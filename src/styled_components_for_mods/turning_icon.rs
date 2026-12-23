//! How far an icon has turned, such as that of the reload button. It speeds up gently, and
//! when it should stop, it slows down to land exactly upright.

use gpui::{App, ElementId, Radians, Window, percentage};
use std::time::Instant;

/// In turns for each second.
const FULL_SPEED: f32 = 1.25;
const SECONDS_TO_SPEED_UP: f32 = 0.3;
/// Less than this would be a sudden stop, so then it goes round once more.
const SHORTEST_LANDING: f32 = 0.25;
const MOST_SECONDS_TO_LAND: f32 = 1.1;

/// Angles are in turns, and speeds in turns for each second.
#[derive(Clone, Copy, Debug)]
enum Motion {
    Upright,
    Turning {
        since: Instant,
        from: f32,
        first_speed: f32,
    },
    Landing {
        since: Instant,
        from: f32,
        first_speed: f32,
        distance: f32,
        seconds: f32,
    },
}

impl Motion {
    fn begin_turning(self, now: Instant) -> Self {
        if let Self::Turning { .. } = self {
            return self;
        }
        let (from, first_speed) = self.angle_and_speed(now);
        Self::Turning {
            since: now,
            from,
            first_speed,
        }
    }

    fn begin_landing(self, now: Instant) -> Self {
        let Self::Turning { .. } = self else {
            return self;
        };
        let (from, first_speed) = self.angle_and_speed(now);
        let distance = (from + SHORTEST_LANDING).ceil() - from;
        // With this much time, it slows down evenly.
        let seconds = 2. * distance / first_speed.max(f32::EPSILON);
        Self::Landing {
            since: now,
            from,
            first_speed,
            distance,
            seconds: seconds.min(MOST_SECONDS_TO_LAND),
        }
    }

    fn rest_if_landed(self, now: Instant) -> Self {
        match self {
            Self::Landing { since, seconds, .. }
                if now.duration_since(since).as_secs_f32() >= seconds =>
            {
                Self::Upright
            }
            _ => self,
        }
    }

    fn angle_and_speed(self, now: Instant) -> (f32, f32) {
        match self {
            Self::Upright => (0., 0.),
            Self::Turning {
                since,
                from,
                first_speed,
            } => {
                let passed = now.duration_since(since).as_secs_f32();
                let speeding_up = passed.min(SECONDS_TO_SPEED_UP);
                let speed =
                    first_speed + (FULL_SPEED - first_speed) * speeding_up / SECONDS_TO_SPEED_UP;
                let turned =
                    (first_speed + speed) / 2. * speeding_up + FULL_SPEED * (passed - speeding_up);
                // Small numbers stay exact, however long a page takes.
                ((from + turned).fract(), speed)
            }
            Self::Landing {
                since,
                from,
                first_speed,
                distance,
                seconds,
            } => {
                let part = (now.duration_since(since).as_secs_f32() / seconds).min(1.);
                // A curve that begins with this speed, and ends at this distance with none.
                let push = first_speed * seconds;
                let turned =
                    push * part * (1. - part).powi(2) + distance * part.powi(2) * (3. - 2. * part);
                let speed =
                    push * (1. - part) * (1. - 3. * part) + distance * 6. * part * (1. - part);
                ((from + turned).fract(), speed / seconds)
            }
        }
    }
}

/// Call this each time the icon is drawn. While it moves, the view around it is drawn again for
/// each frame, without running the mod's code. `id` is that of the button it is in.
pub(super) fn find_angle_of_icon(
    id: &str,
    should_turn: bool,
    window: &mut Window,
    cx: &mut App,
) -> Radians {
    let id = ElementId::from(format!("turning icon of {id}"));
    let motion = window.use_keyed_state(id, cx, |_, _| Motion::Upright);
    if cx.reduce_motion() {
        return percentage(0.).into();
    }
    let now = cx.background_executor().now();
    let moved = motion.update(cx, |motion, _| {
        *motion = match should_turn {
            true => motion.begin_turning(now),
            false => motion.begin_landing(now).rest_if_landed(now),
        };
        *motion
    });
    if !matches!(moved, Motion::Upright) {
        window.request_animation_frame();
    }
    percentage(moved.angle_and_speed(now).0.clamp(0., 1.)).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FRAME: f32 = 1. / 120.;

    fn after(start: Instant, seconds: f32) -> Instant {
        start + Duration::from_secs_f32(seconds)
    }

    /// However long it turns, it never jumps, stops suddenly or turns back.
    #[test]
    fn it_lands_upright_without_a_jerk() {
        let start = Instant::now();
        for loading_time in [0., 0.01, 0.1, 0.3, 0.5, 0.77, 1., 1.3, 60.2] {
            let stop = after(start, loading_time);
            let turning = Motion::Upright.begin_turning(start);
            let landing = turning.begin_landing(stop);
            let Motion::Landing { seconds, .. } = landing else {
                panic!("it should land");
            };
            assert!(seconds <= MOST_SECONDS_TO_LAND);
            let (mut angle, mut speed) = turning.angle_and_speed(stop);
            for frame in 1..=(seconds / FRAME) as usize {
                let now = after(stop, frame as f32 * FRAME);
                let (next_angle, next_speed) = landing.angle_and_speed(now);
                let moved = (next_angle - angle).rem_euclid(1.);
                assert!(
                    moved < 0.03 || moved > 0.9999,
                    "{loading_time}: {angle} to {next_angle}"
                );
                assert!(
                    (next_speed - speed).abs() < 0.12 && next_speed > -0.001,
                    "{loading_time}: {speed} to {next_speed}"
                );
                (angle, speed) = (next_angle, next_speed);
            }
            let end = after(stop, seconds + FRAME);
            let (angle, speed) = landing.angle_and_speed(end);
            assert!(angle.min(1. - angle) < 0.001, "{loading_time}: {angle}");
            assert!(speed.abs() < 0.001, "{loading_time}: {speed}");
            assert!(matches!(landing.rest_if_landed(end), Motion::Upright));
        }
    }

    #[test]
    fn it_goes_on_smoothly_if_it_must_turn_again_while_it_lands() {
        let start = Instant::now();
        let turning = Motion::Upright.begin_turning(start);
        let landing = turning.begin_landing(after(start, 0.5));
        let again = after(start, 0.7);
        let (angle, speed) = landing.angle_and_speed(again);
        let turning = landing.begin_turning(again);
        assert_eq!(turning.angle_and_speed(again), (angle, speed));
        assert!(speed > 0.);
    }
}
