//! Runs mods with gpui-shell, and turns what they describe into views. It knows
//! nothing about tabs: the functions that mods can call are handed to it.

mod messages_from_mods;

pub use messages_from_mods::print_messages_from_mods;

use crate::mod_finder::{FoundMod, ModFailure};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Render, SharedString, WeakEntity, Window, div,
    prelude::*, px, rgb,
};
use gpui_shell::{
    HostModule, ScriptView, ShellRuntime,
    plugin::MANIFEST_FILE,
    policy::{self, Policy},
};
use std::{
    cell::{Cell, RefCell},
    panic::Location,
    path::PathBuf,
    rc::Rc,
};

/// What mods can import besides gpui-shell's own modules.
pub struct CoreApi {
    /// What `core` in a `mod.json` must be.
    pub version: &'static str,
    /// Called for each mod, so that every mod has functions of its own.
    pub make_modules_for: Box<dyn Fn(CallingMod) -> Vec<HostModule>>,
}

/// The mod that a set of core functions belongs to.
#[derive(Clone)]
pub struct CallingMod {
    pub id: Rc<str>,
    is_drawing: Rc<Cell<bool>>,
}

impl CallingMod {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            is_drawing: Rc::default(),
        }
    }

    /// Whether the mod is describing itself, and so mustn't change anything.
    pub fn is_drawing(&self) -> bool {
        self.is_drawing.get()
    }

    /// Runs `draw` with [`Self::is_drawing`] true.
    pub fn while_drawing<Output>(&self, draw: impl FnOnce() -> Output) -> Output {
        /// Puts the old answer back, even after a panic.
        struct PutBack<'a>(&'a Cell<bool>, bool);
        impl Drop for PutBack<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let _put_back = PutBack(&self.is_drawing, self.is_drawing.replace(true));
        draw()
    }
}

type ReportFailure = Rc<dyn Fn(&ModFailure)>;

pub struct ModRuntime {
    shell_runtime: Rc<ShellRuntime>,
    core_api: CoreApi,
    report_failure: ReportFailure,
    running_mods: RefCell<Vec<WeakEntity<ScriptView>>>,
}

impl ModRuntime {
    /// `report_failure` hears about every failure, once. The mod's view shows
    /// them too.
    pub fn new(
        core_api: CoreApi,
        report_failure: impl Fn(&ModFailure) + 'static,
        cx: &mut App,
    ) -> Result<Self> {
        let shell_runtime = ShellRuntime::new(cx)?;
        // Otherwise it would write types into every mod's own folder.
        shell_runtime.set_editor_files(false);
        Ok(Self {
            shell_runtime,
            core_api,
            report_failure: Rc::new(report_failure),
            running_mods: RefCell::default(),
        })
    }

    /// Runs the first copy of a mod that loads. The view shows the mod, along
    /// with whatever went wrong, so there is always something to place.
    pub fn start_mod(
        &self,
        copies: Vec<Result<FoundMod, ModFailure>>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let mut load_failures = Vec::new();
        let mut running_mod = None;
        for copy in copies {
            match copy.and_then(|found_mod| self.load_mod(found_mod, window, cx)) {
                Ok(loaded_mod) => {
                    running_mod = Some(loaded_mod);
                    break;
                }
                Err(failure) => {
                    (self.report_failure)(&failure);
                    load_failures.push(failure);
                }
            }
        }
        if let Some(running_mod) = &running_mod {
            let script_view = running_mod.script_view.downgrade();
            self.running_mods.borrow_mut().push(script_view);
        }
        cx.new(|_| ModPlace {
            running_mod,
            load_failures,
            draw_failure: None,
            report_failure: self.report_failure.clone(),
        })
        .into()
    }

    /// Makes every mod describe itself again in the next frame. Calling this
    /// many times before then costs no more than calling it once.
    pub fn redraw_every_mod(&self, cx: &mut App) {
        self.running_mods.borrow_mut().retain(|script_view| {
            script_view
                .update(cx, |script_view, cx| script_view.refresh(cx))
                .is_ok()
        });
    }

