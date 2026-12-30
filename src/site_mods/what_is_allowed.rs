//! Decides what a site mod may do, from what its two files ask for. A mod gets only what
//! both allow, and only what is known here. See plans/13-site-mods-plan.md#the-rules.

use super::block_rules::FileWithRules;
use crate::{
    mod_finder::{FoundMod, MANIFEST_OF_SITE_MODS, WhereSiteModRuns},
    site_patterns::SitePattern,
};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, fs};

/// In `mod.json`: lets a mod ask for every site in its manifest. It isn't your approval,
/// because the mod writes it itself.
const ACCESS_TO_EVERY_SITE: &str = "site:access:all";

/// They add nothing beyond the sites that a mod may change.
const ALLOWED: [&str; 4] = ["storage", "unlimitedStorage", "alarms", "scripting"];
/// Block rules work on every site, whatever the manifest says about sites.
const FOR_BLOCK_RULES: [&str; 2] = [
    "declarativeNetRequest",
    "declarativeNetRequestWithHostAccess",
];
/// The mod runs without these.
const NOT_YET: [&str; 9] = [
    "activeTab",
    "clipboardWrite",
    "contextMenus",
    "fontSettings",
    "menus",
    "notifications",
    "tabs",
    "webNavigation",
    "webRequest",
];
const REFUSED: [(&str, &str); 1] = [("cookies", "with it, a mod could use your logins elsewhere")];
/// Lets the mod's background code send messages to the browser, which only runs the commands
/// in `commandsOnThisMac`. A mod with those gets it, also if its manifest doesn't ask.
const NATIVE_MESSAGING: &str = "nativeMessaging";

/// What the web engine may be told about a mod.
#[derive(Debug, PartialEq)]
pub(super) struct Allowed {
    /// The only sites it may read and change, as WebKit writes them.
    pub sites: Vec<String>,
    pub permissions: Vec<String>,
    /// The manifest to use instead of the mod's own. It asks for nothing else.
    pub manifest: String,
    /// The files that the manifest names.
    pub files: Vec<String>,
    /// Those of them with block rules. Nobody has looked into them.
    pub files_with_rules: Vec<FileWithRules>,
    /// Whether it can block what any page loads, also with rules that it adds later.
    pub can_block: bool,
    /// About what was ignored, and what is unusual.
    pub warnings: Vec<String>,
    /// From `commandsOnThisMac`: each name the mod asks with, and the program, a name such as
    /// `zed` or a whole path.
    pub commands: BTreeMap<String, String>,
}

/// `permissions` and `commands` are from `mod.json`. Each error is a reason why the mod can't
/// run.
pub(super) fn decide_what_is_allowed(
    manifest: &str,
    permissions: &[String],
    commands: &BTreeMap<String, String>,
) -> Result<Allowed, Vec<String>> {
    let manifest = match serde_json::from_str(manifest) {
        Ok(Value::Object(manifest)) => manifest,
        Ok(_) => return Err(vec!["it must be an object, in { }".into()]),
        Err(error) => return Err(vec![error.to_string()]),
    };
    let mut checking = Checking {
        manifest,
        may_have_every_site: false,
        errors: Vec::new(),
        warnings: Vec::new(),
        sites: Vec::new(),
        has_every_site: false,
        has_commands: !commands.is_empty(),
    };
    checking.check_mod_json(permissions);
    checking.check_commands(commands);
    checking.check_version();
    let permissions = checking.check_permissions();
    checking.check_sites();
    checking.check_what_is_never_allowed();
    let can_block = permissions
        .iter()
        .any(|permission| FOR_BLOCK_RULES.contains(&&**permission));
    let files_with_rules = checking.check_files_with_rules(can_block);
    let mut files = checking.list_files();
    files.extend(files_with_rules.iter().map(|file| file.path.clone()));
    let needs_every_site = checking.has_every_site || can_block;
    if checking.may_have_every_site && !needs_every_site && checking.errors.is_empty() {
        checking.warnings.push(format!(
            "mod.json asks for \"{ACCESS_TO_EVERY_SITE}\", which this mod doesn't need"
        ));
    }
    if !checking.errors.is_empty() {
        return Err(checking.errors);
    }
    Ok(Allowed {
        sites: checking.sites,
        permissions,
        manifest: Value::Object(checking.manifest).to_string(),
        files,
        files_with_rules,
        can_block,
        warnings: checking.warnings,
        commands: commands.clone(),
    })
}

