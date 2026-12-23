//! Keeps data on disk: one database for each data mod, and `core.db` for the
//! browser's own. Nothing else opens these files or knows SQL, and this knows
//! nothing about what is in a mod's items. See plans/11-data-mods-plan.md.
//!
//! Everything runs in the order it was asked for, on a thread of its own. So what
//! reads after a save always sees it, and a slow disk doesn't stop the window.

use anyhow::{Context as _, Result, anyhow, bail};
use futures::channel::{
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
    oneshot,
};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Transaction, params};
use serde_json::{Map, Value};
use std::{
    collections::HashMap,
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

/// gpui-shell refuses longer lists, so a mod couldn't read more.
pub const MOST_ITEMS: usize = 10_000;
/// For each database. A mod that saves without end must not fill the disk.
const MOST_BYTES: i64 = 500 * 1024 * 1024;
const DAILY_BACKUPS_TO_KEEP: usize = 7;
/// A browser that is just quitting may still use the files.
const LONGEST_WAIT_FOR_ANOTHER_BROWSER: Duration = Duration::from_secs(3);

/// One saved thing of a mod. `fields` doesn't have the ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: Uuid,
    pub fields: Map<String, Value>,
}

/// The tabs as they were when last saved, in the order they were opened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTabs {
    pub tabs: Vec<SavedTab>,
    /// The one on screen.
    pub shown: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    /// Both in milliseconds since 1970.
    pub opened_at: i64,
    pub last_viewed_at: Option<i64>,
}

/// Which icon a page has. Both are codes for an address.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedPageWithIcon {
    pub page: Uuid,
    pub icon: Uuid,
    /// In milliseconds since 1970.
    pub last_used_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedIcon {
    pub id: Uuid,
    pub png: Vec<u8>,
    /// In milliseconds since 1970.
    pub downloaded_at: i64,
}

/// Why nothing can be saved: another browser has these files open.
#[derive(Debug, PartialEq)]
pub struct IsInUse;

/// Arrives once the work is done. The error is for people to read.
pub type Later<Output> = oneshot::Receiver<Result<Output, String>>;

type Work = Box<dyn FnOnce(&mut Databases) + Send>;

/// Cheap to copy. All copies use the same files.
#[derive(Clone)]
pub struct Storage {
    worker: Worker,
}

#[derive(Clone)]
enum Worker {
    Thread(mpsc::Sender<Work>),
    /// Tests with a fake clock can't wait for a thread.
    #[cfg(test)]
    AtOnce(std::sync::Arc<std::sync::Mutex<Databases>>),
}

impl Storage {
    /// Uses this folder, and creates it if needed. If that fails, the browser can
    /// still run, but every call says why nothing is saved.
    ///
    /// Also returns the news: what went wrong with the files and was dealt with,
    /// such as a damaged one that was replaced by its backup. People must hear it.
    pub fn open(folder: &Path) -> Result<(Self, UnboundedReceiver<String>), IsInUse> {
        let (news, heard) = unbounded();
        let mut databases = Databases::open(folder, news)?;
        let (sender, work) = mpsc::channel::<Work>();
        thread::spawn(move || {
            for work in work {
                work(&mut databases);
            }
        });
        let worker = Worker::Thread(sender);
        Ok((Self { worker }, heard))
    }

    /// The same, but each call is done before it returns.
    #[cfg(test)]
    pub fn open_without_thread(folder: &Path) -> (Self, UnboundedReceiver<String>) {
        let (news, heard) = unbounded();
        let databases = Databases::open(folder, news).expect("nothing else uses it");
        let worker = Worker::AtOnce(std::sync::Arc::new(std::sync::Mutex::new(databases)));
        (Self { worker }, heard)
    }

    #[cfg(test)]
    pub fn fail_every_change(&self, fails: bool) {
        self.run(Box::new(move |databases| {
            databases.fails_every_change = fails
        }));
    }

    /// Saves all of them or none. One without an ID is new, and gets one. One with an
    /// ID replaces what was saved, and it is an error if nothing was.
    pub fn save_items(
        &self,
        mod_id: &str,
        items: Vec<(Option<Uuid>, Map<String, Value>)>,
    ) -> Later<Vec<Item>> {
        self.change(Owner::Mod(mod_id.into()), move |changes| {
            let items = items.into_iter();
            items
                .map(|(id, fields)| save_item(changes, id, fields))
                .collect()
        })
    }

    /// Deletes all of them. One that has gone already is fine.
    pub fn delete_items(&self, mod_id: &str, ids: Vec<Uuid>) -> Later<()> {
        self.change(Owner::Mod(mod_id.into()), move |changes| {
            let mut delete = changes.prepare_cached("DELETE FROM item WHERE id = ?1")?;
            for id in ids {
                delete.execute([id.as_bytes()])?;
            }
            Ok(())
        })
    }

    /// `None` if there is no such item.
    pub fn get_item(&self, mod_id: &str, id: Uuid) -> Later<Option<Item>> {
        self.read(Owner::Mod(mod_id.into()), move |connection| {
            let mut find = connection.prepare_cached("SELECT value FROM item WHERE id = ?1")?;
            let value = find.query_row([id.as_bytes()], |row| row.get::<_, String>(0));
            let value = value.optional()?;
            value.map(|value| read_item(id, &value)).transpose()
        })
    }