    /// TypeScript declarations for everything a mod can import.
    pub fn type_declarations(&self) -> Result<String> {
        self.with_policy_for(CallingMod::new("types"), || {
            Ok(self.shell_runtime.type_declarations())
        })
    }

    fn load_mod(
        &self,
        found_mod: FoundMod,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RunningMod, ModFailure> {
        let calling_mod = CallingMod::new(&found_mod.id);
        let loaded = self.load_script_view(&found_mod, calling_mod.clone(), window, cx);
        match loaded {
            Ok(script_view) => Ok(RunningMod {
                calling_mod,
                folder: found_mod.folder,
                script_view,
            }),
            // Some of gpui-shell's errors don't say which file they are about.
            Err(error) => Err(ModFailure {
                mod_id: found_mod.id,
                message: format!(
                    "could not load {}: {error:#}",
                    found_mod.folder.join(found_mod.entry_file).display()
                ),
            }),
        }
    }

    fn load_script_view(
        &self,
        found_mod: &FoundMod,
        calling_mod: CallingMod,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<ScriptView>> {
        ensure!(
            found_mod.core_version == self.core_api.version,
            "it needs version {} of the core API, but this is version {}",
            found_mod.core_version,
            self.core_api.version
        );
        // gpui-shell would download whatever this file asks for.
        if found_mod.folder.join(MANIFEST_FILE).exists() {
            bail!("{MANIFEST_FILE} is not supported; a mod can only use its own files");
        }
        self.with_policy_for(calling_mod, || {
            let application = self
                .shell_runtime
                .load_application(&found_mod.folder, &found_mod.entry_file)?;
            self.shell_runtime
                .mount_application(&application, window, cx)
        })
    }

    /// Loading uses gpui-shell's default policy, and a view keeps the one it was
    /// loaded with. So this makes one mod's policy the default for a moment. It
    /// allows no files, network or programs, only the core functions.
    fn with_policy_for<Output>(
        &self,
        calling_mod: CallingMod,
        act: impl FnOnce() -> Result<Output>,
    ) -> Result<Output> {
        /// Goes back to a default that allows nothing, also after a failure.
        struct PutBack;
        impl Drop for PutBack {
            fn drop(&mut self) {
                policy::set_default(Policy::new());
            }
        }
        let mut mod_policy = Policy::new().with_application(&calling_mod.id);
        for module in (self.core_api.make_modules_for)(calling_mod) {
            mod_policy = mod_policy
                .with_host_module(module)
                .context("the core API is wrong")?;
        }
        let _put_back = PutBack;
        policy::set_default(mod_policy);
        act()
    }
}

struct RunningMod {
    calling_mod: CallingMod,
    folder: PathBuf,
    script_view: Entity<ScriptView>,
}

/// The view given to the window: a mod, under anything that went wrong.
struct ModPlace {
    /// `None` if no copy of the mod could be loaded.
    running_mod: Option<RunningMod>,
    load_failures: Vec<ModFailure>,
    draw_failure: Option<ModFailure>,
    report_failure: ReportFailure,
}

impl ModPlace {
    /// gpui-shell shows an error from `render()` itself, but doesn't say which
    /// mod it came from.
    fn update_draw_failure(&mut self, cx: &mut Context<Self>) {
        let Some(running_mod) = &self.running_mod else {
            return;
        };
        let build_error = running_mod.script_view.read(cx).build_error();
        let draw_failure = build_error.map(|error| ModFailure {
            mod_id: running_mod.calling_mod.id.to_string(),
            message: format!("could not draw: {error}"),
        });
        if self.draw_failure != draw_failure {
            if let Some(failure) = &draw_failure {
                (self.report_failure)(failure);
            }
            self.draw_failure = draw_failure;
            cx.notify();
        }
    }
}

impl Render for ModPlace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut messages: Vec<String> = self
            .load_failures
            .iter()
            .chain(&self.draw_failure)
            .map(ModFailure::to_string)
            .collect();
        if let (Some(running_mod), false) = (&self.running_mod, self.load_failures.is_empty()) {
            let folder = running_mod.folder.display();
            messages.push(format!("Using the copy in {folder} instead."));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(!messages.is_empty(), |place| {
                place.child(render_failure_messages(messages.join("\n\n")))
            })
            .children(self.running_mod.as_ref().map(|running_mod| {
                // If it has never drawn, gpui-shell shows a large message of its
                // own, which would cover ours in a small place. It must still be
                // laid out, because that is how it tries again.
                let has_drawn = running_mod.script_view.read(cx).snapshot().is_some();
                let shows_only_an_error = self.draw_failure.is_some() && !has_drawn;
                div()
                    .debug_selector(|| "mod-contents".into())
                    .overflow_hidden()
                    .map(|contents| match shows_only_an_error {
                        true => contents.flex_none().h_0(),
                        false => contents.flex_1().min_h_0(),
                    })
                    .child(MarkedAsDrawing {
                        calling_mod: running_mod.calling_mod.clone(),
                        script_view: running_mod.script_view.clone().into_any_element(),
                        place: cx.weak_entity(),
                    })
            }))
    }
}

fn render_failure_messages(text: String) -> impl IntoElement {
    div()
        .id("mod-failures")
        .debug_selector(|| "mod-failures".into())
        .flex_none()
        .max_h(px(240.))
        .overflow_y_scroll()
        .p_2()
        .text_xs()
        .text_color(rgb(0x991b1b))
        .bg(rgb(0xfee2e2))
        .child(SharedString::from(text))
}

/// Draws a mod's view, and lets its core functions know meanwhile that it is
/// drawing. gpui-shell keeps that to itself.
struct MarkedAsDrawing {
    calling_mod: CallingMod,
    script_view: AnyElement,
    place: WeakEntity<ModPlace>,
}

impl Element for MarkedAsDrawing {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    /// This is where `render()` runs.
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let script_view = &mut self.script_view;
        let layout = self
            .calling_mod
            .while_drawing(|| script_view.request_layout(window, cx));
        // GPUI ignores requests to redraw while it is drawing.
        let place = self.place.clone();
        cx.defer(move |cx| {
            place.update(cx, ModPlace::update_draw_failure).ok();
        });
        (layout, ())
    }

