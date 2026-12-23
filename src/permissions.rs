//! What each mod may do beyond the browser itself, such as reach a website. A mod asks
//! in its `mod.json`, and only you can allow it, once, in the window. See
//! docs/12-hooks-plan.md#step-7.

use anyhow::{Context as _, Result, bail, ensure};
use gpui::Context;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::{Component, Path, PathBuf},
};

const FILE_NAME: &str = "permissions.json";

/// One thing that a mod can't do unless you allow it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    /// Talk to this one website or service.
    Network(String),
    /// Read and change everything in this folder.
    Files(PathBuf),
    ReadClipboard,
    WriteClipboard,
    ShowNotifications,
}

impl Permission {
    /// Understands one line of `needs` in a `mod.json`.
    pub fn understand(text: &str, home_folder: &Path) -> Result<Self> {
        match text.split_once(':') {
            Some(("network", host)) => {
                let is_name = |part: &str| {
                    let mut letters = part.chars();
                    !part.is_empty() && letters.all(|it| it.is_ascii_alphanumeric() || it == '-')
                };
                let is_host = host.split('.').all(is_name);
                ensure!(
                    is_host,
                    "\"{text}\": write only the name of one website, such as \
                     \"network:api.github.com\""
                );
                Ok(Self::Network(host.to_ascii_lowercase()))
            }
            Some(("files", folder)) => Ok(Self::Files(
                understand_folder(folder, home_folder).with_context(|| format!("\"{text}\""))?,
            )),
            Some(("clipboard", "read")) => Ok(Self::ReadClipboard),
            Some(("clipboard", "write")) => Ok(Self::WriteClipboard),
            None if text == "notifications" => Ok(Self::ShowNotifications),
            _ => bail!(
                "\"{text}\" isn't something a mod can need. It can need \
                 \"network:api.example.com\", \"files:~/Some Folder\", \"clipboard:read\", \
                 \"clipboard:write\" and \"notifications\""
            ),
        }
    }

    /// As in a `mod.json`, with whole paths.
    pub fn as_written(&self) -> String {
        match self {
            Self::Network(host) => format!("network:{host}"),
            Self::Files(folder) => format!("files:{}", folder.display()),
            Self::ReadClipboard => "clipboard:read".into(),
            Self::WriteClipboard => "clipboard:write".into(),
            Self::ShowNotifications => "notifications".into(),
        }
    }
}

/// For people who decide whether to allow it.
impl fmt::Display for Permission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(host) => write!(formatter, "exchange data with {host}"),
            Self::Files(folder) => {
                write!(formatter, "read and change files in {}", folder.display())
            }
            Self::ReadClipboard => write!(formatter, "read what you copied"),
            Self::WriteClipboard => write!(formatter, "replace what you copied"),
            Self::ShowNotifications => write!(formatter, "show notifications"),
        }
    }
}

/// Refuses folders that would give away much more than anyone expects.
fn understand_folder(folder: &str, home_folder: &Path) -> Result<PathBuf> {
    let path = match folder.strip_prefix("~/") {
        Some(inside) => home_folder.join(inside),
        None => PathBuf::from(folder),
    };
    let mut parts = path.components();
    ensure!(
        path.is_absolute() && parts.all(|part| part != Component::ParentDir),
        "write a whole path, such as \"files:~/Documents/Notes\", without \"..\""
    );
    // Removes a slash at the end and the like, so that each folder has one name.
    let path: PathBuf = path.components().collect();
    refuse_private_folder(&path, home_folder)?;
    // Also where it really is: it may be a link, or have other capitals.
    if let (Ok(path), Ok(home_folder)) = (path.canonicalize(), home_folder.canonicalize()) {
        refuse_private_folder(&path, &home_folder)?;
    }
    Ok(path)
}

fn refuse_private_folder(path: &Path, home_folder: &Path) -> Result<()> {
    ensure!(
        !home_folder.starts_with(path),
        "a mod can't get your whole home folder. Choose a folder in it"
    );
    let first = path.strip_prefix(home_folder).ok();
    let first = first.and_then(|inside| inside.components().next());
    let first = first.map(|name| name.as_os_str().to_string_lossy().to_lowercase());
    // What apps know about you, and hidden folders, which often hold keys.
    let is_private = first.is_some_and(|name| name == "library" || name.starts_with('.'));
    ensure!(
        !is_private,
        "a mod can't get this folder, because apps keep settings and passwords there"
    );
    Ok(())
}

/// What a mod still waits for.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub mod_id: String,
    pub needs: Vec<Permission>,
}

/// Tell the views that show it with `cx.observe`.
pub struct Permissions {
    /// Where they are saved. An agent can read and change that file, like everything
    /// else of yours. This protects against mods, not against programs.
    file: PathBuf,
    allowed: BTreeMap<String, BTreeSet<Permission>>,
    waiting: BTreeMap<String, Vec<Permission>>,
    /// You said "not now". They ask again the next time the browser starts.
    put_off: BTreeSet<String>,
}