    /// In the order they were first saved. With `newest`, only that many of the last
    /// ones saved, however many there are. Fails if it would be more than [`MOST_ITEMS`].
    pub fn get_all_items(&self, mod_id: &str, newest: Option<usize>) -> Later<Vec<Item>> {
        self.read(Owner::Mod(mod_id.into()), move |connection| {
            if let Some(newest) = newest.filter(|newest| *newest > MOST_ITEMS) {
                bail!("{newest} items can't be read at once, only {MOST_ITEMS}");
            }
            let count = connection.prepare_cached("SELECT count(*) FROM item")?;
            let count: i64 = { count }.query_row([], |row| row.get(0))?;
            let count = usize::try_from(count)?;
            if newest.is_none() && count > MOST_ITEMS {
                bail!(
                    "there are {count} items, and at most {MOST_ITEMS} can be read at once. To \
                     read only the last ones saved, use getAllItems({{ newest: {MOST_ITEMS} }})"
                );
            }
            let count = newest.map_or(count, |newest| newest.min(count));
            // The last rows, but in the order they were saved.
            let mut find = connection.prepare_cached(
                "SELECT id, value FROM (SELECT row, id, value FROM item ORDER BY row DESC LIMIT ?1) \
                 ORDER BY row",
            )?;
            let mut rows = find.query([i64::try_from(count)?])?;
            let mut items = Vec::with_capacity(count);
            while let Some(row) = rows.next()? {
                let value: String = row.get(1)?;
                items.push(read_item(Uuid::from_bytes(row.get(0)?), &value)?);
            }
            Ok(items)
        })
    }

    /// A random ID for this mod that stays the same, also after a restart. For when
    /// something else keeps its data.
    pub fn id_of_mod(&self, mod_id: &str) -> Later<Uuid> {
        let mod_id = mod_id.to_string();
        self.ask(Owner::Browser, move |databases, _| {
            databases.find_mod_folder(&mod_id)
        })
    }

    /// Replaces the saved tabs.
    pub fn save_tabs(&self, tabs: SavedTabs) -> Later<()> {
        self.change(Owner::Browser, move |changes| {
            changes.execute("DELETE FROM tab", [])?;
            let mut insert = changes.prepare_cached(
                "INSERT INTO tab (id, url, title, opened_at, last_viewed_at, is_shown)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for tab in tabs.tabs {
                insert.execute(params![
                    tab.id.as_bytes(),
                    tab.url,
                    tab.title,
                    tab.opened_at,
                    tab.last_viewed_at,
                    tabs.shown == Some(tab.id),
                ])?;
            }
            Ok(())
        })
    }

    /// Waits for them, because there is nothing to show before that.
    pub fn load_tabs(&self) -> Result<SavedTabs, String> {
        let saved = self.read(Owner::Browser, |connection| {
            let mut find = connection.prepare(
                "SELECT id, url, title, opened_at, last_viewed_at, is_shown FROM tab ORDER BY row",
            )?;
            let mut rows = find.query([])?;
            let mut saved = SavedTabs::default();
            while let Some(row) = rows.next()? {
                let tab = SavedTab {
                    id: Uuid::from_bytes(row.get(0)?),
                    url: row.get(1)?,
                    title: row.get(2)?,
                    opened_at: row.get(3)?,
                    last_viewed_at: row.get(4)?,
                };
                if row.get(5)? {
                    saved.shown = Some(tab.id);
                }
                saved.tabs.push(tab);
            }
            Ok(saved)
        });
        let saved = futures::executor::block_on(saved);
        saved.unwrap_or_else(|_| Err("the storage thread has stopped".into()))
    }

    /// Replaces the saved pages, adds or replaces these icons, and deletes those that no page
    /// uses.
    pub fn save_site_icons(
        &self,
        pages: Vec<SavedPageWithIcon>,
        new_icons: Vec<SavedIcon>,
    ) -> Later<()> {
        self.change(Owner::Browser, move |changes| {
            changes.execute("DELETE FROM page_with_icon", [])?;
            let mut insert = changes.prepare_cached(
                "INSERT INTO page_with_icon (page, icon, last_used_at) VALUES (?1, ?2, ?3)",
            )?;
            for page in pages {
                let (id, icon) = (page.page.as_bytes(), page.icon.as_bytes());
                insert.execute(params![id, icon, page.last_used_at])?;
            }
            let mut insert = changes.prepare_cached(
                "INSERT OR REPLACE INTO site_icon (id, png, downloaded_at) VALUES (?1, ?2, ?3)",
            )?;
            for icon in new_icons {
                insert.execute(params![icon.id.as_bytes(), icon.png, icon.downloaded_at])?;
            }
            changes.execute(
                "DELETE FROM site_icon WHERE id NOT IN (SELECT icon FROM page_with_icon)",
                [],
            )?;
            Ok(())
        })
    }

    /// Waits for them, because tabs are drawn with them right after this.
    pub fn load_site_icons(&self) -> Result<(Vec<SavedPageWithIcon>, Vec<SavedIcon>), String> {
        let saved = self.read(Owner::Browser, |connection| {
            let mut pages =
                connection.prepare("SELECT page, icon, last_used_at FROM page_with_icon")?;
            let pages = pages.query_map([], |row| {
                Ok(SavedPageWithIcon {
                    page: Uuid::from_bytes(row.get(0)?),
                    icon: Uuid::from_bytes(row.get(1)?),
                    last_used_at: row.get(2)?,
                })
            })?;
            let pages = pages.collect::<rusqlite::Result<_>>()?;
            let mut icons = connection.prepare("SELECT id, png, downloaded_at FROM site_icon")?;
            let icons = icons.query_map([], |row| {
                Ok(SavedIcon {
                    id: Uuid::from_bytes(row.get(0)?),
                    png: row.get(1)?,
                    downloaded_at: row.get(2)?,
                })
            })?;
            let icons = icons.collect::<rusqlite::Result<_>>()?;
            Ok((pages, icons))
        });
        let saved = futures::executor::block_on(saved);
        saved.unwrap_or_else(|_| Err("the storage thread has stopped".into()))
    }

