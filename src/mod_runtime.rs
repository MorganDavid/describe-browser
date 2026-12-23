//! Runs mods with gpui-shell, and turns what they describe into views. It knows
//! nothing about tabs: the functions that mods can call are handed to it.

mod messages_from_mods;

use crate::mod_finder::{FoundMod, ModFailure};
use anyhow::{Context as _, Result, bail, ensure};
use futures::StreamExt;
use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, AsyncApp, AvailableSpace, Bounds, Context, Element,
    ElementId, Entity, GlobalElementId, InspectorElementId, LayoutId, Pixels, Render, Style,
    WeakEntity, Window, div, prelude::*, relative,
};
use gpui_shell::{
    Capabilities, HostModule, ScriptView, ShellRuntime,
    plugin::MANIFEST_FILE,
    policy::{self, Policy},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    panic::Location,
    path::PathBuf,
    rc::Rc,
};
use uuid::Uuid;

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
    #[cfg_attr(not(test), expect(dead_code, reason = "data mods will need it"))]
    pub id: Rc<str>,
    is_drawing: Rc<Cell<bool>>,
    /// Tells which version of the mod this is. See [`Version::capabilities`].
    capabilities: Capabilities,
}

impl CallingMod {
    fn new(id: &str, version: &Version) -> Self {
        Self {
            id: id.into(),
            is_drawing: Rc::default(),
            capabilities: version.capabilities(),
        }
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

/// Something about the mod in one place.
pub struct ModNews<'a> {
    pub place_id: &'a str,
    pub mod_id: &'a str,
    pub event: ModEvent,
}

/// Problems name the file, and the line when it is known.
pub enum ModEvent {
    /// Loading was tried.
    Loaded {
        /// Why copies or new versions were refused. Empty if all is well.
        problems: Vec<String>,
        /// What runs because of those problems.
        used_instead: Option<String>,
        /// Whether the place has something else in it now.
        is_new_version: bool,
        /// The folder of the copy that runs, if any.
        running_from: Option<PathBuf>,
    },
    /// It was drawn. These are all the problems with that, usually none.
    Drawn { problems: Vec<String> },
    /// Something else failed, such as a click, or a row of a long list.
    Failed { problem: String },
    /// It used `console`, or gpui-shell has advice. Neither is a problem.
    Said {
        /// Such as "warn".
        level: String,
        text: String,
    },
}

type TellNews = Rc<dyn Fn(ModNews, &mut App)>;

/// What gpui-shell says when it stops code that ran for too long.
const STOPPED_FOR_TAKING_TOO_LONG: &str = "without returning and was stopped";

pub struct ModRuntime {
    shell_runtime: Rc<ShellRuntime>,
    core_api: CoreApi,
    tell: TellNews,
    /// Every place that has a mod, by its ID.
    places: RefCell<HashMap<String, WeakEntity<ModPlace>>>,
    script_views: ScriptViews,
    /// Those that may have left messages to collect.
    versions: RefCell<Vec<Version>>,
}

impl ModRuntime {
    /// `tell` hears everything that happens to mods. It mustn't call the runtime.
    pub fn new(
        core_api: CoreApi,
        tell: impl Fn(ModNews, &mut App) + 'static,
        cx: &mut App,
    ) -> Result<Rc<Self>> {
        let shell_runtime = ShellRuntime::new(cx)?;
        // Otherwise it would write types into every mod's own folder.
        shell_runtime.set_editor_files(false);
        let this = Rc::new(Self {
            shell_runtime,
            core_api,
            tell: Rc::new(tell),
            places: RefCell::default(),
            script_views: ScriptViews::collect_from_now_on(cx),
            versions: RefCell::default(),
        });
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

    /// Runs the first copy of a mod that loads. There is always a view to place,
    /// but it is empty if no copy works. The mod stops when the view is dropped.
    pub fn start_mod(
        &self,
        place_id: &str,
        copies: Vec<Result<FoundMod, ModFailure>>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let mod_id = match copies.first() {
            Some(Ok(found_mod)) => found_mod.id.clone(),
            Some(Err(failure)) => failure.mod_id.clone(),
            None => String::new(),
        };
        let (shown, problems) = self.load_first_that_works(place_id, copies, window, cx);
        let place = cx.new(|_| ModPlace {
            place_id: place_id.into(),
            mod_id,
            shown,
            trial: None,
            shows_only_an_error: false,
            script_views: self.script_views.clone(),
            tell: self.tell.clone(),
        });
        let mut places = self.places.borrow_mut();
        places.retain(|_, place| place.upgrade().is_some());
        places.insert(place_id.into(), place.downgrade());
        drop(places);
        place.update(cx, |place, cx| place.tell_loaded(problems, true, cx));
        place.into()
    }

    /// Loads mods again: the place of each, and the copies of its mod.
    ///
    /// A new version takes over only after it was loaded, and drawn out of sight.
    /// Until then, and if it fails, the one before it stays. When this returns,
    /// every problem has been told.
    pub fn reload_mods(
        &self,
        mods: Vec<(String, Vec<Result<FoundMod, ModFailure>>)>,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        let mut tried = Vec::new();
        for (place_id, mut copies) in mods {
            let place = self.places.borrow().get(&place_id).cloned();
            let Some(place) = place.and_then(|place| place.upgrade()) else {
                continue;
            };
            let problems = window.update(cx, |_, window, cx| {
                if place.read(cx).has_something_to_show(cx) {
                    // What is there can stay, so there is no need for a fallback.
                    copies.truncate(1);
                }
                let (trial, problems) = self.load_first_that_works(&place_id, copies, window, cx);
                place.update(cx, |place, cx| {
                    place.trial = trial;
                    cx.notify();
                });
                problems
            })?;
            tried.push((place, problems));
        }
        self.draw_now(window, cx)?;
        for (place, problems) in tried {
            place.update(cx, |place, cx| place.finish_trial(problems, cx));
        }
        self.draw_now(window, cx)
    }

    /// Draws the window without waiting for the screen, and tells every problem
    /// there is. macOS asks for no frames while a window is covered, which is when
    /// an agent is likely to be working.
    pub fn draw_now(&self, window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<()> {
        window.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        cx.update(|cx| self.pass_on_messages(cx));
        Ok(())
    }

    /// Collects what mods and gpui-shell said, and finds out whose it was.
    fn pass_on_messages(&self, cx: &mut App) {
        for message in messages_from_mods::take_messages() {
            let versions = self.versions.borrow();
            let mut versions = versions.iter();
            let version = versions.find(|version| version.owns(&message.capabilities));
            let version = version.cloned().unwrap_or_default();
            let place = self.places.borrow().get(&version.place_id).cloned();
            let place = place.and_then(|place| place.upgrade());
            let event = if message.level == tracing::Level::ERROR && !message.is_from_console {
                let Some(place) = place else {
                    continue; // It has been stopped.
                };
                let is_on_trial = place.update(cx, |place, _| {
                    let trial = place.trial.as_mut();
                    let trial = trial.filter(|running_mod| running_mod.version == version.name);
                    trial.map(|trial| trial.other_problems.push(message.text.clone()))
                });
                let shown = place.read(cx).shown.as_ref();
                let is_shown = shown.is_some_and(|shown| shown.version == version.name);
                if is_on_trial.is_some() || !is_shown {
                    continue;
                }
                ModEvent::Failed {
                    problem: message.text,
                }
            } else {
                ModEvent::Said {
                    level: message.level.as_str().to_lowercase(),
                    text: message.text,
                }
            };
            let news = ModNews {
                place_id: &version.place_id,
                mod_id: &version.mod_id,
                event,
            };
            (self.tell)(news, cx);
        }
        let places: Vec<_> = self.places.borrow().values().cloned().collect();
        let places: Vec<_> = places.iter().filter_map(WeakEntity::upgrade).collect();
        self.versions.borrow_mut().retain(|version| {
            let mut running = places.iter().flat_map(|place| {
                let place = place.read(cx);
                place.shown.iter().chain(&place.trial)
            });
            running.any(|running_mod| running_mod.version == version.name)
        });
    }

    /// Makes every mod describe itself again in the next frame. Calling this
    /// many times before then costs no more than calling it once.
    pub fn redraw_every_mod(&self, cx: &mut App) {
        let places: Vec<_> = self.places.borrow().values().cloned().collect();
        for place in places.iter().filter_map(WeakEntity::upgrade) {
            let shown = place.read(cx).shown.as_ref();
            // One that takes too long would freeze the window at every change.
            let shown = shown.filter(|running_mod| !running_mod.takes_too_long);
            if let Some(script_view) = shown.map(|running_mod| running_mod.script_view.clone()) {
                script_view.update(cx, |script_view, cx| script_view.refresh(cx));
            }
        }
    }

    /// TypeScript declarations for everything a mod can import.
    pub fn type_declarations(&self) -> Result<String> {
        let version = Version::default();
        let calling_mod = CallingMod::new("types", &version);
        self.with_policy_for(&version, calling_mod, || {
            Ok(self.shell_runtime.type_declarations())
        })
    }

    /// Also returns why the copies before it were refused.
    fn load_first_that_works(
        &self,
        place_id: &str,
        copies: Vec<Result<FoundMod, ModFailure>>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Option<RunningMod>, Vec<String>) {
        let mut problems = Vec::new();
        for copy in copies {
            match copy.and_then(|found_mod| self.load_mod(place_id, found_mod, window, cx)) {
                Ok(mut running_mod) => {
                    running_mod.is_fallback = !problems.is_empty();
                    return (Some(running_mod), problems);
                }
                Err(failure) => problems.push(failure.message),
            }
        }
        (None, problems)
    }

    fn load_mod(
        &self,
        place_id: &str,
        found_mod: FoundMod,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<RunningMod, ModFailure> {
        let version = Version {
            name: format!("{}.invalid", Uuid::now_v7()),
            place_id: place_id.into(),
            mod_id: found_mod.id.clone(),
        };
        let calling_mod = CallingMod::new(&found_mod.id, &version);
        self.versions.borrow_mut().push(version.clone());
        let loaded = self.load_script_view(&found_mod, &version, calling_mod.clone(), window, cx);
        match loaded {
            Ok(script_view) => Ok(RunningMod {
                version: version.name,
                calling_mod,
                folder: found_mod.folder,
                script_view,
                other_problems: Vec::new(),
                is_fallback: false,
                takes_too_long: false,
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
        version: &Version,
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
        self.with_policy_for(version, calling_mod, || {
            let application = self
                .shell_runtime
                .load_application(&found_mod.folder, &found_mod.entry_file)?;
            self.shell_runtime
                .mount_application(&application, window, cx)
        })
    }

    /// Loading uses gpui-shell's default policy, and a view keeps the one it was
    /// loaded with, as do the views it makes. So this makes one mod's policy the
    /// default for a moment. It allows no files, network or programs, only the
    /// core functions.
    fn with_policy_for<Output>(
        &self,
        version: &Version,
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
        let mut mod_policy = Policy::new()
            .with_application(&version.name)
            .with_capabilities(version.capabilities());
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

/// One loading of a mod, in one place.
#[derive(Clone, Default)]
struct Version {
    /// Different each time something is loaded.
    name: String,
    place_id: String,
    mod_id: String,
}

impl Version {
    /// gpui-shell says what running code may do, but not whose code it is. So each
    /// version may reach a network address of its own. It leads nowhere: names
    /// that end in `.invalid` are reserved for that.
    fn capabilities(&self) -> Capabilities {
        let address = Some(self.name.clone()).filter(|name| !name.is_empty());
        Capabilities::new().network_hosts(address)
    }

    fn owns(&self, capabilities: &Capabilities) -> bool {
        capabilities.may_reach(&self.name)
    }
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

    /// Why views of this version of a mod can't be drawn.
    fn draw_problems(&self, version: &str, cx: &App) -> Vec<String> {
        let mut problems = Vec::new();
        self.0.borrow_mut().retain(|script_view| {
            let Some(script_view) = script_view.upgrade() else {
                return false;
            };
            let script_view = script_view.read(cx);
            if let Some(error) = script_view.build_error()
                && script_view.policy().application() == version
            {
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
    /// What went wrong outside `render()` while it was on trial.
    other_problems: Vec<String>,
    /// Whether a copy that comes before this one was refused.
    is_fallback: bool,
    /// Whether drawing it had to be stopped.
    takes_too_long: bool,
}

/// The view given to the window: a mod, and perhaps a new version on trial.
struct ModPlace {
    place_id: String,
    mod_id: String,
    /// `None` if no copy of the mod could be loaded.
    shown: Option<RunningMod>,
    /// Drawn out of sight, to see whether it works.
    trial: Option<RunningMod>,
    shows_only_an_error: bool,
    script_views: ScriptViews,
    tell: TellNews,
}

impl ModPlace {
    fn has_something_to_show(&self, cx: &App) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|running_mod| running_mod.script_view.read(cx).snapshot().is_some())
    }

    /// Call this after the version on trial was drawn. `problems` are those from
    /// loading it.
    fn finish_trial(&mut self, mut problems: Vec<String>, cx: &mut Context<Self>) {
        let trial = self.trial.take();
        let is_new_version = if self.has_something_to_show(cx) {
            if let Some(trial) = &trial {
                problems.extend(self.script_views.draw_problems(&trial.version, cx));
                problems.extend(trial.other_problems.iter().cloned());
            }
            problems.is_empty()
        } else {
            // Nothing is lost by showing it, even if it can't be drawn.
            true
        };
        let mut other_problems = Vec::new();
        if is_new_version {
            self.shown = trial;
            self.shows_only_an_error = false;
            if let Some(shown) = &mut self.shown {
                other_problems = std::mem::take(&mut shown.other_problems);
            }
        }
        self.tell_loaded(problems, is_new_version, cx);
        for problem in other_problems {
            self.tell(ModEvent::Failed { problem }, cx);
        }
        cx.notify();
    }

    fn tell_loaded(&self, problems: Vec<String>, is_new_version: bool, cx: &mut Context<Self>) {
        let shown = self.shown.as_ref().filter(|_| !problems.is_empty());
        let used_instead = shown.map(|running_mod| match running_mod.is_fallback {
            true => format!(
                "Using the copy in {} instead.",
                running_mod.folder.display()
            ),
            false => "Your change failed, so the previous version is still showing.".into(),
        });
        self.tell(
            ModEvent::Loaded {
                problems,
                used_instead,
                is_new_version,
                running_from: self.shown.as_ref().map(|shown| shown.folder.clone()),
            },
            cx,
        );
    }

    fn tell(&self, event: ModEvent, cx: &mut Context<Self>) {
        let news = ModNews {
            place_id: &self.place_id,
            mod_id: &self.mod_id,
            event,
        };
        (self.tell)(news, cx);
    }

    fn tell_how_drawing_went(&mut self, cx: &mut Context<Self>) {
        let has_something_to_show = self.has_something_to_show(cx);
        let Some(shown) = &mut self.shown else {
            return;
        };
        let mut problems = self.script_views.draw_problems(&shown.version, cx);
        shown.takes_too_long = false;
        for problem in &mut problems {
            if problem.contains(STOPPED_FOR_TAKING_TOO_LONG) {
                shown.takes_too_long = true;
                problem.push_str("\nIt won't hear about changes to tabs until you fix it.");
            }
        }
        let shows_only_an_error = !problems.is_empty() && !has_something_to_show;
        if self.shows_only_an_error != shows_only_an_error {
            self.shows_only_an_error = shows_only_an_error;
            cx.notify();
        }
        self.tell(ModEvent::Drawn { problems }, cx);
    }
}

impl Render for ModPlace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.as_ref().map(|running_mod| {
            div()
                .debug_selector(|| "mod-contents".into())
                .overflow_hidden()
                // gpui-shell shows a large message of its own if a mod has never
                // been drawn. It must still be laid out, because that is how it
                // tries again.
                .map(|contents| match self.shows_only_an_error {
                    true => contents.h_0(),
                    false => contents.size_full(),
                })
                .child(MarkedAsDrawing {
                    calling_mod: running_mod.calling_mod.clone(),
                    script_view: running_mod.script_view.clone().into_any_element(),
                    place: cx.weak_entity(),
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
        div().size_full().relative().children(shown).children(trial)
    }
}

/// Runs all of a mod's drawing code, at the size of its place, but shows nothing.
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
        self.calling_mod
            .while_drawing(|| script_view.prepaint_as_root(bounds.origin, space, window, cx));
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
            place.update(cx, ModPlace::tell_how_drawing_went).ok();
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
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};
    use gpui_shell::{HostError, HostValue};

    /// Runs mods that can import `note` and `change` from `core/test`.
    struct Setup {
        folder: TemporaryFolder,
        runtime: Rc<ModRuntime>,
        /// What mods passed to `note`, after their ID.
        notes: Rc<RefCell<Vec<String>>>,
        told: Rc<RefCell<Told>>,
    }

    /// The latest that the runtime said about the only place.
    #[derive(Default)]
    struct Told {
        loading: Vec<String>,
        used_instead: Option<String>,
        is_new_version: bool,
        drawing: Vec<String>,
        other_failures: Vec<String>,
        said: Vec<String>,
    }

    impl Setup {
        fn new(cx: &mut TestAppContext) -> Self {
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
                            .declarations(
                                "export function note(text: string): void;\n\
                                 export function change(): void;",
                            );
                        vec![module]
                    }
                }),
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
                    ModEvent::Drawn { problems } => told.drawing = problems,
                    ModEvent::Failed { problem } => told.other_failures.push(problem),
                    ModEvent::Said { level, text } => {
                        told.said.push(format!("{} {level}: {text}", news.mod_id));
                    }
                }
            };
            let runtime = cx.update(|cx| {
                gpui_shell::init(cx);
                ModRuntime::new(core_api, tell, cx).unwrap()
            });
            Self {
                folder: TemporaryFolder::new(),
                runtime,
                notes,
                told,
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
    return div().id("area").size_full().on_click((event, cx) => {{ {on_click} }});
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
            let place_id = match &copies[0] {
                Ok(found_mod) => found_mod.id.clone(),
                Err(failure) => failure.mod_id.clone(),
            };
            let (_, cx) = cx.add_window_view(move |window, cx| TestWindow {
                mod_view: runtime.start_mod(&place_id, copies, window, cx),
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

        /// Loads the mod again, from the first of these that works.
        fn reload(&self, copies: Vec<Result<FoundMod, ModFailure>>, cx: &mut VisualTestContext) {
            let window = cx.window_handle();
            let mods = vec![("test-mod".to_string(), copies)];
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
        assert!(setup.problems().is_empty());

        let found_mod = setup.write_mod("bad", "change();", "");
        let cx = setup.start(vec![Ok(found_mod)], cx);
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
        let cx = setup.start(vec![Ok(found_mod)], cx);
        assert!(setup.problems().is_empty());

        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(setup.only_problem().contains("oh no"));
        // The last good view still works.
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);

        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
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
        let cx = setup.start(vec![Ok(found_mod)], cx);
        cx.run_until_parked();
        assert!(setup.only_problem().contains("oh no"));
        let contents = cx.debug_bounds("mod-contents").unwrap();
        assert_eq!(contents.size.height, px(0.));

        // It still gets another chance.
        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(setup.problems().is_empty());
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
        setup.start(copies, cx);

        assert_eq!(setup.take_notes(), ["test-mod drew"]);
        let problems = setup.problems();
        assert_eq!(problems.len(), bad_copies.len());
        for (problem, (copy, expected)) in problems.iter().zip(&bad_copies) {
            assert!(problem.contains(expected), "{problem}");
            let folder = copy.folder.display().to_string();
            assert!(problem.contains(&folder), "{problem}");
        }
        let used_instead = setup.told.borrow().used_instead.clone().unwrap();
        assert!(used_instead.contains("/working "), "{used_instead}");
    }

    #[gpui::test]
    fn a_mod_with_no_working_copy_says_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let not_installed = ModFailure {
            mod_id: "test-mod".into(),
            message: "not installed".into(),
        };
        let cx = setup.start(vec![Err(not_installed)], cx);
        assert_eq!(setup.only_problem(), "not installed");
        assert_eq!(setup.told.borrow().used_instead, None);

        // Then someone adds it.
        let found_mod = setup.write_mod("mod", "", r#"note("clicked");"#);
        setup.reload(vec![Ok(found_mod)], cx);
        assert!(setup.problems().is_empty());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod clicked"]);
    }

    #[gpui::test]
    fn a_new_version_takes_over_once_it_has_drawn(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let old = setup.write_mod("mod", "", r#"note("old");"#);
        let cx = setup.start(vec![Ok(old)], cx);
        let new = setup.write_mod("mod", r#"note("drew");"#, r#"note("new");"#);
        setup.reload(vec![Ok(new)], cx);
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
        let cx = setup.start(vec![Ok(old.clone())], cx);
        let shipped = setup.write_mod("shipped", "", r#"note("shipped");"#);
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
            setup.reload(vec![Ok(old.clone()), Ok(shipped.clone())], cx);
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
        setup.reload(vec![Ok(fixed), Ok(shipped)], cx);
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
        let cx = setup.start(vec![Ok(bad)], cx);
        click(cx);
        cx.run_until_parked();
        let problem = setup.only_problem();
        assert!(problem.contains("missing"), "{problem}");
        assert!(problem.contains("mod/main.js:6:"), "{problem}");
        // These aren't problems, whatever they say.
        let said = setup.told.borrow_mut().said.split_off(0);
        assert_eq!(said, ["test-mod info: clicked 1", "test-mod error: hm"]);

        let fixed = setup.write_mod("mod", "", "");
        setup.reload(vec![Ok(fixed)], cx);
        assert!(setup.problems().is_empty());

        // Even something without a file or line comes from the right mod.
        let cx = setup.start(vec![Ok(other)], cx);
        click(cx);
        cx.run_until_parked();
        assert!(setup.only_problem().contains("no stack"));
    }

    #[gpui::test]
    fn a_new_version_whose_rows_fail_is_refused(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let old = setup.write_mod("mod", "", r#"note("old");"#);
        let cx = setup.start(vec![Ok(old.clone())], cx);
        setup.write_mod_file(
            "mod",
            r#"import { View, uniform_list, div } from "gpui-kit";
export default class Rows extends View {
  render() {
    return uniform_list("rows", 100, (index) => `${index}`, () => { throw new Error("bad row"); }).size_full();
  }
}"#,
        );
        setup.reload(vec![Ok(old)], cx);
        assert!(
            setup.problems()[0].contains("bad row"),
            "{:?}",
            setup.problems()
        );
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod old"]);
    }

    #[gpui::test]
    fn a_fallback_stays_until_your_copy_works(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let shipped = setup.write_mod("shipped", "", r#"note("shipped");"#);
        let yours = setup.write_mod_file("yours", "broken 1");
        let cx = setup.start(vec![Ok(yours.clone()), Ok(shipped.clone())], cx);
        setup.write_mod_file("yours", "broken 2");
        setup.reload(vec![Ok(yours), Ok(shipped.clone())], cx);
        assert_eq!(setup.problems().len(), 1);
        let used_instead = setup.told.borrow().used_instead.clone().unwrap();
        assert!(used_instead.contains("/shipped "), "{used_instead}");
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod shipped"]);

        let yours = setup.write_mod("yours", "", r#"note("yours");"#);
        setup.reload(vec![Ok(yours), Ok(shipped)], cx);
        assert!(setup.problems().is_empty());
        click(cx);
        assert_eq!(setup.take_notes(), ["test-mod yours"]);
    }

    #[gpui::test]
    fn an_endless_loop_is_stopped_and_not_tried_at_every_change(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let found_mod = setup.write_mod(
            "mod",
            r#"note("drew"); if (this.stuck) while (true) {}"#,
            "this.stuck = true; cx.notify();",
        );
        let cx = setup.start(vec![Ok(found_mod)], cx);
        click(cx);
        cx.run_until_parked();
        let problem = setup.only_problem();
        assert!(problem.contains("was stopped"), "{problem}");
        setup.take_notes();
        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        cx.run_until_parked();
        assert!(setup.take_notes().is_empty());

        // A new version with a loop is refused, and a good one is drawn again.
        let stuck = setup.write_mod("mod", "while (true) {}", "");
        setup.reload(vec![Ok(stuck)], cx);
        assert!(!setup.told.borrow().is_new_version);
        let fixed = setup.write_mod("mod", r#"note("drew");"#, "");
        setup.reload(vec![Ok(fixed)], cx);
        assert!(setup.problems().is_empty());
        setup.take_notes();
        cx.update(|_, cx| setup.runtime.redraw_every_mod(cx));
        assert_eq!(setup.take_notes(), ["test-mod drew"]);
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
