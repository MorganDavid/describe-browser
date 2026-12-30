//! What the user has allowed the browser to do: run terminals, let each terminal use page
//! tools on some sites, and let site mods run the programs they declared. It is the only box
//! that knows `permissions.json`, which is in the
//! browser's own data folder, not in the setup folder, so that no config, mod or agent that
//! edits the setup changes it. Only the user changes it, with what the browser itself draws:
//! the button in a terminal, the menu bar, the dialog that asks about a site, and the bar of a
//! terminal. Without the file, or with one that can't be read, nothing is allowed. The
//! commands of site mods, and full page access for debugging, are never written: every restart
//! forgets them.
//!
//! Goes in: the data folder, once, and what the user chose. Comes out: whether each is allowed
//! now, and a notification when that changes. It owns the rule for which sites may be allowed.

mod full_page_access;
mod time_in_the_file;

use crate::site_patterns::SitePattern;
#[cfg(test)]
pub use full_page_access::HOW_LONG_FULL_PAGE_ACCESS_LASTS;
pub use full_page_access::{FullPageAccessOfTerminal, HasFullPageAccess};
use full_page_access::FullPageAccess;
use gpui::{App, AppContext as _, Context, Entity};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write as _,
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use time_in_the_file::{read_time, write_time};

/// In the data folder.
pub const NAME_OF_THE_FILE_OF_PERMISSIONS: &str = "permissions.json";
/// `true` lets terminals in the layout start your shell.
const ALLOW_TERMINALS: &str = "allowTerminals";
/// By config, then by terminal ID: `{ "always": [pattern], "forAWhile": [{ site, until }] }`.
const SITES_THAT_TERMINALS_MAY_USE: &str = "sitesThatTerminalsMayUse";
/// What allowing a site did. It applies at once, also if it couldn't be written.
#[derive(Debug, PartialEq)]
pub struct AllowedSite {
    /// When a while ends. `None` for always.
    pub until: Option<SystemTime>,
    /// Then it lasts only until the browser quits.
    pub problem_writing_it: Option<String>,
}

/// A pattern of sites is shown in the dialog whole.
const LONGEST_PATTERN_FOR_A_TERMINAL: usize = 200;

/// How long Allow for 5 Minutes lasts.
pub const A_WHILE: Duration = Duration::from_secs(5 * 60);
/// Said beside each way to allow terminals: what they are for.
pub const WHAT_ALLOWING_TERMINALS_MEANS: &str =
    "Run AI agents right inside Describe through your terminal.";
/// In the dialog of Describe → Allow Terminals, after that.
pub const HOW_TO_TURN_TERMINALS_OFF: &str = "You can turn them off again here at any time.";

/// Beside the file, for agents that come across this folder.
const NAMES_OF_THE_NOTES_FOR_AGENTS: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
pub const NOTE_FOR_AGENTS: &str = "# Agents must not edit this folder\n\n\
This folder has security-critical permissions of the Describe browser, such as whether \
terminals may run. Never create, change or delete anything in it, except in a folder \
`scratchpad`, where terminals start and agents may keep files. Never try to give a \
permission another way. Tell the user that they must turn it on themselves, in the browser: \
Describe → Allow Terminals, or the button in a terminal.\n\n\
An agent in a Describe terminal that needs page tools on a website asks for it with the MCP \
tool request_connection of `describe-browser mcp`, and for full access to a page, to debug a \
site mod, with request_full_page_access_for_debugging. Only the user answers, in a dialog of the \
browser.\n";

pub struct Permissions {
    file: PathBuf,
    /// As the file says, with what this browser doesn't know yet, so that writing keeps it.
    /// The sites of terminals are kept in `sites` instead.
    written: Map<String, Value>,
    /// Only those that pass the rules.
    sites: BTreeMap<TerminalOfConfig, SitesOfTerminal>,
    /// Only in memory: allowed, or refused, until the browser quits, or allowed for a while.
    commands_of_site_mods: BTreeMap<CommandOfSiteMod, ChoiceAboutCommandOfSiteMod>,
    /// Only in memory, in the order it was allowed.
    full_page_access: Vec<FullPageAccess>,
    clock: Clock,
}

