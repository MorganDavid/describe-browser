//! Runs mods with gpui-shell, and turns what they describe into views. It knows
//! nothing about tabs: the functions that mods can call are handed to it.
//!
//! A view mod runs once for each panel. A data mod runs once, in no panel, and
//! never draws.

mod actions_of_views;
mod copy_of_mod;
mod messages_from_mods;
mod open_popovers;

use crate::{
    actions::{OfferedAction, list_actions_given_to_panels},
    mod_finder::{
        FoundMod, ModFailure, ModKind, PermissionOfMod, PermissionsOfMod, WebsiteThatModMayUse,
        WebsitesToShowImagesFrom,
    },
    reactivity::{Key, WhatWasRead, note_what_is_read},
};
use actions_of_views::{ActionsOfView, WhenDone};
use anyhow::{Context as _, Result, bail, ensure};
use copy_of_mod::{CopyOfMod, FileNames, FolderForCopies};
use futures::{StreamExt, channel::oneshot};
use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, AsyncApp, AvailableSpace, Bounds, Context, Element,
    ElementId, Entity, GlobalElementId, InspectorElementId, LayoutId, Pixels, Render, Style,
    WeakEntity, Window, div, prelude::*, relative,
};
use gpui_base::{
    Theme,
    input::{InputBaseState, InputEditorStyle, InputMode, InputModeKind, TextareaMode},
};
use gpui_shell::{
    Capabilities, FrozenComponentRegistry, HostModule, HttpRequestGrant, ScriptView, ShellRuntime,
    plugin::MANIFEST_FILE,
    policy::{self, Policy},
};
use open_popovers::add_note_of_open_popovers;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    convert::Infallible,
    panic::Location,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};
use uuid::Uuid;

/// What mods can import besides gpui-shell's own modules.
pub struct CoreApi {
    /// What `core` in a `mod.json` must be.
    pub version: &'static str,
    /// Called for each mod, so that every mod has functions of its own.
    pub make_modules_for: Box<dyn Fn(CallingMod) -> Vec<HostModule>>,
    /// What to write types for: everything that any kind of mod can import.
    pub make_modules_for_types: Box<dyn Fn(CallingMod) -> Vec<HostModule>>,
    /// Gives a data mod's functions their requests, with functions from
    /// `make_modules_for`. It imports the mod from `"ENTRY_OF_THE_MOD"`, and exports
    /// a class whose `init()` starts it.
    pub code_that_starts_data_mods: &'static str,
    /// What only view mods can import besides those modules.
    pub component_library: ModuleInJavaScript,
}

/// A module that isn't made of Rust functions. Each mod that imports it runs its own copy.
#[derive(Clone, Copy)]
pub struct ModuleInJavaScript {
    /// What mods import it as.
    pub name: &'static str,
    /// The one with everything that can be imported.
    pub first_file: &'static str,
    /// The name of each file, and its code.
    pub files: &'static [(&'static str, &'static str)],
}

/// The mod that a set of core functions belongs to.
#[derive(Clone)]
pub struct CallingMod {
    pub id: Rc<str>,
    /// `None` for a data mod.
    pub panel_id: Option<Rc<str>>,
    pub kind: ModKind,
    permissions: PermissionsOfMod,
    is_drawing: Rc<Cell<bool>>,
    /// Replaced when all of the mod is drawn again.
    drawing: Rc<RefCell<Rc<()>>>,
    /// Whether the next time it draws, it describes all of itself.
    draws_everything_next: Rc<Cell<bool>>,
    /// Whether the next time it draws, all that it described before is drawn again.
    draws_every_component_next: Rc<Cell<bool>>,
    /// Whether it did so the last time. Otherwise what components noted may be out of date.
    drew_every_component: Rc<Cell<bool>>,
    /// By any of its views, since all of it was last drawn.
    what_was_read: WhatWasRead,
    /// Noted by its code since all of it was last drawn.
    problems_while_drawing: Rc<RefCell<Vec<String>>>,
    /// Noted by components since all of them were last drawn.
    problems_of_components: Rc<RefCell<Vec<String>>>,
    warnings_of_components: Rc<RefCell<Vec<String>>>,
    /// Whether one was drawn when its panel was last drawn.
    has_open_popover: Rc<Cell<bool>>,
    version: Rc<str>,
    file_names: FileNames,
    /// Tells which version of the mod this is. See [`Version::capabilities`].
    capabilities: Capabilities,
    /// Gone once the mod has stopped.
    stopped: Weak<WaitingForEnd>,
}

thread_local! {
    /// `None` while none is being drawn.
    static THE_MOD_THAT_DRAWS: RefCell<Option<WhatComponentsMayUse>> = const { RefCell::new(None) };
    /// Of the panel that is being drawn. `None` while none is, or while a version on trial is.
    static PLACE_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS_IN_THE_PANEL_THAT_DRAWS:
        RefCell<Option<PlaceOfSystemTrafficLightButtons>> = const { RefCell::new(None) };
}

/// Where `SystemTrafficLightButtons` was in a panel, in the window, when the panel was last
/// really drawn. GPUI draws a panel again from what it drew before only while the panel is
/// exactly where it was, so then this is still right. `None` if the mod hasn't one.
type PlaceOfSystemTrafficLightButtons = Rc<Cell<Option<Bounds<Pixels>>>>;

/// For `SystemTrafficLightButtons`, which doesn't know whose it is, when it knows where it is
/// in the window. The first in a panel wins. While no panel is being drawn, it does nothing.
pub fn note_system_traffic_light_buttons_of_the_mod_that_draws(bounds: Bounds<Pixels>) {
    PLACE_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS_IN_THE_PANEL_THAT_DRAWS.with_borrow(|place| {
        if let Some(place) = place
            && place.get().is_none()
        {
            place.set(Some(bounds));
        }
    });
}

/// Runs `draw` while what it draws tells `place`, or nobody if `None`.
fn while_noting_system_traffic_light_buttons_in<Output>(
    place: Option<PlaceOfSystemTrafficLightButtons>,
    draw: impl FnOnce() -> Output,
) -> Output {
    /// Puts the old one back, even after a panic.
    struct PutBack(Option<PlaceOfSystemTrafficLightButtons>);
    impl Drop for PutBack {
        fn drop(&mut self) {
            PLACE_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS_IN_THE_PANEL_THAT_DRAWS.set(self.0.take());
        }
    }
    let _put_back =
        PutBack(PLACE_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS_IN_THE_PANEL_THAT_DRAWS.replace(place));
    draw()
}

/// The same as [`CallingMod::note_problem_while_drawing`], for a component, which doesn't know
/// whose it is. While no mod is being drawn, it does nothing.
pub fn note_problem_of_the_mod_that_draws(problem: String) {
    THE_MOD_THAT_DRAWS.with_borrow(|drawing| {
        if let Some(drawing) = drawing {
            add_if_new(&drawing.problems, problem);
        }
    });
}

/// The same, for what the mod mustn't find out, such as that an image from a website failed. Only
/// the report for agents has it. A problem is also shown above the mod, which leaves less room for
/// what it draws, and it can notice that.
pub fn note_warning_of_the_mod_that_draws(warning: String) {
    THE_MOD_THAT_DRAWS.with_borrow(|drawing| {
        if let Some(drawing) = drawing {
            add_if_new(&drawing.warnings, warning);
        }
    });
}

/// What components find out about the mod that they are drawn for.
struct WhatComponentsMayUse {
    problems: Rc<RefCell<Vec<String>>>,
    warnings: Rc<RefCell<Vec<String>>>,
    shows_images: ModThatShowsImages,
}

/// Who shows an image from a website, and from which ones it may.
#[derive(Clone)]
pub struct ModThatShowsImages {
    pub mod_id: Rc<str>,
    pub may_show_images_from: WebsitesToShowImagesFrom,
}

/// For `Image`, which doesn't know whose it is. `None` while no mod is being drawn.
pub fn find_who_shows_images_while_drawing() -> Option<ModThatShowsImages> {
    THE_MOD_THAT_DRAWS.with_borrow(|drawing| Some(drawing.as_ref()?.shows_images.clone()))
}

fn add_if_new(problems: &RefCell<Vec<String>>, problem: String) {
    let mut problems = problems.borrow_mut();
    if !problems.contains(&problem) {
        problems.push(problem);
    }
}

/// Those that want to know when a mod stops. Dropping it tells them.
type WaitingForEnd = RefCell<Vec<oneshot::Sender<Infallible>>>;

impl CallingMod {
    /// It runs for as long as `waiting_for_end` is there.
    fn new(
        id: &str,
        kind: ModKind,
        version: &Version,
        waiting_for_end: &Rc<WaitingForEnd>,
    ) -> Self {
        Self {
            stopped: Rc::downgrade(waiting_for_end),
            id: id.into(),
            panel_id: version.panel_id.as_deref().map(Into::into),
            kind,
            permissions: version.permissions.clone(),
            is_drawing: Rc::default(),
            drawing: Rc::default(),
            draws_everything_next: Rc::default(),
            draws_every_component_next: Rc::default(),
            drew_every_component: Rc::default(),
            what_was_read: WhatWasRead::default(),
            problems_while_drawing: Rc::default(),
            problems_of_components: Rc::default(),
            warnings_of_components: Rc::default(),
            has_open_popover: Rc::default(),
            version: version.name.as_str().into(),
            file_names: version.file_names.clone(),
            capabilities: version.capabilities(),
        }
    }

    /// Whether its `mod.json` has this in `permissions`.
    pub fn has_permission(&self, permission: PermissionOfMod) -> bool {
        self.permissions.granted.contains(&permission)
    }

    /// Different each time the mod is loaded.
    pub fn version(&self) -> &Rc<str> {
        &self.version
    }