    /// Waits until everything asked for so far is on disk, but not forever. Call this
    /// before the program ends. Returns whether it is.
    pub fn finish(&self, longest_wait: Duration) -> bool {
        let (sender, done) = mpsc::channel();
        self.run(Box::new(move |_| {
            sender.send(()).ok();
        }));
        done.recv_timeout(longest_wait).is_ok()
    }

    /// Everything that `change` does is saved, or nothing if it fails.
    fn change<Output: Send + 'static>(
        &self,
        owner: Owner,
        change: impl FnOnce(&Transaction<'_>) -> Result<Output> + Send + 'static,
    ) -> Later<Output> {
        self.ask(owner, move |databases, owner| {
            #[cfg(test)]
            anyhow::ensure!(!databases.fails_every_change, "a test says so");
            databases.back_up_if_due(owner)?;
            let transaction = databases.open_database(owner)?.transaction()?;
            let output = change(&transaction)?;
            transaction.commit()?;
            Ok(output)
        })
    }

    fn read<Output: Send + 'static>(
        &self,
        owner: Owner,
        read: impl FnOnce(&Connection) -> Result<Output> + Send + 'static,
    ) -> Later<Output> {
        self.ask(owner, move |databases, owner| {
            read(databases.open_database(owner)?)
        })
    }

    fn ask<Output: Send + 'static>(
        &self,
        owner: Owner,
        ask: impl FnOnce(&mut Databases, &Owner) -> Result<Output> + Send + 'static,
    ) -> Later<Output> {
        let (sender, answer) = oneshot::channel();
        self.run(Box::new(move |databases| {
            let output = ask(databases, &owner).map_err(|error| {
                if is_damaged(&error) {
                    // It is looked at, and repaired, when it is next opened.
                    databases.open.remove(&owner);
                }
                describe_error(&error)
            });
            sender.send(output).ok();
        }));
        answer
    }

    fn run(&self, work: Work) {
        match &self.worker {
            // If the thread is gone, so is whoever would answer, and the caller hears it.
            Worker::Thread(sender) => drop(sender.send(work)),
            #[cfg(test)]
            Worker::AtOnce(databases) => work(&mut databases.lock().unwrap()),
        }
    }
}

/// Whose data it is. Each has a database file of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Owner {
    /// `core.db`.
    Browser,
    /// A data mod, by its ID.
    Mod(String),
}

impl Owner {
    fn describe(&self) -> String {
        match self {
            Owner::Browser => "the browser's own data, such as tabs".into(),
            Owner::Mod(mod_id) => format!("the data of {mod_id}"),
        }
    }

    /// How each version is made from the one before it, starting with an empty file. Only add
    /// steps at the end, because there are databases and backups of every version.
    fn steps(&self) -> &'static [&'static str] {
        match self {
            Owner::Browser => &[
                "CREATE TABLE mod_folder (
                   mod_id TEXT PRIMARY KEY,
                   folder BLOB NOT NULL UNIQUE CHECK (length(folder) = 16)
                 ) STRICT;
                 CREATE TABLE tab (
                   row            INTEGER PRIMARY KEY,
                   id             BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
                   url            TEXT NOT NULL,
                   title          TEXT NOT NULL,
                   opened_at      INTEGER NOT NULL,
                   last_viewed_at INTEGER,
                   is_shown       INTEGER NOT NULL CHECK (is_shown IN (0, 1))
                 ) STRICT;",
                "CREATE TABLE page_with_icon (
                   page         BLOB PRIMARY KEY NOT NULL CHECK (length(page) = 16),
                   icon         BLOB NOT NULL CHECK (length(icon) = 16),
                   last_used_at INTEGER NOT NULL
                 ) STRICT;
                 CREATE TABLE site_icon (
                   id            BLOB PRIMARY KEY NOT NULL CHECK (length(id) = 16),
                   png           BLOB NOT NULL,
                   downloaded_at INTEGER NOT NULL
                 ) STRICT;",
            ],
            Owner::Mod(_) => &["CREATE TABLE item (
                   row   INTEGER PRIMARY KEY,
                   id    BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
                   value TEXT NOT NULL CHECK (json_valid(value))
                 ) STRICT;"],
        }
    }
}

/// Where one database and its backups are.
#[derive(Clone)]
struct Place {
    file: PathBuf,
    /// Has one file for each day, such as `2026-12-13.db`.
    backups: PathBuf,
}

struct Databases {
    /// Or why it can't be used.
    folder: Result<PathBuf, String>,
    open: HashMap<Owner, Connection>,
    /// The day of the last backup of each that is open.
    backed_up: HashMap<Owner, String>,
    news: UnboundedSender<String>,
    #[cfg(test)]
    fails_every_change: bool,
    /// Others can't lock it until this is closed.
    _lock: Option<File>,
}

impl Databases {
    fn open(folder: &Path, news: UnboundedSender<String>) -> Result<Self, IsInUse> {
        let lock = lock_folder(folder);
        let (folder, lock) = match lock {
            Ok(Some(lock)) => (Ok(folder.to_path_buf()), Some(lock)),
            Ok(None) => return Err(IsInUse),
            Err(error) => (Err(format!("{error:#}")), None),
        };
        Ok(Self {
            folder,
            open: HashMap::new(),
            backed_up: HashMap::new(),
            news,
            #[cfg(test)]
            fails_every_change: false,
            _lock: lock,
        })
    }

    fn open_database(&mut self, owner: &Owner) -> Result<&mut Connection> {
        if !self.open.contains_key(owner) {
            let place = self.find_place(owner)?;
            let connection = match open_file(&place.file, owner) {
                Err(error) if is_damaged(&error) => self.replace_damaged(&place, owner)?,
                opened => opened?,
            };
            self.open.insert(owner.clone(), connection);
        }
        Ok(self.open.get_mut(owner).expect("it was just opened"))
    }