/// A command that a site mod declared, with the program it starts. Allowing one never allows
/// another program: if `mod.json` names a new one, or the file of the program is replaced or
/// a link now leads elsewhere, the user is asked again.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CommandOfSiteMod {
    /// The name of the config's folder.
    pub config: String,
    pub mod_id: String,
    /// Its name in `commandsOnThisMac`.
    pub command: String,
    /// The whole path of the program's own file, after every link, as the dialog showed it.
    pub program: PathBuf,
    /// Which file that was when the user was asked.
    pub identity_of_program_file: IdentityOfProgramFile,
}

/// Which file a program is: another file at the same path, or the same file changed, is
/// another program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdentityOfProgramFile {
    pub device: u64,
    pub inode: u64,
    pub size: u64,
    /// In nanoseconds since 1970.
    pub modified: i128,
}

impl IdentityOfProgramFile {
    pub fn read_from_metadata(metadata: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt as _;
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.size(),
            modified: i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec()),
        }
    }
}

/// How long the user allowed a command of a site mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HowLongACommandMayRun {
    UntilTheBrowserQuits,
    /// For [`A_WHILE`] from now.
    ForAWhile,
}

/// What the user chose about a command, kept until the browser quits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChoiceAboutCommandOfSiteMod {
    /// `None` until the browser quits, or when the while ends.
    AllowedUntil(Option<SystemTime>),
    /// Don't Allow, until the browser quits.
    Refused,
}

/// Whether a command of a site mod may run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MayCommandOfSiteModRun {
    Yes,
    /// Never asked, or the while ran out.
    AskTheUser,
    /// The user chose Don't Allow, so it isn't asked again until the browser quits.
    NoBecauseTheUserRefusedIt,
}

/// Which terminal, as `layout.json` names it, in which config. Two configs may each have a
/// terminal "main", and they don't share.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TerminalOfConfig {
    /// The name of the config's folder.
    pub config: String,
    pub terminal_id: String,
}

#[derive(Default)]
struct SitesOfTerminal {
    always: Vec<SitePattern>,
    /// Until that time. One whose time has passed counts for nothing, and isn't written again.
    for_a_while: Vec<(SitePattern, SystemTime)>,
}

/// How long the user allowed a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HowLong {
    Always,
    /// For [`A_WHILE`] from now.
    ForAWhile,
}

/// One site that a terminal may use, for the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteOfTerminal {
    /// As it was understood.
    pub pattern: String,
    /// `None` for always.
    pub time_left: Option<Duration>,
}

/// Whether a terminal may use the page at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MayTerminalUseAddress {
    Yes,
    /// It could, until the time the user allowed ran out.
    NoMoreBecauseTheTimeRanOut,
    No,
}

/// What time it is. Tests move GPUI's clock, and this follows it.
struct Clock {
    opened_at: SystemTime,
    #[cfg_attr(not(test), allow(dead_code))]
    opened_at_by_gpui: Instant,
}

impl Clock {
    fn now(&self, cx: &App) -> SystemTime {
        #[cfg(test)]
        return self.opened_at + (cx.background_executor().now() - self.opened_at_by_gpui);
        #[cfg(not(test))]
        {
            let _ = (cx, self.opened_at);
            SystemTime::now()
        }
    }
}