/// You allowed something, or took it back, so this mod must be loaded again.
pub struct PermissionsChanged {
    pub mod_id: String,
}

impl gpui::EventEmitter<PermissionsChanged> for Permissions {}

impl Permissions {
    /// Without a file that makes sense, nothing is allowed.
    pub fn open(data_folder: &Path) -> Self {
        let file = data_folder.join(FILE_NAME);
        let allowed = match read(&file) {
            Ok(allowed) => allowed,
            Err(error) => {
                eprintln!("mods must ask again for what they need: {error:#}");
                BTreeMap::new()
            }
        };
        Self {
            file,
            allowed,
            waiting: BTreeMap::new(),
            put_off: BTreeSet::new(),
        }
    }

    /// Call this each time a mod of yours is loaded. Returns what it may do now. If
    /// anything is missing, you are asked.
    pub fn find_allowed(
        &mut self,
        mod_id: &str,
        needs: &[Permission],
        cx: &mut Context<Self>,
    ) -> Vec<Permission> {
        let allowed = self.allowed.get(mod_id);
        let is_allowed = |need: &&Permission| allowed.is_some_and(|it| it.contains(need));
        let (has, lacks): (Vec<_>, Vec<_>) = needs.iter().partition(is_allowed);
        let has = has.into_iter().cloned().collect();
        let lacks: Vec<_> = lacks.into_iter().cloned().collect();
        let before = self.waiting.get(mod_id);
        if before.map_or(&[][..], Vec::as_slice) != lacks {
            match lacks.is_empty() {
                true => self.waiting.remove(mod_id),
                // It asks for something else now.
                false => {
                    self.put_off.remove(mod_id);
                    self.waiting.insert(mod_id.into(), lacks)
                }
            };
            cx.notify();
        }
        has
    }

    /// Nobody needs to decide about mods that aren't installed or used any more.
    pub fn keep_waiting_only_for(
        &mut self,
        is_used: impl Fn(&str) -> bool,
        cx: &mut Context<Self>,
    ) {
        let before = self.waiting.len();
        self.waiting.retain(|mod_id, _| is_used(mod_id));
        if self.waiting.len() != before {
            cx.notify();
        }
    }

    /// What to ask you now.
    pub fn questions(&self) -> Vec<Waiting> {
        self.all_waiting()
            .filter(|waiting| !self.put_off.contains(&waiting.mod_id))
            .collect()
    }

    /// For the report, so that an agent knows why something doesn't work.
    pub fn describe_waiting(&self) -> Option<String> {
        let lines = self.all_waiting().map(|Waiting { mod_id, needs }| {
            let needs: Vec<_> = needs.iter().map(Permission::to_string).collect();
            format!("\n  {mod_id}: {}", needs.join(", "))
        });
        let lines: String = lines.collect();
        (!lines.is_empty()).then(|| {
            format!("Waiting until you allow it in the window, so it can't do this yet:{lines}")
        })
    }

    fn all_waiting(&self) -> impl Iterator<Item = Waiting> {
        let waiting = self.waiting.iter();
        waiting.map(|(mod_id, needs)| Waiting {
            mod_id: mod_id.clone(),
            needs: needs.clone(),
        })
    }

    /// Only call this because of a click in a part of the window that no mod draws.
    /// `question` is what you saw, and nothing else is allowed.
    pub fn allow(&mut self, question: &Waiting, cx: &mut Context<Self>) {
        let allowed = self.allowed.entry(question.mod_id.clone()).or_default();
        allowed.extend(question.needs.iter().cloned());
        if let Err(error) = self.save() {
            eprintln!("what you allowed is forgotten when the browser quits: {error:#}");
        }
        cx.emit(PermissionsChanged {
            mod_id: question.mod_id.clone(),
        });
        cx.notify();
    }

    pub fn put_off(&mut self, question: &Waiting, cx: &mut Context<Self>) {
        self.put_off.insert(question.mod_id.clone());
        cx.notify();
    }

    /// Takes everything back, so every mod asks again.
    pub fn take_everything_back(&mut self, cx: &mut Context<Self>) {
        self.put_off.clear();
        for mod_id in std::mem::take(&mut self.allowed).into_keys() {
            cx.emit(PermissionsChanged { mod_id });
        }
        if let Err(error) = self.save() {
            eprintln!("what you allowed comes back when the browser starts: {error:#}");
        }
        cx.notify();
    }

    fn save(&self) -> Result<()> {
        let write_mod = |(mod_id, allowed): (&String, &BTreeSet<Permission>)| {
            let allowed: Vec<_> = allowed.iter().map(Permission::as_written).collect();
            (mod_id.clone(), allowed.into())
        };
        let text: serde_json::Map<String, serde_json::Value> =
            self.allowed.iter().map(write_mod).collect();
        let folder = self.file.parent().context("it has no folder")?;
        fs::create_dir_all(folder)?;
        // In one go, so that a crash leaves the old file or the new one.
        let unfinished = self.file.with_extension("json.new");
        fs::write(&unfinished, serde_json::to_string_pretty(&text)?)
            .with_context(|| format!("could not write {}", unfinished.display()))?;
        fs::rename(&unfinished, &self.file)
            .with_context(|| format!("could not write {}", self.file.display()))
    }
}

