# Keep the docs for users' agents up to date

Users change their browser with an agent that only sees what we write to their setup folder. If that is wrong or missing, the agent fails. So whenever you change what a mod, JSON file or command can do, update these in the same change:

- `src/mod_finder/index_for_agents.md`: their `AGENTS.md`, which says what to read and edit
- `.claude/skills/change-mod-writing/SKILL.md`: the guide
- `types/` and `schemas/`: every function and every setting

Keep them short, with headings and lists instead of tables.

# Edit the templates

A new config is a copy of a template in `templates/`. The user opens them for editing with `./run.sh --config edit-templates`, a setup folder that links to each of them, and commits the result. When they ask for a change to a template:

- Read `edit-templates/settings.json` first. Its `"config"` says which one is open: `edit-vertical-tabs` is `templates/vertical-tabs/`. If it names none of the links, ask the user to choose the one called `edit-…` in Mods → Load Config.
- Edit the files in `templates/`, in the checkout that the browser was started from. This is the exception to making a worktree and committing: the user looks at the diff and commits.
- The window updates by itself. Then run `target/debug/Describe.app/Contents/MacOS/describe-browser check --config edit-templates`.
- Configs that were made before keep what they have. The browser never changes a user's config.
- A change to an app mod in `mods/` reaches every config with a link to it, and needs `run.sh` again. Ask whether it should be there, or only in a template, with the code in the place of its link.
- A template has a link to every app mod, and every line of the built-in `shortcuts.json`. If you add either, add it to every template.
- If a template gets or loses a mod, update `src/mod_finder/index_for_agents.md`.

For a new template, also add it to `TEMPLATES` in `src/mod_finder.rs`, and its link: `ln -s ../../templates/<template> edit-templates/configs/edit-<template>`.

# Example mods

`example-mods/<name>/` has a finished mod, or several that belong together, for users' agents to copy or learn from. The browser copies it to `reference/example-mods/`, and never runs it. `examples/` is something else: setups for tests.

For a new one:

- Lay it out like `example-mods/spotify-controls/`, with a short `README.md`: what to read it for, what is in it, how to add it, what to tell the user, its limits
- Leave out anything personal, such as a Client ID
- Add a line to "Examples of mods" in `src/mod_finder/index_for_agents.md`. It should also say for which similar requests to read it
- Test that it works when added as its README says, as `src/connect_boxes/tests_of_example_mods.rs` does

# Build with black boxes

The code is split into black boxes with clear inputs and outputs, mapped in [docs/architecture.html](docs/architecture.html). Read the map before changing `src/`.

**Inside a box**, change anything, as long as its inputs, outputs, failures and timing stay the same. Test it only through those.

**Between boxes**, review every change carefully. This is our main defence against spaghetti code.

- Prefer a change inside one box. Otherwise, make the smallest interface change that works.
- Never reach into another box. Improve its interface instead.
- Each fact has one owner.
- Update the map in the same change.

## A view draws from one snapshot

A data mod's answer and the browser's facts change at different moments, so a view that joins them shows a mix for a frame.

- Data mod + browser facts about the same things (same IDs): the data mod does the join, and the view only reads its result. `tab-organizer`'s `items` carries what lists draw of each tab.
- Two data mods about the same things: a sign that one fact has two owners. Merge them into one data mod; they can't join each other, and the view shouldn't.
- Unrelated things, such as tabs and downloads: join them in the view.

Never `stop_propagation()` in an `on_click` inside something draggable: it hides the release from everything around it. Stop both the press and the click on a wrapper, as `ListRow`'s end slot does (`src/styled_components_for_mods/list_row.rs`).

Tests usually check end states, so they miss a one-frame flash. To catch one, check after each step, as `a_pin_stays_in_its_place_at_every_step_while_it_closes_and_opens_again` does.

**Every feature needs a checklist step in `test-config/` and a test that does it**, besides unit tests. Try it with `./open-test-config.sh`.

If any interface changed, end your reply with a section called **"Black box interface changes"**: which boxes, what now crosses between them, and why.

When planning or implementing: think, did the user ask me to build this? did the user ask me to add this to the plan? if it seems off-topic the user shuold have a say in defining requirements and you should ask if the feature is really needed and then if it is, ask the user for reuqirements.

When implementing: make a worktree with a feature name outside of the repo in dev/worktrees. Always commit as you go in sensible intervals. Everything should be commited by the end.

**Only one agent at a time may run `tests/site_mods_in_webkit.rs`**, which a plain `cargo test` includes. Two runs delete each other's WebKit data, so tests fail at random although the code is fine. Check first with `pgrep -f site_mods_in_webkit`. `cargo test --bin describe-browser` is always safe.

**Open the real browser as rarely as possible in tests.** Opening and closing it is the slow part. Put as many checks as you can into one page, and into a browser that is already open. Open it again only to test starting itself, such as after a restart.

# Mod Philosphy
Mods are first class citizens. All functionality should go through mods where possible. This gives the user the most power to edit their browser however they want. Avoid hard coding anything in Rust, especially UI.

Every shortcut, from a key or a mouse button, goes through the shortcuts box (`src/shortcuts.rs`) and `shortcuts.json`. Never bind input anywhere else.