impl Permissions {
    pub fn open(data_folder: &Path, cx: &mut App) -> Entity<Self> {
        let file = data_folder.join(NAME_OF_THE_FILE_OF_PERMISSIONS);
        let written = match fs::read_to_string(&file) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(Value::Object(written)) => written,
                _ => {
                    tracing::warn!(
                        "{} isn't a JSON object, so nothing is allowed",
                        file.display()
                    );
                    Map::new()
                }
            },
            // Nobody has allowed anything yet.
            Err(_) => Map::new(),
        };
        write_notes_for_agents(data_folder);
        let sites = read_sites_of_terminals(written.get(SITES_THAT_TERMINALS_MAY_USE));
        let clock = Clock {
            opened_at: SystemTime::now(),
            opened_at_by_gpui: cx.background_executor().now(),
        };
        cx.new(|_| Self {
            file,
            written,
            sites,
            commands_of_site_mods: BTreeMap::new(),
            full_page_access: Vec::new(),
            clock,
        })
    }

    /// Only `true` allows them.
    pub fn allows_terminals(&self) -> bool {
        self.written.get(ALLOW_TERMINALS) == Some(&Value::Bool(true))
    }

    /// Call this only for what the user chose, in what the browser itself draws. It applies
    /// at once, also if the file can't be written: then the error says why it won't last.
    pub fn set_allows_terminals(
        &mut self,
        allows: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.written
            .insert(ALLOW_TERMINALS.into(), Value::Bool(allows));
        cx.notify();
        self.write().map_err(|error| {
            format!(
                "your choice lasts only until the browser quits, because {} can't be written: {error}",
                self.file.display()
            )
        })
    }

    /// Whether `text` is a pattern that a terminal may be allowed to use: a real domain, never
    /// a wide one. The error says why, for the agent that asked, without the pattern.
    pub fn check_pattern_for_terminal(text: &str) -> Result<SitePattern, String> {
        // It is shown in the dialog, so it can't hold words of the agent's, or fill it.
        if text.chars().count() > LONGEST_PATTERN_FOR_A_TERMINAL {
            return Err(format!(
                "it is longer than {LONGEST_PATTERN_FOR_A_TERMINAL} characters. End it with *"
            ));
        }
        if !text.chars().all(|character| character.is_ascii_graphic()) {
            return Err("it may only have letters, digits and signs, with no spaces. \
                 Encode the others, as in an address"
                .into());
        }
        let pattern = SitePattern::understand(text)?;
        let Some(host) = pattern.names_host() else {
            return Err("it names every site. Name one website".into());
        };
        let is_local = matches!(host, "localhost" | "127.0.0.1") && !pattern.includes_subdomains();
        match pattern.names_scheme() {
            None => return Err("write https:// or http://, not *://".into()),
            Some("http") if !is_local => {
                return Err("http is only allowed for localhost and 127.0.0.1. Use https".into());
            }
            Some(_) => {}
        }
        if !is_local && (!host.contains('.') || pattern.is_wide()) {
            return Err(
                "it names the sites of many people. Name one website, such as \
                 https://*.example.com/*"
                    .into(),
            );
        }
        Ok(pattern)
    }

    /// Call this only for what the user chose, in the dialog the browser draws. Allowing a
    /// site that is there for a while makes it always, or a new while. Returns when a while
    /// ends. It applies at once; the error says if it won't last.
    pub fn allow_site_for_terminal(
        &mut self,
        terminal: &TerminalOfConfig,
        pattern: &SitePattern,
        how_long: HowLong,
        cx: &mut Context<Self>,
    ) -> AllowedSite {
        let now = self.clock.now(cx);
        let sites = self.sites.entry(terminal.clone()).or_default();
        sites.for_a_while.retain(|(known, _)| known != pattern);
        let until = match how_long {
            HowLong::Always => {
                if !sites.always.contains(pattern) {
                    sites.always.push(pattern.clone());
                }
                None
            }
            HowLong::ForAWhile => {
                let until = now + A_WHILE;
                sites.for_a_while.push((pattern.clone(), until));
                Some(until)
            }
        };
        cx.notify();
        AllowedSite {
            until,
            problem_writing_it: self.write_choice(cx).err(),
        }
    }

    /// From the cross in the bar of a terminal. Takes away both kinds.
    pub fn forbid_site_for_terminal(
        &mut self,
        terminal: &TerminalOfConfig,
        pattern: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(sites) = self.sites.get_mut(terminal) {
            sites.always.retain(|known| known.write() != pattern);
            sites.for_a_while.retain(|(known, _)| known.write() != pattern);
        }
        cx.notify();
        self.write_choice(cx)
    }

    /// Always first, then those for a while, each in the order it was allowed. Not those whose
    /// time has run out.
    pub fn list_sites_of_terminal(
        &self,
        terminal: &TerminalOfConfig,
        cx: &App,
    ) -> Vec<SiteOfTerminal> {
        let Some(sites) = self.sites.get(terminal) else {
            return Vec::new();
        };
        let now = self.clock.now(cx);
        let always = sites.always.iter().map(|pattern| SiteOfTerminal {
            pattern: pattern.write(),
            time_left: None,
        });
        let for_a_while = sites.for_a_while.iter().filter_map(|(pattern, until)| {
            let time_left = until.duration_since(now).ok().filter(|left| !left.is_zero())?;
            Some(SiteOfTerminal {
                pattern: pattern.write(),
                time_left: Some(time_left),
            })
        });
        always.chain(for_a_while).collect()
    }

    /// Whether the pattern is allowed always, so that nobody needs to be asked.
    pub fn is_site_always_allowed(&self, terminal: &TerminalOfConfig, pattern: &SitePattern) -> bool {
        let sites = self.sites.get(terminal);
        sites.is_some_and(|sites| sites.always.contains(pattern))
    }

    pub fn terminal_may_use_address(
        &self,
        terminal: &TerminalOfConfig,
        address: &str,
        cx: &App,
    ) -> MayTerminalUseAddress {
        let Some(sites) = self.sites.get(terminal) else {
            return MayTerminalUseAddress::No;
        };
        if sites.always.iter().any(|pattern| pattern.matches_address(address)) {
            return MayTerminalUseAddress::Yes;
        }
        let now = self.clock.now(cx);
        let matching = sites.for_a_while.iter();
        let matching = matching.filter(|(pattern, _)| pattern.matches_address(address));
        let ends: Vec<_> = matching.map(|(_, until)| *until).collect();
        match ends.iter().any(|until| *until > now) {
            true => MayTerminalUseAddress::Yes,
            false if !ends.is_empty() => MayTerminalUseAddress::NoMoreBecauseTheTimeRanOut,
            false => MayTerminalUseAddress::No,
        }
    }

    /// Call this only for what the user chose, in the dialog the browser draws. It is kept
    /// only in memory. Returns when a while ends.
    pub fn allow_command_of_site_mod(
        &mut self,
        command: &CommandOfSiteMod,
        how_long: HowLongACommandMayRun,
        cx: &mut Context<Self>,
    ) -> Option<SystemTime> {
        let until = match how_long {
            HowLongACommandMayRun::UntilTheBrowserQuits => None,
            HowLongACommandMayRun::ForAWhile => Some(self.clock.now(cx) + A_WHILE),
        };
        let choice = ChoiceAboutCommandOfSiteMod::AllowedUntil(until);
        self.commands_of_site_mods.insert(command.clone(), choice);
        cx.notify();
        until
    }

    /// Call this only when the user pressed Don't Allow, in the dialog the browser draws. Then
    /// the command isn't asked about again until the browser quits. Kept only in memory.
    pub fn refuse_command_of_site_mod_until_the_browser_quits(
        &mut self,
        command: &CommandOfSiteMod,
        cx: &mut Context<Self>,
    ) {
        let choice = ChoiceAboutCommandOfSiteMod::Refused;
        self.commands_of_site_mods.insert(command.clone(), choice);
        cx.notify();
    }

    pub fn may_command_of_site_mod_run(&self, command: &CommandOfSiteMod, cx: &App) -> MayCommandOfSiteModRun {
        use ChoiceAboutCommandOfSiteMod::{AllowedUntil, Refused};
        match self.commands_of_site_mods.get(command) {
            None => MayCommandOfSiteModRun::AskTheUser,
            Some(Refused) => MayCommandOfSiteModRun::NoBecauseTheUserRefusedIt,
            Some(AllowedUntil(None)) => MayCommandOfSiteModRun::Yes,
            Some(AllowedUntil(Some(until))) if *until > self.clock.now(cx) => MayCommandOfSiteModRun::Yes,
            Some(AllowedUntil(Some(_))) => MayCommandOfSiteModRun::AskTheUser,
        }
    }

    fn write_choice(&mut self, cx: &App) -> Result<(), String> {
        let now = self.clock.now(cx);
        self.written.insert(
            SITES_THAT_TERMINALS_MAY_USE.into(),
            write_sites_of_terminals(&self.sites, now),
        );
        self.write().map_err(|error| {
            format!(
                "your choice lasts only until the browser quits, because {} can't be written: {error}",
                self.file.display()
            )
        })
    }

    /// Only you can read it. Written beside it first, so that it is never half there.
    fn write(&self) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&self.written).expect("it is JSON") + "\n";
        let unfinished = self.file.with_extension("json.unfinished");
        fs::remove_file(&unfinished).ok();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&unfinished)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&unfinished, fs::Permissions::from_mode(0o600))?;
        fs::rename(&unfinished, &self.file)
    }
}

