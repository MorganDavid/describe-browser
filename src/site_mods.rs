//! Site mods change websites. They are web extensions, and the web engine runs them in its
//! own processes. This decides what each one may do, and hides how that is read, checked
//! and copied. The web engine only does as it is told. See plans/13-site-mods-plan.md.
//!
//! Site mods have no connection to other mods or the core. Their background code may send the
//! browser a message, to run a command that their `mod.json` declares: this passes it on with
//! what the mod declared, and the commands box decides.
//!
//! A site mod may also hold skills for agents, in `skills/`. The mod finder reads them when the
//! mod is checked, and this keeps them with the sites of the version that runs, for the page
//! tools box. The web engine never gets them.

mod block_rules;
mod copy_of_site_mod;
mod errors_of_site_mods;
mod sites_to_leave_alone;
mod what_is_allowed;

use crate::{
    mod_finder::{
        FoundMod, MANIFEST_OF_SITE_MODS, ModFailure, ModKind, SkillForAgents, TextFile,
        read_mod_description, read_skills_for_agents,
    },
    problem_list::{About, LoadResult, ProblemList},
    site_patterns::SitePattern,
    storage::Storage,
};
use block_rules::check_rules_and_add_ours;
use copy_of_site_mod::{CopyOfSiteMod, FolderForCopies};
use errors_of_site_mods::{describe_for_terminal, describe_without_its_message};
use futures::{
    StreamExt,
    channel::{mpsc::UnboundedReceiver, oneshot},
};
use gpui::{App, AppContext as _, AsyncApp, Context, Entity};
use sites_to_leave_alone::read_sites_to_leave_alone;
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
use uuid::Uuid;
use what_is_allowed::decide_what_is_allowed;
pub use what_is_allowed::find_where_site_mod_runs;

/// Someone who asks what is wrong waits this long for mods that are still starting.
const LONGEST_WAIT_FOR_AN_ANSWER: Duration = Duration::from_secs(5);
/// Pages wait this long for mods when the browser opens. Otherwise the first ones would
/// load without them, and have ads.
const LONGEST_WAIT_FOR_PAGES: Duration = Duration::from_secs(2);
/// For each time a mod is loaded. A website could cause errors without end.
const MOST_ERRORS_IN_TERMINAL: usize = 50;
/// Of each mod that runs, the newest, for agents with full page access.
const MOST_ERRORS_KEPT: usize = 50;
/// In characters.
const LONGEST_MESSAGE_KEPT: usize = 2_000;

/// What runs site mods. Every answer comes later, as a [`SiteModEvent`].
pub trait SiteModEngine {
    /// Whether this macOS is new enough. If not, nothing else here may be called.
    fn can_run_site_mods(&self) -> bool;
    /// Runs this instead of the version of the same mod that runs now. If it doesn't
    /// start, that one stays.
    fn run_site_mod(&self, site_mod: SiteModToRun);
    /// Also stops a version that is still starting. Does nothing if there is none.
    fn stop_site_mod(&self, mod_id: &str);
    /// No page loads anything before this is called once. Until then, pages wait.
    fn let_pages_load(&self);
    /// No mod may read or change these sites and their subdomains, whatever it was allowed.
    /// Replaces the ones before. A page that is open now changes when it loads again. This
    /// isn't about block rules, which have rules of ours for these sites.
    fn leave_sites_alone(&self, sites: &[String]);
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
    /// Its background code has started, or never will. WebKit doesn't say when block rules
    /// work. If they didn't change since the last time, they already do. Otherwise it needs
    /// another second or two for long lists.
    IsReady,
    /// It doesn't run. If another version did, that one still does.
    Refused { problem: String },
    /// The engine can't use a part of it. Only the mod's own files decide what this says.
    HasMistake { problem: String },
    /// Its code failed, or logged an error. Websites can influence this text.
    Failed { message: String },
    /// Its background code sent the browser a message with `runtime.sendNativeMessage`, as
    /// JSON. Only the mod's own code can, not the website's.
    SentMessage {
        message: String,
        reply: ReplyToSiteMod,
    },
}

/// Answers a message of a site mod exactly once: with JSON, or with an error that its code
/// sees. If it is dropped unanswered, the mod hears that the browser is closing.
#[derive(Clone)]
pub struct ReplyToSiteMod(Rc<WaitingReply>);