/// For a list of mods. From its files, whether it runs now or not. `None` if they have a mistake,
/// so that it can't run.
pub fn find_where_site_mod_runs(found_mod: &FoundMod) -> Option<WhereSiteModRuns> {
    let manifest = fs::read_to_string(found_mod.folder.join(MANIFEST_OF_SITE_MODS)).ok()?;
    let (permissions, commands) = (&found_mod.permissions, &found_mod.commands_on_this_mac);
    let allowed = decide_what_is_allowed(&manifest, permissions, commands).ok()?;
    let mut runs_on = WhereSiteModRuns {
        can_block_on_every_website: allowed.can_block,
        ..Default::default()
    };
    for site in &allowed.sites {
        let pattern = SitePattern::understand(site).ok()?;
        match pattern.names_host() {
            Some(host) if !pattern.is_wide() => {
                runs_on.websites.insert(host.into());
            }
            _ => runs_on.is_every_website = true,
        }
    }
    Some(runs_on)
}

struct Checking {
    /// Becomes the one that WebKit gets.
    manifest: Map<String, Value>,
    /// Whether `mod.json` allows it.
    may_have_every_site: bool,
    /// Whether the manifest asks for it.
    has_every_site: bool,
    sites: Vec<String>,
    errors: Vec<String>,
    warnings: Vec<String>,
    /// Whether `mod.json` declares programs it may run.
    has_commands: bool,
}

impl Checking {
    fn check_mod_json(&mut self, permissions: &[String]) {
        for permission in permissions {
            if permission == ACCESS_TO_EVERY_SITE {
                self.may_have_every_site = true;
            } else {
                self.errors.push(format!(
                    "mod.json asks for {permission:?}, and there is no such permission. The only \
                     one of a site mod is \"{ACCESS_TO_EVERY_SITE}\""
                ));
            }
        }
    }

    fn check_commands(&mut self, commands: &BTreeMap<String, String>) {
        for (name, program) in commands {
            if name.trim().is_empty() {
                self.errors
                    .push("each name in \"commandsOnThisMac\" needs letters".into());
            }
            let is_whole_path = program.starts_with('/');
            let is_name = !program.is_empty() && !program.contains('/');
            if !is_whole_path && !is_name {
                self.errors.push(format!(
                    "the program of {name:?} in \"commandsOnThisMac\" must be a name, such as \
                     \"zed\", or a whole path, such as \"/usr/bin/touch\""
                ));
            }
        }
    }

    fn check_version(&mut self) {
        if self.manifest.get("manifest_version") != Some(&Value::from(3)) {
            self.errors.push("\"manifest_version\" must be 3".into());
        }
        // WebKit calls this an error, and nobody sees it here.
        self.manifest
            .entry("description")
            .or_insert_with(|| "A site mod".into());
    }

    fn check_permissions(&mut self) -> Vec<String> {
        let mut allowed = Vec::new();
        for permission in self.read_list("permissions") {
            if ALLOWED.contains(&&*permission) {
                allowed.push(permission);
            } else if permission == NATIVE_MESSAGING {
                if !self.has_commands {
                    self.errors.push(format!(
                        "the permission {permission:?} needs \"commandsOnThisMac\" in mod.json, \
                         the programs that the mod may ask to run"
                    ));
                }
            } else if FOR_BLOCK_RULES.contains(&&*permission) {
                if !self.may_have_every_site {
                    self.errors.push(format!(
                        "the permission {permission:?} blocks on every site, so mod.json must \
                         have \"{ACCESS_TO_EVERY_SITE}\""
                    ));
                }
                allowed.push(permission);
            } else if NOT_YET.contains(&&*permission) {
                self.warnings.push(format!(
                    "the permission {permission:?} isn't there yet, so the mod runs without it"
                ));
            } else if let Some((_, why)) = REFUSED.iter().find(|(name, _)| *name == permission) {
                self.errors.push(format!(
                    "the permission {permission:?} is never allowed: {why}"
                ));
            } else if permission == "<all_urls>" || permission.contains("://") {
                self.errors.push(format!(
                    "{permission:?} is a site, so it belongs in \"host_permissions\""
                ));
            } else {
                self.errors
                    .push(format!("the permission {permission:?} isn't known"));
            }
        }
        if self.has_commands {
            allowed.push(NATIVE_MESSAGING.into());
        }
        self.manifest
            .insert("permissions".into(), allowed.clone().into());
        // A mod could ask for these while it runs. Nothing would answer.
        for name in ["optional_permissions", "optional_host_permissions"] {
            if self
                .manifest
                .remove(name)
                .is_some_and(|list| list != Value::Array(Vec::new()))
            {
                self.warnings.push(format!(
                    "{name:?} is ignored, because a mod can't ask for more while it runs"
                ));
            }
        }
        allowed
    }