    /// Is done when this loading of the mod stops, for whatever reason. `None` if it already
    /// has, though its code may still finish something.
    pub fn when_it_stops(&self) -> Option<impl Future<Output = ()> + 'static> {
        let (sender, stopped) = oneshot::channel();
        self.stopped.upgrade()?.borrow_mut().push(sender);
        Some(async move {
            stopped.await.ok();
        })
    }

    /// For something that is wrong with what the mod draws now, though it draws. It
    /// is told until all of the mod has been drawn again.
    pub fn note_problem_while_drawing(&self, problem: String) {
        add_if_new(&self.problems_while_drawing, problem);
    }

    /// For when something the mod asked for fails after its call has returned, so
    /// that it is too late for an error in JavaScript. It is told like a failed
    /// click.
    pub fn report_failure(&self, problem: String) {
        messages_from_mods::add_failure(problem, self.capabilities.clone());
    }

    /// Whether the mod is describing itself, and so mustn't change anything.
    pub fn is_drawing(&self) -> bool {
        self.is_drawing.get()
    }

    /// Can be upgraded for as long as what the mod is drawing now may be on screen.
    /// `None` if it isn't drawing.
    pub fn current_drawing(&self) -> Option<Weak<()>> {
        self.is_drawing()
            .then(|| Rc::downgrade(&self.drawing.borrow()))
    }

    /// Changes an error from this mod's code so that it names your files. Mods run
    /// from a copy.
    pub fn use_original_file_names(&self, error: &str) -> String {
        self.file_names.use_original_names(error)
    }

    /// Call this when a frame begins.
    fn begin_drawing(&self) {
        // Otherwise only some of it may run, or none. Then what the rest read before
        // is still on screen.
        let draws_every_component = self.draws_every_component_next.take();
        let draws_everything = self.draws_everything_next.take();
        let draws_every_component = draws_every_component || draws_everything;
        self.drew_every_component.set(draws_every_component);
        if draws_every_component {
            self.problems_of_components.take();
            self.warnings_of_components.take();
        }
        if draws_everything {
            self.drawing.take();
            self.problems_while_drawing.take();
            self.what_was_read.forget_everything();
        }
    }

    /// Whether components noted something that may not be so any more, because only some of the
    /// mod was drawn since.
    fn may_have_old_notes_of_components(&self) -> bool {
        let has_notes = !self.problems_of_components.borrow().is_empty()
            || !self.warnings_of_components.borrow().is_empty();
        has_notes && !self.drew_every_component.get()
    }

    /// Runs `draw` with [`Self::is_drawing`] true, and notes what it reads.
    fn while_drawing<Output>(&self, draw: impl FnOnce() -> Output) -> Output {
        /// Puts the old answer back, even after a panic.
        struct PutBack<'a> {
            is_drawing: &'a Cell<bool>,
            was_drawing: bool,
            drew_before: Option<WhatComponentsMayUse>,
        }
        impl Drop for PutBack<'_> {
            fn drop(&mut self) {
                self.is_drawing.set(self.was_drawing);
                THE_MOD_THAT_DRAWS.set(self.drew_before.take());
            }
        }
        let websites = &self.permissions.websites_to_show_images_from;
        let drawing = WhatComponentsMayUse {
            problems: self.problems_of_components.clone(),
            warnings: self.warnings_of_components.clone(),
            shows_images: ModThatShowsImages {
                mod_id: self.id.clone(),
                may_show_images_from: websites.clone(),
            },
        };
        let _put_back = PutBack {
            is_drawing: &self.is_drawing,
            was_drawing: self.is_drawing.replace(true),
            drew_before: THE_MOD_THAT_DRAWS.replace(Some(drawing)),
        };
        note_what_is_read(&self.what_was_read, || {
            messages_from_mods::keep_as_messages_of(&self.capabilities, draw)
        })
    }
}

/// Something about the mod in one panel, or about a data mod.
pub struct ModNews<'a> {
    /// `None` for a data mod.
    pub panel_id: Option<&'a str>,
    pub mod_id: &'a str,
    pub event: ModEvent,
}

/// Problems name the file, and the line when it is known.
pub enum ModEvent {
    /// Loading was tried.
    Loaded {
        /// Why it, or a new version of it, was refused. Empty if all is well.
        problems: Vec<String>,
        /// What runs because of those problems.
        used_instead: Option<String>,
        /// About what is ignored in the version that runs.
        warnings: Vec<String>,
        /// Whether the panel has something else in it now.
        is_new_version: bool,
        /// The folder that it runs from, if it does.
        running_from: Option<PathBuf>,
    },
    /// It was drawn. These are all the problems with that, usually none, and what looks
    /// like a mistake though it works.
    Drawn {
        problems: Vec<String>,
        warnings: Vec<String>,
    },
    /// [`ModRuntime::has_open_popover`] has another answer for this panel.
    PopoverOpenedOrClosed,
    /// Something else failed, such as a click, or a row of a long list.
    Failed { problem: String },
    /// Its code had to be stopped, because it ran for too long. A view mod is gone by
    /// now, and its panel is empty. A data mod still runs, until it is dropped.
    Froze {
        /// Says which loading of the mod it was.
        version: String,
        problem: String,
        /// Whether it never worked, so that trying again makes no sense.
        while_loading: bool,
    },
    /// It used `console`, or gpui-shell has advice. Neither is a problem.
    Said {
        /// Such as "warn".
        level: String,
        text: String,
    },
}

/// Who decides how large a panel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeOfPanel {
    /// The mod fills the space that its panel has.
    Given,
    /// It is exactly as large as what the mod draws, if there is room. Then the mod may
    /// also draw a shadow outside it.
    OfTheMod,
}

type TellNews = Rc<dyn Fn(ModNews, &mut App)>;

/// Hands a view mod's actions their requests. See [`actions_of_views`].
const CODE_THAT_STARTS_VIEW_MODS: &str = include_str!("mod_runtime/start_view_mod.js");
/// Before the start code of each mod.
const CODE_THAT_EXPLAINS_REFUSED_FETCHES: &str =
    include_str!("mod_runtime/explain_refused_fetch.js");
/// For editors and agents, instead of what gpui-shell says about it.
const TYPES_FOR_FETCH: &str = include_str!("../types/fetch.d.ts");
/// All that a mod may fetch with, on the websites that it names.
const METHODS_OF_FETCH: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// What gpui-shell says when it stops code that ran for too long, whatever the code
/// was doing.
const STOPPED_FOR_TAKING_TOO_LONG: &str = " and was stopped.\nCheck for a loop that never ends";

fn says_that_it_froze(problem: &str) -> bool {
    problem.contains(STOPPED_FOR_TAKING_TOO_LONG)
}

pub struct ModRuntime {
    shell_runtime: Rc<ShellRuntime>,
    core_api: CoreApi,
    tell: TellNews,
    /// Every panel that has a mod, by its ID.
    panels: RefCell<HashMap<String, WeakEntity<ModPanel>>>,
    script_views: ScriptViews,
    /// The latest version of each data mod that worked, by the mod's ID.
    data_mods: RefCell<HashMap<String, KnownDataMod>>,
    folder_for_copies: Rc<FolderForCopies>,
    /// Those that may have left messages to collect.
    versions: RefCell<Vec<Version>>,
}

/// A data mod that runs until this is dropped.
pub struct RunningDataMod {
    running_mod: RunningMod,
    _is_running: Rc<()>,
}

impl RunningDataMod {
    /// The same as [`CallingMod::version`].
    pub fn version(&self) -> &str {
        &self.running_mod.version
    }

    /// Where its code is.
    pub fn folder(&self) -> &Path {
        &self.running_mod.folder
    }
}

struct KnownDataMod {
    version: String,
    folder: PathBuf,
    is_running: Weak<()>,
}

impl ModRuntime {
    /// `components` are the finished ones that mods can import. `tell` hears everything
    /// that happens to mods. It mustn't call the runtime.
    pub fn new(
        core_api: CoreApi,
        components: FrozenComponentRegistry,
        tell: impl Fn(ModNews, &mut App) + 'static,
        cx: &mut App,
    ) -> Result<Rc<Self>> {
        let shell_runtime = ShellRuntime::new_with_components(cx, components)?;
        // Otherwise it would write types into every mod's own folder.
        shell_runtime.set_editor_files(false);
        show_selected_text_in_text_fields_of::<InputMode>(cx);
        show_selected_text_in_text_fields_of::<TextareaMode>(cx);
        let folder_for_copies = Rc::new(FolderForCopies::new());
        let this = Rc::new(Self {
            shell_runtime,
            core_api,
            tell: Rc::new(tell),
            panels: RefCell::default(),
            script_views: ScriptViews::collect_from_now_on(cx),
            data_mods: RefCell::default(),
            folder_for_copies: folder_for_copies.clone(),
            versions: RefCell::default(),
        });
        cx.on_app_quit(move |_| {
            folder_for_copies.delete();
            async {}
        })
        .detach();
        let mut messages = messages_from_mods::listen();
        let runtime = Rc::downgrade(&this);
        cx.spawn(async move |cx| {
            while messages.next().await.is_some()
                && let Some(runtime) = runtime.upgrade()
            {
                cx.update(|cx| runtime.pass_on_messages(cx));
            }
        })
        .detach();
        Ok(this)
    }

    /// Runs a mod. There is always a view to place, but it is empty if the mod doesn't
    /// load. The mod stops when the view is dropped.
    pub fn start_mod(
        &self,
        panel_id: &str,
        size: SizeOfPanel,
        found: Result<FoundMod, ModFailure>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        self.start_mod_in_panel(panel_id, size, found, true, window, cx)
    }

    /// Like [`Self::start_mod`], for a panel whose mod worked and should begin again,
    /// without anything that happened in it. It is the same code, so what went wrong
    /// before may still be wrong.
    pub fn start_mod_afresh(
        &self,
        panel_id: &str,
        size: SizeOfPanel,
        found: Result<FoundMod, ModFailure>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        self.start_mod_in_panel(panel_id, size, found, false, window, cx)
    }

    fn start_mod_in_panel(
        &self,
        panel_id: &str,
        size: SizeOfPanel,
        found: Result<FoundMod, ModFailure>,
        is_new_version: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let mod_id = match &found {
            Ok(found_mod) => found_mod.id.clone(),
            Err(failure) => failure.mod_id.clone(),
        };
        let (shown, problem) = self.load_if_found(Some(panel_id), found, window, cx);
        let panel = cx.new(|_| ModPanel {
            panel_id: panel_id.into(),
            mod_id,
            size,
            shown,
            trial: None,
            shows_only_an_error: false,
            told_that_a_popover_is_open: false,
            script_views: self.script_views.clone(),
            tell: self.tell.clone(),
            place_of_system_traffic_light_buttons: Rc::default(),
        });
        let mut panels = self.panels.borrow_mut();
        panels.retain(|_, panel| panel.upgrade().is_some());
        panels.insert(panel_id.into(), panel.downgrade());
        drop(panels);
        panel.update(cx, |panel, cx| {
            panel.tell_loaded(problem.into_iter().collect(), is_new_version, cx)
        });
        panel.into()
    }