    fn find_place(&mut self, owner: &Owner) -> Result<Place> {
        let folder = self.folder.clone().map_err(|error| anyhow!(error))?;
        let Owner::Mod(mod_id) = owner else {
            return Ok(Place {
                file: folder.join("core.db"),
                backups: folder.join("backups/core"),
            });
        };
        let id = self.find_mod_folder(mod_id)?.to_string();
        Ok(Place {
            file: folder.join("mods").join(&id).join("data.db"),
            backups: folder.join("backups/mods").join(&id),
        })
    }

    /// The name of the folder with a mod's data. A mod's own name isn't used, because
    /// it may be renamed one day.
    fn find_mod_folder(&mut self, mod_id: &str) -> Result<Uuid> {
        let mods = self.folder.clone().map_err(|error| anyhow!(error))?;
        let mods = mods.join("mods");
        let core = self.open_database(&Owner::Browser)?;
        let known = core
            .prepare_cached("SELECT folder FROM mod_folder WHERE mod_id = ?1")?
            .query_row([mod_id], |row| row.get(0))
            .optional()?;
        if let Some(folder) = known {
            return Ok(Uuid::from_bytes(folder));
        }
        // `core.db` may have been replaced by an older backup.
        let folder = find_folder_by_name(&mods, mod_id).unwrap_or_else(Uuid::now_v7);
        let path = mods.join(folder.to_string());
        fs::create_dir_all(&path)
            .with_context(|| format!("could not create {}", path.display()))?;
        fs::write(path.join(NAME_FILE), mod_id)
            .with_context(|| format!("could not write in {}", path.display()))?;
        core.execute(
            "INSERT INTO mod_folder (mod_id, folder) VALUES (?1, ?2)",
            params![mod_id, folder.as_bytes()],
        )?;
        Ok(folder)
    }

    /// Keeps the damaged file, for anyone who can still read something in it, and
    /// uses the newest backup that works. If there is none, starts empty.
    fn replace_damaged(&mut self, place: &Place, owner: &Owner) -> Result<Connection> {
        let now: String = Connection::open_in_memory()?.query_row(
            "SELECT strftime('%Y-%m-%d-%H%M%f', 'now', 'localtime')",
            [],
            |row| row.get(0),
        )?;
        let damaged = place.file.with_extension(format!("damaged-{now}.db"));
        fs::rename(&place.file, &damaged)
            .with_context(|| format!("could not move {}", place.file.display()))?;
        // It belongs to the damaged file, and would be applied to the next one.
        let journal = |file: &Path| PathBuf::from(format!("{}-journal", file.display()));
        fs::rename(journal(&place.file), journal(&damaged)).ok();

        let mut used = None;
        for backup in list_backups(&place.backups).into_iter().rev() {
            if fs::copy(&backup, &place.file).is_ok()
                && let Ok(connection) = open_file(&place.file, owner)
            {
                used = Some((connection, backup));
                break;
            }
            fs::remove_file(&place.file).ok();
        }
        let (connection, instead) = match used {
            Some((connection, backup)) => {
                let day = backup.file_stem().unwrap_or_default().to_string_lossy();
                let instead = format!(
                    "Restored the backup from the start of {day}. Anything saved after that is missing"
                );
                (connection, instead)
            }
            None => {
                let instead = "There was no backup, so it starts empty".to_string();
                (open_file(&place.file, owner)?, instead)
            }
        };
        self.tell(format!(
            "Damaged file: could not read {}. {instead}. The damaged file was kept at {}",
            owner.describe(),
            damaged.display()
        ));
        Ok(connection)
    }

    /// Before the first change of each day. So a backup has everything up to the day
    /// before, and a mistake made today can be undone.
    fn back_up_if_due(&mut self, owner: &Owner) -> Result<()> {
        let connection = self.open_database(owner)?;
        let today = "SELECT date('now', 'localtime')";
        let today: String = connection.query_row(today, [], |row| row.get(0))?;
        if self.backed_up.get(owner) == Some(&today) {
            return Ok(());
        }
        let place = self.find_place(owner)?;
        let backup = place.backups.join(format!("{today}.db"));
        let connection = self.open_database(owner)?;
        if !backup.exists()
            && let Err(error) = write_backup(connection, &place.backups, &backup)
        {
            // What is being saved now matters more.
            self.tell(format!(
                "Backup failed for {}: {}",
                owner.describe(),
                describe_error(&error)
            ));
        }
        self.backed_up.insert(owner.clone(), today);
        Ok(())
    }

    fn tell(&self, news: String) {
        self.news.unbounded_send(news).ok();
    }
}

/// Has the mod's name, so that people, and a browser that lost `core.db`, know whose
/// data is beside it.
const NAME_FILE: &str = "name.txt";

fn find_folder_by_name(mods: &Path, mod_id: &str) -> Option<Uuid> {
    let mut folders = fs::read_dir(mods).ok()?.flatten().filter(|folder| {
        let name = fs::read_to_string(folder.path().join(NAME_FILE));
        name.is_ok_and(|name| name.trim() == mod_id)
    });
    folders.find_map(|folder| Uuid::parse_str(folder.file_name().to_str()?).ok())
}

/// `None` if another browser has it.
fn lock_folder(folder: &Path) -> Result<Option<File>> {
    let describe = || format!("could not use {}", folder.display());
    fs::create_dir_all(folder).with_context(describe)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("in-use.lock"))
        .with_context(describe)?;
    let started = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(Some(lock)),
            Err(TryLockError::WouldBlock)
                if started.elapsed() < LONGEST_WAIT_FOR_ANOTHER_BROWSER =>
            {
                thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error).with_context(describe),
        }
    }
}

