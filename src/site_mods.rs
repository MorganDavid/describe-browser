//! Site mods change websites. They are web extensions, and the web engine runs them in its
//! own processes. This decides what each one may do, and hides how that is read, checked
//! and copied. The web engine only does as it is told. See docs/13-site-mods-plan.md.
//!
//! Site mods have no connection to other mods or the core.

mod copy_of_site_mod;
mod errors_of_site_mods;
mod sites;
mod what_is_allowed;

use crate::{
    mod_finder::{FoundMod, MANIFEST_OF_SITE_MODS, ModFailure, ModKind, read_mod_description},
    problem_list::{About, LoadResult, ProblemList},
    storage::Storage,
};
use copy_of_site_mod::{CopyOfSiteMod, FolderForCopies};
use errors_of_site_mods::{describe_for_terminal, describe_without_its_message};
use futures::{
    StreamExt,
    channel::{mpsc::UnboundedReceiver, oneshot},
};
use gpui::{AppContext as _, AsyncApp, Context, Entity};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
use uuid::Uuid;
use what_is_allowed::decide_what_is_allowed;

/// Someone who asks what is wrong waits this long for mods that are still starting.
const LONGEST_WAIT_FOR_AN_ANSWER: Duration = Duration::from_secs(5);
/// For each time a mod is loaded. A website could cause errors without end.
const MOST_ERRORS_IN_TERMINAL: usize = 50;

/// What runs site mods. Every answer comes later, as a [`SiteModEvent`].
pub trait SiteModEngine {
    /// Whether this macOS is new enough. If not, nothing else here may be called.
    fn can_run_site_mods(&self) -> bool;
    /// Runs this instead of the version of the same mod that runs now. If it doesn't
    /// start, that one stays.
    fn run_site_mod(&self, site_mod: SiteModToRun);
    /// Also stops a version that is still starting. Does nothing if there is none.
    fn stop_site_mod(&self, mod_id: &str);
}

/// A mod that was checked, and everything it may do.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteModToRun {
    pub mod_id: String,
    /// Different each time. Every event about it has this.
    pub version: Uuid,
    /// What the mod's own data is kept under.
    pub data_id: Uuid,
    /// Stays as it is for as long as the mod runs.
    pub folder: PathBuf,
    /// The only sites it may read and change, such as `https://*.example.com/*`.
    pub sites: Vec<String>,
    /// The only permissions it has, by their names in a manifest.
    pub permissions: Vec<String>,
}

pub struct SiteModEvent {
    pub version: Uuid,
    pub what: SiteModNews,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SiteModNews {
    /// It runs, and the version before it has stopped.
    Runs,
    /// Its background code has started too, or never will.
    IsReady,
    /// It doesn't run. If another version did, that one still does.
    Refused { problem: String },
    /// The engine can't use a part of it. Only the mod's own files decide what this says.
    HasMistake { problem: String },
    /// Its code failed, or logged an error. Websites can influence this text.
    Failed { message: String },
}

pub struct SiteMods {
    engine: Box<dyn SiteModEngine>,
    storage: Storage,
    problems: Entity<ProblemList>,
    folder_for_copies: Rc<FolderForCopies>,
    mods: BTreeMap<String, SiteMod>,
    print: Box<dyn Fn(&str)>,
    /// They want to know when nothing is starting.
    waiting: Vec<oneshot::Sender<()>>,
}

/// Every one that was found, also if it can't run.
#[derive(Default)]
struct SiteMod {
    /// The newest version, until it runs or is refused.
    starting: Option<Starting>,
    running: Option<Running>,
}

struct Starting {
    version: Uuid,
    /// `None` while it is being checked.
    checked: Option<CheckedMod>,
}

struct Running {
    version: Uuid,
    is_ready: bool,
    errors_in_terminal: usize,
    checked: CheckedMod,
}

struct CheckedMod {
    /// The mod's own folder.
    source: PathBuf,
    copy: CopyOfSiteMod,
    sites: Vec<String>,
    permissions: Vec<String>,
    warnings: Vec<String>,
}

impl SiteMods {
    /// `print` gets the whole text of errors, for people who look at the terminal.
    pub fn new(
        engine: Box<dyn SiteModEngine>,
        mut events: UnboundedReceiver<SiteModEvent>,
        storage: Storage,
        problems: Entity<ProblemList>,
        print: impl Fn(&str) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |site_mods, cx| {
            while let Some(event) = events.next().await {
                let heard = site_mods.update(cx, |site_mods, cx| site_mods.hear(event, cx));
                if heard.is_err() {
                    break; // The window has closed.
                }
            }
        })
        .detach();
        let folder_for_copies = Rc::new(FolderForCopies::new());
        let copies = folder_for_copies.clone();
        cx.on_app_quit(move |_, _| {
            copies.delete();
            async {}
        })
        .detach();
        Self {
            engine,
            storage,
            problems,
            folder_for_copies,
            mods: BTreeMap::new(),
            print: Box::new(print),
            waiting: Vec::new(),
        }
    }