    /// Runs a data mod, with no panel. `None` if it doesn't load. Drop what this returns to
    /// stop it. If a version of it runs already, that one isn't touched.
    pub fn start_data_mod(
        &self,
        mod_id: &str,
        found: Result<FoundMod, ModFailure>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<RunningDataMod> {
        let old = {
            let mut data_mods = self.data_mods.borrow_mut();
            data_mods.retain(|_, known| known.is_running.strong_count() > 0);
            data_mods.get(mod_id).map(|known| known.folder.clone())
        };
        let (running_mod, problem) = self.load_if_found(None, found, window, cx);
        let is_new_version = running_mod.is_some() || old.is_none();
        let folder = running_mod.as_ref().map(|running_mod| &running_mod.folder);
        let problems = problem.into_iter().collect();
        let event = describe_loading(folder.or(old.as_ref()), problems, is_new_version);
        let news = ModNews {
            panel_id: None,
            mod_id,
            event,
        };
        (self.tell)(news, cx);
        let running_mod = running_mod?;
        let is_running = Rc::new(());
        let known = KnownDataMod {
            version: running_mod.version.clone(),
            folder: running_mod.folder.clone(),
            is_running: Rc::downgrade(&is_running),
        };
        self.data_mods.borrow_mut().insert(mod_id.into(), known);
        Some(RunningDataMod {
            running_mod,
            _is_running: is_running,
        })
    }

    fn is_running_data_mod(&self, version: &Version) -> bool {
        let data_mods = self.data_mods.borrow();
        data_mods.get(&version.mod_id).is_some_and(|known| {
            known.version == version.name && known.is_running.strong_count() > 0
        })
    }

    /// Loads mods again: the panel of each, and its mod.
    ///
    /// A new version takes over only after it was loaded, and drawn out of sight.
    /// Until then, and if it fails, the one before it stays. When this returns,
    /// every problem has been told.
    pub fn reload_mods(
        &self,
        mods: Vec<(String, Result<FoundMod, ModFailure>)>,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        let mut tried = Vec::new();
        for (panel_id, found) in mods {
            let panel = self.panels.borrow().get(&panel_id).cloned();
            let Some(panel) = panel.and_then(|panel| panel.upgrade()) else {
                continue;
            };
            let problem = window.update(cx, |_, window, cx| {
                let (trial, problem) = self.load_if_found(Some(&panel_id), found, window, cx);
                panel.update(cx, |panel, cx| {
                    panel.trial = trial;
                    cx.notify();
                });
                problem
            })?;
            tried.push((panel, problem.into_iter().collect()));
        }
        self.draw_now(window, cx)?;
        for (panel, problems) in tried {
            panel.update(cx, |panel, cx| panel.finish_trial(problems, cx));
        }
        self.draw_now(window, cx)
    }

    /// Draws the window without waiting for the screen, and tells every problem
    /// there is. macOS asks for no frames while a window is covered, which is when
    /// an agent is likely to be working.
    pub fn draw_now(&self, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
        cx.update(|cx| self.draw_mods_again_whose_notes_may_be_old(cx));
        window.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        cx.update(|cx| self.pass_on_messages(cx));
        Ok(())
    }

    fn draw_mods_again_whose_notes_may_be_old(&self, cx: &mut App) {
        let panels: Vec<_> = self.panels.borrow().values().cloned().collect();
        for panel in panels.iter().filter_map(WeakEntity::upgrade) {
            panel.update(cx, |panel, cx| {
                panel.draw_again_if_notes_may_be_old(cx);
            });
        }
    }

    /// Collects what mods and gpui-shell said, and finds out whose it was.
    fn pass_on_messages(&self, cx: &mut App) {
        for message in messages_from_mods::take_messages() {
            let versions = self.versions.borrow();
            let mut versions = versions.iter();
            let version = versions.find(|version| version.owns(&message.capabilities));
            let version = version.cloned().unwrap_or_default();
            let text = version.file_names.use_original_names(&message.text);
            let event = if message.level == tracing::Level::ERROR && !message.is_from_console {
                if !self.may_tell_failure(&version, &text, cx) {
                    continue;
                }
                if says_that_it_froze(&text) {
                    self.take_frozen_view_away(&version, cx);
                    ModEvent::Froze {
                        version: version.name.clone(),
                        problem: text,
                        while_loading: false,
                    }
                } else {
                    ModEvent::Failed { problem: text }
                }
            } else {
                ModEvent::Said {
                    level: message.level.as_str().to_lowercase(),
                    text,
                }
            };
            let news = ModNews {
                panel_id: version.panel_id.as_deref(),
                mod_id: &version.mod_id,
                event,
            };
            (self.tell)(news, cx);
        }
        let panels: Vec<_> = self.panels.borrow().values().cloned().collect();
        let panels: Vec<_> = panels.iter().filter_map(WeakEntity::upgrade).collect();
        self.versions.borrow_mut().retain(|version| {
            if self.is_running_data_mod(version) {
                return true;
            }
            let mut running = panels.iter().flat_map(|panel| {
                let panel = panel.read(cx);
                panel.shown.iter().chain(&panel.trial)
            });
            running.any(|running_mod| running_mod.version == version.name)
        });
    }

    fn take_frozen_view_away(&self, version: &Version, cx: &mut App) {
        let panel = version.panel_id.as_ref();
        let panel = panel.and_then(|panel| self.panels.borrow().get(panel)?.upgrade());
        if let Some(panel) = panel {
            panel.update(cx, |panel, cx| {
                panel.shown = None;
                cx.notify();
            });
        }
    }

    /// Whether a failure is about something that runs now. If it is about a version
    /// on trial, this keeps it until the trial ends.
    fn may_tell_failure(&self, version: &Version, problem: &str, cx: &mut App) -> bool {
        let Some(panel_id) = &version.panel_id else {
            return self.is_running_data_mod(version);
        };
        let panel = self.panels.borrow().get(panel_id).cloned();
        let Some(panel) = panel.and_then(|panel| panel.upgrade()) else {
            return false; // It has been stopped.
        };
        panel.update(cx, |panel, _| {
            if let Some(trial) = &mut panel.trial
                && trial.version == version.name
            {
                trial.other_problems.push(problem.into());
                return false;
            }
            let shown = panel.shown.as_ref();
            shown.is_some_and(|shown| shown.version == version.name)
        })
    }

    /// Whether a mod runs in this panel, rather than having failed or frozen.
    pub fn is_shown(&self, panel_id: &str, cx: &AsyncApp) -> bool {
        let panel = self.panels.borrow().get(panel_id).cloned();
        let panel = panel.and_then(|panel| panel.upgrade());
        panel.is_some_and(|panel| panel.read_with(cx, |panel, _| panel.shown.is_some()))
    }

    /// Whether the mod in this panel shows something in front of everything else, also outside
    /// its panel, such as a menu or a card. Tooltips don't count.
    pub fn has_open_popover(&self, panel_id: &str, cx: &App) -> bool {
        let panel = self.panels.borrow().get(panel_id).cloned();
        let panel = panel.and_then(|panel| panel.upgrade());
        panel.is_some_and(|panel| panel.read(cx).has_open_popover())
    }

    /// Where `SystemTrafficLightButtons` is in the window, in the mod in this panel, as it was
    /// when the panel was last drawn. `None` if it has none, or doesn't work.
    pub fn find_system_traffic_light_buttons(
        &self,
        panel_id: &str,
        cx: &App,
    ) -> Option<Bounds<Pixels>> {
        let panel = self.panels.borrow().get(panel_id)?.upgrade()?;
        let panel = panel.read(cx);
        let works = panel.shown.is_some() && !panel.shows_only_an_error;
        works
            .then(|| panel.place_of_system_traffic_light_buttons.get())
            .flatten()
    }

    /// What the mod in this panel can do when asked. `None` if no mod runs there.
    pub fn offered_actions_of_view(&self, panel_id: &str, cx: &App) -> Option<Vec<OfferedAction>> {
        let panel = self.panels.borrow().get(panel_id)?.upgrade()?;
        let shown = panel.read(cx).shown.as_ref()?;
        Some(shown.actions.offered())
    }

    /// Asks the mod in this panel to run one of its actions, and then draws it again. A new
    /// version that is still on trial is never asked. `when_done` is dropped if the mod
    /// stops first. It mustn't call the runtime.
    pub fn run_action_of_view(
        &self,
        panel_id: &str,
        action: &str,
        arguments: serde_json::Value,
        when_done: WhenDone,
        cx: &App,
    ) {
        let panel = self.panels.borrow().get(panel_id).cloned();
        let panel = panel.and_then(|panel| panel.upgrade());
        match panel
            .as_ref()
            .and_then(|panel| panel.read(cx).shown.as_ref())
        {
            Some(shown) => shown.actions.run(action, arguments, when_done),
            None => when_done(Err("it can't run, because its mod doesn't work".into())),
        }
    }

    /// Makes each mod that read `key` describe itself again in the next frame. Calling
    /// this many times before then runs its code once.
    pub fn redraw_mods_that_read(&self, key: &Key, cx: &mut App) {
        let panels: Vec<_> = self.panels.borrow().values().cloned().collect();
        for panel in panels.iter().filter_map(WeakEntity::upgrade) {
            if let Some(running_mod) = &panel.read(cx).shown
                && running_mod.calling_mod.what_was_read.includes(key)
            {
                running_mod.calling_mod.draws_everything_next.set(true);
                let version = running_mod.version.clone();
                // Not only with the others, in case it is drawn before this update ends.
                let main_view = running_mod.script_view.clone();
                main_view.update(cx, |main_view, cx| main_view.refresh(cx));
                self.script_views
                    .change_all_of(version, ScriptView::refresh, cx);
            }
        }
    }

    /// Draws each mod that read `key` again in the next frame, from what it described before.
    /// None of its code runs, so it can't notice that something changed, or when. Only the rows
    /// of long lists are described again, as in every frame that draws them.
    pub fn redraw_mods_that_read_without_running_them(&self, key: &Key, cx: &mut App) {
        let panels: Vec<_> = self.panels.borrow().values().cloned().collect();
        for panel in panels.iter().filter_map(WeakEntity::upgrade) {
            panel.update(cx, |panel, cx| {
                if let Some(shown) = &panel.shown
                    && shown.calling_mod.what_was_read.includes(key)
                {
                    panel.script_views.draw_again_without_running(shown, cx);
                }
            });
        }
    }

    /// For editors, and for agents to copy from.
    pub fn component_library(&self) -> ModuleInJavaScript {
        self.core_api.component_library
    }

    /// TypeScript declarations for everything a mod can import, except the component library.
    /// Files with a name and their text: a small one for each of our own modules and for `fetch`,
    /// and a huge one for the rest.
    pub fn type_declarations(&self) -> Result<Vec<(String, String)>> {
        let version = Version::default();
        let calling_mod = CallingMod::new("types", ModKind::View, &version, &Rc::default());
        let modules = (self.core_api.make_modules_for_types)(calling_mod);
        self.with_policy_for(&version, modules, || {
            Ok(split_by_core_module(
                &self.shell_runtime.type_declarations(),
            ))
        })
    }

    /// Also returns why it couldn't be loaded. Without a panel, it must be a data mod.
    fn load_if_found(
        &self,
        panel_id: Option<&str>,
        found: Result<FoundMod, ModFailure>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Option<RunningMod>, Option<String>) {
        match found.and_then(|found_mod| self.load_mod(panel_id, found_mod, window, cx)) {
            Ok(running_mod) => (Some(running_mod), None),
            Err(failure) => (None, Some(failure.message)),
        }
    }

    fn load_mod(
        &self,
        panel_id: Option<&str>,
        found_mod: FoundMod,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RunningMod, ModFailure> {
        let mut version = Version {
            name: format!("{}.invalid", Uuid::now_v7()),
            panel_id: panel_id.map(Into::into),
            mod_id: found_mod.id.clone(),
            permissions: found_mod
                .code
                .as_ref()
                .map(|code| code.permissions.clone())
                .unwrap_or_default(),
            file_names: FileNames::default(),
        };
        let loaded = self.load_version(&found_mod, &mut version, window, cx);
        loaded.map_err(|error| {
            // Some of gpui-shell's errors don't say which file they are about.
            let code = found_mod.code.as_ref();
            let entry_file = code.map_or("mod.json", |code| &code.entry_file);
            let message = format!(
                "could not load {}: {error:#}",
                found_mod.folder.join(entry_file).display()
            );
            ModFailure {
                mod_id: found_mod.id,
                message: explain_failed_import(explain_waiting(
                    version.file_names.use_original_names(&message),
                )),
            }
        })
    }

    fn load_version(
        &self,
        found_mod: &FoundMod,
        version: &mut Version,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RunningMod> {
        let Some(code) = &found_mod.code else {
            bail!(
                "it is a site mod, which only changes websites. It runs by itself, so it can't be \
                 in the layout or in a tab"
            );
        };
        ensure!(
            code.core_version == self.core_api.version,
            "it needs version {} of the core API, but this is version {}",
            code.core_version,
            self.core_api.version
        );
        // gpui-shell would download whatever this file asks for.
        if found_mod.folder.join(MANIFEST_FILE).exists() {
            bail!("{MANIFEST_FILE} is not supported; a mod can only use its own files");
        }
        let make_copy = |start_code: &str, may_draw| {
            CopyOfMod::make(
                &found_mod.folder,
                &code.entry_file,
                &format!("{CODE_THAT_EXPLAINS_REFUSED_FETCHES}{start_code}"),
                may_draw,
                self.core_api.component_library,
                &self.folder_for_copies,
            )
        };
        let copy = match (found_mod.kind, &version.panel_id) {
            (ModKind::View, Some(_)) => make_copy(CODE_THAT_STARTS_VIEW_MODS, true)?,
            (ModKind::Data, None) => make_copy(self.core_api.code_that_starts_data_mods, false)?,
            (ModKind::Data, Some(_)) => bail!(
                "it is a data mod, which never draws. It runs by itself, so it can't be in the \
                 layout or in a tab"
            ),
            (ModKind::View, None) => bail!("it is a view mod, so it can't run as a data mod"),
            (ModKind::Site, _) => bail!("a site mod has no code for this engine"),
        };
        version.file_names = copy.names().clone();
        let waiting_for_end = Rc::default();
        let calling_mod = CallingMod::new(&found_mod.id, found_mod.kind, version, &waiting_for_end);
        self.versions.borrow_mut().push(version.clone());
        let mut modules = (self.core_api.make_modules_for)(calling_mod.clone());
        let actions = Rc::new(ActionsOfView::default());
        if found_mod.kind == ModKind::View {
            let module = actions.make_module_for(&calling_mod);
            modules.push(add_note_of_open_popovers(module, &calling_mod));
        }
        let script_view = self.with_policy_for(version, modules, || {
            let application = self
                .shell_runtime
                .load_application(copy.folder(), copy.start_file())?;
            self.shell_runtime
                .mount_application(&application, window, cx)
        })?;
        Ok(RunningMod {
            version: version.name.clone(),
            calling_mod,
            folder: found_mod.folder.clone(),
            script_view,
            actions,
            other_problems: Vec::new(),
            _waiting_for_end: waiting_for_end,
            _copy: copy,
        })
    }

    /// Loading uses gpui-shell's default policy, and a view keeps the one it was
    /// loaded with, as do the views it makes. So this makes one mod's policy the
    /// default for a moment. It allows no files, network or programs, only the
    /// core functions and what [`Version::capabilities`] says.
    fn with_policy_for<Output>(
        &self,
        version: &Version,
        modules: Vec<HostModule>,
        act: impl FnOnce() -> Result<Output>,
    ) -> Result<Output> {
        /// Goes back to a default that allows nothing, also after a failure.
        struct PutBack;
        impl Drop for PutBack {
            fn drop(&mut self) {
                policy::set_default(Policy::new());
            }
        }
        let mut mod_policy = Policy::new()
            .with_application(&version.name)
            .with_capabilities(version.capabilities());
        for module in modules {
            mod_policy = mod_policy
                .with_host_module(module)
                .context("the core API is wrong")?;
        }
        let _put_back = PutBack;
        policy::set_default(mod_policy);
        act()
    }
}

/// So that nobody has to find `core/tabs` in 800 KB of GPUI.
fn split_by_core_module(declarations: &str) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut rest = String::new();
    let mut core_module: Option<(String, String)> = None;
    let mut is_about_fetch = false;
    for line in declarations.split_inclusive('\n') {
        // Ours are in a file of their own.
        is_about_fetch |= line.starts_with("interface ShellFetch");
        if is_about_fetch || line.starts_with("declare function fetch(") {
            is_about_fetch &= line.trim_end() != "}";
            continue;
        }
        let name = line.strip_prefix("declare module \"core/");
        if let Some((name, _)) = name.and_then(|name| name.split_once('"')) {
            core_module = Some((format!("core-{name}.d.ts"), String::new()));
        }
        match &mut core_module {
            Some((_, text)) => text.push_str(line),
            None => rest.push_str(line),
        }
        if line.trim_end() == "}" {
            files.extend(core_module.take());
        }
    }
    files.push(("fetch.d.ts".into(), TYPES_FOR_FETCH.into()));
    files.push(("gpui.d.ts".into(), rest));
    files
}

/// gpui-shell's own words don't say what to do about it.
fn explain_waiting(problem: String) -> String {
    problem.replace(
        "Error blocking on a promise resulted in a dead lock",
        "it has an `await` outside a function, and nothing can arrive while a file loads. Move \
         it into a function",
    )
}

/// Agents may try to share a file between mods.
fn explain_failed_import(problem: String) -> String {
    problem.replace(
        "cannot resolve module",
        "a mod can only import its own files and the modules of the browser. To use a file of \
         another mod, copy it into this mod's folder. Cannot resolve module",
    )
}

/// What to say after trying to load a mod. `running` is what runs now.
fn describe_loading(
    running: Option<&PathBuf>,
    problems: Vec<String>,
    is_new_version: bool,
) -> ModEvent {
    let because_of_problems = running.filter(|_| !problems.is_empty());
    let used_instead = because_of_problems
        .map(|_| "The previous version keeps running until this is fixed.".into());
    ModEvent::Loaded {
        problems,
        used_instead,
        warnings: Vec::new(),
        is_new_version,
        running_from: running.cloned(),
    }
}

/// One loading of a mod, in one panel or, for a data mod, in none.
#[derive(Clone, Default)]
struct Version {
    /// Different each time something is loaded.
    name: String,
    panel_id: Option<String>,
    mod_id: String,
    permissions: PermissionsOfMod,
    file_names: FileNames,
}

impl Version {
    /// gpui-shell says what running code may do, but not whose code it is. So each
    /// version may reach a network address of its own. It leads nowhere: names
    /// that end in `.invalid` are reserved for that.
    ///
    /// `fetch` has grants of its own, for exactly the websites in the mod's `mod.json`. They never
    /// go into the network hosts, which would allow every other kind of connection too.
    ///
    /// A view mod may also put text on the clipboard, the same one that Cmd+C uses. None may
    /// read it, or it could see every password that you copy.
    fn capabilities(&self) -> Capabilities {
        let address = Some(self.name.clone()).filter(|name| !name.is_empty());
        Capabilities::new()
            .network_hosts(address)
            .http_requests(
                self.permissions
                    .websites_to_fetch_from
                    .iter()
                    .map(allow_fetch),
            )
            .clipboard_write(self.panel_id.is_some())
    }

    fn owns(&self, capabilities: &Capabilities) -> bool {
        capabilities.may_reach(&self.name)
    }
}

fn allow_fetch(website: &WebsiteThatModMayUse) -> HttpRequestGrant {
    const NO_SINGLE_PATHS: [&str; 0] = [];
    let start_of_path = [website.path.as_str()];
    let grant = HttpRequestGrant::new(
        &website.host,
        METHODS_OF_FETCH,
        NO_SINGLE_PATHS,
        start_of_path,
    );
    match website.port {
        Some(port) => grant.port(port),
        None => grant,
    }
}

/// Text fields of gpui-base 0.13.0 ignore the theme's colour for selected text. They use
/// its `accent` at 40% instead, which can't be seen on white. And gpui-shell has no way
/// for a mod to choose another, so every field gets the right one when it is made.
fn show_selected_text_in_text_fields_of<Mode: InputModeKind>(cx: &mut App) {
    fn use_selection_color_of_theme<Mode: InputModeKind>(
        text_field: &mut InputBaseState<Mode>,
        cx: &mut Context<InputBaseState<Mode>>,
    ) {
        // The colours that aren't set still come from the theme.
        text_field.set_editor_style(InputEditorStyle {
            selection: Theme::global(cx).tokens.colors.selection,
            ..Default::default()
        });
        cx.notify();
    }
    cx.observe_new::<InputBaseState<Mode>>(|text_field, _, cx| {
        use_selection_color_of_theme(text_field, cx);
        cx.observe_global::<Theme>(use_selection_color_of_theme)
            .detach();
    })
    .detach();
}

/// Every view that mods have made. A mod can put views inside its own, and each
/// keeps its error to itself.
#[derive(Clone, Default)]
struct ScriptViews(Rc<RefCell<Vec<WeakEntity<ScriptView>>>>);

impl ScriptViews {
    fn collect_from_now_on(cx: &mut App) -> Self {
        let script_views = Self::default();
        let collected = script_views.clone();
        cx.observe_new::<ScriptView>(move |_, _, cx| {
            collected.0.borrow_mut().push(cx.weak_entity());
        })
        .detach();
        script_views
    }

    /// Runs `change` for all views of this version of a mod, such as to make them describe
    /// themselves again, as soon as the current update ends.
    ///
    /// A view that was only just made isn't in the list yet, and may have been drawn
    /// already. If it were left out, what it read would be forgotten with the rest, and it
    /// would miss every change from then on. GPUI does what was asked of it in order, so by
    /// the time this runs, every view that is there now is in the list.
    fn change_all_of(
        &self,
        version: String,
        change: fn(&mut ScriptView, &mut Context<ScriptView>),
        cx: &mut App,
    ) {
        let script_views = self.clone();
        cx.defer(move |cx| {
            let script_views: Vec<_> = {
                let script_views = script_views.0.borrow();
                script_views
                    .iter()
                    .filter_map(WeakEntity::upgrade)
                    .collect()
            };
            for script_view in script_views {
                if script_view.read(cx).policy().application() == version {
                    script_view.update(cx, change);
                }
            }
        });
    }

    /// Draws all of a mod again in the next frame, from what it described before.
    fn draw_again_without_running(&self, running_mod: &RunningMod, cx: &mut App) {
        let calling_mod = &running_mod.calling_mod;
        calling_mod.draws_every_component_next.set(true);
        let main_view = running_mod.script_view.clone();
        main_view.update(cx, |_, cx| cx.notify());
        self.change_all_of(running_mod.version.clone(), |_, cx| cx.notify(), cx);
    }

    /// Why views of this mod can't be drawn.
    fn draw_problems(&self, running_mod: &RunningMod, cx: &App) -> Vec<String> {
        let mut problems = Vec::new();
        self.0.borrow_mut().retain(|script_view| {
            let Some(script_view) = script_view.upgrade() else {
                return false;
            };
            let script_view = script_view.read(cx);
            if let Some(error) = script_view.build_error()
                && script_view.policy().application() == running_mod.version
            {
                let error = running_mod.calling_mod.use_original_file_names(error);
                let problem = format!("could not draw: {error}");
                if !problems.contains(&problem) {
                    problems.push(problem);
                }
            }
            true
        });
        problems
    }
}

struct RunningMod {
    /// The name of its [`Version`]. Also in the policy of its views.
    version: String,
    calling_mod: CallingMod,
    folder: PathBuf,
    script_view: Entity<ScriptView>,
    /// Empty for a data mod, which has a box for that.
    actions: Rc<ActionsOfView>,
    /// What went wrong outside `render()` while it was on trial.
    other_problems: Vec<String>,
    _waiting_for_end: Rc<WaitingForEnd>,
    /// What it runs from. Last, so that it is deleted after the mod stops.
    _copy: CopyOfMod,
}

/// The view given to the window: a mod, and perhaps a new version on trial.
struct ModPanel {
    panel_id: String,
    mod_id: String,
    size: SizeOfPanel,
    /// `None` if no copy of the mod could be loaded, or it froze.
    shown: Option<RunningMod>,
    /// Drawn out of sight, to see whether it works.
    trial: Option<RunningMod>,
    shows_only_an_error: bool,
    told_that_a_popover_is_open: bool,
    script_views: ScriptViews,
    tell: TellNews,
    place_of_system_traffic_light_buttons: PlaceOfSystemTrafficLightButtons,
}

impl ModPanel {
    fn has_something_to_show(&self, cx: &App) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|running_mod| running_mod.script_view.read(cx).snapshot().is_some())
    }