/// Opens a database and checks all of it. Creates it if there is none.
fn open_file(file: &Path, owner: &Owner) -> Result<Connection> {
    let mut connection =
        Connection::open(file).with_context(|| format!("could not open {}", file.display()))?;
    connection.busy_timeout(Duration::from_secs(5))?;
    // With a write-ahead log, a database is three files, and people would copy only
    // one. `fullfsync` has the disk really write, which macOS doesn't otherwise.
    connection.execute_batch(
        "PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;",
    )?;
    let page_size: i64 = connection.query_row("PRAGMA page_size", [], |row| row.get(0))?;
    let most_pages = format!("PRAGMA max_page_count = {}", MOST_BYTES / page_size);
    connection.query_row(&most_pages, [], |_| Ok(()))?;
    let health: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if health != "ok" {
        return Err(Damaged(health).into());
    }
    set_up(&mut connection, owner)?;
    Ok(connection)
}

fn set_up(connection: &mut Connection, owner: &Owner) -> Result<()> {
    let version = "PRAGMA user_version";
    let version: u32 = connection.query_row(version, [], |row| row.get(0))?;
    let version = usize::try_from(version)?;
    let steps = owner.steps();
    if version > steps.len() {
        bail!(
            "{} was saved by a newer version of Describe, and this one can't read it",
            owner.describe()
        );
    }
    if version < steps.len() {
        let transaction = connection.transaction()?;
        for step in &steps[version..] {
            transaction.execute_batch(step)?;
        }
        transaction.execute_batch(&format!("PRAGMA user_version = {}", steps.len()))?;
        transaction.commit()?;
    }
    Ok(())
}

fn write_backup(connection: &Connection, folder: &Path, backup: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    // Under another name, so that half a backup never looks like one.
    let unfinished = folder.join("unfinished");
    fs::remove_file(&unfinished).ok();
    let written = connection.execute("VACUUM INTO ?1", [unfinished.to_string_lossy()]);
    if let Err(error) = written {
        fs::remove_file(&unfinished).ok();
        return Err(error.into());
    }
    fs::rename(&unfinished, backup)?;
    let backups = list_backups(folder);
    let old = backups.len().saturating_sub(DAILY_BACKUPS_TO_KEEP);
    for backup in &backups[..old] {
        fs::remove_file(backup).ok();
    }
    Ok(())
}

/// Oldest first. Leaves out files that people put there under other names.
fn list_backups(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut backups: Vec<_> = entries
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let shape: String = name
                .chars()
                .map(|character| match character.is_ascii_digit() {
                    true => '0',
                    false => character,
                })
                .collect();
            shape == "0000-00-00.db"
        })
        .collect();
    backups.sort();
    backups
}

fn save_item(
    changes: &Transaction<'_>,
    id: Option<Uuid>,
    fields: Map<String, Value>,
) -> Result<Item> {
    let value = serde_json::to_string(&fields)?;
    if let Some(id) = id {
        let mut update = changes.prepare_cached("UPDATE item SET value = ?2 WHERE id = ?1")?;
        if update.execute(params![id.as_bytes(), value])? == 0 {
            bail!(
                "this mod has no item with the ID {id}. It may have been deleted. For a new item, \
                 leave out `id`"
            );
        }
        return Ok(Item { id, fields });
    }
    let id = Uuid::now_v7();
    changes
        .prepare_cached("INSERT INTO item (id, value) VALUES (?1, ?2)")?
        .execute(params![id.as_bytes(), value])?;
    Ok(Item { id, fields })
}

fn read_item(id: Uuid, value: &str) -> Result<Item> {
    let fields = serde_json::from_str(value)
        .with_context(|| format!("the item with the ID {id} isn't an object"))?;
    Ok(Item { id, fields })
}

/// What SQLite found when it checked a file.
#[derive(Debug)]
struct Damaged(String);

impl std::fmt::Display for Damaged {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "the file is damaged: {}", self.0)
    }
}

impl std::error::Error for Damaged {}

fn is_damaged(error: &anyhow::Error) -> bool {
    error.is::<Damaged>()
        || matches!(
            sqlite_error_code(error),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        )
}

fn sqlite_error_code(error: &anyhow::Error) -> Option<ErrorCode> {
    let error = error.downcast_ref::<rusqlite::Error>();
    error.and_then(rusqlite::Error::sqlite_error_code)
}