    /// Every site mod that was found and not removed, also if it can't run.
    pub fn installed(&self) -> impl Iterator<Item = &String> {
        self.mods.keys()
    }

    /// Runs what is in this folder now. It is copied and checked first, so this doesn't
    /// wait. If it can't run, the version before it stays, and the problem list says why.
    pub fn load(
        &mut self,
        mod_id: &str,
        found: Result<FoundMod, ModFailure>,
        cx: &mut Context<Self>,
    ) {
        let version = Uuid::now_v7();
        let starting = Starting {
            version,
            checked: None,
        };
        self.mods.entry(mod_id.into()).or_default().starting = Some(starting);
        let found_mod = match found {
            Ok(found_mod) => found_mod,
            Err(failure) => return self.refuse(mod_id, vec![failure.message], cx),
        };
        if !self.engine.can_run_site_mods() {
            let problem = "site mods need macOS 15.4 or newer. Everything else works".into();
            return self.refuse(mod_id, vec![problem], cx);
        }
        let mod_id = mod_id.to_string();
        let data_id = self.storage.id_of_mod(&mod_id);
        let copies = self.folder_for_copies.path().to_path_buf();
        let check = cx.background_spawn({
            let mod_id = mod_id.clone();
            async move { check_mod(&mod_id, &found_mod.folder, &copies) }
        });
        cx.spawn(async move |site_mods, cx| {
            let checked = check.await;
            let data_id = data_id.await;
            let start = |site_mods: &mut Self, cx: &mut Context<Self>| {
                if site_mods.is_starting(&mod_id, version) {
                    site_mods.start(&mod_id, version, data_id.ok(), checked, cx);
                }
            };
            // Fails only if the window has closed.
            site_mods.update(cx, start).ok();
        })
        .detach();
    }

    /// Stops a mod whose folder has gone. What it saved is kept, for when it comes back.
    pub fn remove(&mut self, mod_id: &str, cx: &mut Context<Self>) {
        if self.mods.remove(mod_id).is_none() {
            return;
        }
        if self.engine.can_run_site_mods() {
            self.engine.stop_site_mod(mod_id);
        }
        let about = About::SiteMod(mod_id.into());
        self.problems
            .update(cx, |problems, cx| problems.forget(&about, cx));
        self.look_whether_all_have_started();
    }

    /// Waits until nothing is starting any more, but not forever. Then the problem list
    /// has whatever is wrong with loading.
    pub async fn wait_until_started(site_mods: &Entity<Self>, cx: &mut AsyncApp) {
        let (sender, all_have_started) = oneshot::channel();
        site_mods.update(cx, |site_mods, _| {
            site_mods.waiting.push(sender);
            site_mods.look_whether_all_have_started();
        });
        let timer = cx.background_executor().timer(LONGEST_WAIT_FOR_AN_ANSWER);
        futures::future::select(all_have_started, timer).await;
    }