    fn check_sites(&mut self) {
        let mut hosts = Vec::new();
        for site in self.read_list("host_permissions") {
            hosts.extend(self.check_site("host_permissions", &site));
        }
        self.manifest
            .insert("host_permissions".into(), hosts.into());

        let scripts = self.manifest.remove("content_scripts");
        let mut scripts = match scripts {
            None => return,
            Some(Value::Array(scripts)) => scripts,
            Some(_) => {
                self.errors
                    .push("\"content_scripts\" must be a list".into());
                return;
            }
        };
        for script in &mut scripts {
            let Some(matches) = script.get("matches").and_then(read_strings) else {
                self.errors.push(
                    "each entry in \"content_scripts\" needs \"matches\", a list of sites".into(),
                );
                continue;
            };
            let sites = matches
                .iter()
                .filter_map(|site| self.check_site("content_scripts", site));
            script["matches"] = sites.collect::<Vec<_>>().into();
            if script.get("world").is_some_and(|world| world == "MAIN") {
                self.warnings.push(
                    "a script runs in the page's own world (\"world\": \"MAIN\"), so the website \
                     can read and change everything it does"
                        .into(),
                );
            }
        }
        self.manifest
            .insert("content_scripts".into(), scripts.into());
    }

    /// Returns what WebKit gets instead, unless it isn't allowed.
    fn check_site(&mut self, place: &str, text: &str) -> Option<String> {
        let site = match SitePattern::understand(text) {
            Ok(site) => site,
            Err(error) => {
                self.errors
                    .push(format!("{text:?} in {place:?} isn't allowed: {error}"));
                return None;
            }
        };
        if site.is_wide() {
            self.has_every_site = true;
            if !self.may_have_every_site {
                self.add_error_once(format!(
                    "{text:?} in {place:?} means every site. Name the sites that the mod is for. \
                     If it really needs them all, add \"permissions\": [\"{ACCESS_TO_EVERY_SITE}\"] \
                     to mod.json"
                ));
                return None;
            }
        }
        let for_web_engine = site.describe_for_web_engine();
        if site.leaves_out_http() {
            let warning = format!(
                "{text:?} only means https. For plain http too, add {:?}",
                for_web_engine.replacen("https", "http", 1)
            );
            if !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
        }
        if !self.sites.contains(&for_web_engine) {
            self.sites.push(for_web_engine.clone());
        }
        Some(for_web_engine)
    }

    fn check_what_is_never_allowed(&mut self) {
        if self.manifest.contains_key("externally_connectable") {
            self.errors.push(
                "\"externally_connectable\" is never allowed: with it, websites could send \
                 messages straight to the mod"
                    .into(),
            );
        }
        if self.manifest.contains_key("web_accessible_resources") {
            self.warnings.push(
                "websites can look for the files in \"web_accessible_resources\", and so find out \
                 that you have this mod"
                    .into(),
            );
        }
    }

    fn check_files_with_rules(&mut self, can_block: bool) -> Vec<FileWithRules> {
        let Some(rules) = self.manifest.get("declarative_net_request") else {
            return Vec::new();
        };
        if !can_block {
            self.errors.push(
                "\"declarative_net_request\" needs the permission \"declarativeNetRequest\"".into(),
            );
            return Vec::new();
        }
        let read = |file: &Value| {
            Some(FileWithRules {
                path: file.get("path")?.as_str()?.into(),
            })
        };
        let files = rules.get("rule_resources").and_then(Value::as_array);
        let files = files.and_then(|files| files.iter().map(read).collect());
        files.unwrap_or_else(|| {
            self.errors.push(
                "\"declarative_net_request\" needs \"rule_resources\", a list in which each has \
                 a \"path\""
                    .into(),
            );
            Vec::new()
        })
    }

    /// WebKit only says that one is missing after the mod has replaced the one before it.
    fn list_files(&self) -> Vec<String> {
        let scripts = self.manifest.get("content_scripts");
        let scripts = scripts.and_then(Value::as_array).into_iter().flatten();
        let in_scripts = scripts.flat_map(|script| [script.get("js"), script.get("css")]);
        let in_background = self
            .manifest
            .get("background")
            .into_iter()
            .flat_map(|background| {
                [
                    background.get("service_worker"),
                    background.get("scripts"),
                    background.get("page"),
                ]
            });
        let values = in_scripts.chain(in_background).flatten();
        let files = values.flat_map(|value| match value {
            Value::String(file) => vec![file.clone()],
            value => read_strings(value).unwrap_or_default(),
        });
        files.collect()
    }

