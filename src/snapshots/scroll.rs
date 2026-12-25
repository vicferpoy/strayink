//! How the row of prints runs along the cord: inertia, a soft stop at both ends, a glide to where
//! it is asked to be, and the sway that follows its speed. Positions are in points.

use super::theme;

/// The longest step taken at once, so that the springs stay stable.
const STEP: f32 = 1.0 / 240.0;

/// The steps a frame of `seconds` takes: equal ones that add up to it, so that the row runs the same
/// however many frames a display shows.
fn steps(seconds: f32) -> (usize, f32) {
    let seconds = seconds * theme::PACE;
    let count = (seconds / STEP).ceil().max(1.0);
    (count as usize, seconds / count)
}

/// A damped spring at rest on zero.
#[derive(Clone, Copy, Default)]
pub struct Glide {
    pub at: f32,
    velocity: f32,
}

impl Glide {
    pub fn from(at: f32) -> Self {
        Self { at, velocity: 0.0 }
    }

    fn pull(&mut self, to: f32, (period, damping): (f32, f32), dt: f32) {
        let stiffness = std::f32::consts::TAU / period;
        let force = stiffness * stiffness * (to - self.at) - 2.0 * damping * stiffness * self.velocity;
        self.velocity += force * dt;
        self.at += self.velocity * dt;
    }

    fn resting(&self, on: f32, distance: f32) -> bool {
        (self.at - on).abs() < distance && self.velocity.abs() < distance * 20.0
    }

    /// Moves toward zero for `seconds`. False once it is there.
    pub fn step(&mut self, seconds: f32) -> bool {
        let (count, dt) = steps(seconds);
        for _ in 0..count {
            self.pull(0.0, theme::REFLOW, dt);
        }
        let moving = !self.resting(0.0, 0.3);
        if !moving {
            *self = Self::default();
        }
        moving
    }
}

#[derive(Default)]
pub struct Scroll {
    /// How far the row has run: nothing shows its start.
    row: Glide,
    /// How far it can run.
    max: f32,
    /// Where it was asked to go.
    target: Option<f32>,
    /// Set while the pointer holds it.
    held: bool,
    /// The angle the prints trail at, in radians.
    sway: Glide,
    moving: bool,
}

impl Scroll {
    pub fn at(&self) -> f32 {
        self.row.at
    }

    pub fn sway(&self) -> f32 {
        self.sway.at
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    /// Changes how far the row can run. If it is left beyond that, it glides back.
    pub fn set_max(&mut self, max: f32) {
        self.max = max;
        self.target = self.target.map(|target| target.min(max));
        self.moving |= self.row.at > max;
    }

    /// Puts it somewhere, at rest.
    pub fn jump(&mut self, to: f32) {
        (self.row, self.sway) = (Glide::from(to.clamp(0.0, self.max)), Glide::default());
        (self.target, self.held, self.moving) = (None, false, false);
    }

    /// Glides there from wherever it is, at whatever speed it has.
    pub fn go(&mut self, to: f32) {
        self.target = Some(to.clamp(0.0, self.max));
        (self.held, self.moving) = (false, true);
    }

    /// Glides a bit further than it was going.
    pub fn go_by(&mut self, distance: f32) {
        self.go(self.target.unwrap_or(self.row.at) + distance);
    }

    /// Follows a hand or a trackpad, giving way less past the ends.
    pub fn follow(&mut self, to: f32, velocity: f32) {
        let beyond = to - to.clamp(0.0, self.max);
        self.row = Glide { at: to - beyond * (1.0 - theme::GIVE), velocity };
        (self.target, self.held, self.moving) = (None, true, true);
    }

    pub fn nudge(&mut self, distance: f32) {
        let beyond = self.row.at < 0.0 || self.row.at > self.max;
        let distance = if beyond { distance * theme::GIVE } else { distance };
        self.follow_from(self.row.at + distance, distance * 60.0);
    }

    fn follow_from(&mut self, at: f32, velocity: f32) {
        self.row = Glide { at, velocity };
        (self.target, self.held, self.moving) = (None, false, true);
    }

    /// Lets go, keeping its speed.
    pub fn release(&mut self, velocity: f32) {
        (self.row.velocity, self.held, self.moving) = (velocity, false, true);
    }

    /// Catches the row where it is.
    pub fn grab(&mut self) {
        (self.row.velocity, self.target, self.held) = (0.0, None, true);
    }

    pub fn step(&mut self, seconds: f32) {
        if !self.moving {
            return;
        }
        let (count, dt) = steps(seconds);
        for _ in 0..count {
            let beyond = self.row.at.clamp(0.0, self.max);
            if self.held {
                // The hand moves it: its speed only fades, for the sway.
                self.row.velocity *= (-theme::FRICTION * 4.0 * dt).exp();
            } else if let Some(target) = self.target {
                self.row.pull(target, theme::TRAVEL, dt);
            } else if beyond != self.row.at {
                self.row.pull(beyond, theme::STOP, dt);
            } else {
                self.row.velocity *= (-theme::FRICTION * dt).exp();
                self.row.at += self.row.velocity * dt;
            }
            let trail = (-self.row.velocity * theme::SWAY_PER_SPEED).clamp(-theme::SWAY_MOST, theme::SWAY_MOST);
            self.sway.pull(trail, theme::SWING, dt);
        }
        let end = self.target.unwrap_or(self.row.at.clamp(0.0, self.max));
        let still = self.sway.resting(0.0, 0.002)
            && if self.held { self.row.velocity.abs() < 4.0 } else { self.row.resting(end, 0.4) };
        if still {
            let at = if self.held { self.row.at } else { end };
            (self.row, self.sway) = (Glide::from(at), Glide::default());
            (self.target, self.moving) = (None, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing may keep running once the row is still.
    #[test]
    fn it_always_comes_to_rest_within_its_ends() {
        let mut scroll = Scroll::default();
        scroll.set_max(1000.0);
        for (start, velocity) in [(500.0, 6000.0), (500.0, -6000.0), (-80.0, 0.0), (300.0, 40.0)] {
            scroll.follow(start, velocity);
            scroll.release(velocity);
            let frames = (0..1000).take_while(|_| {
                scroll.step(1.0 / 60.0);
                scroll.moving()
            });
            assert!(frames.count() < 600);
            assert!((0.0..=1000.0).contains(&scroll.at()));
            assert_eq!(scroll.sway(), 0.0);
        }
        scroll.go(2000.0);
        while scroll.moving() {
            scroll.step(1.0 / 60.0);
        }
        assert_eq!(scroll.at(), 1000.0);
    }
}