    fn has_open_popover(&self) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|running_mod| running_mod.calling_mod.has_open_popover.get())
    }

    /// Call this after the panel was drawn, because only then is it known.
    fn tell_if_popover_opened_or_closed(&mut self, cx: &mut Context<Self>) {
        let is_open = self.has_open_popover();
        if std::mem::replace(&mut self.told_that_a_popover_is_open, is_open) != is_open {
            self.tell(ModEvent::PopoverOpenedOrClosed, cx);
        }
    }

    /// Call this after the version on trial was drawn. `problems` are those from
    /// loading it.
    fn finish_trial(&mut self, mut problems: Vec<String>, cx: &mut Context<Self>) {
        let trial = self.trial.take();
        let mut drawing_problems = Vec::new();
        if let Some(trial) = &trial {
            drawing_problems = self.script_views.draw_problems(trial, cx);
            drawing_problems.extend(trial.other_problems.iter().cloned());
        }
        if self.has_something_to_show(cx) {
            problems.extend(drawing_problems);
            let is_new_version = problems.is_empty();
            if is_new_version {
                self.show(trial);
            }
            return self.tell_loaded(problems, is_new_version, cx);
        }
        let froze = drawing_problems
            .iter()
            .find(|problem| says_that_it_froze(problem));
        if let (Some(trial), Some(problem)) = (&trial, froze) {
            // Showing it would freeze the window again.
            let event = ModEvent::Froze {
                version: trial.version.clone(),
                problem: problem.clone(),
                while_loading: true,
            };
            self.show(None);
            self.tell_loaded(problems, true, cx);
            return self.tell(event, cx);
        }
        // Nothing is lost by showing it, even if it can't be drawn.
        let other_problems = trial.as_ref().map(|trial| trial.other_problems.clone());
        self.show(trial);
        self.tell_loaded(problems, true, cx);
        for problem in other_problems.unwrap_or_default() {
            self.tell(ModEvent::Failed { problem }, cx);
        }
        cx.notify();
    }

    fn show(&mut self, running_mod: Option<RunningMod>) {
        self.shown = running_mod;
        self.shows_only_an_error = false;
    }

    fn tell_loaded(&self, problems: Vec<String>, is_new_version: bool, cx: &mut Context<Self>) {
        let folder = self.shown.as_ref().map(|running_mod| &running_mod.folder);
        let mut event = describe_loading(folder, problems, is_new_version);
        if let (ModEvent::Loaded { warnings, .. }, Some(shown)) = (&mut event, &self.shown) {
            let offered = shown.actions.offered();
            for (name, gets_it) in list_actions_given_to_panels() {
                if offered.iter().any(|it| it.name == name) {
                    warnings.push(format!(
                        "its action \"{name}\" never runs, because the browser gives {gets_it} \
                         its own action with that name. Call yours something else"
                    ));
                }
            }
        }
        self.tell(event, cx);
        cx.notify();
    }

    fn tell(&self, event: ModEvent, cx: &mut Context<Self>) {
        let news = ModNews {
            panel_id: Some(&self.panel_id),
            mod_id: &self.mod_id,
            event,
        };
        (self.tell)(news, cx);
    }

    /// A mod can draw one of its views again by itself. That doesn't say whether something that
    /// a component noted before is still so. No code of the mod runs for this.
    fn draw_again_if_notes_may_be_old(&self, cx: &mut Context<Self>) {
        if let Some(shown) = &self.shown
            && shown.calling_mod.may_have_old_notes_of_components()
        {
            self.script_views.draw_again_without_running(shown, cx);
        }
    }

    fn tell_how_drawing_went(&mut self, cx: &mut Context<Self>) {
        self.draw_again_if_notes_may_be_old(cx);
        let has_something_to_show = self.has_something_to_show(cx);
        let Some(shown) = &self.shown else {
            return;
        };
        let mut problems = self.script_views.draw_problems(shown, cx);
        if let Some(problem) = problems.iter().find(|problem| says_that_it_froze(problem)) {
            let event = ModEvent::Froze {
                version: shown.version.clone(),
                problem: problem.clone(),
                while_loading: false,
            };
            self.show(None);
            cx.notify();
            return self.tell(event, cx);
        }
        let shows_only_an_error = !problems.is_empty() && !has_something_to_show;
        if self.shows_only_an_error != shows_only_an_error {
            self.shows_only_an_error = shows_only_an_error;
            cx.notify();
        }
        // These don't stop it from drawing.
        if let Some(shown) = &self.shown {
            let calling_mod = &shown.calling_mod;
            for noted in [
                &calling_mod.problems_while_drawing,
                &calling_mod.problems_of_components,
            ] {
                problems.extend(noted.borrow().iter().cloned());
            }
        }
        let mut warnings = self.find_mistakes_in_look(cx);
        if let Some(shown) = &self.shown {
            let noted = shown.calling_mod.warnings_of_components.borrow();
            warnings.extend(noted.iter().cloned());
        }
        self.tell(ModEvent::Drawn { problems, warnings }, cx);
    }

    /// What is drawn around the box that you see, such as a margin, still belongs to a
    /// panel of this size. It can't be seen, but it catches clicks. Then the outermost
    /// element usually has no background.
    fn find_mistakes_in_look(&self, cx: &App) -> Vec<String> {
        let shown = self
            .shown
            .as_ref()
            .filter(|_| self.size == SizeOfPanel::OfTheMod);
        let has_invisible_edge = shown.is_some_and(|shown| {
            let script_view = shown.script_view.read(cx);
            let described = script_view.snapshot().map(|snapshot| snapshot.debug_tree());
            described.is_some_and(|described| is_plain_element_without_background(&described))
        });
        let warning = has_invisible_edge.then(|| NO_BACKGROUND.to_string());
        warning.into_iter().collect()
    }
}