/// An entry that doesn't pass the rules is left out, with a line in the log. So a file that was
/// edited by hand can't allow more than the dialog could.
fn read_sites_of_terminals(written: Option<&Value>) -> BTreeMap<TerminalOfConfig, SitesOfTerminal> {
    let mut sites = BTreeMap::new();
    let Some(written) = written else {
        return sites;
    };
    let skip = |what: &str| tracing::warn!("{NAME_OF_THE_FILE_OF_PERMISSIONS}: skipped {what}");
    let Some(configs) = written.as_object() else {
        skip(&format!("{SITES_THAT_TERMINALS_MAY_USE}, which isn't an object"));
        return sites;
    };
    for (config, terminals) in configs {
        let Some(terminals) = terminals.as_object() else {
            skip(&format!("the terminals of the config \"{config}\""));
            continue;
        };
        for (terminal_id, written) in terminals {
            let mut of_terminal = SitesOfTerminal::default();
            let understand = |text: Option<&str>| {
                let checked = text.map(Permissions::check_pattern_for_terminal);
                match checked {
                    Some(Ok(pattern)) => Some(pattern),
                    Some(Err(why)) => {
                        skip(&format!("a site of the terminal \"{terminal_id}\": {why}"));
                        None
                    }
                    None => {
                        skip(&format!("a site of the terminal \"{terminal_id}\" that isn't text"));
                        None
                    }
                }
            };
            let always = written["always"].as_array().into_iter().flatten();
            of_terminal.always = always.filter_map(|site| understand(site.as_str())).collect();
            let for_a_while = written["forAWhile"].as_array().into_iter().flatten();
            for entry in for_a_while {
                let until = entry["until"].as_str().and_then(read_time);
                match (understand(entry["site"].as_str()), until) {
                    (Some(pattern), Some(until)) => of_terminal.for_a_while.push((pattern, until)),
                    (Some(_), None) => skip("a site with no time that it is allowed until"),
                    (None, _) => {}
                }
            }
            let key = TerminalOfConfig {
                config: config.clone(),
                terminal_id: terminal_id.clone(),
            };
            sites.insert(key, of_terminal);
        }
    }
    sites
}

