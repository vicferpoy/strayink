//! How the bar unfolds, folds, arrives, leaves and lets the line of snapshots out: springs stepped
//! in fixed slices of time. Time goes in, positions come out, and it sleeps. What hangs in the line
//! takes the same steps.

use crate::spring::{Spring, Steps};

/// Let a fresh push or knock reach the cord before testing for rest.
const QUIET: u32 = 5;
/// The `(stiffness, damping)` of the fold, and of arriving: a critical spring of 24 rad/s.
const FOLD: (f32, f32) = (550.0, 43.0);
const PRESENCE: (f32, f32) = (576.0, 48.0);
/// The line coming out, and going back.
const OUT: (f32, f32) = (390.0, 32.0);
const IN: (f32, f32) = (530.0, 43.0);

/// Whether a spring is within `distance` of `to`, and all but still.
fn near(spring: &Spring, to: f32, distance: f32) -> bool {
    (spring.at - to).abs() < distance && spring.velocity.abs() < distance * 30.0
}

#[derive(Default)]
pub struct Motion {
    open: bool,
    shown: bool,
    /// Whether the line of snapshots is out, or on its way there.
    line: bool,
    fold: Spring,
    presence: Spring,
    drawer: Spring,
    steps: Steps,
    quiet: u32,
    moving: bool,
}

impl Motion {
    /// Whether it is unfolded, or on its way there.
    pub fn open(&self) -> bool {
        self.open
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    /// Unfolds or folds, from wherever it is and at whatever speed it has. Folding takes the line
    /// with it.
    pub fn set_open(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.line &= open;
            self.wake();
        }
    }

    /// Whether the line is out, or on its way there.
    pub fn line(&self) -> bool {
        self.line
    }

    /// Lets the line out, unfolding the bar for it, or takes it back.
    pub fn set_line(&mut self, out: bool) {
        if self.line != out {
            self.line = out;
            self.open |= out;
            self.wake();
        }
    }

    pub fn set_shown(&mut self, shown: bool) {
        if self.shown != shown {
            self.shown = shown;
            self.wake();
        }
    }

    /// Which moment between the last two steps is on the screen, for what takes them with it.
    pub fn blend(&self) -> f32 {
        self.steps.blend()
    }

    /// How unfolded it shows, from 0 to 1.
    pub fn unfolded(&self) -> f32 {
        self.fold.shown(self.blend()).clamp(0.0, 1.0)
    }

    /// How far it shows to have arrived, from 0 to 1.
    pub fn presence(&self) -> f32 {
        self.presence.shown(self.blend()).clamp(0.0, 1.0)
    }

    /// How far out the line shows, from 0 to 1.
    pub fn drawer(&self) -> f32 {
        self.drawer.shown(self.blend()).clamp(0.0, 1.0)
    }

    /// Something was done to what moves with it: it goes on until that is still too.
    pub fn wake(&mut self) {
        if !self.moving {
            self.steps = Steps::default();
        }
        (self.quiet, self.moving) = (0, true);
    }

    /// Where the fold, the presence and the drawer are heading. A folding bar stays as wide as the
    /// line it is taking back.
    fn goals(&self) -> (f32, f32, f32) {
        let fold = if self.open { 1.0 } else { self.drawer.at.clamp(0.0, 1.0) };
        (fold, f32::from(u8::from(self.shown)), f32::from(u8::from(self.line)))
    }

    /// Moves on for `seconds`, taking `step` along with each of its own. `travel` is how many points
    /// it grows as it unfolds, which says how close is close enough. False once it is still.
    pub fn advance(&mut self, seconds: f64, travel: f32, rope_moving: bool, mut step: impl FnMut()) -> bool {
        if !self.moving {
            return false;
        }
        let mut steps = self.steps;
        steps.advance(seconds, || {
            let (fold, presence, drawer) = self.goals();
            self.fold.step(fold, FOLD);
            self.presence.step(presence, PRESENCE);
            self.drawer.step(drawer, if self.line { OUT } else { IN });
            step();
            self.quiet = self.quiet.saturating_add(1);
        });
        self.steps = steps;
        let (fold, presence, drawer) = self.goals();
        let near = near(&self.fold, fold, 0.125 / travel.max(1.0))
            && near(&self.presence, presence, 0.004)
            && near(&self.drawer, drawer, 0.000_4);
        if self.quiet >= QUIET && near && !rope_moving {
            self.settle();
        }
        self.moving
    }

    /// Lands where it was going, at rest.
    pub fn settle(&mut self) {
        let drawer = f32::from(u8::from(self.line));
        self.drawer = Spring::rest(drawer);
        let (fold, presence, _) = self.goals();
        self.fold = Spring::rest(fold);
        self.presence = Spring::rest(presence);
        (self.steps, self.moving) = (Steps::default(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAVEL: f32 = 3000.0;

    /// Frames of `seconds` until it sleeps.
    fn run(motion: &mut Motion, seconds: f64) -> usize {
        (0..10_000).take_while(|_| motion.advance(seconds, TRAVEL, false, || {})).count()
    }

    #[test]
    fn it_comes_to_rest_exactly_where_it_was_going() {
        for seconds in [1.0 / 60.0, 1.0 / 144.0] {
            let mut motion = Motion::default();
            motion.set_shown(true);
            motion.set_open(true);
            assert!((run(&mut motion, seconds) as f64) * seconds < 1.5);
            assert_eq!((motion.unfolded(), motion.presence()), (1.0, 1.0));
            assert!(!motion.moving());
            motion.set_line(true);
            motion.settle();
            motion.wake();
            assert!((0..150).all(|_| motion.advance(seconds, TRAVEL, true, || {})));
            assert!(!motion.advance(seconds, TRAVEL, false, || {}));
            assert_eq!(motion.drawer(), 1.0);
        }
    }

    #[test]
    fn every_frame_shows_something_new() {
        for fps in [60.0, 120.0, 144.0] {
            let mut motion = Motion::default();
            motion.set_shown(true);
            motion.set_open(true);
            let (mut seconds, mut last) = (1.0 / 120.0, 0.0);
            for frame in 0.. {
                motion.advance(seconds, TRAVEL, false, || {});
                assert!(motion.unfolded() > last, "{fps} fps, frame {frame}: {last} again");
                (seconds, last) = (1.0 / fps, motion.unfolded());
                if last > 0.99 {
                    break;
                }
            }
        }
    }

    #[test]
    fn it_stays_bounded_however_it_is_interrupted() {
        let mut motion = Motion::default();
        for turn in 0..500 {
            motion.set_open(turn % 2 == 0);
            motion.set_shown(turn % 3 != 0);
            // A stall of a minute counts as one short frame.
            let seconds = if turn % 7 == 0 { 60.0 } else { 0.004 * f64::from(turn % 11) };
            motion.set_line(turn % 5 == 0);
            motion.advance(seconds, TRAVEL, false, || {});
            assert!((-0.3..1.3).contains(&motion.fold.at) && motion.fold.velocity.abs() < 30.0);
            assert!((-0.3..1.3).contains(&motion.presence.at));
        }
        motion.set_open(false);
        motion.set_shown(false);
        run(&mut motion, 1.0 / 60.0);
        assert_eq!((motion.unfolded(), motion.presence(), motion.drawer(), motion.moving()), (0.0, 0.0, 0.0, false));
    }
}
