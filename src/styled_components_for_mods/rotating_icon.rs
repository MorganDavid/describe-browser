//! An icon that can turn round and round, such as that of the reload button, and `.rotates()`
//! for the components that have one. When it should stop, it slows down to land upright.
//!
//! GPUI paints it once for each part of its motion, and then moves what it painted, so that no
//! panel is drawn again while it turns. GPUI repeats such a motion forever, on one clock that
//! started with the app. So here is worked out which round of that clock looks as if the motion
//! begins now. If GPUI can start one itself some day, only this file changes.

use super::{
    describe_to_mods::{
        describe_component_without_id, describe_method_with_text, finish_without_children,
        read_changes, read_made,
    },
    icons::find_icon,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, Easing, Element as _, ElementId,
    Global, Pixels, RenderOnce, SharedString, StyleRefinement, Task, TimedTransformation,
    Transformation, Window, div, prelude::*, px, radians, svg,
};
use gpui_shell::{
    ArgumentDescriptor, ArgumentSchema, ComponentArgument, ComponentDescriptor, ComponentPayload,
    MaterializeRequest, MethodDescriptor, anyhow,
};
use std::{
    any::Any,
    cell::Cell,
    f32::consts::TAU,
    rc::Rc,
    time::{Duration, Instant},
};

const SIZE: f32 = 16.;
const DEFAULT_DURATION: f64 = 800.;
/// In milliseconds. More than an hour would be a mistake, and far more can't be calculated.
const POSSIBLE_DURATIONS: std::ops::RangeInclusive<f64> = 200. ..=3_600_000.;
/// In turns. Less than this would be a sudden stop, so then it goes round once more.
const SHORTEST_LANDING: f64 = 0.25;

/// What a mod asked for with `.rotates()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rotation {
    is_on: bool,
    /// Of one turn.
    duration: Duration,
    lands_smoothly: bool,
}

pub(super) fn describe_rotates_method<Change: Any + Send + Sync>(
    change: fn(Rotation) -> Change,
) -> MethodDescriptor {
    let optional = |schema| ArgumentSchema::Optional(Box::new(schema));
    let expected = vec![
        ArgumentDescriptor::new("isOn", ArgumentSchema::Boolean),
        ArgumentDescriptor::new("duration", optional(ArgumentSchema::Number)),
        ArgumentDescriptor::new(
            "stop",
            optional(ArgumentSchema::Enum(&["ease-out", "none"])),
        ),
    ];
    MethodDescriptor::new("rotates", expected, move |given| {
        Ok(ComponentPayload::new(change(read_rotation(given)?)))
    })
    .with_documentation(
        "Rotates the icon for as long as `isOn` is true, so say it at each `render()`: \
         `.rotates(tab.live === \"loading\")`. Use a round icon, such as \
         `rotate-cw`. `duration` is how many milliseconds one turn takes: at least 200, and 800 \
         by default. `stop` says how it ends: with `\"ease-out\"`, the default, it slows down \
         and lands upright, and with `\"none\"` it is upright at once. Both in one line: \
         `.rotates(isOn, 1600, \"none\")`. It stands still if macOS should reduce motion.",
    )
}

fn read_rotation(given: &[ComponentArgument]) -> Result<Rotation, String> {
    let [
        ComponentArgument::Boolean(is_on),
        ComponentArgument::Optional(duration),
        ComponentArgument::Optional(stop),
    ] = given
    else {
        return Err("rotates() needs true or false".into());
    };
    let duration = match duration.as_deref() {
        Some(ComponentArgument::Number(duration)) => *duration,
        _ => DEFAULT_DURATION,
    };
    if !POSSIBLE_DURATIONS.contains(&duration) {
        return Err(format!(
            "rotates(): one turn must take from {} to {} milliseconds, not {duration}",
            POSSIBLE_DURATIONS.start(),
            POSSIBLE_DURATIONS.end()
        ));
    }
    Ok(Rotation {
        is_on: *is_on,
        duration: Duration::from_secs_f64(duration / 1000.),
        lands_smoothly: !matches!(
            stop.as_deref(),
            Some(ComponentArgument::Enum(stop)) if stop == "none"
        ),
    })
}

#[derive(Clone)]
struct MadeIcon {
    path: SharedString,
}

#[derive(Clone)]
enum IconChange {
    Id(String),
    Rotates(Rotation),
}