struct WaitingReply(RefCell<Option<Box<dyn FnOnce(Result<String, String>)>>>);

impl ReplyToSiteMod {
    pub fn new(reply: impl FnOnce(Result<String, String>) + 'static) -> Self {
        Self(Rc::new(WaitingReply(RefCell::new(Some(Box::new(reply))))))
    }

    pub fn give(&self, answer: Result<String, String>) {
        let reply = self.0.0.borrow_mut().take();
        if let Some(reply) = reply {
            reply(answer);
        }
    }
}

impl Drop for WaitingReply {
    fn drop(&mut self) {
        if let Some(reply) = self.0.get_mut().take() {
            reply(Err("Describe is closing.".into()));
        }
    }
}

impl fmt::Debug for ReplyToSiteMod {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ReplyToSiteMod")
    }
}

impl PartialEq for ReplyToSiteMod {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// A message from the background code of a site mod that runs, with what its `mod.json`
/// declares. For the commands box.
pub struct MessageOfSiteMod {
    pub mod_id: String,
    /// Its `title`, or its ID. One line.
    pub title_of_mod: String,
    /// From `commandsOnThisMac`: each name, and its program as it is written.
    pub commands: BTreeMap<String, String>,
    pub sites: SitesOfSiteMod,
    /// JSON, as the mod sent it.
    pub message: String,
    pub reply: ReplyToSiteMod,
}

/// Where a site mod runs.
#[derive(Clone, Debug)]
pub struct SitesOfSiteMod {
    patterns: Vec<SitePattern>,
    /// Names of sites, which mean their subdomains too.
    left_alone: Vec<String>,
}

impl SitesOfSiteMod {
    /// Whether the mod runs on the page at this address.
    pub fn includes_address(&self, address: &str) -> bool {
        let host = url::Url::parse(address)
            .ok()
            .and_then(|url| url.host_str().map(str::to_lowercase));
        let Some(host) = host else { return false };
        let is_left_alone = self.left_alone.iter().any(|site| {
            host == *site || host.ends_with(&format!(".{site}"))
        });
        !is_left_alone && self.patterns.iter().any(|pattern| pattern.matches_address(address))
    }
}

/// What went wrong in a site mod that runs, with its whole message. A website can write parts of
/// it, so only an agent that may read the page anyway gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorOfSiteMod {
    pub mod_id: String,
    /// The engine puts the file, line and column at its end, such as ` (content.js:4:45)`.
    pub message: String,
}

/// A skill for agents of a site mod that runs, for the page tools box.
#[derive(Clone, Debug)]
pub struct SkillOfSiteMod {
    pub mod_id: String,
    pub skill: SkillForAgents,
    /// The mod's own sites, where the skill is listed.
    pub sites: SitesOfSiteMod,
}

type HearMessage = Box<dyn Fn(MessageOfSiteMod, &mut App)>;

pub struct SiteMods {
    engine: Box<dyn SiteModEngine>,
    storage: Storage,
    problems: Entity<ProblemList>,
    folder_for_copies: Rc<FolderForCopies>,
    mods: BTreeMap<String, SiteMod>,
    print: Box<dyn Fn(&str)>,
    /// They want to know when nothing is starting.
    waiting: Vec<oneshot::Sender<()>>,
    /// Which sites no mod may touch. `None` until that could be read, and then no mod runs.
    sites_to_leave_alone: Option<Vec<String>>,
    /// Hears the messages of mods. Without it, each is refused.
    hear_message: Option<HearMessage>,
}

/// Every one that was found, also if it can't run.
#[derive(Default)]
struct SiteMod {
    /// The newest version, until it runs or is refused.
    starting: Option<Starting>,
    running: Option<Running>,
    /// Pages loaded without it, because it took too long.
    was_too_late: bool,
    /// What was found last, for when `settings.json` changes.
    found: Option<FoundMod>,
    /// Refused because another mod has a skill with the same name. It is loaded again when
    /// another mod runs, is refused or is removed, which may free the name.
    waits_for_a_skill_name: bool,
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
    /// Since this version started, oldest first. The engine tells the same one only once.
    messages_of_errors: VecDeque<String>,
    checked: CheckedMod,
}

