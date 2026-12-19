//! Which files are being downloaded now, and where each goes. It asks where, cleans names,
//! and moves complete files to their place. The web engine does the downloading, and data
//! mods remember what ended. See plans/20-downloads-plan.md.

mod complete_files;
mod folders;
mod names;

use crate::{
    page_questions::{Asks, PageQuestion, WaitingAnswer},
    reactivity::{Key, publish},
    tabs::TabId,
};
use complete_files::{Place, PlacedFile, put_in_place, show_unfinished};
pub use folders::FoldersForDownloads;
use futures::{
    StreamExt as _,
    channel::{
        mpsc::{UnboundedReceiver, UnboundedSender},
        oneshot,
    },
};
use gpui::{App, AsyncApp, Context, Entity, EventEmitter, Task, WeakEntity, prelude::*};
use names::make_safe_name;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use uuid::Uuid;

/// How often the progress is read. A download is also in the list for at least this long, or
/// views would never see a small one.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(500);

/// How long to wait for the first bytes before a file is shown in its folder. After that, it
/// only comes there when it is complete.
const TRIES_TO_SHOW_UNFINISHED: usize = 20;
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(100);

/// What the web engine says about a file. An `id` is only for this run of the browser.
pub enum FileEvent {
    /// It waits until it knows where to put the file.
    Coming(ComingFile),
    /// Everything has arrived.
    Complete { id: Uuid },
    /// It stopped by itself. Never because [`FileTransfer`] was dropped.
    Broken { id: Uuid, problem: String },
}

pub struct ComingFile {
    pub id: Uuid,
    pub tab: TabId,
    pub url: String,
    /// What the website calls it. It can be anything.
    pub suggested_name: String,
    /// `None` if the website doesn't say.
    pub bytes: Option<u64>,
    pub transfer: Box<dyn FileTransfer>,
}

/// A file on its way. Dropping this stops it, and may leave a part of the file behind.
pub trait FileTransfer {
    /// Call this once. There must be no such file. It may be renamed while it arrives.
    fn save_to(&self, file: &Path);
    fn received_bytes(&self) -> u64;
}

/// What a decider gets to know.
pub struct FileToPlace {
    pub tab: TabId,
    pub url: String,
    pub file_name: String,
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhereToSave {
    Ask,
    /// One that [`Downloads::check_folder`] allowed.
    Folder(PathBuf),
    Nowhere,
}

/// Decides where a file goes. Without one, or without an answer, you are asked.
pub trait PlaceDecider {
    /// `None` if nobody has an opinion. The answer is canceled if nobody had one after all.
    fn decide_where_to_save(
        &self,
        file: &FileToPlace,
        cx: &mut App,
    ) -> Option<oneshot::Receiver<WhereToSave>>;
}

#[derive(Clone, Debug)]
pub struct Download {
    /// Only for this run of the browser.
    pub id: Uuid,
    /// It may have closed.
    pub tab: TabId,
    pub file_name: String,
    /// Where it is when it is complete. It can still get a number until then.
    pub file: PathBuf,
    /// Without the file itself, if the address has that in it.
    pub url: String,
    pub bytes: Option<u64>,
    pub started_at: SystemTime,
}

pub struct RunningDownload<'a> {
    pub download: &'a Download,
    pub received_bytes: u64,
}

/// Sent after it happened. Nobody hears about a download that you canceled.
pub enum DownloadEvent {
    /// It has a place. Never for one whose save dialog you cancel.
    Started(Download),
    Finished(Download),
    Failed {
        download: Download,
        problem: String,
    },
}

/// Shows where a file is, without opening it.
pub type ShowFile = Box<dyn Fn(&Path, &App)>;

impl EventEmitter<DownloadEvent> for Downloads {}

pub struct Downloads {
    folders: FoldersForDownloads,
    show_file: ShowFile,
    /// To the box that asks you.
    questions: UnboundedSender<PageQuestion>,
    decider: Option<Box<dyn PlaceDecider>>,
    /// In the order they began.
    transfers: Vec<Transfer>,
    /// Whether something reads the progress again and again.
    is_looking: bool,
}

