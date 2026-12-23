# Keep the docs for users' agents up to date

Users change their browser with an agent that only sees what we write to their setup folder. If that is wrong or missing, the agent fails. So whenever you change what a mod, JSON file or command can do, update these in the same change:

- `src/mod_finder/index_for_agents.md`: their `AGENTS.md`, which says what to read and edit
- `.claude/skills/change-mod-writing/SKILL.md`: the guide
- `types/` and `schemas/`: every function and every setting

Keep them short, with headings and lists instead of tables.

# Build with black boxes

The code is split into black boxes with clear inputs and outputs, mapped in [docs/architecture.html](docs/architecture.html). Read the map before changing `src/`.

**Inside a box**, change anything, as long as its inputs, outputs, failures and timing stay the same. Test it only through those.

**Between boxes**, review every change carefully. This is our main defence against spaghetti code.

- Prefer a change inside one box. Otherwise, make the smallest interface change that works.
- Never reach into another box. Improve its interface instead.
- Each fact has one owner.
- Update the map in the same change.

**Every feature needs a checklist step in `test-config/` and a test that does it**, besides unit tests. Try it with `./open-test-config.sh`.

If any interface changed, end your reply with a section called **"Black box interface changes"**: which boxes, what now crosses between them, and why.

When planning or implementing: think, did the user ask me to build this? did the user ask me to add this to the plan? if it seems off-topic the user shuold have a say in defining requirements and you should ask if the feature is really needed and then if it is, ask the user for reuqirements.

When implementing: make a worktree with a feature name outside of the repo in dev/worktrees. Always commit as you go in sensible intervals. Everything should be commited by the end.

**Only one agent at a time may run `tests/site_mods_in_webkit.rs`**, which a plain `cargo test` includes. Two runs delete each other's WebKit data, so tests fail at random although the code is fine. Check first with `pgrep -f site_mods_in_webkit`. `cargo test --bin change-browse` is always safe.

**Open the real browser as rarely as possible in tests.** Opening and closing it is the slow part. Put as many checks as you can into one page, and into a browser that is already open. Open it again only to test starting itself, such as after a restart.