    /// Rows of long lists are described here.
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let script_view = &mut self.script_view;
        self.calling_mod
            .while_drawing(|| script_view.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.script_view.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use gpui_shell::{HostError, HostValue};

    /// Runs mods that can import `note` and `change` from `core/test`.
    struct Setup {
        folder: TemporaryFolder,
        runtime: Rc<ModRuntime>,
        /// What mods passed to `note`, after their ID.
        notes: Rc<RefCell<Vec<String>>>,
        failures: Rc<RefCell<Vec<ModFailure>>>,
    }

    impl Setup {
        fn new(cx: &mut TestAppContext) -> Self {
            let notes = Rc::new(RefCell::new(Vec::new()));
            let failures = Rc::new(RefCell::new(Vec::new()));
            let core_api = CoreApi {
                version: "1",
                make_modules_for: Box::new({
                    let notes = notes.clone();
                    move |calling_mod| {
                        let notes = notes.clone();
                        let caller = calling_mod.clone();
                        let module = HostModule::new("core/test")
                            .function("note", move |arguments| {
                                let note = format!("{} {}", caller.id, arguments.string(0)?);
                                notes.borrow_mut().push(note);
                                Ok(HostValue::Null)
                            })
                            .function("change", move |_| match calling_mod.is_drawing() {
                                true => Err(HostError::new("not while drawing")),
                                false => Ok(HostValue::Null),
                            })
                            .declarations(
                                "export function note(text: string): void;\n\
                                 export function change(): void;",
                            );
                        vec![module]
                    }
                }),
            };
            let heard = failures.clone();
            let report_failure =
                move |failure: &ModFailure| heard.borrow_mut().push(failure.clone());
            let runtime = cx.update(|cx| {
                gpui_shell::init(cx);
                Rc::new(ModRuntime::new(core_api, report_failure, cx).unwrap())
            });
            Self {
                folder: TemporaryFolder::new(),
                runtime,
                notes,
                failures,
            }
        }

        /// Writes a mod that draws one large area, which can be clicked.
        fn write_mod(&self, folder: &str, render: &str, on_click: &str) -> FoundMod {
            self.write_mod_file(
                folder,
                &format!(
                    r#"import {{ View, div }} from "gpui-kit";
import {{ note, change }} from "core/test";
export default class TestMod extends View {{
  render(cx) {{
    {render}
    return div().id("area").size_full().on_click(() => {{ {on_click} }});
  }}
}}"#
                ),
            )
        }

        fn write_mod_file(&self, folder: &str, code: &str) -> FoundMod {
            self.folder.write(&format!("{folder}/main.js"), code);
            FoundMod {
                id: "test-mod".into(),
                folder: self.folder.path().join(folder),
                entry_file: "main.js".into(),
                core_version: "1".into(),
            }
        }

        /// Opens a window filled by the first of these that works.
        fn start<'a>(
            &self,
            copies: Vec<Result<FoundMod, ModFailure>>,
            cx: &'a mut TestAppContext,
        ) -> &'a mut VisualTestContext {
            let runtime = self.runtime.clone();
            let (_, cx) = cx.add_window_view(move |window, cx| TestWindow {
                mod_view: runtime.start_mod(copies, window, cx),
            });
            cx
        }

