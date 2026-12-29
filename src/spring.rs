//! What moves in fixed steps, the bar and what hangs in it, so that it runs the same on every
//! display. The steps run a little ahead of the screen, and what is drawn is a blend of the last
//! two: every frame shows something new while something moves, whatever the display's rate.

/// The time one step covers. The stiffest mode of the cord is close to what this can follow, so it
/// never grows.
pub const STEP: f64 = 1.0 / 120.0;
/// The most time one frame can add: after a stall things go on from where they were.
const LONGEST: f64 = 0.05;

/// The snapshots drawer uses the same stiffness and damping in the window and the bar.
pub const DRAWER_OUT: (f32, f32) = (390.0, 32.0);
pub const DRAWER_IN: (f32, f32) = (530.0, 43.0);
/// Let a fresh push or knock reach the cord before testing for rest.
pub const QUIET_STEPS: u32 = 5;

/// How far the steps taken are ahead of the screen.
#[derive(Clone, Copy, Default)]
pub struct Steps {
    ahead: f64,
}

impl Steps {
    /// Takes the steps that `seconds` more on the screen need.
    pub fn advance(&mut self, seconds: f64, mut step: impl FnMut()) {
        self.ahead -= seconds.clamp(0.0, LONGEST);
        while self.ahead < 0.0 {
            self.ahead += STEP;
            step();
        }
    }

    /// Where the screen is from the step before the last, 0, to the last one, 1.
    pub fn blend(&self) -> f32 {
        (1.0 - self.ahead / STEP) as f32
    }
}

/// `blend` of the way from `was` to `is`, and exactly `is` at 1.
pub fn mix(was: f32, is: f32, blend: f32) -> f32 {
    is - (is - was) * (1.0 - blend)
}

/// From 0 to 1, easing at both ends.
pub fn smooth(at: f32) -> f32 {
    let at = at.clamp(0.0, 1.0);
    at * at * (3.0 - 2.0 * at)
}

/// A damped spring, which keeps its speed when it is sent elsewhere.
#[derive(Clone, Copy, Default)]
pub struct Spring {
    /// Where it is after the last step, and a step before.
    pub at: f32,
    was: f32,
    pub velocity: f32,
}

impl Spring {
    pub fn rest(at: f32) -> Self {
        Self { at, was: at, velocity: 0.0 }
    }

    /// One [`STEP`] toward `to`.
    pub fn step(&mut self, to: f32, (stiffness, damping): (f32, f32)) {
        let step = STEP as f32;
        self.was = self.at;
        self.velocity += step * (stiffness * (to - self.at) - damping * self.velocity);
        self.at += step * self.velocity;
    }

    /// Where it shows. See [`Steps::blend`].
    pub fn shown(&self, blend: f32) -> f32 {
        mix(self.was, self.at, blend)
    }

    /// Moves it at once, without it going anywhere.
    pub fn shift(&mut self, by: f32) {
        self.at += by;
        self.was += by;
    }
}