pub(super) fn describe_icon() -> ComponentDescriptor {
    describe_component_without_id(
        "Icon",
        "An icon from Lucide, by its name: `Icon.new(\"loader-circle\").rotates(isSaving)`. It \
         is 16 × 16 and has the colour of the text around it; `.size(20)` and `.text_color()` \
         change that. For one that can be clicked, use `IconButton`.",
        &["icon"],
        |arguments| {
            Ok(MadeIcon {
                path: find_icon(&arguments[0])?,
            })
        },
        vec![
            describe_method_with_text(
                "id",
                "Needed only if it turns while something before it comes or goes. Without one, \
                 it is known by its place, so it would begin again.",
                |id| Ok(IconChange::Id(id)),
            ),
            describe_rotates_method(IconChange::Rotates),
        ],
        |mut request: MaterializeRequest<'_>| -> anyhow::Result<AnyElement> {
            let MadeIcon { path } = read_made(&request)?;
            let mut id = request.element_id().clone();
            let mut rotation = None;
            for change in read_changes(&request) {
                match change {
                    IconChange::Id(chosen) => id = ElementId::from(format!("icon {chosen}")),
                    IconChange::Rotates(asked) => rotation = Some(asked),
                }
            }
            let icon = RotatingIcon::new(id, path, px(SIZE), rotation);
            finish_without_children(&mut request, icon)
        },
    )
}

/// Looks like gpui-component's `Icon`, which can't move after it was painted.
#[derive(IntoElement)]
pub(super) struct RotatingIcon {
    id: ElementId,
    path: SharedString,
    side: Pixels,
    rotation: Option<Rotation>,
    style: StyleRefinement,
}

impl RotatingIcon {
    /// Draw it with the same `id` each time, or it begins again.
    pub(super) fn new(
        id: ElementId,
        path: SharedString,
        side: Pixels,
        rotation: Option<Rotation>,
    ) -> Self {
        Self {
            id,
            path,
            side,
            rotation,
            style: StyleRefinement::default(),
        }
    }
}

impl Styled for RotatingIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for RotatingIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = match self.rotation {
            Some(rotation) if !cx.reduce_motion() => {
                let moving = window.use_keyed_state(self.id, cx, |_, _| MovingIcon::default());
                if rotation.is_on || moving.read(cx).motion != Motion::Upright {
                    let clock_start = find_start_of_animation_clock(window, cx);
                    moving.update(cx, |moving, cx| moving.go_on(rotation, clock_start, cx))
                } else {
                    None
                }
            }
            _ => None,
        };
        let name = match motion {
            None => "still",
            Some(Round { slows_down, .. }) if slows_down => "landing",
            Some(_) => "turning",
        };
        let name = format!("{name} {}", self.path);
        let mut icon = svg()
            .debug_selector(|| name)
            .flex_shrink_0()
            .path(self.path)
            .size(self.side)
            .text_color(window.text_style().color);
        icon.style().refine(&self.style);
        icon.when_some(motion, |icon, round| {
            icon.with_timed_transformation(round.describe_to_gpui())
        })
    }
}

/// What is remembered of an icon while it is drawn.
#[derive(Default)]
struct MovingIcon {
    motion: Motion,
    /// Draws it once more when it has landed.
    _landed: Option<Task<()>>,
}

impl MovingIcon {
    fn go_on(
        &mut self,
        rotation: Rotation,
        clock_start: Instant,
        cx: &mut Context<Self>,
    ) -> Option<Round> {
        let now = cx.background_executor().now();
        self.motion = self.motion.go_on(rotation, now, clock_start);
        // A new one each time, so that it can't be missed if it was drawn just before the end.
        self._landed = self.motion.find_end().map(|end| {
            let wait = cx
                .background_executor()
                .timer(end.saturating_duration_since(now));
            cx.spawn(async move |this, cx| {
                wait.await;
                // This draws the view that the icon is in.
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        });
        self.motion.find_round(clock_start)
    }
}

/// Angles are in turns, clockwise, and 0 is upright.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Motion {
    #[default]
    Upright,
    Turning {
        since: Instant,
        from: f64,
        duration: Duration,
    },
    Landing {
        since: Instant,
        /// From where it began to upright.
        distance: f64,
        duration: Duration,
    },
}

impl Motion {
    fn go_on(self, wanted: Rotation, now: Instant, clock_start: Instant) -> Self {
        let has_landed = self.find_end().is_some_and(|end| now >= end);
        let current = match has_landed {
            true => Self::Upright,
            false => self,
        };
        match (current, wanted.is_on) {
            (Self::Turning { duration, .. }, true) if duration == wanted.duration => current,
            (_, true) => Self::Turning {
                since: now,
                from: current.find_angle(now),
                duration: wanted.duration,
            },
            (_, false) if !wanted.lands_smoothly => Self::Upright,
            (Self::Turning { duration, .. }, false) => {
                Self::land(current.find_angle(now), duration, now, clock_start)
            }
            (_, false) => current,
        }
    }

