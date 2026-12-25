//! How the bar unfolds, folds, arrives and leaves: springs stepped in fixed slices of time, so
//! that it runs the same on every display. Time goes in, positions come out, and it sleeps.

const STEP: f64 = 1.0 / 120.0;
/// The most time one frame can add: after a stall the bar goes on from where it was.
const LONGEST: f64 = 0.05;
/// The fewest steps after the last input before the bar may be called still.
const QUIET: u32 = 54;
/// The `(stiffness, damping)` of the fold, and of arriving: a critical spring of 24 rad/s.
const FOLD: (f32, f32) = (550.0, 43.0);
const PRESENCE: (f32, f32) = (576.0, 48.0);

#[derive(Clone, Copy, Default)]
struct Spring {
    at: f32,
    velocity: f32,
}

impl Spring {
    fn step(&mut self, to: f32, (stiffness, damping): (f32, f32)) {
        let step = STEP as f32;
        self.velocity += step * (stiffness * (to - self.at) - damping * self.velocity);
        self.at += step * self.velocity;
    }

    fn near(&self, to: f32, distance: f32) -> bool {
        (self.at - to).abs() < distance && self.velocity.abs() < distance * 30.0
    }
}

#[derive(Default)]
pub struct Motion {
    open: bool,
    shown: bool,
    fold: Spring,
    presence: Spring,
    /// Time that didn't fill a step yet.
    carry: f64,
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

    /// Unfolds or folds, from wherever it is and at whatever speed it has.
    pub fn set_open(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.wake();
        }
    }

    pub fn set_shown(&mut self, shown: bool) {
        if self.shown != shown {
            self.shown = shown;
            self.wake();
        }
    }

    /// How unfolded it is, from 0 to 1.
    pub fn unfolded(&self) -> f32 {
        self.fold.at.clamp(0.0, 1.0)
    }

    /// How far it has arrived, from 0 to 1.
    pub fn presence(&self) -> f32 {
        self.presence.at.clamp(0.0, 1.0)
    }

    fn wake(&mut self) {
        if !self.moving {
            self.carry = 0.0;
        }
        (self.quiet, self.moving) = (0, true);
    }

    fn goals(&self) -> (f32, f32) {
        (f32::from(u8::from(self.open)), f32::from(u8::from(self.shown)))
    }

    /// Moves on for `seconds`. `travel` is how many points it grows as it unfolds, which says how
    /// close is close enough. False once it is still.
    pub fn advance(&mut self, seconds: f64, travel: f32) -> bool {
        if !self.moving {
            return false;
        }
        let (fold, presence) = self.goals();
        self.carry += seconds.clamp(0.0, LONGEST);
        while self.carry >= STEP {
            self.carry -= STEP;
            self.fold.step(fold, FOLD);
            self.presence.step(presence, PRESENCE);
            self.quiet = self.quiet.saturating_add(1);
        }
        if self.quiet >= QUIET && self.fold.near(fold, 0.125 / travel.max(1.0)) && self.presence.near(presence, 0.004) {
            self.settle();
        }
        self.moving
    }

    /// Lands where it was going, at rest.
    pub fn settle(&mut self) {
        let (fold, presence) = self.goals();
        self.fold = Spring { at: fold, velocity: 0.0 };
        self.presence = Spring { at: presence, velocity: 0.0 };
        (self.carry, self.moving) = (0.0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAVEL: f32 = 3000.0;

    /// Frames of `seconds` until it sleeps.
    fn run(motion: &mut Motion, seconds: f64) -> usize {
        (0..10_000).take_while(|_| motion.advance(seconds, TRAVEL)).count()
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
            motion.advance(seconds, TRAVEL);
            assert!((-0.3..1.3).contains(&motion.fold.at) && motion.fold.velocity.abs() < 30.0);
            assert!((-0.3..1.3).contains(&motion.presence.at));
        }
        motion.set_open(false);
        motion.set_shown(false);
        run(&mut motion, 1.0 / 60.0);
        assert_eq!((motion.unfolded(), motion.presence(), motion.moving()), (0.0, 0.0, false));
    }
}