fn read(file: &Path) -> Result<BTreeMap<String, BTreeSet<Permission>>> {
    let text = match fs::read_to_string(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        text => text.with_context(|| format!("could not read {}", file.display()))?,
    };
    let saved: BTreeMap<String, Vec<String>> =
        serde_json::from_str(&text).with_context(|| file.display().to_string())?;
    // Paths in it are whole, so no home folder is needed.
    let understand = |text: &String| Permission::understand(text, Path::new("/nowhere"));
    let mods = saved.into_iter().map(|(mod_id, allowed)| {
        let allowed: Result<BTreeSet<_>> = allowed.iter().map(understand).collect();
        Ok((mod_id, allowed?))
    });
    mods.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use gpui::{AppContext as _, TestAppContext};

    fn understand(text: &str) -> Result<Permission> {
        Permission::understand(text, Path::new("/Users/you"))
    }

    #[test]
    fn what_a_mod_needs_is_understood() {
        let notes = Permission::Files("/Users/you/Notes".into());
        for (text, expected) in [
            (
                "network:API.github.com",
                Permission::Network("api.github.com".into()),
            ),
            ("files:~/Notes/", notes.clone()),
            ("files:/Users/you/Notes", notes),
            ("clipboard:read", Permission::ReadClipboard),
            ("clipboard:write", Permission::WriteClipboard),
            ("notifications", Permission::ShowNotifications),
        ] {
            assert_eq!(understand(text).unwrap(), expected, "{text}");
        }
    }

    #[test]
    fn too_much_is_refused() {
        for text in [
            "network",
            "network:",
            "network:*",
            "network:*.github.com",
            "network:https://github.com",
            "network:github.com/path",
            "files:",
            "files:Notes",
            "files:/",
            "files:~/",
            "files:/Users",
            "files:/Users/you",
            "files:~/Notes/../..",
            "files:~/Library/Cookies",
            "files:~/library",
            "files:~/.ssh",
            "files:~/.aws/keys",
            "clipboard",
            "camera",
        ] {
            assert!(understand(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_link_to_a_private_folder_is_refused() {
        let home = TemporaryFolder::new();
        home.write(".ssh/key", "secret");
        home.write("Real Notes/a", "b");
        for (link, to) in [("Keys", ".ssh"), ("Notes", "Real Notes")] {
            let (link, to) = (home.path().join(link), home.path().join(to));
            std::os::unix::fs::symlink(to, link).unwrap();
        }
        assert!(Permission::understand("files:~/Keys", home.path()).is_err());
        assert!(Permission::understand("files:~/Notes", home.path()).is_ok());
    }

    #[gpui::test]
    fn what_you_allow_is_remembered_for_that_mod_only(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        let needs = [
            understand("clipboard:read").unwrap(),
            understand("network:a.b").unwrap(),
        ];
        let open =
            |cx: &mut TestAppContext| cx.new(|_| Permissions::open(&folder.path().join("data")));
        let permissions = open(cx);
        permissions.update(cx, |permissions, cx| {
            assert!(
                permissions
                    .find_allowed("notes", &needs[..1], cx)
                    .is_empty()
            );
            let question = permissions.questions().remove(0);
            assert_eq!(question.needs, needs[..1]);
            permissions.allow(&question, cx);
            assert_eq!(permissions.find_allowed("notes", &needs, cx), needs[..1]);
            assert!(
                permissions
                    .find_allowed("other", &needs[..1], cx)
                    .is_empty()
            );
            // It needs more now, so it asks for that.
            assert_eq!(permissions.questions()[0].needs, needs[1..]);
            permissions.put_off(&permissions.questions()[0].clone(), cx);
            assert_eq!(permissions.questions().len(), 1);
            let waiting = permissions.describe_waiting().unwrap();
            assert!(
                waiting.contains("notes: exchange data with a.b"),
                "{waiting}"
            );
        });

        open(cx).update(cx, |permissions, cx| {
            assert_eq!(permissions.find_allowed("notes", &needs, cx), needs[..1]);
            permissions.take_everything_back(cx);
            assert!(permissions.find_allowed("notes", &needs, cx).is_empty());
        });
        open(cx).update(cx, |permissions, cx| {
            assert!(permissions.find_allowed("notes", &needs, cx).is_empty());
        });
    }

    #[gpui::test]
    fn a_damaged_file_allows_nothing(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write("permissions.json", r#"{ "notes": ["everything"] }"#);
        let permissions = cx.new(|_| Permissions::open(folder.path()));
        let needs = [Permission::ReadClipboard];
        permissions.update(cx, |permissions, cx| {
            assert!(permissions.find_allowed("notes", &needs, cx).is_empty());
        });
    }
}