struct Transfer {
    /// Until there is a place, `file` is only the name.
    download: Download,
    running: Box<dyn FileTransfer>,
    /// Where it is until it is complete.
    unfinished: PathBuf,
    received_bytes: u64,
    /// `None` while that isn't decided.
    place: Option<(Place, Instant)>,
    /// How it ended, if it has.
    end: Option<Result<(), String>>,
    is_being_moved: bool,
}

impl Downloads {
    /// `questions` go to whoever asks you, together with those of websites.
    pub fn start(
        mut events: UnboundedReceiver<FileEvent>,
        questions: UnboundedSender<PageQuestion>,
        folders: FoldersForDownloads,
        show_file: ShowFile,
        cx: &mut App,
    ) -> Entity<Self> {
        // From before a crash.
        fs::remove_dir_all(&folders.unfinished).ok();
        cx.new(|cx| {
            cx.spawn(async move |this: WeakEntity<Self>, cx| {
                while let Some(event) = events.next().await {
                    if this.update(cx, |this, cx| this.hear(event, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
            Self {
                folders,
                show_file,
                questions,
                decider: None,
                transfers: Vec::new(),
                is_looking: false,
            }
        })
    }

    pub fn set_decider(&mut self, decider: impl PlaceDecider + 'static) {
        self.decider = Some(Box::new(decider));
    }

    /// Understands a folder that a mod wrote, or says why files can't go there. It may not
    /// be there yet.
    pub fn check_folder(&self, folder: &str) -> Result<PathBuf, String> {
        self.folders.check(folder)
    }

    /// Those that have a place, in the order they began.
    pub fn running(&self) -> impl Iterator<Item = RunningDownload<'_>> {
        let placed = self.transfers.iter().filter(|it| it.place.is_some());
        placed.map(|transfer| RunningDownload {
            download: &transfer.download,
            received_bytes: transfer.received_bytes,
        })
    }

    /// Deletes what was there. Does nothing if it has ended, or is on its way to its place.
    pub fn cancel(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut transfers = self.transfers.iter();
        if transfers.any(|it| it.download.id == id && !it.is_being_moved) {
            self.forget(id, cx);
        }
    }

    /// In the program of the system that shows files.
    pub fn show_in_finder(&self, file: &Path, cx: &App) {
        (self.show_file)(file, cx);
    }

    /// Nobody hears about it.
    pub fn stop_all_before_quitting(&mut self) {
        for Transfer {
            running,
            unfinished,
            ..
        } in self.transfers.drain(..)
        {
            drop(running);
            fs::remove_file(unfinished).ok();
        }
        fs::remove_dir_all(&self.folders.unfinished).ok();
    }

    fn find(&mut self, id: Uuid) -> Option<&mut Transfer> {
        let mut transfers = self.transfers.iter_mut();
        transfers.find(|it| it.download.id == id)
    }

    fn hear(&mut self, event: FileEvent, cx: &mut Context<Self>) {
        let (id, end) = match event {
            FileEvent::Coming(coming) => return self.find_place(coming, cx),
            FileEvent::Complete { id } => (id, Ok(())),
            FileEvent::Broken { id, problem } => (id, Err(problem)),
        };
        match self.find(id) {
            Some(transfer) => {
                transfer.received_bytes = transfer.running.received_bytes();
                transfer.end = Some(end);
                self.settle_if_ready(id, cx);
            }
            // It broke before anyone knew what it is called.
            None => {
                if let Err(problem) = end {
                    eprintln!("could not download a file: {problem}");
                }
            }
        }
    }

    fn find_place(&mut self, coming: ComingFile, cx: &mut Context<Self>) {
        let ComingFile {
            id,
            tab,
            url,
            suggested_name,
            bytes,
            transfer,
        } = coming;
        let file_name = make_safe_name(&suggested_name);
        let url = leave_file_out_of_address(url);
        let file = FileToPlace {
            tab,
            url: url.clone(),
            file_name: file_name.clone(),
            bytes,
        };
        let decider = self.decider.as_ref();
        let decided = decider.and_then(|decider| decider.decide_where_to_save(&file, cx));
        self.transfers.push(Transfer {
            download: Download {
                id,
                tab,
                file: PathBuf::from(&file_name),
                file_name: file_name.clone(),
                url,
                bytes,
                started_at: SystemTime::now(),
            },
            running: transfer,
            unfinished: self.folders.unfinished.join(id.to_string()),
            received_bytes: 0,
            place: None,
            end: None,
            is_being_moved: false,
        });
        cx.spawn(async move |this, cx| {
            let wanted = match decided {
                Some(decided) => decided.await.unwrap_or(WhereToSave::Ask),
                None => WhereToSave::Ask,
            };
            let folder = match wanted {
                WhereToSave::Nowhere => {
                    this.update(cx, |this, cx| this.forget(id, cx)).ok();
                    return;
                }
                WhereToSave::Folder(folder) => make_folder(folder, cx).await,
                WhereToSave::Ask => None,
            };
            // You may take long to choose. If nobody reads what a website sends meanwhile, it
            // hangs up, so the file begins to arrive now. Chrome and Firefox do the same.
            if this.update(cx, |this, _| this.begin(id)).is_err() {
                return; // The window has closed.
            }
            let place = match folder {
                Some(folder) => Some(Place {
                    file: folder.join(file_name),
                    replaces: false,
                }),
                None => ask_for_place(&this, file_name, cx).await,
            };
            let Some(place) = place else {
                this.update(cx, |this, cx| this.forget(id, cx)).ok();
                return;
            };
            show_in_its_folder(&this, id, &place, cx).await;
            this.update(cx, |this, cx| this.set_place(id, place, cx))
                .ok();
        })
        .detach();
    }

    fn begin(&mut self, id: Uuid) {
        fs::create_dir_all(&self.folders.unfinished).ok();
        if let Some(transfer) = self.find(id)
            && transfer.end.is_none()
        {
            transfer.running.save_to(&transfer.unfinished);
        }
    }

    fn set_place(&mut self, id: Uuid, place: Place, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(transfer) = self.find(id) else {
            return;
        };
        let name = place.file.file_name().unwrap_or_default();
        transfer.download.file_name = name.to_string_lossy().into();
        transfer.download.file = place.file.clone();
        transfer.received_bytes = transfer.running.received_bytes();
        transfer.place = Some((place, now));
        let started = DownloadEvent::Started(transfer.download.clone());
        publish(Key::Downloads, cx);
        cx.emit(started);
        self.keep_looking_at_progress(cx);
        self.settle_if_ready(id, cx);
    }

    fn keep_looking_at_progress(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.is_looking, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TIME_BETWEEN_LOOKS).await;
                let goes_on = this.update(cx, |this, cx| this.look_at_progress(cx));
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Returns whether it should look again, because something runs.
    fn look_at_progress(&mut self, cx: &mut Context<Self>) -> bool {
        let mut has_changed = false;
        for transfer in self.transfers.iter_mut().filter(|it| it.end.is_none()) {
            let received_bytes = transfer.running.received_bytes();
            has_changed |= transfer.place.is_some() && received_bytes != transfer.received_bytes;
            transfer.received_bytes = received_bytes;
        }
        if has_changed {
            publish(Key::Downloads, cx);
        }
        let goes_on = self.running().next().is_some();
        self.is_looking = goes_on;
        goes_on
    }

    /// Once it has ended and has a place, whichever came first.
    fn settle_if_ready(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(transfer) = self.find(id) else {
            return;
        };
        let (Some((_, seen_since)), Some(_)) = (&transfer.place, &transfer.end) else {
            return;
        };
        let wait = TIME_BETWEEN_LOOKS.saturating_sub(now - *seen_since);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let moving = this.update(cx, |this, cx| this.move_to_place(id, cx));
            let Ok(Some(moving)) = moving else {
                return; // You canceled it, or the window has closed.
            };
            let moved = moving.await;
            this.update(cx, |this, cx| this.tell_how_it_ended(id, moved, cx))
                .ok();
        })
        .detach();
    }

    fn move_to_place(
        &mut self,
        id: Uuid,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<PlacedFile, String>>> {
        let transfer = self.find(id)?;
        let unfinished = transfer.unfinished.clone();
        let (place, _) = transfer.place.clone()?;
        if let Err(problem) = transfer.end.clone()? {
            return Some(Task::ready(Err(problem)));
        }
        transfer.is_being_moved = true;
        // It may be a copy to another disk, or macOS may ask you first.
        Some(cx.background_spawn(async move {
            put_in_place(&unfinished, &place).map_err(|error| {
                format!(
                    "it could not be saved as {}: {error:#}",
                    place.file.display()
                )
            })
        }))
    }

    fn tell_how_it_ended(
        &mut self,
        id: Uuid,
        moved: Result<PlacedFile, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut download) = self.find(id).map(|it| it.download.clone()) else {
            return;
        };
        self.forget(id, cx);
        cx.emit(match moved {
            Ok(PlacedFile { file, bytes }) => {
                let name = file.file_name().unwrap_or_default();
                download.file_name = name.to_string_lossy().into();
                download.file = file;
                download.bytes = Some(bytes);
                DownloadEvent::Finished(download)
            }
            Err(problem) => {
                eprintln!("could not download {}: {problem}", download.file.display());
                DownloadEvent::Failed { download, problem }
            }
        });
    }

    /// Stops it if it still runs, and deletes what isn't in its place.
    fn forget(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut transfers = self.transfers.iter();
        let Some(place) = transfers.position(|it| it.download.id == id) else {
            return;
        };
        let Transfer {
            running,
            unfinished,
            place,
            ..
        } = self.transfers.remove(place);
        drop(running);
        fs::remove_file(unfinished).ok();
        let was_seen = place.is_some();
        if was_seen {
            publish(Key::Downloads, cx);
        }
    }
}

/// So that you see in Finder that it isn't complete. If that can't be done, such as on another
/// disk, it only comes there when it is complete.
async fn show_in_its_folder(
    this: &WeakEntity<Downloads>,
    id: Uuid,
    place: &Place,
    cx: &mut AsyncApp,
) {
    for _ in 0..TRIES_TO_SHOW_UNFINISHED {
        let unfinished = this.update(cx, |this, _| {
            let transfer = this.find(id)?;
            transfer.end.is_none().then(|| transfer.unfinished.clone())
        });
        let Ok(Some(unfinished)) = unfinished else {
            return; // It has ended, so it is moved to its place anyway.
        };
        if !unfinished.exists() {
            cx.background_executor().timer(TIME_BETWEEN_TRIES).await;
            continue;
        }
        let place = place.clone();
        let shown = cx
            .background_executor()
            .spawn(async move { show_unfinished(&unfinished, &place) });
        let Ok(shown) = shown.await else {
            return;
        };
        let found = this.update(cx, |this, _| {
            let transfer = this.find(id)?;
            transfer.unfinished = shown.clone();
            Some(())
        });
        if !matches!(found, Ok(Some(()))) {
            fs::remove_file(shown).ok(); // The browser is closing.
        }
        return;
    }
}

/// `None` if there can't be such a folder. Then you are asked.
async fn make_folder(folder: PathBuf, cx: &AsyncApp) -> Option<PathBuf> {
    let made = cx.background_executor().spawn(async move {
        let made = fs::create_dir_all(&folder);
        made.map(|()| folder.clone())
            .map_err(|error| (folder, error))
    });
    made.await
        .inspect_err(|(folder, error)| {
            eprintln!("could not make the folder {}: {error}", folder.display());
        })
        .ok()
}

/// Waits for as long as you need. `None` if you cancel.
async fn ask_for_place(
    this: &WeakEntity<Downloads>,
    file_name: String,
    cx: &mut AsyncApp,
) -> Option<Place> {
    let folder = this.read_with(cx, |this, _| this.folders.usual()).ok()?;
    make_folder(folder.clone(), cx).await;
    let (sender, chosen) = oneshot::channel();
    let question = PageQuestion {
        // The dialog of the system has no room for it.
        site: String::new(),
        asks: Asks::ChooseWhereToSave {
            folder,
            file_name,
            answer: WaitingAnswer::new(move |chosen| {
                sender.send(chosen).ok();
            }),
        },
    };
    let questions = this.read_with(cx, |this, _| this.questions.clone()).ok()?;
    questions.unbounded_send(question).ok();
    let file: PathBuf = chosen.await.ok()??;
    Some(Place {
        // The dialog has asked you about that.
        replaces: file.symlink_metadata().is_ok(),
        file,
    })
}

/// A `data:` address has the whole file in it, which can be very long.
fn leave_file_out_of_address(mut url: String) -> String {
    if url.starts_with("data:")
        && let Some(comma) = url.find(',')
    {
        url.truncate(comma + 1);
    }
    url
}
