# 22. Configs: plan

Written on 15 December 2026. Steps 1 to 3 are built. What the owner decided is [below](#decided). On 17 December 2026, [templates and app mods](#templates-and-app-mods) replaced part of it.

**The goal: a config is one complete, shareable folder that says how the browser looks and behaves.** People have several, and switch between them. Only the one in use runs.

**The setup folder** is still the whole `~/.config/change-browse/` folder, and it holds the configs. A config is never called a setup, and the setup folder never a config, even though `--config` keeps its name and picks a setup folder.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [Configs, chosen at the start](#step-1-configs-chosen-at-the-start-l) | L | **Done** |
| 2. [Switch by restarting](#step-2-switch-by-restarting-s) | S | **Done** |
| 3. [Explain old habits](#step-3-explain-old-habits-s) | S | **Done** |
| Later: [default-traditional, sharing](#later) | | Not planned in detail |

## Templates and app mods

**The rule: the app's code is ours to update, and a config is the user's. A mod runs only if it has a folder in `configs/<config>/mods/`.** Decided on 17 December 2026. It replaces everything below about `default-modern`, `default-traditional`, built-in mods that run by themselves, and the copy behind yours: decisions 1, 5, 11, 13 and 16, and the defaults in decision 12.

**A mod folder is one of these:**

- **The user's own code.**
- **A link to an app mod:** a `mod.json` with only `"use": "core/history"`, and an `AGENTS.md` and `CLAUDE.md` that say how to put the code there instead. The folder has the name of the app mod.

Either can have `"enabled": false` in its own `mod.json`, which turns it off in that config. The switches in Mods → Show All Mods… write that. Nothing of the mod runs, its panels and menu items are gone, and shortcuts for it do nothing. The list itself has no switch, because nobody could turn it on again there.

**Where each shipped mod is:**

- **App mods, linked:** `ublock-origin-lite`, `history`, `downloads`, `tab-organizer`, `find-in-page`, `installed-mods-list`. They are in `mods/`.
- **Code in the templates:** `vertical-tabs`, `search-box`, `horizontal-tabs`, `new-tab`, `tab-opener`, `downloads-list`, `history-page`.
- **Only in the tests and `test-config/`:** `address-bar`, and the old `vertical-tabs`, `search-box`, `tab-opener` and `downloads-list`.

**Templates** are whole configs in `templates/`: `vertical-tabs` and `horizontal-tabs`. Each has its code, its links, and every shortcut.

- The browser copies one to make a config, and never changes a config after that.
- If `settings.json` names no config that can be used, `horizontal-tabs` runs from the app, with an error that says so.
- `reference/templates/`, `reference/app-mods/` and `reference/app-mod-links/` are for reading and copying. They replace `reference/configs/` and `reference/built-in-mods/`.

**The menu Mods** has, below the items of the config: Load Config, with only the user's configs; Create New Config from Template…, which asks for one, copies it to `configs/my-config-2/` or the next free name, and restarts; Restart Browser; and Restart in Safe Mode (`--safe-mode`), which runs `horizontal-tabs` from the app. In Safe Mode, the last one is Restart With Your Config.

**Names are a contract.** The app mod `downloads` opens `downloads-list`, and the component library calls `tab-opener`. Both are the user's code. If one is missing, the caller says so in `check` and carries on.

**The built-in `shortcuts.json`** has only keys of the browser and of app mods. A line is skipped if the config has no folder for its mod.

**A config needs a `layout.json`.** Without one, that is an error, and only the page shows.

**Configs from before this** have no links, so `history` and the others don't run in them. Nothing moves them: make a new one from a template.

## The setup folder afterwards

```
~/.config/change-browse/            the setup folder; the agent is opened here
  AGENTS.md, SKILL.md, CLAUDE.md    written by the browser, as now
  reference/                        written by the browser at every start, never edited
    templates/                      a copy of each template, to copy from
    app-mods/, app-mod-links/       the code of each app mod, and a link to it
  jsconfig.json                     written by the browser, for the config in use
  settings.json                     personal: "config", and siteMods.neverOn
  configs/                          only the user's own configs
    my-config/
      config.json                   name, description, theme (light and dark)
      layout.json
      shortcuts.json
      themes/
      mods/                         every mod that runs: its code, or a link to an app mod
```

```json
{ "$schema": "./reference/schemas/settings.schema.json", "config": "my-config", "siteMods": { "neverOn": ["mybank.com"] } }
```

```json
{ "$schema": "../../reference/schemas/config.schema.json", "name": "My config", "description": "Tabs on the left.", "theme": { "dark": "my-dark" } }
```

`config` is the name of a folder in `configs/`.

## Decided

By the owner, before this plan:

1. **A mod is found in two places, in this order:** the config's `mods/`, then the built-in mods in the app. No `mods/` at the top any more. A built-in mod is never copied into a config unless the config changes it.
2. **Any kind of mod can be in a config.** One that isn't built in is copied into each config that wants it.
3. **Saved data stays in one place, one database per mod name,** outside the configs. Tabs, history and logins stay when you switch.
4. **Only the config in use runs:** its mods, layout, shortcuts, theme and site mods.
5. **default-modern and default-traditional can't be edited, and aren't in `configs/`.** They run from the app. A copy of each is in `reference/configs/`, which the browser writes again at every start. Going back to the default is the reset, and the user's config stays. The owner decided this on 15 December 2026, so that an edit can never seem to work and then vanish at the next start. default-modern is made from the trial setup `test-after-changes`, with its edited `tab-opener`. Its layout is a placeholder until the real one is designed. Its History page needs `mod://` tabs, which are built on the branch `mods-in-tabs` and not merged yet. Nothing in this plan waits for that.
6. **`settings.json` keeps what is personal.** The theme moves to `config.json`.
7. **Nothing moves old setups.** There are no users yet. Files at the top of a setup folder, such as `layout.json` and `mods/`, are no longer read, and step 3 makes `check` say so.
8. **Downloads, and how mods talk to each other, don't change.**
9. **The kinds of mod are view, data and site mods.** Not "panels".
10. **The name is "config".** The owner chose it on 15 December 2026.
11. **A config can't leave out a built-in mod.** It can only replace one with its own copy. Turning mods on and off may come later. Decided on 15 December 2026.
12. **A menu lists the configs: Mods → Load Config.** The user's own come first, with a tick at the one in use. The defaults are below a line. Choosing one names it in `settings.json` and restarts. A default opens as it ships, not as a copy, so that looking at one makes no new configs. Decided on 15 December 2026, after the steps below were built. It replaces "Restart to Use <config>", which they describe.
13. **The general changes to default-modern's `tab-opener` go into the built-in one**: showing a `mod://` tab that is open already, and the query `kindOfTypedText`. The rest stays in default-modern.
14. **`check` checks only the config in use.** Decided on 15 December 2026.
15. **Switching restarts the browser.** Nothing switches while it is open, because whatever the old config left running would be hard to find and to test. Decided on 15 December 2026.
16. **A new user gets a config of their own, `configs/my-config/`, the first time the browser opens.** It is a copy of default-modern, and `settings.json` names it, so the first change needs no restart. Until someone changes it, the browser copies the default again when a new version has another one. `configs/.my-config-as-written` is how it knows. In future, a selector before the browser opens lets them pick default-modern or default-traditional. Decided on 15 December 2026, after the steps below were built.

## Where each thing is found

| What | First | Then |
|---|---|---|
| A mod | `configs/<in use>/mods/<name>/` | Nowhere. If that is a link, `mods/<name>/` in the app |
| `layout.json` | The config's | Nowhere |
| `shortcuts.json` | The config's, for the keys it has | The built-in one, for every other key |
| A theme | The config's `themes/` | The built-in `default-light` and `default-dark` |
| Which themes | `theme` in `config.json` | `default-light` and `default-dark` |
| Which config, `neverOn` | `settings.json` | The template `horizontal-tabs`, no sites |

## Saved data

**Checked against the code: nothing in storage changes.**

- `src/storage.rs` finds a mod's database by its name alone (`find_mod_folder`, and `mods/<GUID>/data.db` around line 488). It never sees a folder of the mod. So `history` in two configs has different code and the same database.
- The data folder is chosen from the path of the setup folder (`choose_data_folder` in `src/mod_finder.rs`), not of the config. Every config of one setup folder shares `core.db` (tabs, icons) and WebKit's data (logins, cookies).
- A site mod's own WebKit data is under `id_of_mod(name)`, so it is shared by name too.
- **A trial setup (`--config`) still has data of its own**, as today.

What a data mod saves must stay readable by its namesakes in other configs. **No formal contract, and the browser checks nothing.** The owner decided on 15 December 2026 that the guide for agents is enough. It says:

1. Saved data starts in the format of the built-in mod. Every config can expect those fields.
2. Items may have fields that another config's copy added, such as a `colour` on a bookmark. Code must not break on fields it doesn't know.
3. Keep fields you don't know: save `{ ...item, title }`, never a new object. Saving replaces the whole item, so leaving one out erases it for the other config.
4. Never rename a built-in field, or change what it means.

If agents get rule 3 wrong in practice, storage could later keep unknown fields itself. Nothing needs that now.

## Switching

**You switch in Mods → Load Config, which changes `config` in `settings.json` and restarts.** An agent changes `config` itself, and then you restart. Every start reads one config from scratch, so nothing of the old one is left running.

- **The browser notices the change.** It already watches `settings.json` for `neverOn`. When the file changes, it reads `config` and compares it with the config it started with. Only if they differ does anything happen.
- **A notice above the page:** "Config switch detected: looks like you switched to Custom. To use it, choose Mods → Restart Browser." It goes away if `config` is set back.
- **The menu Mods → Load Config** is always there. If `settings.json` has a mistake, a dialog says so, and nothing is changed or restarted. It uses the restart code that "Restart Without Your Mods" uses (`src/restart.rs`).
- **Running downloads:** before restarting, a macOS dialog says how many will stop, and asks.
- **Tabs come back after the restart,** as after any restart.
- **The agent can't restart the browser.** After it sets `config`, it asks the user to choose Mods → Restart Browser, which is always there. The notice says the same. A new user's first change needs none, because they [have a config of their own](#decided) from the start. Edits to the config in use load as they do today. There is no command for agents to restart, because it could close the browser while the user is typing.

## When something is wrong

| Case | At the start | While open |
|---|---|---|
| No `config` in `settings.json` | The template `horizontal-tabs`, and an error | That error, and no notice to restart |
| `config` names no folder, or isn't a folder name | The same, and an error: "There is no `configs/foo`. There are: …" | That error, and no notice |
| `settings.json` isn't JSON | The same, and an error | That error, and no notice. Site mods keep their `neverOn`, as today |
| No `layout.json`, or one with a mistake | Only the page, and an error | The last one that worked stays, and an error |
| No `config.json`, or no `name` | Fine. The folder's name is used | |
| `config.json` isn't JSON, or has a wrong `theme` | The config runs. The theme is chosen as for a wrong theme today | |
| A wrong layout, mod or shortcut | As today | As today |
| `theme` still in `settings.json` | A warning: it is in `config.json` now | |

**Mods → Restart in Safe Mode** (`--safe-mode`) runs the template `horizontal-tabs` from the app, and ignores `settings.json` and the user's configs. Nothing is moved or written into configs.

**A new user** (no `settings.json`, and no configs) gets `configs/my-config/`, a copy of default-modern, and a `settings.json` that names it. See [decision 16](#decided). If that can't be written, default-modern runs, with an error.

## The shipped defaults

**The app's `Resources/` folder is arranged like the repository**, as tests rely on today:

```
Resources/  mods/  configs/default-modern/  shortcuts.json  themes/  typescript/  licenses/
```

- **In the repository**, `layout.json` moves into `configs/default-modern/`, with the layout, `shortcuts.json` and the mods `vertical-tabs`, `search-box`, `downloads-list`, `tab-opener` and `history-page` of `test-after-changes`, and a `config.json`. `run.sh` copies `configs/` instead of `layout.json`.
- **When it is in use, the browser runs the app's copy.** Nothing of it is in `configs/`, so there is nothing there for an agent to edit by mistake.
- **At every start**, the finder writes `reference/configs/default-modern/` with the rest of `reference/`, so that an agent can read it and copy it. The browser never runs that copy. An edit there does nothing, and step 3 makes `check` say so at once.

### `reference/`

- `reference/built-in-mods/`: as now. Each `mod.json` gets the `$schema` path that is right in `configs/<name>/mods/<mod>/`, so a copy works as it is.
- `reference/configs/`: new. A copy of each default config, to read and to copy into `configs/`. Its `$schema` paths are those that are right after copying, so a copy works as it is.
- `reference/defaults/`: keeps `shortcuts.json` and `themes/`. `layout.json` goes, because `reference/configs/default-modern/layout.json` is the default.
- `reference/schemas/`: adds `config.schema.json`.
- The finder no longer puts a `layout.json` at the top (`put_shipped_layout_in_your_folder` goes).

## The copy behind yours

Today, when your copy freezes too often, `find_shipped_copy_behind_yours` gives live reload the shipped copy, until you save yours. **Afterwards it means: the config's copy, else the built-in one.**

- Renamed `find_built_in_copy_behind_the_configs`. It returns a copy only if both exist.
- A mod that is only in the config stays stopped, as today.
- default-modern's own `tab-opener` falls back to the built-in one too. The message says "the copy in default-modern", not "your copy".
- `is_in_your_folder` means: in the config in use, and not run from the app. Decisions of those mods count first, as today.

## Live reload

- At the start, before anything is read: choose the config.
- It looks at the config in use instead of the top of the setup folder: its `layout.json`, `shortcuts.json`, `themes/`, `config.json` and every mod.
- `settings.json` gets stamps of its own. A change reads `neverOn` again and asks the finder which config it names. If that differs from the one in use, it [offers a restart](#switching).

## Commands for agents

- **`config-problems`, `check` and `shot`** ask the open browser, so they are about the config in use. The report begins with it: `Config in use: My config (configs/my-config)`.
- **`check`** checks the types of the config in use, because `jsconfig.json` includes only `configs/<in use>/mods`. Other configs aren't checked. The report says so.
- Nothing changes in `src/commands_for_agents.rs`.

## Paths one folder deeper

| File | Path |
|---|---|
| `jsconfig.json` | Stays at the top. `include` has `reference/api` and `configs/<in use>/mods`. `paths` doesn't change |
| `actions.d.ts`, `data-mods.d.ts` | Point to `../../configs/<in use>/mods/<mod>/main.js`, or to `../built-in-mods/…`. For default-modern, to `../configs/default-modern/mods/…`, the copy in `reference/`, because the app's copy isn't in the setup folder |
| `config.json`, `layout.json`, `shortcuts.json`, themes | `"$schema": "../../reference/schemas/<file>.schema.json"` |
| A mod's `mod.json` | `"$schema": "../../../../reference/schemas/mod.schema.json"` |

Copying a config keeps every path right, because all configs are at the same depth.

## Docs for agents

- **`src/mod_finder/index_for_agents.md`:** a first section, "Configs": `settings.json` names the config in use, and every edit goes in `configs/<that>/`. While a default is in use, never edit anything in `reference/`: copy the default with `cp -R reference/configs/default-modern configs/custom`, set `"config": "custom"`, and edit there. Do it at the first change, without asking. If `configs/custom/` exists already, ask whether to use it or start a new one, such as `custom-2`. Going back to the default is how to undo everything. Every "Edit:" line gets the config's path. `settings.json` now says which config, and `config.json` which theme. The list of built-in mods adds those of default-modern.
- **`.claude/skills/change-mod-writing/SKILL.md`:** step 2 copies into `configs/<in use>/mods/`. New short section "Configs": what is shared (data, by mod name) and what isn't. The four rules of [saved data](#saved-data), with an example of keeping unknown fields. Give a new data mod a name of its own. "Remove something" no longer says that the browser writes a new `layout.json`. "Commands" says that `check` names the config and checks only that one.
- **`schemas/`:** new `config.schema.json` (`name`, `description`, `theme`). `settings.schema.json` loses `theme` and gets `config`. `mod.schema.json` and `theme.schema.json` say `configs/<name>/…`. Examples use the deeper `$schema` paths. The test that compares schemas with the code covers the new one.
- **`types/core-theme.d.ts`:** "the two themes in `config.json`".

## The boxes

| Box | Change |
|---|---|
| **Mod finder** | Owns which config is in use. New: `choose_config_from_settings()` at the start, which returns the config (name, folder, problems), and `read_config_named_in_settings()` later, which only says which config `settings.json` names now. Every clone sees the same config, so the actions box needs no change. "Your folder" becomes the config's folder. `ThemeFiles.settings` becomes `ThemeFiles.config`. Warns about unknown keys in `settings.json`, instead of the theme box. Writes default-modern. `find_built_in_copy_behind_the_configs` |
| **Live reload** | As [above](#live-reload). Reports the config to the problem list, and tells the menu bar when `settings.json` names another one |
| **Menu bar** | Shows "Restart to Use <config>" while a change is waiting. Asks before stopping running downloads, which it learns from the downloads box |
| **Theme** | `choose_themes` reads `theme` from `config.json`, and no longer reads `settings.json` |
| **Problem list** | One more `About`: the config. The report starts with it. The notice to restart uses `set_notice`, which exists |
| **Site mods** | No change. It still reads `neverOn` from `settings.json`, and ignores `config` |
| **Storage, data mods, actions, layout, shortcuts, mod runtime, commands** | No interface change |

**The map ([architecture.html](architecture.html)) afterwards:** the mod finder's job is "finds the config in use, and in it mods, themes, `layout.json` and `shortcuts.json`, then the built-in ones". Its "Two folders" becomes three: the setup folder, the config in use and the app's folder. Live reload's inputs add "`settings.json` names another config". The theme reads `config.json`. Storage says that data is by mod name, shared by every config. A new story, "You switch configs", follows "You save a theme".

## Easy to get wrong

- **The tests write to `setup/layout.json`, `setup/mods/…` and the like in 154 places, in 12 files.** Give the test setup a config of its own and a helper that writes into it.
- **Agents still write `mods/` at the top**, from habit or an old guide. Step 3 warns.
- **An edit to `reference/configs/default-modern/` does nothing.** That is on purpose, so `check` must say why at once, before the user thinks it worked.
- **Mods with the same name share data** in every config. A config that changes what `tab-organizer` saves can break the others. The [rules in the guide](#saved-data) prevent it.
- **The defaults must never be written into `configs/`.** Writing `reference/` deletes and rewrites only that folder, as today.
- **`$schema` in the repository's own `mods/`** stays as it is. Only the copy in `reference/built-in-mods/` gets the deeper path.

## Steps

Each leaves a working browser, and updates the docs for agents and the map in the same change. No step needs real WebKit. `tests/site_mods_in_webkit.rs` only gets its path to `test-config/` corrected, and runs once, by one agent.

**`test-config/` becomes a setup folder with configs:** `settings.json` says `"config": "checklist"`, and `configs/checklist/` has today's `layout.json`, `shortcuts.json` and `mods/`. `open-test-config.sh` doesn't change. `open_test_config()` copies `settings.json` and `configs/checklist/`.

### Step 1: configs, chosen at the start (L)

Everything above except the notice and menu item to restart, and the warnings of step 3. Includes default-modern in the app, `run.sh`, the schemas and the docs. A change of `config` while open only makes `check` say "used at the next start".

| Checklist step | You see |
|---|---|
| `the_config_in_use_is_named` | `change-browse config-problems --config test-config` begins with "Config in use: Checklist" |
| `choose_themes_in_the_config` | Replaces `choose_themes_in_the_settings`. Set `theme.light` to `default-dark` in `configs/checklist/config.json`: the panels are dark |
| `a_config_uses_the_built_in_mods` | `configs/checklist/` has no `vertical-tabs`, and the list of tabs is there |
| `a_missing_config_is_explained` | Set `config` to `nowhere`, quit and open again: default-modern, and `check` lists the configs there are |

### Step 2: switch by restarting (S)

The notice, the menu item and the question about downloads, as in [switching](#switching). `test-config/configs/checklist-other/` is another small config to switch to.

| Checklist step | You see |
|---|---|
| `choosing_another_config_offers_a_restart` | Set `config` to `checklist-other`: the notice and Mods → Restart to Use Checklist Other appear. Set it back: both go |
| `restart_into_another_config` | Choose that menu item: the browser opens again with `checklist-other`, and the tabs are back |
| `a_restart_asks_about_downloads` | Start a slow download from the checklist, then choose the menu item: the dialog says that 1 download will stop |
| `a_missing_config_is_not_offered` | Set `config` to `nowhere`: an error, and no menu item |

The tests check the notice, the menu item and the dialog with the fake web engine. They don't restart: `src/restart.rs` has its own test.

### Step 3: explain old habits (S)

| Checklist step | You see |
|---|---|
| `files_at_the_top_are_explained` | Make `test-config/mods/x/`: `check` warns that `mods/` at the top isn't used, and names `configs/checklist/mods/` |
| `edits_to_a_default_config_are_explained` | Change `reference/configs/default-modern/layout.json`: `check` says that it never runs, and how to copy it into `configs/` |

## Later

Not planned here:

- **default-traditional**, Chrome-like, with tabs on top. It is in the repository, in `configs/default-traditional/`, with its mods `horizontal-tabs` and `new-tab`, but the browser doesn't offer it yet. Once it is in `DEFAULT_CONFIGS` in `src/mod_finder.rs`, the finder writes it like default-modern. Then `src/mod_finder/index_for_agents.md` must list it and its mods. Until then, open it with `./run.sh --config edit-defaults`.
- **The choice between the two defaults** at the first launch.
- **Sharing configs on GitHub**, with a warning before using someone else's, and that the same mod name means the same data.

## Open questions

None. Everything above is decided.