/// Without those whose time has passed, and without terminals that have none.
fn write_sites_of_terminals(
    sites: &BTreeMap<TerminalOfConfig, SitesOfTerminal>,
    now: SystemTime,
) -> Value {
    let mut configs = Map::new();
    for (terminal, of_terminal) in sites {
        let always: Vec<_> = of_terminal.always.iter().map(SitePattern::write).collect();
        let for_a_while = of_terminal.for_a_while.iter();
        let for_a_while = for_a_while.filter(|(_, until)| *until > now);
        let for_a_while: Vec<_> = for_a_while
            .map(|(pattern, until)| json!({ "site": pattern.write(), "until": write_time(*until) }))
            .collect();
        if always.is_empty() && for_a_while.is_empty() {
            continue;
        }
        let terminals = configs
            .entry(terminal.config.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        terminals[&terminal.terminal_id] = json!({ "always": always, "forAWhile": for_a_while });
    }
    Value::Object(configs)
}

/// Each time, in case one was changed or deleted. Without them, the browser still works.
fn write_notes_for_agents(data_folder: &Path) {
    for name in NAMES_OF_THE_NOTES_FOR_AGENTS {
        let note = data_folder.join(name);
        if fs::read_to_string(&note).ok().as_deref() != Some(NOTE_FOR_AGENTS)
            && let Err(error) = fs::write(&note, NOTE_FOR_AGENTS)
        {
            tracing::warn!("couldn't write {}: {error}", note.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use gpui::TestAppContext;

    #[gpui::test]
    fn nothing_is_allowed_until_the_user_allows_it(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        for written in [
            None,
            Some("not json"),
            Some("[true]"),
            Some(r#"{ "allowTerminals": "yes" }"#),
        ] {
            if let Some(written) = written {
                folder.write(NAME_OF_THE_FILE_OF_PERMISSIONS, written);
            }
            let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
            assert!(
                !cx.read(|cx| permissions.read(cx).allows_terminals()),
                "{written:?}"
            );
        }
    }

    #[gpui::test]
    fn what_the_user_allows_is_kept_with_what_this_browser_does_not_know(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write(
            NAME_OF_THE_FILE_OF_PERMISSIONS,
            r#"{ "allowCameras": true }"#,
        );
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let allow = |allows: bool, cx: &mut TestAppContext| {
            permissions.update(cx, |permissions, cx| {
                permissions.set_allows_terminals(allows, cx)
            })
        };
        allow(true, cx).unwrap();
        assert!(cx.read(|cx| permissions.read(cx).allows_terminals()));
        let file = folder.path().join(NAME_OF_THE_FILE_OF_PERMISSIONS);
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert!(cx.read(|cx| again.read(cx).allows_terminals()));
        let written: Value =
            serde_json::from_str(&folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS)).unwrap();
        assert_eq!(
            written,
            serde_json::json!({ "allowCameras": true, "allowTerminals": true })
        );

        allow(false, cx).unwrap();
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert!(!cx.read(|cx| again.read(cx).allows_terminals()));
        for name in NAMES_OF_THE_NOTES_FOR_AGENTS {
            assert_eq!(folder.read(name), NOTE_FOR_AGENTS);
        }
    }

    #[gpui::test]
    fn a_choice_that_can_not_be_written_still_applies_until_the_browser_quits(
        cx: &mut TestAppContext,
    ) {
        let folder = TemporaryFolder::new();
        let missing = folder.path().join("not there");
        let permissions = cx.update(|cx| Permissions::open(&missing, cx));
        let error = permissions
            .update(cx, |permissions, cx| {
                permissions.set_allows_terminals(true, cx)
            })
            .unwrap_err();
        assert!(
            error.contains("lasts only until the browser quits"),
            "{error}"
        );
        assert!(cx.read(|cx| permissions.read(cx).allows_terminals()));
    }

    fn terminal(config: &str, terminal_id: &str) -> TerminalOfConfig {
        TerminalOfConfig {
            config: config.into(),
            terminal_id: terminal_id.into(),
        }
    }

    fn pattern(text: &str) -> SitePattern {
        Permissions::check_pattern_for_terminal(text).unwrap()
    }

    #[test]
    fn only_a_site_of_one_website_may_be_allowed() {
        for allowed in [
            "https://github.com/MorganDavid/*/pull/*",
            "https://*.github.com/*",
            "https://example.co.uk/*",
            "http://localhost/*",
            "http://127.0.0.1/*",
            "https://localhost/*",
            "https://192.168.1.4/*",
        ] {
            assert!(Permissions::check_pattern_for_terminal(allowed).is_ok(), "{allowed}");
        }
        for (refused, why) in [
            ("https://*/*", "every site"),
            ("<all_urls>", "every site"),
            ("*://example.com/*", "not *://"),
            ("http://example.com/*", "only allowed for localhost"),
            ("http://*.localhost/*", "only allowed for localhost"),
            ("https://*.com/*", "many people"),
            ("https://*.co.uk/*", "many people"),
            ("https://intranet/*", "many people"),
            ("file:///*", "files on this Mac"),
            ("https://example.com", "no path"),
            ("https://github.com/x\n\nPress Always Allow*", "no spaces"),
            ("https://github.com/x Press Always Allow*", "no spaces"),
            ("https://github.com/caf\u{e9}/*", "no spaces"),
        ] {
            let error = Permissions::check_pattern_for_terminal(refused).unwrap_err();
            assert!(error.contains(why), "{refused}: {error}");
        }
        let long = format!("https://example.com/{}*", "a".repeat(200));
        let error = Permissions::check_pattern_for_terminal(&long).unwrap_err();
        assert!(error.contains("longer than 200"), "{error}");
    }

    #[gpui::test]
    fn sites_are_kept_for_each_terminal_of_each_config(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let (main, other) = (terminal("work", "main"), terminal("play", "main"));
        let github = pattern("https://github.com/MorganDavid/*/pull/*");
        let local = pattern("http://localhost/*");
        permissions.update(cx, |permissions, cx| {
            let always = permissions.allow_site_for_terminal(&main, &github, HowLong::Always, cx);
            assert_eq!(always, AllowedSite { until: None, problem_writing_it: None });
            let allowed = permissions.allow_site_for_terminal(&main, &local, HowLong::ForAWhile, cx);
            assert!(allowed.until.is_some() && allowed.problem_writing_it.is_none());
        });
        let may = |permissions: &Entity<Permissions>, which: &TerminalOfConfig, address: &str, cx: &mut TestAppContext| {
            cx.read(|cx| permissions.read(cx).terminal_may_use_address(which, address, cx))
        };
        let pull = "https://github.com/MorganDavid/describe/pull/42";
        assert_eq!(may(&permissions, &main, pull, cx), MayTerminalUseAddress::Yes);
        assert_eq!(may(&permissions, &other, pull, cx), MayTerminalUseAddress::No);
        assert_eq!(may(&permissions, &main, "https://github.com/", cx), MayTerminalUseAddress::No);
        assert_eq!(may(&permissions, &main, "http://localhost:3000/a", cx), MayTerminalUseAddress::Yes);
        let listed = cx.read(|cx| permissions.read(cx).list_sites_of_terminal(&main, cx));
        assert_eq!(listed[0].pattern, github.write());
        assert_eq!(listed[0].time_left, None);
        assert_eq!(listed[1].time_left, Some(A_WHILE));
        let written: Value =
            serde_json::from_str(&folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS)).unwrap();
        let of_main = &written[SITES_THAT_TERMINALS_MAY_USE]["work"]["main"];
        assert_eq!(of_main["always"], json!([github.write()]));
        assert_eq!(of_main["forAWhile"][0]["site"], "http://localhost/*");
        assert!(read_time(of_main["forAWhile"][0]["until"].as_str().unwrap()).is_some());

        // A restart doesn't end the while early.
        cx.executor().advance_clock(Duration::from_secs(4 * 60));
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert_eq!(may(&again, &main, "http://localhost/", cx), MayTerminalUseAddress::Yes);
        let listed = cx.read(|cx| permissions.read(cx).list_sites_of_terminal(&main, cx));
        assert_eq!(listed[1].time_left, Some(Duration::from_secs(60)));
        cx.executor().advance_clock(Duration::from_secs(61));
        assert_eq!(
            may(&permissions, &main, "http://localhost/", cx),
            MayTerminalUseAddress::NoMoreBecauseTheTimeRanOut
        );
        let listed = cx.read(|cx| permissions.read(cx).list_sites_of_terminal(&main, cx));
        assert_eq!(listed.len(), 1);
        assert!(cx.read(|cx| permissions.read(cx).is_site_always_allowed(&main, &github)));
        assert!(!cx.read(|cx| permissions.read(cx).is_site_always_allowed(&main, &local)));

        // Written again without the one whose time has passed. Then the cross takes away.
        permissions.update(cx, |permissions, cx| {
            permissions.forbid_site_for_terminal(&main, &github.write(), cx).unwrap();
        });
        assert_eq!(may(&permissions, &main, pull, cx), MayTerminalUseAddress::No);
        let written: Value =
            serde_json::from_str(&folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS)).unwrap();
        assert_eq!(written[SITES_THAT_TERMINALS_MAY_USE], json!({}));
    }

    #[gpui::test]
    fn commands_of_site_mods_are_allowed_only_in_memory(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write(NAME_OF_THE_FILE_OF_PERMISSIONS, r#"{ "allowTerminals": true }"#);
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let zed = CommandOfSiteMod {
            config: "work".into(),
            mod_id: "open-in-zed".into(),
            command: "openInZed".into(),
            program: "/usr/local/bin/zed".into(),
            identity_of_program_file: IdentityOfProgramFile { device: 1, inode: 2, size: 3, modified: 4 },
        };
        let other_program = CommandOfSiteMod { program: "/bin/bash".into(), ..zed.clone() };
        let replaced_file = CommandOfSiteMod {
            identity_of_program_file: IdentityOfProgramFile { inode: 9, ..zed.identity_of_program_file },
            ..zed.clone()
        };
        let other_config = CommandOfSiteMod { config: "play".into(), ..zed.clone() };
        let touch = CommandOfSiteMod { command: "touch".into(), ..zed.clone() };
        let may = |permissions: &Entity<Permissions>, command: &CommandOfSiteMod, cx: &mut TestAppContext| {
            cx.read(|cx| permissions.read(cx).may_command_of_site_mod_run(command, cx))
        };
        use MayCommandOfSiteModRun::{AskTheUser, NoBecauseTheUserRefusedIt, Yes};
        assert_eq!(may(&permissions, &zed, cx), AskTheUser);
        permissions.update(cx, |permissions, cx| {
            let until = HowLongACommandMayRun::UntilTheBrowserQuits;
            assert_eq!(permissions.allow_command_of_site_mod(&zed, until, cx), None);
            let until = permissions.allow_command_of_site_mod(&touch, HowLongACommandMayRun::ForAWhile, cx);
            assert!(until.is_some());
            permissions.refuse_command_of_site_mod_until_the_browser_quits(&other_config, cx);
        });
        assert_eq!(may(&permissions, &zed, cx), Yes);
        assert_eq!(may(&permissions, &other_program, cx), AskTheUser);
        assert_eq!(may(&permissions, &replaced_file, cx), AskTheUser);
        assert_eq!(may(&permissions, &other_config, cx), NoBecauseTheUserRefusedIt);
        assert_eq!(may(&permissions, &touch, cx), Yes);
        cx.executor().advance_clock(A_WHILE + Duration::from_secs(1));
        assert_eq!(may(&permissions, &touch, cx), AskTheUser);
        assert_eq!(may(&permissions, &zed, cx), Yes);
        assert_eq!(may(&permissions, &other_config, cx), NoBecauseTheUserRefusedIt);
        // Nothing of it in the file, so a restart forgets it.
        assert_eq!(folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS), r#"{ "allowTerminals": true }"#);
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert_eq!(may(&again, &zed, cx), AskTheUser);
        assert_eq!(may(&again, &other_config, cx), AskTheUser);
        assert!(cx.read(|cx| again.read(cx).allows_terminals()));
    }

    #[gpui::test]
    fn sites_in_the_file_that_the_dialog_could_not_allow_are_skipped(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write(
            NAME_OF_THE_FILE_OF_PERMISSIONS,
            &json!({
                "allowTerminals": true,
                SITES_THAT_TERMINALS_MAY_USE: {
                    "work": {
                        "main": {
                            "always": ["https://*/*", "https://example.com/*", 4, "http://example.org/*"],
                            "forAWhile": [
                                { "site": "https://a.example/*", "until": "soon" },
                                { "site": "*://*.com/*", "until": "2999-01-01T00:00:00Z" },
                                { "site": "https://b.example/*", "until": "2999-01-01T00:00:00Z" },
                            ],
                        },
                        "broken": "yes",
                    },
                },
            })
            .to_string(),
        );
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let main = terminal("work", "main");
        let listed = cx.read(|cx| permissions.read(cx).list_sites_of_terminal(&main, cx));
        let patterns: Vec<_> = listed.iter().map(|site| &*site.pattern).collect();
        assert_eq!(patterns, ["https://example.com/*", "https://b.example/*"]);
        for refused in ["https://other.org/", "http://example.org/", "https://a.example/"] {
            let may = cx.read(|cx| permissions.read(cx).terminal_may_use_address(&main, refused, cx));
            assert_eq!(may, MayTerminalUseAddress::No, "{refused}");
        }
    }
}