struct CheckedMod {
    /// The mod's own folder.
    source: PathBuf,
    copy: CopyOfSiteMod,
    sites: Vec<String>,
    permissions: Vec<String>,
    can_block: bool,
    /// The list that its block rules know.
    sites_to_leave_alone: Vec<String>,
    warnings: Vec<String>,
    /// Its `title`, or its ID.
    title: String,
    /// From `commandsOnThisMac`.
    commands: BTreeMap<String, String>,
    /// From `skills/`, read from the mod's own folder.
    skills: Vec<SkillForAgents>,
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
            sites_to_leave_alone: None,
            hear_message: None,
        }
    }

    /// Who hears what the background code of a running mod sends the browser.
    pub fn when_a_site_mod_sends_a_message(
        &mut self,
        hear: impl Fn(MessageOfSiteMod, &mut App) + 'static,
    ) {
        self.hear_message = Some(Box::new(hear));
    }

    /// Call this before the first mod, and again when the file changed. With a mistake in
    /// it, the list before it stays. Without one before it, no mod runs.
    pub fn read_settings(&mut self, settings: Option<&TextFile>, cx: &mut Context<Self>) {
        let sites = read_sites_to_leave_alone(settings);
        let result = LoadResult {
            problems: sites.as_ref().err().cloned().into_iter().collect(),
            used_instead: Some(match &self.sites_to_leave_alone {
                Some(_) => "Site mods still stay away from the sites of the list before.".into(),
                None => "No site mod runs until this is fixed, because it may say where they \
                         must never run."
                    .into(),
            }),
            is_new_version: sites.is_ok(),
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::SiteModSettings, result, cx);
        });
        let Ok(sites) = sites else { return };
        if self.sites_to_leave_alone.as_ref() == Some(&sites) {
            return;
        }
        if self.engine.can_run_site_mods() {
            self.engine.leave_sites_alone(&sites);
        }
        let have_all_waited = self.sites_to_leave_alone.replace(sites).is_none();
        // Block rules have the list in them.
        let mods = self.mods.iter().filter(|(_, site_mod)| {
            let can_block = site_mod
                .running
                .as_ref()
                .is_some_and(|it| it.checked.can_block);
            have_all_waited || can_block || site_mod.starting.is_some()
        });
        let mods = mods.filter_map(|(id, it)| Some((id.clone(), it.found.clone()?)));
        for (mod_id, found_mod) in mods.collect::<Vec<_>>() {
            self.load(&mod_id, Ok(found_mod), cx);
        }
    }

    /// Call this once, after the mods that were there when the browser opened. Pages wait
    /// until those are ready, but not longer than [`LONGEST_WAIT_FOR_PAGES`].
    pub fn let_pages_load_when_ready(site_mods: &Entity<Self>, cx: &mut App) {
        if !site_mods.read(cx).engine.can_run_site_mods() {
            return; // Then pages never wait.
        }
        if site_mods.read(cx).have_all_started() {
            return site_mods.read(cx).engine.let_pages_load();
        }
        let site_mods = site_mods.clone();
        cx.spawn(async move |cx| {
            Self::wait_until_started(&site_mods, LONGEST_WAIT_FOR_PAGES, cx).await;
            site_mods.update(cx, |site_mods, cx| {
                site_mods.engine.let_pages_load();
                site_mods.note_who_is_too_late(cx);
            });
        })
        .detach();
    }

    fn note_who_is_too_late(&mut self, cx: &mut Context<Self>) {
        let mut late_but_running = Vec::new();
        for (mod_id, site_mod) in &mut self.mods {
            if !site_mod.has_started() {
                site_mod.was_too_late = true;
                if site_mod.starting.is_none() {
                    late_but_running.push(mod_id.clone());
                }
            }
        }
        for mod_id in late_but_running {
            self.list_what_runs(&mod_id, false, cx);
        }
    }

    /// Every site mod that was found and not removed, also if it can't run.
    pub fn installed(&self) -> impl Iterator<Item = &String> {
        self.mods.keys()
    }

    /// The skills of the version of each mod that runs now, with its sites, sorted by name.
    /// A mod that is off, or doesn't run, has none here.
    pub fn list_skills_for_agents(&self) -> Vec<SkillOfSiteMod> {
        let left_alone = self.sites_to_leave_alone.clone().unwrap_or_default();
        let mut skills = Vec::new();
        for (mod_id, site_mod) in &self.mods {
            let Some(running) = &site_mod.running else { continue };
            let checked = &running.checked;
            if checked.skills.is_empty() {
                continue;
            }
            let sites = SitesOfSiteMod {
                patterns: understand_patterns(&checked.sites),
                left_alone: left_alone.clone(),
            };
            for skill in &checked.skills {
                skills.push(SkillOfSiteMod {
                    mod_id: mod_id.clone(),
                    skill: skill.clone(),
                    sites: sites.clone(),
                });
            }
        }
        skills.sort_by(|a, b| a.skill.name.cmp(&b.skill.name));
        skills
    }

    /// Everything that went wrong in the mods that run on the page at this address, since each
    /// started, oldest first. Give it only to an agent that has full access to that page: a
    /// message can have text of a website. The problem list never has it.
    pub fn list_errors_of_site_mods_on_page_at(&self, address: &str) -> Vec<ErrorOfSiteMod> {
        let left_alone = self.sites_to_leave_alone.clone().unwrap_or_default();
        let mut errors = Vec::new();
        for (mod_id, site_mod) in &self.mods {
            let Some(running) = &site_mod.running else { continue };
            let sites = SitesOfSiteMod {
                patterns: understand_patterns(&running.checked.sites),
                left_alone: left_alone.clone(),
            };
            if !sites.includes_address(address) {
                continue;
            }
            errors.extend(running.messages_of_errors.iter().map(|message| ErrorOfSiteMod {
                mod_id: mod_id.clone(),
                message: message.clone(),
            }));
        }
        errors
    }

    fn keep_message_of_error(&mut self, mod_id: &str, message: &str) {
        let Some(running) = self.find_running(mod_id) else {
            return;
        };
        let messages = &mut running.messages_of_errors;
        messages.push_back(message.chars().take(LONGEST_MESSAGE_KEPT).collect());
        if messages.len() > MOST_ERRORS_KEPT {
            messages.pop_front();
        }
    }

    /// Another mod that has a skill with one of these names, and the name.
    fn find_other_mod_with_skill(&self, mod_id: &str, skills: &[SkillForAgents]) -> Option<(String, String)> {
        for (other_id, other) in &self.mods {
            if other_id == mod_id {
                continue;
            }
            let running = other.running.as_ref().map(|running| &running.checked);
            let starting = other.starting.as_ref().and_then(|starting| starting.checked.as_ref());
            for checked in running.into_iter().chain(starting) {
                let same = checked
                    .skills
                    .iter()
                    .find(|theirs| skills.iter().any(|ours| ours.name == theirs.name));
                if let Some(same) = same {
                    return Some((other_id.clone(), same.name.clone()));
                }
            }
        }
        None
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
        let site_mod = self.mods.entry(mod_id.into()).or_default();
        site_mod.starting = Some(starting);
        site_mod.was_too_late = false;
        site_mod.waits_for_a_skill_name = false;
        site_mod.found = found.as_ref().ok().cloned();
        let found_mod = match found {
            Ok(found_mod) => found_mod,
            Err(failure) => return self.refuse(mod_id, vec![failure.message], cx),
        };
        if !self.engine.can_run_site_mods() {
            let problem = "site mods need macOS 15.4 or newer. Everything else works".into();
            return self.refuse(mod_id, vec![problem], cx);
        }
        let Some(sites_to_leave_alone) = self.sites_to_leave_alone.clone() else {
            let problem = "it waits until the mistake in settings.json is fixed".into();
            return self.refuse(mod_id, vec![problem], cx);
        };
        let mod_id = mod_id.to_string();
        let data_id = self.storage.id_of_mod(&mod_id);
        let copies = self.folder_for_copies.path().to_path_buf();
        let check = cx.background_spawn({
            let mod_id = mod_id.clone();
            async move { check_mod(&mod_id, &found_mod.folder, sites_to_leave_alone, &copies) }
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
        // First, so that nobody hears that all have started just before they start again.
        self.load_again_mods_that_wait_for_a_skill_name(mod_id, cx);
        self.look_whether_all_have_started();
    }

    /// After a change of another mod, which may have freed a skill's name.
    fn load_again_mods_that_wait_for_a_skill_name(&mut self, changed: &str, cx: &mut Context<Self>) {
        let waiting: Vec<(String, FoundMod)> = self
            .mods
            .iter()
            .filter(|(id, it)| it.waits_for_a_skill_name && id.as_str() != changed)
            .filter_map(|(id, it)| Some((id.clone(), it.found.clone()?)))
            .collect();
        for (mod_id, found) in waiting {
            self.load(&mod_id, Ok(found), cx);
        }
    }

    /// Waits until nothing is starting any more, but not forever. Then the problem list
    /// has whatever is wrong with loading.
    pub async fn wait_until_all_started(site_mods: &Entity<Self>, cx: &mut AsyncApp) {
        Self::wait_until_started(site_mods, LONGEST_WAIT_FOR_AN_ANSWER, cx).await;
    }

    async fn wait_until_started(
        site_mods: &Entity<Self>,
        longest_wait: Duration,
        cx: &mut AsyncApp,
    ) {
        let (sender, all_have_started) = oneshot::channel();
        site_mods.update(cx, |site_mods, _| {
            site_mods.waiting.push(sender);
            site_mods.look_whether_all_have_started();
        });
        let timer = cx.background_executor().timer(longest_wait);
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
        if let Some((other, name)) = self.find_other_mod_with_skill(mod_id, &checked.skills) {
            let problem = format!(
                "{}: the mod \"{other}\" has a skill called \"{name}\" too. An agent asks for a skill by its name, so rename one of the two folders",
                checked.source.join("skills").join(&name).display()
            );
            if let Some(site_mod) = self.mods.get_mut(mod_id) {
                site_mod.waits_for_a_skill_name = true;
            }
            return self.refuse(mod_id, vec![problem], cx);
        }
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
        // Its new version may have taken a name that another mod waits for. Not when it waits
        // itself, or two that wait would load each other without end.
        let may_free_a_name = !site_mod.waits_for_a_skill_name;
        let has_old_list = |running: &mut Running| {
            let sites = &running.checked.sites_to_leave_alone;
            running.checked.can_block && Some(sites) != self.sites_to_leave_alone.as_ref()
        };
        // It would block on a site that was added since.
        if site_mod.running.take_if(has_old_list).is_some() {
            self.engine.stop_site_mod(mod_id);
        }
        let running = site_mod.running.as_ref();
        let result = LoadResult {
            name: mod_id.into(),
            problems,
            used_instead: Some(match running {
                Some(_) => "The previous version keeps running until this is fixed.".into(),
                None => "It doesn't run.".into(),
            }),
            warnings: site_mod.list_warnings(),
            is_new_version: false,
            running_from: running.map(|running| running.checked.source.display().to_string()),
        };
        self.list_load_result(mod_id, result, cx);
        if may_free_a_name {
            self.load_again_mods_that_wait_for_a_skill_name(mod_id, cx);
        }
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
                self.keep_message_of_error(&mod_id, &problem);
                let source = self
                    .find_running(&mod_id)
                    .map(|it| it.checked.source.clone());
                let place = source.unwrap_or_default().join(MANIFEST_OF_SITE_MODS);
                self.add_problem(&mod_id, format!("{}: {problem}", place.display()), cx);
            }
            SiteModNews::Failed { message } => {
                self.keep_message_of_error(&mod_id, &message);
                self.list_failure(&mod_id, &message, cx)
            }
            SiteModNews::SentMessage { message, reply } => {
                self.pass_message_on(&mod_id, version, message, reply, cx)
            }
        }
    }

    /// Only from the version that runs, which is what the message knows.
    fn pass_message_on(
        &mut self,
        mod_id: &str,
        version: Uuid,
        message: String,
        reply: ReplyToSiteMod,
        cx: &mut Context<Self>,
    ) {
        let running = self.mods.get(mod_id).and_then(|it| it.running.as_ref());
        let (Some(running), Some(hear)) = (running.filter(|it| it.version == version), &self.hear_message)
        else {
            return reply.give(Err("This version of the mod has stopped.".into()));
        };
        let checked = &running.checked;
        let sent = MessageOfSiteMod {
            mod_id: mod_id.into(),
            title_of_mod: checked.title.clone(),
            commands: checked.commands.clone(),
            sites: SitesOfSiteMod {
                patterns: understand_patterns(&checked.sites),
                left_alone: self.sites_to_leave_alone.clone().unwrap_or_default(),
            },
            message,
            reply,
        };
        hear(sent, cx);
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
        // The copy of the version before it goes away with this.
        site_mod.running = Some(Running {
            version,
            is_ready: false,
            errors_in_terminal: 0,
            messages_of_errors: VecDeque::new(),
            checked,
        });
        self.list_what_runs(mod_id, true, cx);
        // Its version before may have had a skill that another mod waits for.
        self.load_again_mods_that_wait_for_a_skill_name(mod_id, cx);
    }

    fn list_what_runs(&self, mod_id: &str, is_new_version: bool, cx: &mut Context<Self>) {
        let Some(site_mod) = self.mods.get(mod_id) else {
            return;
        };
        let running = site_mod.running.as_ref();
        let result = LoadResult {
            name: mod_id.into(),
            warnings: site_mod.list_warnings(),
            is_new_version,
            running_from: running.map(|running| running.checked.source.display().to_string()),
            ..Default::default()
        };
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

    fn have_all_started(&self) -> bool {
        self.mods.values().all(SiteMod::has_started)
    }

    fn look_whether_all_have_started(&mut self) {
        if self.have_all_started() {
            for waiting in self.waiting.drain(..) {
                waiting.send(()).ok();
            }
        }
    }
}