    /// Slows down evenly, from the speed of `duration` for each turn to nothing.
    fn land(angle: f64, duration: Duration, now: Instant, clock_start: Instant) -> Self {
        let distance = (angle + SHORTEST_LANDING).ceil() - angle;
        // It takes twice as long as at full speed. The round has the way back too, which is
        // never seen, so the landing must begin when a round is halfway.
        let wanted_round = 2. * 2. * distance * duration.as_secs_f64();
        let passed = now.saturating_duration_since(clock_start).as_secs_f64();
        let rounds_before = (passed / wanted_round - 0.5).round().max(0.);
        // Nearly what was wanted, unless the app has only just started.
        let round = passed / (rounds_before + 0.5);
        let duration = Duration::from_secs_f64(round) / 2;
        if duration.is_zero() {
            return Self::Upright;
        }
        Self::Landing {
            since: now,
            distance,
            duration,
        }
    }

    fn find_end(self) -> Option<Instant> {
        match self {
            Self::Landing {
                since, duration, ..
            } => Some(since + duration),
            _ => None,
        }
    }

    fn find_angle(self, now: Instant) -> f64 {
        let passed = |since| now.saturating_duration_since(since).as_secs_f64();
        let angle: f64 = match self {
            Self::Upright => 0.,
            Self::Turning {
                since,
                from,
                duration,
            } => from + passed(since) / duration.as_secs_f64(),
            Self::Landing {
                since,
                distance,
                duration,
            } => {
                let left = 1. - (passed(since) / duration.as_secs_f64()).min(1.);
                -distance * left * left
            }
        };
        angle.rem_euclid(1.)
    }