fn describe_error(error: &anyhow::Error) -> String {
    match sqlite_error_code(error) {
        Some(ErrorCode::DiskFull) => format!(
            "there is no room. Either the disk is full, or this is more than the {} MB that each \
             mod can save",
            MOST_BYTES / 1024 / 1024
        ),
        _ => format!("{error:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use futures::executor::block_on;
    use serde_json::json;

    /// With the real thread.
    fn open(folder: &TemporaryFolder) -> (Storage, UnboundedReceiver<String>) {
        Storage::open(&folder.path().join("data")).unwrap()
    }

    fn fields(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(fields) => fields,
            _ => panic!("not an object"),
        }
    }

    fn save(
        storage: &Storage,
        mod_id: &str,
        id: Option<Uuid>,
        value: Value,
    ) -> Result<Item, String> {
        let saved = storage.save_items(mod_id, vec![(id, fields(value))]);
        block_on(saved).unwrap().map(|mut items| items.remove(0))
    }

    fn values(storage: &Storage, mod_id: &str) -> Vec<Value> {
        let items = block_on(storage.get_all_items(mod_id, None))
            .unwrap()
            .unwrap();
        items.into_iter().map(|item| item.fields.into()).collect()
    }

    /// The file with the data of a mod.
    fn file_of(folder: &TemporaryFolder, mod_id: &str) -> PathBuf {
        let mods = folder.path().join("data/mods");
        let id = find_folder_by_name(&mods, mod_id).unwrap();
        mods.join(id.to_string()).join("data.db")
    }

    fn backups_of(folder: &TemporaryFolder, mod_id: &str) -> PathBuf {
        let file = file_of(folder, mod_id);
        let id = file.parent().unwrap().file_name().unwrap();
        folder.path().join("data/backups/mods").join(id)
    }

    fn news(heard: &mut UnboundedReceiver<String>) -> Vec<String> {
        std::iter::from_fn(|| heard.try_recv().ok()).collect()
    }

    #[test]
    fn items_are_still_there_after_opening_again() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let first = save(&storage, "notes", None, json!({ "text": "a" })).unwrap();
        let second = save(
            &storage,
            "notes",
            None,
            json!({ "text": "b", "more": [1, null] }),
        );
        let second = second.unwrap();
        assert_ne!(first.id, second.id);
        // Replacing one keeps its place, and drops fields that are left out.
        save(&storage, "notes", Some(first.id), json!({ "new": 1.5 })).unwrap();
        // Nobody waits for this, or for the files to be closed.
        drop(storage.save_items("notes", vec![(None, fields(json!({ "text": "c" })))]));
        assert!(storage.finish(Duration::from_secs(10)));
        drop(storage);

        let (storage, mut heard) = open(&folder);
        let expected = [
            json!({ "new": 1.5 }),
            json!({ "text": "b", "more": [1, null] }),
            json!({ "text": "c" }),
        ];
        assert_eq!(values(&storage, "notes"), expected);
        let found = block_on(storage.get_item("notes", second.id)).unwrap();
        assert_eq!(found.unwrap(), Some(second.clone()));

        block_on(storage.delete_items("notes", vec![second.id, Uuid::now_v7()]))
            .unwrap()
            .unwrap();
        let found = block_on(storage.get_item("notes", second.id)).unwrap();
        assert_eq!(found.unwrap(), None);
        assert_eq!(values(&storage, "notes").len(), 2);
        assert!(news(&mut heard).is_empty());
    }

    #[test]
    fn several_items_are_saved_together_or_not_at_all() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let saved = save(&storage, "notes", None, json!({ "text": "a" })).unwrap();
        let unknown = Uuid::now_v7();
        let items = vec![
            (Some(saved.id), fields(json!({ "text": "changed" }))),
            (None, fields(json!({ "text": "new" }))),
            (Some(unknown), fields(json!({}))),
        ];
        let error = block_on(storage.save_items("notes", items))
            .unwrap()
            .unwrap_err();
        assert!(error.contains(&unknown.to_string()), "{error}");
        assert_eq!(values(&storage, "notes"), [json!({ "text": "a" })]);
    }

    #[test]
    fn a_mod_can_not_reach_the_items_of_another() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let mine = save(&storage, "mine", None, json!({})).unwrap();
        assert!(values(&storage, "yours").is_empty());
        assert_eq!(
            block_on(storage.get_item("yours", mine.id))
                .unwrap()
                .unwrap(),
            None
        );
        assert!(save(&storage, "yours", Some(mine.id), json!({})).is_err());
        assert_ne!(file_of(&folder, "mine"), file_of(&folder, "yours"));
    }

    #[test]
    fn a_mod_keeps_its_random_id() {
        let folder = TemporaryFolder::new();
        let ask = |storage: &Storage, mod_id| {
            let id = futures::executor::block_on(storage.id_of_mod(mod_id));
            id.unwrap().unwrap()
        };
        let (storage, _) = open(&folder);
        let id = ask(&storage, "blocker");
        assert_ne!(ask(&storage, "other"), id);
        drop(storage);
        assert_eq!(ask(&open(&folder).0, "blocker"), id);
    }

    #[test]
    fn too_many_items_are_an_error_and_not_a_shorter_list() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let many = |count| (0..count).map(|_| (None, Map::new())).collect();
        block_on(storage.save_items("notes", many(MOST_ITEMS)))
            .unwrap()
            .unwrap();
        assert_eq!(values(&storage, "notes").len(), MOST_ITEMS);
        block_on(storage.save_items("notes", many(1)))
            .unwrap()
            .unwrap();
        let error = block_on(storage.get_all_items("notes", None))
            .unwrap()
            .unwrap_err();
        assert!(error.contains("10001 items"), "{error}");

        // Only the last ones can still be read, in the order they were saved.
        save(&storage, "notes", None, json!({ "text": "last" })).unwrap();
        let newest = block_on(storage.get_all_items("notes", Some(2)))
            .unwrap()
            .unwrap();
        let texts: Vec<_> = newest.iter().map(|item| item.fields.get("text")).collect();
        assert_eq!(texts, [None, Some(&json!("last"))]);
        let error = block_on(storage.get_all_items("notes", Some(MOST_ITEMS + 1)))
            .unwrap()
            .unwrap_err();
        assert!(error.contains("only 10000"), "{error}");
    }

    #[test]
    fn the_newest_items_are_the_last_saved_even_after_some_were_deleted() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let [first, second, third] = ["a", "b", "c"]
            .map(|text| save(&storage, "notes", None, json!({ "text": text })).unwrap());
        save(
            &storage,
            "notes",
            Some(first.id),
            json!({ "text": "a again" }),
        )
        .unwrap();
        block_on(storage.delete_items("notes", vec![third.id]))
            .unwrap()
            .unwrap();
        save(&storage, "notes", None, json!({ "text": "d" })).unwrap();
        let newest = block_on(storage.get_all_items("notes", Some(2)))
            .unwrap()
            .unwrap();
        let ids: Vec<_> = newest.iter().map(|item| item.id).collect();
        assert_eq!(ids[0], second.id);
        assert_eq!(newest[1].fields["text"], "d");
        let all = block_on(storage.get_all_items("notes", Some(10))).unwrap();
        assert_eq!(all.unwrap().len(), 3);
    }

    #[test]
    fn a_mod_that_saves_without_end_is_stopped_with_a_clear_error() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        save(&storage, "notes", None, json!({ "text": "a" })).unwrap();
        // The real limit would take a while.
        let lower = storage.ask(Owner::Mod("notes".into()), |databases, owner| {
            let connection = databases.open_database(owner)?;
            connection.query_row("PRAGMA max_page_count = 20", [], |_| Ok(()))?;
            Ok(())
        });
        block_on(lower).unwrap().unwrap();
        let large = json!({ "text": "x".repeat(1_000_000) });
        let error = save(&storage, "notes", None, large).unwrap_err();
        assert!(error.contains("there is no room"), "{error}");
        // The rest is unharmed, and others can still save.
        save(&storage, "notes", None, json!({ "text": "b" })).unwrap();
        assert_eq!(values(&storage, "notes").len(), 2);
        save(&storage, "other", None, json!({})).unwrap();
    }

    #[test]
    fn tabs_are_replaced_as_a_whole() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        assert_eq!(storage.load_tabs(), Ok(SavedTabs::default()));
        let tab = |title: &str, last_viewed_at| SavedTab {
            id: Uuid::now_v7(),
            url: "https://example.com/".into(),
            title: title.into(),
            opened_at: 1_765_000_000_000,
            last_viewed_at,
        };
        let tabs = vec![tab("a", Some(1_765_000_000_001)), tab("", None)];
        let mut saved = SavedTabs {
            shown: Some(tabs[0].id),
            tabs,
        };
        block_on(storage.save_tabs(saved.clone())).unwrap().unwrap();
        assert_eq!(storage.load_tabs().as_ref(), Ok(&saved));
        saved.tabs.remove(0);
        saved.shown = None;
        block_on(storage.save_tabs(saved.clone())).unwrap().unwrap();
        drop(storage);
        assert_eq!(open(&folder).0.load_tabs(), Ok(saved));
    }

    #[test]
    fn icons_that_no_page_uses_are_deleted() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        assert_eq!(storage.load_site_icons(), Ok(Default::default()));
        let [first, second] = [1, 2].map(|number| SavedIcon {
            id: Uuid::now_v7(),
            png: vec![number; 3000],
            downloaded_at: 1_765_000_000_000,
        });
        let page = |icon: &SavedIcon| SavedPageWithIcon {
            page: Uuid::now_v7(),
            icon: icon.id,
            last_used_at: 1_765_000_000_001,
        };
        let pages = vec![page(&first), page(&second)];
        let icons = vec![first, second.clone()];
        let saved = storage.save_site_icons(pages.clone(), icons);
        block_on(saved).unwrap().unwrap();
        let saved = storage.save_site_icons(pages[1..].to_vec(), Vec::new());
        block_on(saved).unwrap().unwrap();
        drop(storage);
        let saved = open(&folder).0.load_site_icons();
        assert_eq!(saved, Ok((pages[1..].to_vec(), vec![second])));
    }

    /// As it was before there were icons. Never change this.
    const OLD_CORE_DATABASE: &str = "
        CREATE TABLE mod_folder (
          mod_id TEXT PRIMARY KEY,
          folder BLOB NOT NULL UNIQUE CHECK (length(folder) = 16)
        ) STRICT;
        CREATE TABLE tab (
          row            INTEGER PRIMARY KEY,
          id             BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
          url            TEXT NOT NULL,
          title          TEXT NOT NULL,
          opened_at      INTEGER NOT NULL,
          last_viewed_at INTEGER,
          is_shown       INTEGER NOT NULL CHECK (is_shown IN (0, 1))
        ) STRICT;
        INSERT INTO tab (id, url, title, opened_at, is_shown)
          VALUES (randomblob(16), 'https://old.example/', 'Old', 1, 1);
        PRAGMA user_version = 1;";

    #[test]
    fn a_database_and_a_backup_from_before_icons_still_work() {
        let folder = TemporaryFolder::new();
        for file in ["data/core.db", "data/backups/core/2026-12-01.db"] {
            let file = folder.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let old = Connection::open(&file).unwrap();
            old.execute_batch(OLD_CORE_DATABASE).unwrap();
        }
        let icon = SavedIcon {
            id: Uuid::now_v7(),
            png: vec![1],
            downloaded_at: 1,
        };
        let page = SavedPageWithIcon {
            page: Uuid::now_v7(),
            icon: icon.id,
            last_used_at: 1,
        };
        let (pages, icons) = (vec![page], vec![icon]);
        for is_damaged in [false, true] {
            if is_damaged {
                // Today's backup is from after the change, so only the old one is left.
                let backups = folder.path().join("data/backups/core");
                fs::remove_file(list_backups(&backups).pop().unwrap()).unwrap();
                assert_eq!(list_backups(&backups).len(), 1);
                folder.write("data/core.db", "nonsense that isn't a database at all");
            }
            let (storage, mut heard) = open(&folder);
            let tabs = storage.load_tabs().unwrap();
            assert_eq!(tabs.tabs[0].url, "https://old.example/");
            assert_eq!(tabs.shown, Some(tabs.tabs[0].id));
            assert_eq!(news(&mut heard).len(), usize::from(is_damaged));
            assert_eq!(storage.load_site_icons(), Ok(Default::default()));
            let saved = storage.save_site_icons(pages.clone(), icons.clone());
            block_on(saved).unwrap().unwrap();
            let saved = storage.load_site_icons();
            assert_eq!(saved, Ok((pages.clone(), icons.clone())));
        }
    }

    #[test]
    fn a_second_browser_can_not_use_the_same_files() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        let data = folder.path().join("data");
        assert_eq!(Storage::open(&data).err(), Some(IsInUse));
        // One that is quitting gets the time to do so.
        let quitting = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(storage);
        });
        assert!(Storage::open(&data).is_ok());
        quitting.join().unwrap();
    }

    #[test]
    fn without_a_folder_every_call_says_why() {
        let folder = TemporaryFolder::new();
        // A file is where the folder should be.
        folder.write("data", "");
        let (storage, _) = open(&folder);
        let error = save(&storage, "notes", None, json!({})).unwrap_err();
        assert!(error.contains("could not use"), "{error}");
        assert!(storage.load_tabs().is_err());
        assert!(storage.finish(Duration::from_secs(10)));
    }

    #[test]
    fn there_is_one_backup_for_each_day_with_changes() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        save(&storage, "notes", None, json!({ "day": 1 })).unwrap();
        save(&storage, "notes", None, json!({ "day": 1 })).unwrap();
        values(&storage, "unused");
        drop(storage);
        assert!(list_backups(&backups_of(&folder, "unused")).is_empty());

        let backups = backups_of(&folder, "notes");
        let [today] = &list_backups(&backups)[..] else {
            panic!("there should be one");
        };
        // As if that was days ago, and there were more.
        fs::rename(today, backups.join("2020-01-09.db")).unwrap();
        for day in 1..=8 {
            fs::copy(
                backups.join("2020-01-09.db"),
                backups.join(format!("2020-01-0{day}.db")),
            )
            .unwrap();
        }
        fs::write(backups.join("mine.db"), "").unwrap();
        let (storage, _) = open(&folder);
        values(&storage, "notes");
        assert_eq!(list_backups(&backups).len(), 9);
        save(&storage, "notes", None, json!({ "day": 2 })).unwrap();
        let kept = list_backups(&backups);
        assert_eq!(kept.len(), DAILY_BACKUPS_TO_KEEP);
        assert!(kept[0].ends_with("2020-01-04.db"));
        assert!(backups.join("mine.db").exists());

        // The newest has what there was before today.
        let count: i64 = Connection::open(kept.last().unwrap())
            .unwrap()
            .query_row("SELECT count(*) FROM item", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn one_backup_can_be_put_back_without_touching_the_others() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        for mod_id in ["notes", "other"] {
            save(&storage, mod_id, None, json!({ "day": 1 })).unwrap();
        }
        drop(storage);
        let backups = backups_of(&folder, "notes");
        fs::remove_file(&list_backups(&backups)[0]).unwrap();
        let (storage, _) = open(&folder);
        for mod_id in ["notes", "other"] {
            save(&storage, mod_id, None, json!({ "day": 2 })).unwrap();
        }
        drop(storage);

        fs::copy(&list_backups(&backups)[0], file_of(&folder, "notes")).unwrap();
        let (storage, _) = open(&folder);
        assert_eq!(values(&storage, "notes"), [json!({ "day": 1 })]);
        assert_eq!(values(&storage, "other").len(), 2);
    }

    #[test]
    fn a_damaged_file_is_replaced_by_its_newest_good_backup() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        save(&storage, "notes", None, json!({ "day": 1 })).unwrap();
        save(&storage, "other", None, json!({ "day": 1 })).unwrap();
        drop(storage);
        let (file, backups) = (file_of(&folder, "notes"), backups_of(&folder, "notes"));
        fs::copy(&file, backups.join("2020-01-01.db")).unwrap();
        let newest = list_backups(&backups).pop().unwrap();
        fs::write(&newest, "nonsense that isn't a database at all").unwrap();
        fs::write(&file, "nonsense that isn't a database at all").unwrap();

        let (storage, mut heard) = open(&folder);
        assert_eq!(values(&storage, "notes"), [json!({ "day": 1 })]);
        assert_eq!(values(&storage, "other"), [json!({ "day": 1 })]);
        let news = news(&mut heard);
        assert_eq!(news.len(), 1);
        assert!(
            news[0].contains("Damaged file: could not read the data of notes."),
            "{news:?}"
        );
        assert!(news[0].contains("2020-01-01"), "{news:?}");
        let damaged = news[0].rsplit(' ').next().unwrap();
        assert!(fs::read_to_string(damaged).unwrap().starts_with("nonsense"));
        // It can be used as before.
        save(&storage, "notes", None, json!({ "day": 2 })).unwrap();
        assert_eq!(values(&storage, "notes").len(), 2);
    }

    #[test]
    fn losing_the_browsers_own_file_does_not_lose_the_data_of_mods() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        save(&storage, "notes", None, json!({ "text": "a" })).unwrap();
        drop(storage);
        fs::remove_dir_all(folder.path().join("data/backups")).unwrap();
        folder.write("data/core.db", "nonsense that isn't a database at all");
        let (storage, mut heard) = open(&folder);
        assert_eq!(values(&storage, "notes"), [json!({ "text": "a" })]);
        assert!(news(&mut heard)[0].contains("There was no backup"));
    }

    #[test]
    fn data_from_a_newer_version_is_left_alone() {
        let folder = TemporaryFolder::new();
        let (storage, _) = open(&folder);
        save(&storage, "notes", None, json!({})).unwrap();
        drop(storage);
        let file = file_of(&folder, "notes");
        Connection::open(&file)
            .unwrap()
            .execute_batch("PRAGMA user_version = 99")
            .unwrap();
        let before = fs::read(&file).unwrap();
        let (storage, _) = open(&folder);
        let error = save(&storage, "notes", None, json!({})).unwrap_err();
        assert!(error.contains("newer version of Describe"), "{error}");
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}