impl SiteMod {
    /// Or it was refused.
    fn has_started(&self) -> bool {
        let is_ready = self.running.as_ref().is_none_or(|it| it.is_ready);
        self.starting.is_none() && is_ready
    }

    /// About the version that runs.
    fn list_warnings(&self) -> Vec<String> {
        let Some(running) = &self.running else {
            return Vec::new();
        };
        let mut warnings = running.checked.warnings.clone();
        if self.was_too_late {
            let seconds = LONGEST_WAIT_FOR_PAGES.as_secs();
            warnings.push(format!(
                "it wasn't ready {seconds} seconds after the browser opened, so the first pages \
                 may have loaded without it. Reload them"
            ));
        }
        warnings
    }
}

/// Copies a mod, and decides from the copy what it may do. Slow, so not on the main thread.
fn check_mod(
    mod_id: &str,
    source: &Path,
    sites_to_leave_alone: Vec<String>,
    copies: &Path,
) -> Result<CheckedMod, Vec<String>> {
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
    let allowed = decide_what_is_allowed(
        &manifest,
        &description.permissions,
        &description.commands_on_this_mac,
    );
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
    let mut manifest = allowed.manifest;
    if allowed.can_block {
        let files = &allowed.files_with_rules;
        let with_ours = check_rules_and_add_ours(files, &sites_to_leave_alone, &manifest, &copy);
        manifest = with_ours.map_err(|mistakes| {
            let name_file = |mistake: String| {
                let mistake = mistake.trim_start_matches('/');
                format!("{}/{mistake}", source.display())
            };
            mistakes.into_iter().map(name_file).collect::<Vec<_>>()
        })?;
    }
    copy.replace_manifest(&manifest).map_err(describe)?;
    // From the mod's own folder, because the copy leaves them out.
    let skills = read_skills_for_agents(source)?;
    let mut warnings: Vec<String> = allowed.warnings.into_iter().map(name_file).collect();
    if !skills.is_empty() {
        let names: Vec<&str> = skills.iter().map(|skill| skill.name.as_str()).collect();
        warnings.push(format!(
            "{}: it has skills for agents ({}), text that steers the agent in a terminal on its sites. If someone else wrote this mod, read them first",
            source.join("skills").display(),
            names.join(", ")
        ));
    }
    Ok(CheckedMod {
        source: source.into(),
        copy,
        sites: allowed.sites,
        permissions: allowed.permissions,
        can_block: allowed.can_block,
        sites_to_leave_alone,
        warnings,
        title: write_title_in_one_line(description.title.as_deref().unwrap_or(mod_id)),
        commands: allowed.commands,
        skills,
    })
}

/// WebKit's way of writing them, which the site patterns box understands.
fn understand_patterns(sites: &[String]) -> Vec<SitePattern> {
    sites.iter().filter_map(|site| SitePattern::understand(site).ok()).collect()
}

/// For the dialog, which a long title would fill.
fn write_title_in_one_line(title: &str) -> String {
    const MOST_CHARACTERS: usize = 60;
    let line: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = line.chars().take(MOST_CHARACTERS).collect();
    if short.len() < line.len() {
        short.push('…');
    }
    short
}