    fn is_starting(&self, mod_id: &str, version: Uuid) -> bool {
        let starting = self.mods.get(mod_id).and_then(|it| it.starting.as_ref());
        starting.is_some_and(|starting| starting.version == version)
    }

    fn start(
        &mut self,
        mod_id: &str,
        version: Uuid,
        data_id: Option<Result<Uuid, String>>,
        checked: Result<CheckedMod, Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        let checked = match checked {
            Ok(checked) => checked,
            Err(problems) => return self.refuse(mod_id, problems, cx),
        };
        let data_id = match data_id {
            Some(Ok(data_id)) => data_id,
            Some(Err(problem)) => return self.refuse(mod_id, vec![problem], cx),
            None => return self.refuse(mod_id, vec!["the storage has stopped".into()], cx),
        };
        let site_mod = SiteModToRun {
            mod_id: mod_id.into(),
            version,
            data_id,
            folder: checked.copy.folder().into(),
            sites: checked.sites.clone(),
            permissions: checked.permissions.clone(),
        };
        let starting = self
            .mods
            .get_mut(mod_id)
            .and_then(|it| it.starting.as_mut());
        if let Some(starting) = starting {
            starting.checked = Some(checked);
        }
        self.engine.run_site_mod(site_mod);
    }

    /// The newest version can't run.
    fn refuse(&mut self, mod_id: &str, problems: Vec<String>, cx: &mut Context<Self>) {
        let Some(site_mod) = self.mods.get_mut(mod_id) else {
            return;
        };
        site_mod.starting = None;
        let running = site_mod.running.as_ref();
        let result = LoadResult {
            name: mod_id.into(),
            problems,
            used_instead: Some(match running {
                Some(_) => "Your change failed, so the previous version is still running.".into(),
                None => "It doesn't run.".into(),
            }),
            warnings: running.map_or(Vec::new(), |running| running.checked.warnings.clone()),
            is_new_version: false,
            running_from: running.map(|running| running.checked.source.display().to_string()),
        };
        self.list_load_result(mod_id, result, cx);
        self.look_whether_all_have_started();
    }

    fn hear(&mut self, event: SiteModEvent, cx: &mut Context<Self>) {
        let SiteModEvent { version, what } = event;
        let mut mods = self.mods.iter();
        // Anything else is about a version that was replaced or removed.
        let is_it = |site_mod: &SiteMod| {
            let starting = site_mod.starting.as_ref().map(|it| it.version);
            let running = site_mod.running.as_ref().map(|it| it.version);
            [starting, running].contains(&Some(version))
        };
        let Some(mod_id) = mods.find(|(_, it)| is_it(it)).map(|(id, _)| id.clone()) else {
            return;
        };
        match what {
            SiteModNews::Runs => self.note_that_it_runs(&mod_id, cx),
            SiteModNews::IsReady => {
                if let Some(running) = self.find_running(&mod_id) {
                    running.is_ready = true;
                }
                self.look_whether_all_have_started();
            }
            SiteModNews::Refused { problem } => self.refuse(&mod_id, vec![problem], cx),
            SiteModNews::HasMistake { problem } => {
                let source = self
                    .find_running(&mod_id)
                    .map(|it| it.checked.source.clone());
                let place = source.unwrap_or_default().join(MANIFEST_OF_SITE_MODS);
                self.add_problem(&mod_id, format!("{}: {problem}", place.display()), cx);
            }
            SiteModNews::Failed { message } => self.list_failure(&mod_id, &message, cx),
        }
    }

    fn find_running(&mut self, mod_id: &str) -> Option<&mut Running> {
        self.mods.get_mut(mod_id)?.running.as_mut()
    }