const NO_BACKGROUND: &str = "the outermost element that render() returns has no background. In a \
     frameless panel, that element should be the box you see. Empty space around it can't be \
     seen, but it catches clicks";

/// Reads what gpui-shell says about a view. Its first line is the outermost element, with
/// everything that was called on it.
fn is_plain_element_without_background(described: &str) -> bool {
    let outermost = described.lines().next().unwrap_or_default();
    let name = outermost.split(' ').next().unwrap_or_default();
    ["div", "h_flex", "v_flex"].contains(&name) && !outermost.contains(" .bg[")
}

impl Render for ModPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = cx.weak_entity();
        cx.defer(move |cx| {
            panel
                .update(cx, Self::tell_if_popover_opened_or_closed)
                .ok();
        });
        let is_given = self.size == SizeOfPanel::Given;
        // In a row, what a mod draws is as wide as it wants, and narrower if it must be.
        let fit_the_mod = |area: gpui::Div| area.flex().min_w_0().min_h_0();
        let shown = self.shown.as_ref().map(|running_mod| {
            div()
                .debug_selector(|| "mod-contents".into())
                .when(is_given || self.shows_only_an_error, |contents| {
                    contents.overflow_hidden()
                })
                // gpui-shell shows a large message of its own if a mod has never
                // been drawn. It must still be laid out, because that is how it
                // tries again.
                .map(|contents| match self.shows_only_an_error {
                    true => contents.h_0(),
                    false if is_given => contents.size_full(),
                    false => fit_the_mod(contents),
                })
                .child(MarkedAsDrawing {
                    calling_mod: running_mod.calling_mod.clone(),
                    script_view: running_mod.script_view.clone().into_any_element(),
                    panel: cx.weak_entity(),
                    place_of_system_traffic_light_buttons: self
                        .place_of_system_traffic_light_buttons
                        .clone(),
                })
        });
        let trial = self.trial.as_ref().map(|running_mod| {
            let out_of_sight = DrawnOutOfSight {
                calling_mod: running_mod.calling_mod.clone(),
                script_view: running_mod.script_view.clone().into_any_element(),
            };
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(out_of_sight)
        });
        div()
            .relative()
            .map(|panel| match is_given {
                true => panel.size_full(),
                false => fit_the_mod(panel),
            })
            .children(shown)
            .children(trial)
    }
}

/// Runs all of a mod's drawing code, at the size of its panel, but shows nothing.
struct DrawnOutOfSight {
    calling_mod: CallingMod,
    script_view: AnyElement,
}