    fn read_list(&mut self, name: &str) -> Vec<String> {
        let Some(list) = self.manifest.get(name) else {
            return Vec::new();
        };
        read_strings(list).unwrap_or_else(|| {
            self.errors
                .push(format!("{name:?} must be a list of texts"));
            Vec::new()
        })
    }

    fn add_error_once(&mut self, error: String) {
        if !self.errors.contains(&error) {
            self.errors.push(error);
        }
    }
}

fn read_strings(list: &Value) -> Option<Vec<String>> {
    let texts = list.as_array()?.iter();
    texts.map(|text| text.as_str().map(Into::into)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decide(permissions: &[&str], manifest: Value) -> Result<Allowed, Vec<String>> {
        let mut whole = json!({ "manifest_version": 3, "name": "Test", "version": "1" });
        for (name, value) in manifest.as_object().unwrap() {
            whole[name] = value.clone();
        }
        let permissions: Vec<_> = permissions.iter().map(|name| name.to_string()).collect();
        decide_what_is_allowed(&whole.to_string(), &permissions, &BTreeMap::new())
    }

    fn only_error(permissions: &[&str], manifest: Value) -> String {
        let errors = decide(permissions, manifest).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        errors[0].clone()
    }

    const ALL: &[&str] = &["site:access:all"];

    #[test]
    fn a_mod_gets_exactly_the_sites_in_its_manifest() {
        let manifest = json!({
            "host_permissions": ["https://a.example/*"],
            "content_scripts": [
                { "matches": ["https://b.example/*", "*://c.example/*"], "js": ["x.js"] },
                { "matches": ["https://a.example/*"], "css": ["x.css"] },
            ],
        });
        let sites = [
            "https://a.example/*",
            "https://b.example/*",
            "https://c.example/*",
        ];
        let allowed = decide(&[], manifest.clone()).unwrap();
        assert_eq!(allowed.sites, sites);
        assert_eq!(allowed.files, ["x.js", "x.css"]);
        assert_eq!(allowed.warnings.len(), 1);
        assert!(allowed.warnings[0].contains("add \"http://c.example/*\""));
        let for_web_engine: Value = serde_json::from_str(&allowed.manifest).unwrap();
        let matches = &for_web_engine["content_scripts"][0]["matches"];
        assert_eq!(
            *matches,
            json!(["https://b.example/*", "https://c.example/*"])
        );

        // Every site is allowed, but it doesn't ask for that.
        let allowed = decide(ALL, manifest).unwrap();
        assert_eq!(allowed.sites, sites);
        assert!(allowed.warnings[1].contains("doesn't need"));
        assert!(decide(&[], json!({})).unwrap().sites.is_empty());
    }

    #[test]
    fn every_site_needs_a_permission_of_its_own() {
        for site in ["<all_urls>", "*://*/*", "*://*.com/*", "https://*.co.uk/*"] {
            for manifest in [
                json!({ "host_permissions": [site] }),
                json!({ "content_scripts": [{ "matches": [site], "js": ["x.js"] }] }),
            ] {
                let error = only_error(&[], manifest.clone());
                assert!(error.contains("site:access:all"), "{error}");
                let allowed = decide(ALL, manifest).unwrap();
                assert_eq!(allowed.sites.len(), 1);
                assert!(allowed.warnings.is_empty());
            }
        }
    }

    #[test]
    fn a_mod_with_commands_can_send_messages_to_the_browser() {
        let decide_with = |commands: &[(&str, &str)], manifest: Value| {
            let mut whole = json!({ "manifest_version": 3, "name": "Test", "version": "1" });
            for (name, value) in manifest.as_object().unwrap() {
                whole[name] = value.clone();
            }
            let commands = commands.iter().map(|(name, program)| (name.to_string(), program.to_string()));
            decide_what_is_allowed(&whole.to_string(), &[], &commands.collect())
        };
        let zed = [("openInZed", "zed"), ("touch", "/usr/bin/touch")];
        for manifest in [json!({}), json!({ "permissions": ["nativeMessaging", "storage"] })] {
            let allowed = decide_with(&zed, manifest).unwrap();
            assert!(allowed.permissions.contains(&"nativeMessaging".to_string()));
            assert_eq!(allowed.permissions.iter().filter(|it| *it == "nativeMessaging").count(), 1);
            assert!(allowed.manifest.contains("nativeMessaging"), "{}", allowed.manifest);
            assert_eq!(allowed.commands["openInZed"], "zed");
        }
        assert!(decide_with(&[], json!({})).unwrap().permissions.is_empty());
        for program in ["bin/zed", "", "./zed"] {
            let errors = decide_with(&[("open", program)], json!({})).unwrap_err();
            assert!(errors[0].contains("a whole path"), "{errors:?}");
        }
    }

    #[test]
    fn what_is_never_allowed_is_refused_by_name() {
        for (manifest, expected) in [
            (json!({ "permissions": ["cookies"] }), "cookies"),
            (
                json!({ "permissions": ["nativeMessaging"] }),
                "needs \"commandsOnThisMac\"",
            ),
            (json!({ "permissions": ["unheardOf"] }), "unheardOf"),
            (
                json!({ "permissions": ["https://a.example/*"] }),
                "host_permissions",
            ),
            (json!({ "permissions": "storage" }), "must be a list"),
            (
                json!({ "externally_connectable": {} }),
                "externally_connectable",
            ),
            (
                json!({ "host_permissions": ["file:///*"] }),
                "files on this Mac",
            ),
            (
                json!({ "content_scripts": [{ "js": ["x.js"] }] }),
                "matches",
            ),
            (json!({ "content_scripts": {} }), "must be a list"),
            (json!({ "manifest_version": 2 }), "must be 3"),
        ] {
            let error = only_error(ALL, manifest);
            assert!(error.contains(expected), "{error}");
        }
        assert!(only_error(&["site:read:all"], json!({})).contains("site:read:all"));
        let none = BTreeMap::new();
        assert!(decide_what_is_allowed("{", &[], &none).unwrap_err()[0].contains("line 1"));
        assert!(decide_what_is_allowed("[]", &[], &none).is_err());
    }

    #[test]
    fn blocking_needs_the_permission_for_every_site() {
        let rules = json!({ "rule_resources": [
            { "id": "ads", "enabled": true, "path": "ads.json" },
            { "id": "more", "enabled": false, "path": "/more.json" },
        ] });
        for permission in FOR_BLOCK_RULES {
            let manifest = json!({
                "permissions": [permission], "declarative_net_request": rules,
            });
            let error = only_error(&[], manifest.clone());
            assert!(error.contains("site:access:all"), "{error}");
            let allowed = decide(ALL, manifest).unwrap();
            assert_eq!(allowed.files, ["ads.json", "/more.json"]);
            assert_eq!(allowed.files_with_rules.len(), 2);
            assert!(allowed.can_block && allowed.sites.is_empty());
            assert!(allowed.warnings.is_empty(), "{:?}", allowed.warnings);
        }
        let without_permission = json!({ "declarative_net_request": rules });
        assert!(only_error(ALL, without_permission).contains("needs the permission"));
        let misspelled = json!({
            "permissions": ["declarativeNetRequest"],
            "declarative_net_request": { "rule_resources": [{ "file": "ads.json" }] },
        });
        assert!(only_error(ALL, misspelled).contains("rule_resources"));
    }

    #[test]
    fn what_is_not_there_yet_is_left_out_and_said() {
        let allowed = decide(
            &[],
            json!({
                "permissions": ["storage", "tabs", "activeTab", "fontSettings"],
                "optional_permissions": ["cookies"],
                "optional_host_permissions": ["<all_urls>"],
            }),
        );
        let allowed = allowed.unwrap();
        assert_eq!(allowed.permissions, ["storage"]);
        assert!(allowed.sites.is_empty());
        assert_eq!(allowed.warnings.len(), 5, "{:?}", allowed.warnings);
        for gone in ["tabs", "activeTab", "fontSettings", "cookies", "all_urls"] {
            assert!(!allowed.manifest.contains(gone), "{}", allowed.manifest);
        }
    }

    #[test]
    fn unusual_choices_are_allowed_but_said() {
        let manifest = json!({
            "content_scripts": [
                { "matches": ["https://a.example/*"], "js": ["x.js"], "world": "MAIN" },
            ],
            "web_accessible_resources": [],
        });
        let warnings = decide(&[], manifest).unwrap().warnings;
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("own world") && warnings[1].contains("find out"));
    }
}