    fn note_that_it_runs(&mut self, mod_id: &str, cx: &mut Context<Self>) {
        let Some(site_mod) = self.mods.get_mut(mod_id) else {
            return;
        };
        let starting = site_mod.starting.take();
        let Some((version, checked)) = starting.and_then(|it| Some((it.version, it.checked?)))
        else {
            return;
        };
        let result = LoadResult {
            name: mod_id.into(),
            warnings: checked.warnings.clone(),
            is_new_version: true,
            running_from: Some(checked.source.display().to_string()),
            ..Default::default()
        };
        // The copy of the version before it goes away with this.
        site_mod.running = Some(Running {
            version,
            is_ready: false,
            errors_in_terminal: 0,
            checked,
        });
        self.list_load_result(mod_id, result, cx);
    }

    fn list_failure(&mut self, mod_id: &str, message: &str, cx: &mut Context<Self>) {
        let Some(running) = self.find_running(mod_id) else {
            return;
        };
        running.errors_in_terminal += 1;
        let is_printed = running.errors_in_terminal <= MOST_ERRORS_IN_TERMINAL;
        let CheckedMod { copy, source, .. } = &running.checked;
        let problem = describe_without_its_message(message, copy, source);
        if is_printed {
            (self.print)(&describe_for_terminal(mod_id, message));
        }
        self.add_problem(mod_id, problem, cx);
    }

    fn add_problem(&self, mod_id: &str, problem: String, cx: &mut Context<Self>) {
        let about = About::SiteMod(mod_id.into());
        self.problems
            .update(cx, |problems, cx| problems.add_problem(about, problem, cx));
    }

    fn list_load_result(&self, mod_id: &str, result: LoadResult, cx: &mut Context<Self>) {
        let about = About::SiteMod(mod_id.into());
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(about, result, cx);
        });
    }

    fn look_whether_all_have_started(&mut self) {
        let has_started = |site_mod: &SiteMod| {
            let is_ready = site_mod.running.as_ref().is_none_or(|it| it.is_ready);
            site_mod.starting.is_none() && is_ready
        };
        if self.mods.values().all(has_started) {
            for waiting in self.waiting.drain(..) {
                waiting.send(()).ok();
            }
        }
    }
}

/// Copies a mod, and decides from the copy what it may do. Slow, so not on the main thread.
fn check_mod(mod_id: &str, source: &Path, copies: &Path) -> Result<CheckedMod, Vec<String>> {
    let describe = |error: anyhow::Error| vec![format!("{error:#}")];
    let copy = CopyOfSiteMod::make(source, copies).map_err(describe)?;
    let use_original_name = |error: anyhow::Error| {
        let copied = copy.folder().display().to_string();
        vec![format!("{error:#}").replace(&copied, &source.display().to_string())]
    };
    let description = read_mod_description(mod_id, copy.folder()).map_err(use_original_name)?;
    if description.kind != ModKind::Site {
        return Err(vec!["it has just become another type of mod".into()]);
    }
    let manifest_file = source.join(MANIFEST_OF_SITE_MODS);
    let name_file = |problem: String| format!("{}: {problem}", manifest_file.display());
    let manifest = copy.read_manifest().map_err(describe)?;
    let allowed = decide_what_is_allowed(&manifest, &description.permissions);
    let allowed =
        allowed.map_err(|errors| errors.into_iter().map(name_file).collect::<Vec<_>>())?;
    let missing = allowed
        .files
        .iter()
        .filter(|file| copy.find_file(file).is_none());
    let missing: Vec<_> = missing
        .map(|file| name_file(format!("there is no file {file:?} in the mod's folder")))
        .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    copy.replace_manifest(&allowed.manifest).map_err(describe)?;
    Ok(CheckedMod {
        source: source.into(),
        copy,
        sites: allowed.sites,
        permissions: allowed.permissions,
        warnings: allowed.warnings.into_iter().map(name_file).collect(),
    })
}