impl Element for DrawnOutOfSight {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let space = bounds.size.map(AvailableSpace::Definite);
        let script_view = &mut self.script_view;
        // It isn't on screen, so it doesn't decide where the buttons are.
        while_noting_system_traffic_light_buttons_in(None, || {
            self.calling_mod
                .while_drawing(|| script_view.prepaint_as_root(bounds.origin, space, window, cx))
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

/// Draws a mod's view, and lets its core functions know meanwhile that it is
/// drawing. gpui-shell keeps that to itself.
struct MarkedAsDrawing {
    calling_mod: CallingMod,
    script_view: AnyElement,
    panel: WeakEntity<ModPanel>,
    place_of_system_traffic_light_buttons: PlaceOfSystemTrafficLightButtons,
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
        self.calling_mod.begin_drawing();
        // Each one that is still open notes it again.
        self.calling_mod.has_open_popover.set(false);
        let script_view = &mut self.script_view;
        let layout = self
            .calling_mod
            .while_drawing(|| script_view.request_layout(window, cx));
        // GPUI ignores requests to redraw while it is drawing.
        let panel = self.panel.clone();
        cx.defer(move |cx| {
            panel.update(cx, ModPanel::tell_how_drawing_went).ok();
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
        // Found again, because everything in the panel is drawn again now.
        let place = self.place_of_system_traffic_light_buttons.clone();
        place.set(None);
        while_noting_system_traffic_light_buttons_in(Some(place), || {
            self.calling_mod
                .while_drawing(|| script_view.prepaint(window, cx))
        });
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
    use crate::mod_finder::ModCode;
    use crate::reactivity::read;
    use crate::temporary_folder::TemporaryFolder;
    use gpui::{HeadlessAppContext, Modifiers, TestAppContext, VisualTestContext, point, px, size};
    use gpui_shell::{HostError, HostValue};
    use std::sync::Arc;

    /// Runs mods that can import `note`, `change` and `readFact` from `core/test`.
    struct Setup {
        folder: TemporaryFolder,
        runtime: Rc<ModRuntime>,
        /// What mods passed to `note`, after their ID.
        notes: Rc<RefCell<Vec<String>>>,
        told: Rc<RefCell<Told>>,
    }

    /// What every mod of [`Setup::write_mod`] reads.
    const FACT: &str = "fact";

    /// Any key will do, and this one can have a name.
    fn fact(name: &str) -> Key {
        Key::DataMod(name.into())
    }

    /// The latest that the runtime said about the only panel.
    #[derive(Default)]
    struct Told {
        loading: Vec<String>,
        used_instead: Option<String>,
        is_new_version: bool,
        drawing: Vec<String>,
        other_failures: Vec<String>,
        said: Vec<String>,
        times_a_popover_opened_or_closed: usize,
        /// Each time it froze: what was wrong, and whether it never worked.
        frozen: Vec<(String, bool)>,
    }

    impl Setup {
        fn new(cx: &mut TestAppContext) -> Self {
            let setup = cx.update(Self::new_in_app);
            setup.folder.quit_before_deleting(cx);
            setup
        }

        fn new_in_app(cx: &mut App) -> Self {
            let notes = Rc::new(RefCell::new(Vec::new()));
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
                            .function("readFact", |arguments| {
                                read(fact(arguments.string(0)?));
                                Ok(HostValue::Null)
                            })
                            .declarations(
                                "export function note(text: string): void;\n\
                                 export function change(): void;\n\
                                 export function readFact(name: string): void;",
                            );
                        vec![module]
                    }
                }),
                make_modules_for_types: Box::new(|_| {
                    let declarations = "export function note(text: string): void;";
                    let module = HostModule::new("core/test").declarations(declarations);
                    vec![module.function("note", |_| Ok(HostValue::Null))]
                }),
                // Enough to see a data mod start.
                code_that_starts_data_mods: r#"import start from "ENTRY_OF_THE_MOD";
export default class { init() { start(); } }"#,
                component_library: ModuleInJavaScript {
                    name: "core/test-library",
                    first_file: "index.js",
                    files: &[(
                        "index.js",
                        "import { note } from 'core/test';\n\
                         export const noteTwice = (text) => { note(text); note(text); };\n\
                         export const fail = () => { throw new Error('in the library'); };",
                    )],
                },
            };
            let told = Rc::new(RefCell::new(Told::default()));
            let heard = told.clone();
            let tell = move |news: ModNews, _: &mut App| {
                let mut told = heard.borrow_mut();
                match news.event {
                    ModEvent::Loaded {
                        problems,
                        used_instead,
                        is_new_version,
                        ..
                    } => {
                        if is_new_version {
                            told.other_failures.clear();
                        }
                        told.loading = problems;
                        told.used_instead = used_instead;
                        told.is_new_version = is_new_version;
                    }
                    ModEvent::Drawn { problems, .. } => told.drawing = problems,
                    ModEvent::PopoverOpenedOrClosed => {
                        told.times_a_popover_opened_or_closed += 1;
                    }
                    ModEvent::Failed { problem } => told.other_failures.push(problem),
                    ModEvent::Froze {
                        problem,
                        while_loading,
                        ..
                    } => told.frozen.push((problem, while_loading)),
                    ModEvent::Said { level, text } => {
                        told.said.push(format!("{} {level}: {text}", news.mod_id));
                    }
                }
            };
            gpui_shell::init(cx);
            let runtime =
                ModRuntime::new(core_api, FrozenComponentRegistry::default(), tell, cx).unwrap();
            Self {
                folder: TemporaryFolder::new(),
                runtime,
                notes,
                told,
            }
        }

        /// What the change notifier causes when a mod may have read this with `readFact`.
        fn change_fact(&self, name: &str, cx: &mut App) {
            self.runtime.redraw_mods_that_read(&fact(name), cx);
        }

        /// Writes a mod that reads [`FACT`] and draws one large area, which can be clicked.
        fn write_mod(&self, folder: &str, render: &str, on_click: &str) -> FoundMod {
            self.write_mod_file(
                folder,
                &format!(
                    r#"import {{ View, div }} from "gpui-kit";
import {{ note, change, readFact }} from "core/test";
export default class TestMod extends View {{
  render(cx) {{ readFact("{FACT}");
    {render}
    return div().id("area").size_full().on_click((event, cx) => {{ {on_click} }});
  }}
}}"#
                ),
            )
        }

        fn write_mod_file(&self, folder: &str, code: &str) -> FoundMod {
            self.folder.write(&format!("{folder}/main.js"), code);
            FoundMod {
                title: None,
                description: None,
                id: "test-mod".into(),
                kind: ModKind::View,
                folder: self.folder.path().join(folder),
                code: Some(ModCode {
                    entry_file: "main.js".into(),
                    core_version: "1".into(),
                    permissions: PermissionsOfMod::default(),
                }),
                permissions: Vec::new(),
                commands_on_this_mac: std::collections::BTreeMap::new(),
            }
        }

        /// Opens a window filled by this mod.
        fn start<'a>(
            &self,
            found: Result<FoundMod, ModFailure>,
            cx: &'a mut TestAppContext,
        ) -> &'a mut VisualTestContext {
            let runtime = self.runtime.clone();
            let panel_id = match &found {
                Ok(found_mod) => found_mod.id.clone(),
                Err(failure) => failure.mod_id.clone(),
            };
            let (_, cx) = cx.add_window_view(move |window, cx| TestWindow {
                mod_view: runtime.start_mod(&panel_id, SizeOfPanel::Given, found, window, cx),
            });
            cx
        }

        fn take_notes(&self) -> Vec<String> {
            self.notes.take()
        }

        fn problems(&self) -> Vec<String> {
            let told = self.told.borrow();
            let problems = told.loading.iter().chain(&told.drawing);
            problems.chain(&told.other_failures).cloned().collect()
        }

        fn only_problem(&self) -> String {
            let problems = self.problems();
            assert_eq!(problems.len(), 1, "{problems:?}");
            problems[0].clone()
        }