    /// The round that GPUI must repeat to show this motion, from now on.
    fn find_round(self, clock_start: Instant) -> Option<Round> {
        match self {
            Self::Upright => None,
            Self::Turning {
                since,
                from,
                duration,
            } => {
                let passed = since.saturating_duration_since(clock_start);
                let into_round = (passed.as_nanos() % duration.as_nanos()) as f64;
                let start = (from - into_round / duration.as_nanos() as f64).rem_euclid(1.) as f32;
                Some(Round {
                    duration,
                    start,
                    end: start + 1.,
                    slows_down: false,
                })
            }
            Self::Landing {
                distance, duration, ..
            } => Some(Round {
                duration: duration * 2,
                start: 0.,
                end: -distance as f32,
                slows_down: true,
            }),
        }
    }
}

/// What GPUI repeats, always from a whole number of rounds after its clock started.
#[derive(Clone, Copy, Debug)]
struct Round {
    duration: Duration,
    start: f32,
    end: f32,
    /// It speeds up from the start to the end, and then goes back the same way, slowing down.
    /// Otherwise it goes evenly to the end.
    slows_down: bool,
}

impl Round {
    fn describe_to_gpui(self) -> TimedTransformation {
        let turn_by = |turns: f32| Transformation::rotate(radians(turns * TAU));
        let round = TimedTransformation::new(self.duration)
            .from(turn_by(self.start))
            .to(turn_by(self.end));
        match self.slows_down {
            true => round.alternate().with_rotation_easing(Easing::Quadratic),
            false => round,
        }
    }
}

struct StartOfAnimationClock(Instant);

impl Global for StartOfAnimationClock {}

/// GPUI doesn't tell when its clock for repeated animations started. But it tells an animation
/// which part of its time has passed, so one that takes years gives it away. Nothing is drawn.
/// If the app is already open for a day, this can be wrong by 5 ms, which is 2 degrees.
fn find_start_of_animation_clock(window: &mut Window, cx: &mut App) -> Instant {
    const YEARS: Duration = Duration::from_secs(10 * 365 * 24 * 60 * 60);
    if let Some(StartOfAnimationClock(start)) = cx.try_global() {
        return *start;
    }
    let part_that_passed = Rc::new(Cell::new(0.));
    let note_part = part_that_passed.clone();
    // Slow, so that it doesn't ask for another frame.
    let years = Animation::new(YEARS).repeat_synced().with_max_fps(0.001);
    let mut animation = div().with_animation("clock", years, move |nothing, part| {
        note_part.set(part);
        nothing
    });
    window.with_global_id("start of the animation clock".into(), |id, window| {
        animation.request_layout(Some(id), None, window, cx);
    });
    let now = cx.background_executor().now();
    let start = now - YEARS.mul_f64(part_that_passed.get().into());
    cx.set_global(StartOfAnimationClock(start));
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    const FRAME: f64 = 1. / 120.;

    impl Round {
        /// The same as GPUI's `TimedTransformation::at`, which can't be called from here.
        fn find_angle(self, now: Instant, clock_start: Instant) -> f64 {
            let passed = (now - clock_start).as_nanos() % self.duration.as_nanos();
            let mut part =
                Duration::from_nanos(passed as u64).as_secs_f32() / self.duration.as_secs_f32();
            if self.slows_down {
                part = (1. - (2. * part - 1.).abs()).powi(2);
            }
            (self.start + (self.end - self.start) * part).into()
        }
    }

    /// From one angle to the next, the short way round.
    fn measure_step(from: f64, to: f64) -> f64 {
        (to - from + 0.5).rem_euclid(1.) - 0.5
    }

    /// What you see is worked out backwards from a clock that can't be started, so a mistake
    /// shows as a jump. This watches every frame of many pages that load, also if the app has
    /// only just started, if it must turn again while it lands, and if the main thread is busy
    /// when it has landed.
    #[test]
    fn it_never_jumps_and_always_ends_upright() {
        for open_for in [0., 0.004, 0.3, 2., 31.7, 5_000.3, 400_000.1] {
            for duration in [0.2, 0.8, 3.] {
                for loading_time in [0., 0.01, 0.1, 0.37, 0.8, 1.3, 60.2] {
                    // Without a pause, it turns only once.
                    for pause in [0., 0.05, 0.3] {
                        for late in [0., 0.008, 0.03] {
                            watch_a_page_load(open_for, duration, loading_time, pause, late);
                        }
                    }
                }
            }
        }
    }

    /// All in seconds.
    fn watch_a_page_load(open_for: f64, duration: f64, loading_time: f64, pause: f64, late: f64) {
        let case = format!("{open_for} {duration} {loading_time} {pause} {late}");
        let clock_start = Instant::now();
        let after = |seconds| clock_start + Duration::from_secs_f64(open_for + seconds);
        let loads_again = match pause {
            0. => loading_time..loading_time,
            _ => loading_time + pause..loading_time + pause + 0.4,
        };
        let ask_at = |seconds: f64| Rotation {
            is_on: seconds < loading_time || loads_again.contains(&seconds),
            duration: Duration::from_secs_f64(duration),
            lands_smoothly: true,
        };
        let show = |motion: Motion, now| match motion.find_round(clock_start) {
            Some(round) => round.find_angle(now, clock_start),
            None => 0.,
        };
        // At first, no round is nearly as long as a landing should take, so it can take up to
        // twice as long.
        let is_exact = open_for > 30.;
        let longest_landing = 2. * (1. + SHORTEST_LANDING) * duration;
        let longest_landing = longest_landing * if is_exact { 1.1 } else { 2. };
        let (mut motion, mut asked) = (Motion::Upright, None);
        let mut angle = 0.;
        let mut seconds = 0.;
        while seconds < loads_again.end + longest_landing + late + 2. * FRAME {
            let now = after(seconds);
            let seen = show(motion, now);
            let step = measure_step(angle, seen);
            // It never turns back, and never faster than it should. The first is different only
            // for a moment, if it is drawn late.
            let is_smooth = step > -0.04 && step < 1.02 * FRAME / duration + 0.001;
            assert!(
                is_smooth || !is_exact,
                "{case}: {angle} {seen} at {seconds}"
            );
            angle = seen;

            let asks = ask_at(seconds);
            let has_landed = motion
                .find_end()
                .is_some_and(|end| now >= end + Duration::from_secs_f64(late));
            if has_landed || asked != Some(asks) {
                let was_over = motion.find_end().is_some_and(|end| now >= end);
                motion = motion.go_on(asks, now, clock_start);
                asked = Some(asks);
                angle = show(motion, now);
                // Nothing jumps where one part of the motion goes over into the next. If it is
                // drawn late after it landed, it has already begun to leave again. After days, a
                // nanosecond too much in each round adds up to a degree.
                let jump = measure_step(seen, angle).abs();
                let allowed = if was_over { 0.04 } else { 0.005 };
                let is_smooth = jump < allowed || was_over && !is_exact;
                assert!(is_smooth, "{case}: {seen} {angle} at {seconds}");
            }
            seconds += FRAME;
        }
        assert_eq!(motion, Motion::Upright, "{case}");
    }

    /// Everything above needs the right clock, and GPUI could change how it counts. The fake
    /// clock starts together with the app, so here the answer is known.
    #[gpui::test]
    fn the_start_of_the_clock_of_gpui_is_found(cx: &mut TestAppContext) {
        struct Nothing;
        impl Render for Nothing {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                find_start_of_animation_clock(window, cx);
                div()
            }
        }
        let start = cx.executor().now();
        cx.executor().advance_clock(Duration::from_secs(1234));
        let (_, cx) = cx.add_window_view(|_, _| Nothing);
        let found = cx.update(|_, cx| cx.global::<StartOfAnimationClock>().0);
        let mistake = match found > start {
            true => found - start,
            false => start - found,
        };
        assert!(mistake < Duration::from_millis(1), "{mistake:?}");
    }
}