        fn take_notes(&self) -> Vec<String> {
            self.notes.take()
        }

        fn only_failure(&self) -> String {
            let failures = self.failures.borrow();
            assert_eq!(failures.len(), 1, "{failures:?}");
            assert_eq!(failures[0].mod_id, "test-mod");
            failures[0].message.clone()
        }
    }

    struct TestWindow {
        mod_view: AnyView,
    }

    impl Render for TestWindow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.mod_view.clone())
        }
    }

    fn click(cx: &mut VisualTestContext) {
        cx.simulate_click(point(px(300.), px(500.)), Modifiers::default());
    }

    #[gpui::test]
    fn many_changes_run_render_once_and_drawing_again_does_not(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", r#"note("drew");"#, "");
        let cx = setup.start(vec![Ok(found_mod)], cx);
        assert_eq!(setup.take_notes(), ["test-mod drew"]);

        cx.update(|_, cx| {
            for _ in 0..100 {
                setup.runtime.redraw_every_mod(cx);
            }
        });
        assert_eq!(setup.take_notes(), ["test-mod drew"]);

        cx.update(|window, _| window.refresh());
        assert!(setup.take_notes().is_empty());
    }

    #[gpui::test]
    fn each_mod_calls_functions_of_its_own(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let code = r#"note("drew");"#;
        let first = setup.write_mod("first", code, r#"note("clicked");"#);
        let second = FoundMod {
            id: "other-mod".into(),
            ..setup.write_mod("second", code, "")
        };
        setup.start(vec![Ok(second)], cx);
        let cx = setup.start(vec![Ok(first)], cx);
        setup.take_notes();

        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        let mut notes = setup.take_notes();
        notes.sort();
        assert_eq!(notes, ["other-mod drew", "test-mod drew"]);
    }

    #[gpui::test]
    fn a_change_works_in_a_click_but_not_in_render(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", "", r#"change(); note("changed");"#);
        let cx = setup.start(vec![Ok(found_mod)], cx);
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod changed"]);
        assert!(setup.failures.borrow().is_empty());

        let found_mod = setup.write_mod("bad", "change();", "");
        let cx = setup.start(vec![Ok(found_mod)], cx);
        cx.run_until_parked();
        let failure = setup.only_failure();
        assert!(failure.contains("not while drawing"), "{failure}");
        assert!(failure.contains("bad/main.js:5:"), "{failure}");
        assert!(cx.debug_bounds("mod-failures").is_some());
    }

    #[gpui::test]
    fn an_error_in_render_goes_away_once_it_draws_again(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod(
            "mod",
            r#"this.draws = (this.draws ?? 0) + 1;
               if (this.draws === 2) throw new Error("oh no");"#,
            r#"note("clicked");"#,
        );
        let cx = setup.start(vec![Ok(found_mod)], cx);
        assert!(cx.debug_bounds("mod-failures").is_none());

        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(setup.only_failure().contains("oh no"));
        assert!(cx.debug_bounds("mod-failures").is_some());
        // The last good view still works.
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);

        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("mod-failures").is_none());
    }

    #[gpui::test]
    fn a_mod_that_has_never_drawn_shows_only_our_message(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod(
            "mod",
            r#"this.draws = (this.draws ?? 0) + 1;
               if (this.draws === 1) throw new Error("oh no");"#,
            r#"note("clicked");"#,
        );
        let cx = setup.start(vec![Ok(found_mod)], cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("mod-failures").is_some());
        let contents = cx.debug_bounds("mod-contents").unwrap();
        assert_eq!(contents.size.height, px(0.));

        // It still gets another chance.
        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("mod-failures").is_none());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
    }

    #[gpui::test]
    fn a_copy_that_does_not_load_gives_way_to_the_next(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let wrong_version = FoundMod {
            core_version: "99".into(),
            ..setup.write_mod("version", "", "")
        };
        let downloads = setup.write_mod("downloads", "", "");
        setup.folder.write("downloads/gpui-shell.json", "{}");
        let no_entry = FoundMod {
            entry_file: "missing.js".into(),
            ..setup.write_mod("entry", "", "")
        };
        let start_error = "import { View } from \"gpui-kit\";\n\
                           export default class extends View { init() { throw new Error(\"no\"); } }";
        let bad_copies = [
            (
                setup.write_mod_file("syntax", "const fine = 1;\nconst = 2;"),
                "syntax/main.js:2",
            ),
            (
                setup.write_mod_file("import", r#"import { x } from "core/nothing";"#),
                "core/nothing",
            ),
            (
                setup.write_mod_file("name", r#"import { nothing } from "core/test";"#),
                "nothing",
            ),
            (setup.write_mod_file("init", start_error), "init/main.js:2"),
            (wrong_version, "version 99"),
            (downloads, "gpui-shell.json"),
            (no_entry, "missing.js"),
        ];
        let working = setup.write_mod("working", r#"note("drew");"#, "");
        let mut copies: Vec<_> = bad_copies
            .iter()
            .map(|(copy, _)| Ok(copy.clone()))
            .collect();
        copies.push(Ok(working));
        let cx = setup.start(copies, cx);

        assert_eq!(setup.take_notes(), ["test-mod drew"]);
        assert!(cx.debug_bounds("mod-failures").is_some());
        let failures = setup.failures.borrow();
        assert_eq!(failures.len(), bad_copies.len());
        for (failure, (copy, expected)) in failures.iter().zip(&bad_copies) {
            assert_eq!(failure.mod_id, "test-mod");
            assert!(failure.message.contains(expected), "{failure}");
            let folder = copy.folder.display().to_string();
            assert!(failure.message.contains(&folder), "{failure}");
        }
    }

    #[gpui::test]
    fn a_mod_with_no_working_copy_shows_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let not_installed = ModFailure {
            mod_id: "test-mod".into(),
            message: "not installed".into(),
        };
        let cx = setup.start(vec![Err(not_installed)], cx);
        assert_eq!(setup.only_failure(), "not installed");
        assert!(cx.debug_bounds("mod-failures").is_some());
    }

    #[gpui::test]
    fn mods_can_not_read_files(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod_file(
            "mod",
            r#"import { View, div } from "gpui-kit";
import { readFile } from "fs/promises";
import { note } from "core/test";
export default class TestMod extends View {
  init() {
    this.read();
  }
  async read() {
    try { await readFile("/etc/hosts", "utf8"); note("read it"); } catch { note("refused"); }
  }
  render() { return div(); }
}"#,
        );
        let cx = setup.start(vec![Ok(found_mod)], cx);
        cx.run_until_parked();
        assert_eq!(setup.take_notes(), ["test-mod refused"]);
    }

    #[gpui::test]
    fn types_cover_gpui_and_the_core_and_mod_folders_stay_clean(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", "", "");
        let mod_folder = found_mod.folder.clone();
        setup.start(vec![Ok(found_mod)], cx);

        let types = setup.runtime.type_declarations().unwrap();
        assert!(types.contains(r#"declare module "gpui-kit""#));
        assert!(types.contains(r#"declare module "core/test""#));
        assert!(types.contains("export function note(text: string): void;"));
        let files: Vec<_> = std::fs::read_dir(mod_folder)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        assert_eq!(files, ["main.js"]);
    }
}