        /// Loads the mod again, from this.
        fn reload(&self, found: Result<FoundMod, ModFailure>, cx: &mut VisualTestContext) {
            let window = cx.window_handle();
            let mods = vec![("test-mod".to_string(), found)];
            self.runtime
                .reload_mods(mods, window, &mut cx.to_async())
                .unwrap();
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

    /// The first is above the second, and gets the clicks.
    struct TwoPanels([AnyView; 2]);

    impl Render for TwoPanels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let [first, second] = self.0.clone();
            let second = div().absolute().size_full().child(second);
            div()
                .size_full()
                .child(second)
                .child(div().absolute().size_full().child(first))
        }
    }

    fn click(cx: &mut VisualTestContext) {
        cx.simulate_click(point(px(300.), px(500.)), Modifiers::default());
    }

    #[gpui::test]
    fn many_changes_run_render_once_and_drawing_again_does_not(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", r#"note("drew");"#, "");
        let cx = setup.start(Ok(found_mod), cx);
        assert_eq!(setup.take_notes(), ["test-mod drew"]);

        cx.update(|_, cx| {
            for _ in 0..100 {
                setup.change_fact(FACT, cx);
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
        setup.start(Ok(second), cx);
        let cx = setup.start(Ok(first), cx);
        setup.take_notes();

        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
        cx.update(|_, cx| setup.change_fact(FACT, cx));
        let mut notes = setup.take_notes();
        notes.sort();
        assert_eq!(notes, ["other-mod drew", "test-mod drew"]);
    }

    #[gpui::test]
    fn a_change_works_in_a_click_but_not_in_render(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", "", r#"change(); note("changed");"#);
        let cx = setup.start(Ok(found_mod), cx);
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod changed"]);
        assert!(setup.problems().is_empty());

        let found_mod = setup.write_mod("bad", "change();", "");
        let cx = setup.start(Ok(found_mod), cx);
        cx.run_until_parked();
        let failure = setup.only_problem();
        assert!(failure.contains("not while drawing"), "{failure}");
        assert!(failure.contains("bad/main.js:5:"), "{failure}");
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
        let cx = setup.start(Ok(found_mod), cx);
        assert!(setup.problems().is_empty());

        cx.update(|_, cx| setup.change_fact(FACT, cx));
        cx.run_until_parked();
        assert!(setup.only_problem().contains("oh no"));
        // The last good view still works.
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);

        cx.update(|_, cx| setup.change_fact(FACT, cx));
        cx.run_until_parked();
        assert!(setup.problems().is_empty());
    }

    #[gpui::test]
    fn a_mod_that_has_never_drawn_shows_nothing(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod(
            "mod",
            r#"this.draws = (this.draws ?? 0) + 1;
               if (this.draws === 1) throw new Error("oh no");"#,
            r#"note("clicked");"#,
        );
        let cx = setup.start(Ok(found_mod), cx);
        cx.run_until_parked();
        assert!(setup.only_problem().contains("oh no"));
        let contents = cx.debug_bounds("mod-contents").unwrap();
        assert_eq!(contents.size.height, px(0.));

        // It still gets another chance.
        cx.update(|_, cx| setup.change_fact(FACT, cx));
        cx.run_until_parked();
        assert!(setup.problems().is_empty());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
    }

    #[gpui::test]
    fn a_mod_that_does_not_load_says_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let wrong_version = FoundMod {
            code: Some(ModCode {
                entry_file: "main.js".into(),
                core_version: "99".into(),
                permissions: PermissionsOfMod::default(),
            }),
            ..setup.write_mod("version", "", "")
        };
        let downloads = setup.write_mod("downloads", "", "");
        setup.folder.write("downloads/gpui-shell.json", "{}");
        let no_entry = FoundMod {
            code: Some(ModCode {
                entry_file: "missing.js".into(),
                core_version: "1".into(),
                permissions: PermissionsOfMod::default(),
            }),
            ..setup.write_mod("entry", "", "")
        };
        let start_error = "import { View } from \"gpui-kit\";\n\
                           export default class extends View { init() { throw new Error(\"no\"); } }";
        let bad_mods = [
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
        for (found_mod, expected) in bad_mods {
            let folder = found_mod.folder.display().to_string();
            setup.start(Ok(found_mod), cx);
            let problem = setup.only_problem();
            assert!(problem.contains(expected), "{problem}");
            assert!(problem.contains(&folder), "{problem}");
            assert_eq!(setup.told.borrow().used_instead, None);
        }
    }

    #[gpui::test]
    fn a_view_mod_can_import_a_module_in_javascript(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let code = r#"import { View, div } from "gpui-kit";
import { noteTwice, fail } from "core/test-library";
export default class Mod extends View {
  init() { noteTwice("hi"); }
  render() { return div().id("area").size_full().on_click(() => fail()); }
}"#;
        let found_mod = setup.write_mod_file("mod", code);
        setup.start(Ok(found_mod), cx);
        assert_eq!(setup.told.borrow().loading, [""; 0]);
        assert_eq!(*setup.notes.borrow(), ["test-mod hi", "test-mod hi"]);
    }

    #[gpui::test]
    fn importing_from_another_mod_says_what_to_do(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        setup.folder.write("other/row.js", "export const row = 1;");
        let code = r#"import { row } from "../other/row.js";"#;
        let found_mod = setup.write_mod_file("mod", code);
        setup.start(Ok(found_mod), cx);
        let told = setup.told.borrow();
        let problem = &told.loading[0];
        assert!(
            problem.contains("copy it into this mod's folder"),
            "{problem}"
        );
        assert!(problem.contains("../other/row.js"), "{problem}");
    }

    #[gpui::test]
    fn a_mod_that_is_not_installed_says_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let not_installed = ModFailure {
            mod_id: "test-mod".into(),
            message: "not installed".into(),
        };
        let cx = setup.start(Err(not_installed), cx);
        assert_eq!(setup.only_problem(), "not installed");
        assert_eq!(setup.told.borrow().used_instead, None);

        // Then someone adds it.
        let found_mod = setup.write_mod("mod", "", r#"note("clicked");"#);
        setup.reload(Ok(found_mod), cx);
        assert!(setup.problems().is_empty());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
    }

    #[gpui::test]
    fn a_new_version_takes_over_once_it_has_drawn(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let old = setup.write_mod("mod", "", r#"note("old");"#);
        let cx = setup.start(Ok(old), cx);
        let new = setup.write_mod("mod", r#"note("drew");"#, r#"note("new");"#);
        setup.reload(Ok(new), cx);
        assert_eq!(setup.take_notes(), ["test-mod drew"]);
        assert!(setup.problems().is_empty());
        assert!(setup.told.borrow().is_new_version);
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod new"]);
    }

    #[gpui::test]
    fn a_new_version_that_fails_changes_nothing(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let old = setup.write_mod(
            "mod",
            "this.clicks ??= 0;",
            r#"this.clicks += 1; note(`${this.clicks}`);"#,
        );
        let cx = setup.start(Ok(old.clone()), cx);
        let inner_view = r#"import { View, div } from "gpui-kit";
class Inner extends View { render() { throw new Error("oh no"); } }
export default class Outer extends View {
  init(props, cx) { this.inner = cx.new(Inner, {}); }
  render() { return div().child(this.inner); }
}"#;
        for (count, (code, expected)) in [
            ("export default class {", "mod/main.js:1"),
            ("", "export default"),
            (
                "import { View } from \"gpui-kit\";\n\
                 export default class extends View {\n\
                 render() { return missing(); } }",
                "mod/main.js:3",
            ),
            (inner_view, "mod/main.js:2"),
        ]
        .into_iter()
        .enumerate()
        {
            setup.write_mod_file("mod", code);
            setup.reload(Ok(old.clone()), cx);
            let problem = setup.only_problem();
            assert!(problem.contains(expected), "{problem}");
            let told = setup.told.borrow();
            assert!(!told.is_new_version);
            let used_instead = told.used_instead.as_ref().unwrap();
            assert!(used_instead.contains("previous version"));
            drop(told);
            // Its state is still there too.
            click(cx);
            assert_eq!(setup.take_notes(), [format!("test-mod {}", count + 1)]);
        }

        let fixed = setup.write_mod("mod", "", r#"note("fixed");"#);
        setup.reload(Ok(fixed), cx);
        assert!(setup.problems().is_empty());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod fixed"]);
    }

    #[gpui::test]
    fn errors_in_clicks_are_told_until_the_mod_is_reloaded(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let bad = setup.write_mod(
            "mod",
            "",
            r#"console.log("clicked", 1); console.error("hm"); missing();"#,
        );
        let other = FoundMod {
            id: "other-mod".into(),
            ..setup.write_mod("other", "", r#"throw "no stack";"#)
        };
        let cx = setup.start(Ok(bad), cx);
        click(cx);
        cx.run_until_parked();
        let problem = setup.only_problem();
        assert!(problem.contains("missing"), "{problem}");
        assert!(problem.contains("mod/main.js:6:"), "{problem}");
        // These aren't problems, whatever they say.
        let said = setup.told.borrow_mut().said.split_off(0);
        assert_eq!(said, ["test-mod info: clicked 1", "test-mod error: hm"]);

        let fixed = setup.write_mod("mod", "", "");
        setup.reload(Ok(fixed), cx);
        assert!(setup.problems().is_empty());

        // Even something without a file or line comes from the right mod.
        let cx = setup.start(Ok(other), cx);
        click(cx);
        cx.run_until_parked();
        assert!(setup.only_problem().contains("no stack"));
    }

    #[gpui::test]
    fn a_new_version_whose_rows_fail_is_refused(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let old = setup.write_mod("mod", "", r#"note("old");"#);
        let cx = setup.start(Ok(old.clone()), cx);
        setup.write_mod_file(
            "mod",
            r#"import { View, uniform_list, div } from "gpui-kit";
export default class Rows extends View {
  render() {
    return uniform_list("rows", 100, (index) => `${index}`, () => { throw new Error("bad row"); }).size_full();
  }
}"#,
        );
        setup.reload(Ok(old), cx);
        assert!(
            setup.problems()[0].contains("bad row"),
            "{:?}",
            setup.problems()
        );
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod old"]);
    }

    #[gpui::test]
    fn a_view_that_takes_too_long_is_taken_away(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let loops_when_drawn = setup.write_mod(
            "draw",
            r#"note("drew"); if (this.stuck) while (true) {}"#,
            "this.stuck = true; cx.notify();",
        );
        let loops_when_clicked = setup.write_mod("click", r#"note("drew");"#, "while (true) {}");
        for (found_mod, expected) in [
            (loops_when_drawn, "render() ran for"),
            (loops_when_clicked, "click/main.js:6"),
        ] {
            let cx = setup.start(Ok(found_mod), cx);
            click(cx);
            cx.run_until_parked();
            let frozen = std::mem::take(&mut setup.told.borrow_mut().frozen);
            let [(problem, while_loading)] = &frozen[..] else {
                panic!("{frozen:?}");
            };
            assert!(problem.contains(expected), "{problem}");
            assert!(!while_loading);
            assert!(setup.problems().is_empty());
            // Nothing is left that could freeze the window again.
            setup.take_notes();
            cx.update(|window, cx| {
                setup.change_fact(FACT, cx);
                window.refresh();
            });
            click(cx);
            cx.run_until_parked();
            assert!(setup.take_notes().is_empty());
            assert!(setup.told.borrow().frozen.is_empty());

            // Trying it again shows nothing if it freezes while it loads.
            let stuck = setup.write_mod("mod", "while (true) {}", "");
            setup.reload(Ok(stuck.clone()), cx);
            let frozen = std::mem::take(&mut setup.told.borrow_mut().frozen);
            assert_eq!(frozen.len(), 1);
            assert!(frozen[0].1);

            let fixed = setup.write_mod("mod", r#"note("drew");"#, "");
            setup.reload(Ok(fixed), cx);
            assert!(setup.problems().is_empty());
            setup.take_notes();
            cx.update(|_, cx| setup.change_fact(FACT, cx));
            assert_eq!(setup.take_notes(), ["test-mod drew"]);

            // Now there is something to keep.
            setup.write_mod("mod", "while (true) {}", "");
            setup.reload(Ok(stuck), cx);
            assert!(!setup.told.borrow().is_new_version);
            assert!(setup.only_problem().contains("was stopped"));
            assert!(setup.told.borrow().frozen.is_empty());
            setup.told.take();
        }
    }

    const VIEW_INSIDE_A_VIEW: &str = r#"import { View, div } from "gpui-kit";
import { note, readFact } from "core/test";
class Inner extends View { render() { note("inner"); readFact("of inner"); return div(); } }
export default class Outer extends View {
  init(props, cx) { this.inner = cx.new(Inner, {}); }
  render() { note("outer"); readFact("of outer"); return div().child(this.inner); }
}"#;

    #[gpui::test]
    fn views_inside_a_mod_are_drawn_again_too(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod_file("mod", VIEW_INSIDE_A_VIEW);
        let cx = setup.start(Ok(found_mod), cx);
        for name in ["of outer", "of inner", "of outer"] {
            setup.take_notes();
            cx.update(|_, cx| setup.change_fact(name, cx));
            let notes = setup.take_notes();
            assert_eq!(notes, ["test-mod outer", "test-mod inner"], "{name}");
        }
    }

    #[gpui::test]
    fn what_a_mod_stopped_reading_runs_it_once_more_at_most(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod(
            "mod",
            r#"note("drew"); if (!this.isClosed) readFact("open section");"#,
            "this.isClosed = true; cx.notify();",
        );
        let cx = setup.start(Ok(found_mod), cx);
        click(cx);
        setup.take_notes();
        // After the click only one view ran, and another may still show the fact.
        cx.update(|_, cx| setup.change_fact("open section", cx));
        assert_eq!(setup.take_notes(), ["test-mod drew"]);
        cx.update(|_, cx| setup.change_fact("open section", cx));
        assert!(setup.take_notes().is_empty());
        cx.update(|_, cx| setup.change_fact(FACT, cx));
        assert_eq!(setup.take_notes(), ["test-mod drew"]);
    }

    #[gpui::test]
    fn what_rows_of_a_long_list_read_counts_too(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod_file(
            "mod",
            r#"import { View, uniform_list, div } from "gpui-kit";
import { note, readFact } from "core/test";
export default class Rows extends View {
  render() {
    note("drew");
    const drawRows = ({ start, end }) => {
      readFact("of row");
      return Array.from({ length: end - start }, () => div().h(20));
    };
    return uniform_list("rows", 3, (index) => `${index}`, drawRows).size_full();
  }
}"#,
        );
        let cx = setup.start(Ok(found_mod), cx);
        cx.run_until_parked();
        for _ in 0..3 {
            setup.take_notes();
            cx.update(|_, cx| setup.change_fact("of row", cx));
            assert_eq!(setup.take_notes(), ["test-mod drew"]);
        }
        assert!(setup.problems().is_empty(), "{:?}", setup.problems());
    }

    /// GPUI says that there is a new view only when the update ends, which may be after the
    /// view was drawn. Here both views are drawn, and something changes, before that.
    #[gpui::test]
    fn a_change_just_after_a_mod_started_is_not_lost(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod_file("mod", VIEW_INSIDE_A_VIEW);
        let cx = cx.add_empty_window();
        let both = ["test-mod outer", "test-mod inner"];
        cx.update(|window, cx| {
            let runtime = &setup.runtime;
            let mod_view =
                runtime.start_mod("test-mod", SizeOfPanel::Given, Ok(found_mod), window, cx);
            window.replace_root(cx, |_, _| TestWindow { mod_view });
            window.draw(cx).clear(cx);
            assert_eq!(setup.take_notes(), both);
            setup.change_fact("of outer", cx);
            window.draw(cx).clear(cx);
            assert_eq!(setup.take_notes(), ["test-mod outer"]);
        });
        // What the inner view read was forgotten in that drawing, so it had to run too.
        assert!(setup.take_notes().contains(&both[1].into()));
        for name in ["of inner", "of outer", "of inner"] {
            cx.update(|_, cx| setup.change_fact(name, cx));
            assert_eq!(setup.take_notes(), both, "{name}");
        }
    }

    #[gpui::test]
    fn a_drawing_lasts_until_all_of_the_mod_is_drawn_again(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", "", "cx.notify();");
        let cx = setup.start(Ok(found_mod), cx);
        let panel = setup.runtime.panels.borrow()["test-mod"].clone();
        let calling_mod = cx.update(|_, cx| {
            let panel = panel.upgrade().unwrap();
            let shown = panel.read(cx).shown.as_ref().unwrap();
            shown.calling_mod.clone()
        });
        assert!(calling_mod.current_drawing().is_none());
        let first = calling_mod.while_drawing(|| calling_mod.current_drawing().unwrap());

        // Only the view that asked is drawn again, so others may still show it.
        click(cx);
        cx.run_until_parked();
        assert!(first.upgrade().is_some());
        cx.update(|_, cx| {
            setup.change_fact(FACT, cx);
            assert!(first.upgrade().is_some());
        });
        cx.run_until_parked();
        assert!(first.upgrade().is_none());
    }

    #[gpui::test]
    fn a_data_mod_runs_without_a_panel_until_it_is_dropped(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let data_mod = |folder: &str, code: &str| FoundMod {
            kind: ModKind::Data,
            ..setup.write_mod_file(folder, code)
        };
        let throws = data_mod("throws", "export default () => {\n  missing();\n};");
        let draws = data_mod("draws", r#"import { div } from "gpui-kit";"#);
        let view = setup.write_mod("view", "", "");
        let good = data_mod(
            "good",
            r#"import { note } from "core/test";
import { text } from "./parts/text.js";
export default () => { note(text); console.log(text); };"#,
        );
        setup
            .folder
            .write("good/parts/text.js", "export const text = 'started';");

        let in_a_panel = setup.start(Ok(good.clone()), cx);
        assert!(setup.only_problem().contains("can't be in the layout"));
        let start = |found_mod: FoundMod, cx: &mut VisualTestContext| {
            let runtime = &setup.runtime;
            cx.update(|window, cx| runtime.start_data_mod("test-mod", Ok(found_mod), window, cx))
        };
        for (found_mod, expected) in [
            (throws, "/throws/main.js:2"),
            (
                draws,
                "/draws/main.js:1: a data mod can't import \"gpui-kit\"",
            ),
            (view, "it is a view mod"),
        ] {
            assert!(start(found_mod, in_a_panel).is_none());
            let problem = setup.told.borrow().loading.join("\n");
            assert!(problem.contains(expected), "{problem}");
            assert!(!problem.contains("describe-browser-mods-"), "{problem}");
        }
        let running = start(good.clone(), in_a_panel);
        in_a_panel.run_until_parked();
        assert_eq!(setup.take_notes(), ["test-mod started"]);
        assert_eq!(
            setup.told.borrow().said,
            ["test-mod info: started".to_string()]
        );
        assert_eq!(setup.told.borrow().loading, [""; 0]);

        let copy = &running.as_ref().unwrap().running_mod._copy;
        let copied_to = copy.folder().to_path_buf();
        assert!(copied_to.exists());
        let script_view = running
            .as_ref()
            .unwrap()
            .running_mod
            .script_view
            .downgrade();
        in_a_panel.update(|_, _| drop(running));
        in_a_panel.run_until_parked();
        assert!(script_view.upgrade().is_none());
        assert!(!copied_to.exists());

        // When the app quits, nothing is dropped.
        let running = in_a_panel.update(|window, cx| {
            let runtime = &setup.runtime;
            runtime.start_data_mod("test-mod", Ok(good), window, cx)
        });
        let copies = setup.runtime.folder_for_copies.path().to_path_buf();
        assert!(copies.exists());
        // The window closes too, so this can't use it.
        TestAppContext::update(in_a_panel, |cx| cx.shutdown());
        assert!(!copies.exists());
        drop(running);
    }

    /// Looks at real pixels, because a test can't ask GPUI for the shapes that it drew.
    #[test]
    fn selected_text_in_text_fields_can_be_seen() {
        for (field, state) in [("Input", "InputState"), ("Textarea", "TextareaState")] {
            let text_system = Arc::new(gpui::NoopTextSystem::new());
            let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
                gpui_platform::current_headless_renderer()
            });
            let setup = cx.update(Setup::new_in_app);
            let found_mod = setup.write_mod_file(
                "mod",
                &format!(
                    r##"import {{ View, div }} from "gpui-kit";
import {{ {field}, {state} }} from "gpui-base";
export default class TestMod extends View {{
  init() {{
    this.field = {state}.new({{}});
    this.field.set_value("some text to select");
  }}
  render() {{ return div().size_full().bg("#ffffff").child({field}.new(this.field).h(40)); }}
}}"##
                ),
            );
            let runtime = setup.runtime.clone();
            let window = cx
                .open_window(size(px(400.), px(200.)), |window, cx| {
                    let mod_view = runtime.start_mod(
                        "test-mod",
                        SizeOfPanel::Given,
                        Ok(found_mod),
                        window,
                        cx,
                    );
                    cx.new(|_| TestWindow { mod_view })
                })
                .unwrap()
                .into();
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| {
                window.activate_window();
                window.draw(cx).clear(cx);
                window.focus_next(cx);
                window.draw(cx).clear(cx);
            })
            .unwrap();
            cx.run_until_parked();

            // Blue is the theme's colour for selected text, and nothing else here has one.
            let count_blue_pixels = |cx: &mut HeadlessAppContext| {
                let picture = cx.capture_screenshot(window).unwrap();
                let is_blue = |pixel: &&image::Rgba<u8>| pixel[2] > pixel[0].saturating_add(30);
                picture.pixels().filter(is_blue).count()
            };
            assert_eq!(count_blue_pixels(&mut cx), 0, "{field}");
            cx.update_window(window, |_, window, cx| {
                window.dispatch_action(Box::new(gpui_base::input::SelectAll), cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert!(count_blue_pixels(&mut cx) > 1000, "{field}");
            assert!(setup.problems().is_empty(), "{:?}", setup.problems());
        }
    }

    #[gpui::test]
    fn it_is_known_which_panel_has_an_open_popover(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let popovers = [
            r#"Popover.new("popover").open(isOpen).trigger(trigger()).content(content())"#,
            r#"Popup.new("popup", trigger()).when(isOpen, (popup) => popup.content(content()))"#,
            r#"Select.new("select").open(isOpen).track_focus(this.focus)
                .child(Popup.new("list", trigger()).when(isOpen, (list) => list.content(content())))"#,
            // The inner one is always open, but only drawn while the outer one is.
            r#"Popover.new("outer").open(isOpen).trigger(trigger()).content(div()
                .child(Popover.new("inner").open(true).trigger(trigger()).content(content())))"#,
        ];
        for popover in popovers {
            let found_mod = setup.write_mod_file(
                "mod",
                &format!(
                    r#"import {{ View, div }} from "gpui-kit";
import {{ Popover, Popup, Select }} from "gpui-base";
const trigger = () => div().size(20);
const content = () => div().size(50);
export default class TestMod extends View {{
  init(props, cx) {{ this.focus = cx.focus_handle(); }}
  render(cx) {{
    const isOpen = this.isOpen === true;
    return div().id("area").size_full().child({popover})
      .on_click((event, cx) => {{ this.isOpen = !isOpen; cx.notify(); }});
  }}
}}"#
                ),
            );
            // The other one draws in the same window, and has none open.
            let other = setup.write_mod("other", "", "");
            let cx = cx.add_empty_window();
            let runtime = setup.runtime.clone();
            let views = cx.update(|window, cx| {
                [("test-mod", found_mod), ("other", other)].map(|(panel, found_mod)| {
                    runtime.start_mod(panel, SizeOfPanel::Given, Ok(found_mod), window, cx)
                })
            });
            cx.update(|window, cx| {
                window.replace_root(cx, |_, _| TwoPanels(views));
            });
            cx.run_until_parked();
            let frame = |cx: &mut VisualTestContext| {
                for _ in 0..3 {
                    cx.update(|window, cx| window.simulate_next_frame(cx));
                    cx.run_until_parked();
                }
            };
            let has_open = |panel: &str, cx: &mut VisualTestContext| {
                cx.update(|_, cx| setup.runtime.has_open_popover(panel, cx))
            };
            let take_times_told = || {
                let mut told = setup.told.borrow_mut();
                std::mem::take(&mut told.times_a_popover_opened_or_closed)
            };
            for _ in 0..2 {
                frame(cx);
                assert!(!has_open("test-mod", cx), "{popover}");
                click(cx);
                frame(cx);
                assert!(has_open("test-mod", cx), "{popover}");
                assert!(!has_open("other", cx));
                assert_eq!(take_times_told(), 1);
                // Drawing it again changes nothing.
                cx.update(|window, _| window.refresh());
                frame(cx);
                assert!(has_open("test-mod", cx));
                assert_eq!(take_times_told(), 0);
                click(cx);
                frame(cx);
                assert!(!has_open("test-mod", cx), "{popover}");
                assert_eq!(take_times_told(), 1);
            }
            assert!(setup.problems().is_empty(), "{:?}", setup.problems());
        }
    }

    #[gpui::test]
    fn wrong_content_of_a_popover_is_reported_in_the_mods_own_file(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        // This one changes the popovers, for the other one too.
        let first = setup.write_mod("first", "", "");
        setup.start(Ok(first), cx);
        // What gpui-shell itself says about each.
        let undefined = ("undefined", "cannot read property '__id' of undefined");
        let text = ("'text'", "content(element) expects an element");
        for (content, expected) in [undefined, text] {
            let code = format!(
                r#"import {{ View, div }} from "gpui-kit";
import {{ Popover }} from "gpui-base";
export default class TestMod extends View {{
  render() {{ return Popover.new("popover").trigger(div()).content({content}); }}
}}"#
            );
            let found_mod = setup.write_mod_file("second", &code);
            setup.start(Ok(found_mod), cx);
            let problem = setup.only_problem();
            assert!(problem.contains(expected), "{problem}");
            assert!(problem.contains("second/main.js:4"), "{problem}");
            assert!(!problem.contains("start-"), "{problem}");
        }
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
        let cx = setup.start(Ok(found_mod), cx);
        cx.run_until_parked();
        assert_eq!(setup.take_notes(), ["test-mod refused"]);
    }

    #[gpui::test]
    fn types_cover_gpui_and_the_core_and_mod_folders_stay_clean(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod("mod", "", "");
        let mod_folder = found_mod.folder.clone();
        setup.start(Ok(found_mod), cx);

        let types = setup.runtime.type_declarations().unwrap();
        let find = |name: &str| &types.iter().find(|(file, _)| file == name).unwrap().1;
        let gpui = find("gpui.d.ts");
        // Only ours says what `mod.json` needs.
        assert!(!gpui.to_lowercase().contains("fetch("));
        assert!(!gpui.contains("ShellFetch"));
        assert!(find("fetch.d.ts").contains("declare function fetch("));
        assert!(gpui.contains(r#"declare module "gpui-kit""#));
        assert!(!gpui.contains(r#"declare module "core/"#));
        // After the last module there is more, which isn't about that one.
        assert!(gpui.contains("declare const localStorage"));
        let of_test = find("core-test.d.ts");
        assert!(of_test.starts_with("declare module \"core/test\" {\n"));
        assert!(of_test.contains("export function note(text: string): void;"));
        assert!(of_test.ends_with("\n}\n"), "{of_test}");
        let files: Vec<_> = std::fs::read_dir(mod_folder)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        assert_eq!(files, ["main.js"]);
    }
}
