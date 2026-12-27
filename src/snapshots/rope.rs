//! The physics of the line the snapshots hang from: a cord of 17 knots that sags under their weight,
//! the prints swinging from their pegs and the row running along the cord. One fixed step at a time,
//! with no clock and no UI: inputs go in, positions come out, and [`Rope::settle`] lands exactly
//! where the steps were heading.
//!
//! Positions are in points and angles in radians, with y growing downwards.

use std::array::from_fn;
use std::ops::Range;
use std::sync::LazyLock;

use crate::spring::{self, Spring, mix};

const STEP: f32 = spring::STEP as f32;
pub const KNOTS: usize = 17;
/// How far from its ends the cord is tied, inside the line.
pub const CORD_END: f32 = 21.0;
/// Where the ends of the cord are while the line is away.
const AWAY: f32 = -60.0;
/// The `(stiffness, damping)` of the ends coming down, and of a print sliding to a new place.
const ENDS: (f32, f32) = (490.0, 28.0);
const REFLOW: (f32, f32) = (304.6, 29.7);
const TENSION: f32 = 10_800.0;
const DRAG: f32 = 17.0;
/// What each knot weighs, and what a print adds to the two around it for each unit of its mass.
const WEIGHT: f32 = 1_850.0;
const PRINT_WEIGHT: f32 = 6_200.0;
/// How much of its weight a print under the pointer takes off the cord.
const LIFTED: f32 = 0.4;
/// How soon the row gets where it was asked to go, in seconds.
const SCROLL: f32 = 0.086;
static SCROLL_STEP: LazyLock<f32> = LazyLock::new(|| 1.0 - (-STEP / SCROLL).exp());
/// The pull back of a swinging print, what slows it, and how far it can swing.
const GRAVITY: f32 = 235.0;
const AIR: f32 = 11.0;
const SWING: f32 = 0.17;

/// A print as it hangs: which one it is, where it starts along the row and how big it is.
#[derive(Clone, Copy)]
pub struct Print {
    pub id: u64,
    pub left: f32,
    pub width: f32,
    pub height: f32,
    /// The angle it rests at.
    pub rest: f32,
}

/// Where a print is now.
#[derive(Clone, Copy)]
pub struct Pose {
    /// Its left edge on the line.
    pub left: f32,
    /// How far the cord is under its peg, from where an end at rest is.
    pub drop: f32,
    /// How far it is swung from its resting angle.
    pub swing: f32,
    /// From on the peg to gone.
    pub fall: f32,
}

#[derive(Clone, Copy)]
struct Hung {
    print: Print,
    swing: f32,
    /// Its swing a step ago.
    swung: f32,
    speed: f32,
    /// How far it still is from its new place along the row.
    shift: Spring,
    fall: Spring,
}

fn still(spring: Spring, goal: f32, distance: f32) -> bool {
    (spring.at - goal).abs() < distance && spring.velocity.abs() < distance * 20.0
}

pub struct Rope {
    /// The width of the line.
    width: f32,
    prints: Vec<Hung>,
    lifted: Option<u64>,
    /// Still in sight, but no longer weighing on the cord.
    leaving: Vec<Hung>,
    /// Whether the line is coming down or down, rather than going away.
    down: bool,
    /// The height of both ends.
    ends: Spring,
    heights: [f32; KNOTS],
    speeds: [f32; KNOTS],
    /// How far the row has run, where it was asked to go and how far it can.
    scroll: f32,
    goal: f32,
    max: f32,
    /// How much of the room for a scrollbar has been made, from 0 to 1.
    bar: Spring,
    /// How far what holds the cord has moved since the last step.
    pushed: [f32; 2],
    /// The heights and the row a step ago, and which moment between then and now is shown.
    was_heights: [f32; KNOTS],
    was_scroll: f32,
    blend: f32,
}

impl Default for Rope {
    fn default() -> Self {
        Self {
            width: 1_000.0,
            prints: Vec::new(),
            lifted: None,
            leaving: Vec::new(),
            down: false,
            ends: Spring::rest(AWAY),
            heights: [AWAY; KNOTS],
            speeds: [0.0; KNOTS],
            scroll: 0.0,
            goal: 0.0,
            max: 0.0,
            bar: Spring::rest(0.0),
            pushed: [0.0; 2],
            was_heights: [AWAY; KNOTS],
            was_scroll: 0.0,
            blend: 1.0,
        }
    }
}

impl Rope {
    /// The row on a line `width` wide, which can run up to `max`. A print that was already there
    /// slides to its new place and keeps swinging.
    pub fn hang(&mut self, width: f32, max: f32, prints: impl Iterator<Item = Print>) {
        let old = std::mem::take(&mut self.prints);
        let newest = old.iter().map(|hung| hung.print.id).max();
        // How far the print before is from its place.
        let mut beside = Spring::default();
        self.prints = prints
            .map(|print| {
                let previous = old.iter().find(|hung| hung.print.id == print.id).copied().or_else(|| {
                    let index = self.leaving.iter().position(|hung| hung.print.id == print.id)?;
                    Some(self.leaving.remove(index))
                });
                let hung = match previous {
                    Some(hung) => {
                        let mut shift = hung.shift;
                        shift.shift(hung.print.left - print.left);
                        Hung { print, shift, ..hung }
                    }
                    None => {
                        // One that arrives at the end comes in beside its neighbor, not on top of
                        // it, while the row is still making room.
                        let arriving = newest.is_some_and(|newest| print.id > newest);
                        let shift = if arriving { beside } else { Spring::default() };
                        Hung { print, swing: 0.0, swung: 0.0, speed: 0.0, shift, fall: Spring::default() }
                    }
                };
                beside = hung.shift;
                hung
            })
            .collect();
        (self.width, self.max) = (width, max);
        self.goal = self.goal.min(max);
    }

    /// Release the load now. Keep the peg and its paper together in the view until the fade ends.
    pub fn detach(&mut self, index: usize) {
        self.leaving.push(self.prints.remove(index));
    }

    pub fn leaving(&self) -> impl Iterator<Item = (u64, Pose)> + '_ {
        self.leaving.iter().map(|hung| (hung.print.id, self.shown(hung)))
    }

    /// After a completed deletion there is no fall left to reverse.
    pub fn restore(&mut self, index: usize) {
        self.prints[index].fall = Spring::rest(1.0);
    }

    /// Lets the line come down, or sends it away.
    pub fn set_down(&mut self, down: bool) {
        self.down = down;
    }

    /// Which moment between the last two steps is shown, from 0 to 1.
    pub fn show_at(&mut self, blend: f32) {
        self.blend = blend;
    }

    /// How far the row shows to have run.
    pub fn scroll(&self) -> f32 {
        mix(self.was_scroll, self.scroll, self.blend)
    }

    pub fn goal(&self) -> f32 {
        self.goal
    }

    pub fn max(&self) -> f32 {
        self.max
    }

    /// How high the two ends of the cord show.
    pub fn ends(&self) -> f32 {
        self.ends.shown(self.blend)
    }

    /// How much of the room for a scrollbar shows, from 0 to 1: it makes way once the row can run.
    pub fn scrollbar(&self) -> f32 {
        self.bar.shown(self.blend).clamp(0.0, 1.0)
    }

    fn scrollbar_goal(&self) -> f32 {
        f32::from(u8::from(self.max > 0.0))
    }

    /// Runs the row to `to`, bit by bit.
    pub fn run_to(&mut self, to: f32) {
        self.goal = to.clamp(0.0, self.max);
    }

    /// Has the row at `to` without going there: nothing feels it. For a line that just came.
    pub fn jump(&mut self, to: f32) {
        self.goal = to.clamp(0.0, self.max);
        (self.scroll, self.was_scroll) = (self.goal, self.goal);
        self.bar = Spring::rest(self.scrollbar_goal());
    }

    /// Puts the row at `to` at once, as a hand or a trackpad does. The prints feel it.
    pub fn drag_to(&mut self, to: f32) {
        self.goal = to.clamp(0.0, self.max);
        self.pushed[0] += self.scroll - self.goal;
        (self.scroll, self.was_scroll) = (self.goal, self.goal);
    }

    /// Tells it that what it hangs from moved.
    pub fn push(&mut self, x: f32, y: f32) {
        self.pushed[0] += x;
        self.pushed[1] += y;
    }

    /// A small knock to a print, toward the side it leans to: it arrives, the pointer comes over
    /// it, or it lands back on its peg.
    pub fn knock(&mut self, id: u64, speed: f32) {
        if let Some(hung) = self.prints.iter_mut().find(|hung| hung.print.id == id) {
            hung.speed += speed.copysign(hung.print.rest);
        }
    }

    /// The print under the pointer weighs a little less.
    pub fn lift(&mut self, id: Option<u64>) {
        self.lifted = id;
    }

    /// The height of the cord at each knot, as shown.
    pub fn knots(&self) -> [f32; KNOTS] {
        from_fn(|i| mix(self.was_heights[i], self.heights[i], self.blend))
    }

    /// Where the knot `index` is across the line.
    pub fn knot_x(&self, index: usize) -> f32 {
        CORD_END + index as f32 * (self.width - 2.0 * CORD_END) / (KNOTS - 1) as f32
    }

    /// Where the print `index` of the row shows.
    pub fn pose(&self, index: usize) -> Pose {
        self.shown(&self.prints[index])
    }

    fn shown(&self, hung: &Hung) -> Pose {
        let left = hung.print.left + hung.shift.shown(self.blend) - self.scroll();
        let (knot, along) = self.under(left, hung.print.width);
        let a = mix(self.was_heights[knot], self.heights[knot], self.blend);
        let b = mix(self.was_heights[knot + 1], self.heights[knot + 1], self.blend);
        let drop = mix(a, b, along);
        let fall = hung.fall.shown(self.blend).clamp(0.0, 1.0);
        Pose { left, drop, swing: mix(hung.swung, hung.swing, self.blend), fall }
    }

    /// The prints in sight and their neighbors. During reflow the shifts need not be in order.
    pub fn visible(&self) -> Range<usize> {
        let scroll = self.scroll();
        let mut visible = self.prints.iter().enumerate().filter(|(_, hung)| {
            let left = hung.print.left + hung.shift.shown(self.blend) - scroll;
            self.overlaps(left, hung.print.width)
        });
        let Some((first, _)) = visible.next() else { return 0..0 };
        let last = visible.next_back().map_or(first, |(index, _)| index);
        first.saturating_sub(1)..(last + 2).min(self.prints.len())
    }

    fn left(&self, hung: &Hung) -> f32 {
        hung.print.left + hung.shift.at - self.scroll
    }

    /// Whether any of it shows on the line.
    fn in_sight(&self, hung: &Hung) -> bool {
        self.overlaps(self.left(hung), hung.print.width)
    }

    fn overlaps(&self, left: f32, width: f32) -> bool {
        left <= self.width + 34.0 && left + width >= -22.0
    }

    /// The knot before a print's peg, and how far it is from there to the next one, from 0 to 1.
    fn under(&self, left: f32, width: f32) -> (usize, f32) {
        let center = left + width / 2.0;
        let span = (self.width - 2.0 * CORD_END).max(1.0);
        let at = ((center - CORD_END) / span * (KNOTS - 1) as f32).clamp(0.0, (KNOTS - 1) as f32 - 0.000_1);
        (at as usize, at.fract())
    }

    /// What each knot carries.
    fn loads(&self) -> [f32; KNOTS] {
        let mut loads = [WEIGHT; KNOTS];
        for hung in self.prints.iter().filter(|hung| self.in_sight(hung)) {
            let mass = hung.print.width * hung.print.height / 20_000.0;
            let weight = PRINT_WEIGHT * mass * if self.lifted == Some(hung.print.id) { 1.0 - LIFTED } else { 1.0 };
            let (knot, along) = self.under(self.left(hung), hung.print.width);
            loads[knot] += weight * (1.0 - along);
            loads[knot + 1] += weight * along;
        }
        loads
    }

    fn ends_goal(&self) -> f32 {
        if self.down { 0.0 } else { AWAY }
    }

    /// Check both speed and distance from equilibrium: even a taut cord stops at a turnaround.
    pub fn is_moving(&self) -> bool {
        if self.pushed != [0.0; 2] || !self.leaving.is_empty()
            || (self.goal - self.scroll).abs() >= 0.04
            || !still(self.ends, self.ends_goal(), 0.04)
            || !still(self.bar, self.scrollbar_goal(), 0.001)
            || self.speeds.iter().any(|speed| speed.abs() >= 1.0)
        {
            return true;
        }
        if self.prints.iter().any(|hung| self.in_sight(hung) && (
            hung.swing.abs() >= 0.0009 || hung.speed.abs() >= 0.018
            || !still(hung.shift, 0.0, 0.04) || !still(hung.fall, 0.0, 0.001)
        )) {
            return true;
        }
        if !self.down && self.heights == [AWAY; KNOTS] {
            return false;
        }
        self.heights.iter().zip(self.equilibrium()).any(|(at, goal)| (at - goal).abs() >= 0.05)
    }

    /// One [`STEP`] of everything.
    pub fn step(&mut self) {
        (self.was_heights, self.was_scroll) = (self.heights, self.scroll);
        self.ends.step(self.ends_goal(), ENDS);
        self.bar.step(self.scrollbar_goal(), REFLOW);
        let run = *SCROLL_STEP * (self.goal - self.scroll);
        self.scroll += run;
        // On very long rows the remaining step can be smaller than one float increment.
        if self.scroll == self.was_scroll {
            self.scroll = self.goal;
        }
        for hung in &mut self.prints {
            hung.fall.step(0.0, REFLOW);
            hung.shift.step(0.0, REFLOW);
            hung.swung = hung.swing;
        }
        self.leaving.retain_mut(|hung| {
            hung.fall.step(1.0, REFLOW);
            hung.shift.step(0.0, REFLOW);
            hung.swung = hung.swing;
            !(hung.fall.at >= 0.999 && hung.fall.velocity.abs() < 0.05 && still(hung.shift, 0.0, 0.04))
        });
        // How fast what holds the cord moves along it and across it, as felt by what hangs.
        let along = ((self.pushed[0] - run) / STEP).clamp(-2_100.0, 2_100.0);
        let across = (self.pushed[1] / STEP).clamp(-1_650.0, 1_650.0);
        self.pushed = [0.0; 2];

        let loads = self.loads();
        let last = KNOTS - 1;
        (self.heights[0], self.heights[last]) = (self.ends.at, self.ends.at);
        (self.speeds[0], self.speeds[last]) = (0.0, 0.0);
        for (i, load) in loads.iter().enumerate().take(last).skip(1) {
            let pull = TENSION * (self.heights[i - 1] + self.heights[i + 1] - 2.0 * self.heights[i]);
            self.speeds[i] += STEP * (pull + load - DRAG * self.speeds[i]) - 0.2 * across;
        }
        // Only once every speed is known.
        for i in 1..last {
            self.heights[i] += STEP * self.speeds[i];
        }

        for index in 0..self.prints.len() {
            let hung = self.prints[index];
            if !self.in_sight(&hung) {
                let hung = &mut self.prints[index];
                (hung.swing, hung.swung, hung.speed) = (0.0, 0.0, 0.0);
                continue;
            }
            let (knot, at) = self.under(self.left(&hung), hung.print.width);
            let cord = self.speeds[knot] + (self.speeds[knot + 1] - self.speeds[knot]) * at;
            let mass = hung.print.width * hung.print.height / 20_000.0;
            let pull = -GRAVITY * hung.swing.sin() / mass - AIR * hung.speed;
            let knocked = (0.042 * along).clamp(-22.0, 22.0) + 0.72 * cord * hung.print.rest;
            let hung = &mut self.prints[index];
            hung.speed += STEP * (pull + knocked);
            hung.swing = (hung.swing + STEP * hung.speed).clamp(-SWING, SWING);
        }
    }

    /// Where every knot's pull equals its load. The slope of the first span follows from the
    /// loads, and each knot takes its own load off the next span.
    fn equilibrium(&self) -> [f32; KNOTS] {
        let loads = self.loads();
        let mut slope = (1..KNOTS - 1).map(|i| loads[i] * (KNOTS - 1 - i) as f32).sum::<f32>()
            / ((KNOTS - 1) as f32 * TENSION);
        let mut heights = [self.ends_goal(); KNOTS];
        for (i, load) in loads.iter().enumerate().take(KNOTS - 1).skip(1) {
            heights[i] = heights[i - 1] + slope;
            slope -= load / TENSION;
        }
        heights
    }

    /// Everything where it ends up, at rest.
    pub fn settle(&mut self) {
        self.pushed = [0.0; 2];
        self.scroll = self.goal;
        self.leaving.clear();
        for hung in &mut self.prints {
            hung.fall = Spring::default();
            (hung.swing, hung.swung, hung.speed, hung.shift) = (0.0, 0.0, 0.0, Spring::default());
        }
        self.speeds = [0.0; KNOTS];
        self.bar = Spring::rest(self.scrollbar_goal());
        self.ends = Spring::rest(self.ends_goal());
        self.heights = if self.down { self.equilibrium() } else { [AWAY; KNOTS] };
        (self.was_heights, self.was_scroll) = (self.heights, self.scroll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spring::Steps;

    fn print(id: u64) -> Print {
        let rest = if id.is_multiple_of(2) { 0.03 } else { -0.03 };
        Print { id, left: 46.0 + id as f32 * 228.0, width: 202.0, height: 121.0, rest }
    }

    fn line() -> Rope {
        let mut rope = Rope::default();
        rope.hang(1_200.0, 6_000.0, (0..30).map(print));
        rope.set_down(true);
        rope
    }

    fn run(rope: &mut Rope, steps: usize) {
        (0..steps).for_each(|_| rope.step());
    }

    #[test]
    fn it_heads_for_exactly_where_it_settles() {
        let mut rope = line();
        rope.run_to(2_000.0);
        run(&mut rope, 600);
        assert!(!rope.is_moving());
        let (knots, scroll) = (rope.knots(), rope.scroll());
        rope.settle();
        assert!(knots.iter().zip(rope.knots()).all(|(stepped, still)| (stepped - still).abs() < 0.05));
        assert!((scroll - rope.scroll()).abs() < 0.05);
        assert!(rope.knots()[8] > 0.0, "the middle sags under the weight");
        assert_eq!((rope.knots()[0], rope.knots()[KNOTS - 1], rope.pose(9).swing), (0.0, 0.0, 0.0));
        // A change of load alone must wake the cord, even with every speed at zero.
        rope.lift(Some(10));
        assert!(rope.is_moving());
        rope.lift(None);
        assert!(!rope.is_moving());
        // At rest, a step moves nothing that can be seen.
        rope.step();
        assert!(rope.knots().iter().all(|height| height.is_finite()));
        rope.set_down(false);
        rope.settle();
        assert_eq!(rope.knots(), [AWAY; KNOTS]);
        assert!(!rope.is_moving());
    }

    #[test]
    fn it_scrolls_on_every_frame() {
        for fps in [60.0, 120.0, 144.0] {
            let mut rope = line();
            rope.settle();
            rope.run_to(600.0);
            let (mut steps, mut last) = (Steps::default(), rope.scroll());
            for frame in 0..(fps / 4.0) as usize {
                steps.advance(1.0 / fps, || rope.step());
                rope.show_at(steps.blend());
                assert!(rope.scroll() > last, "{fps} fps, frame {frame}: {last} again");
                last = rope.scroll();
            }
        }
    }

    #[test]
    fn it_stays_bounded_whatever_is_done_to_it() {
        let mut rope = line();
        for turn in 0..4_000 {
            // Shoves in opposite directions on alternate steps excite the stiffest mode of the cord.
            let side = if turn % 2 == 0 { 1.0 } else { -1.0 };
            rope.push(side * 5_000.0, side * 5_000.0);
            if turn % 50 == 0 {
                rope.drag_to((turn % 700) as f32 * 9.0);
                rope.knock(turn / 50 % 30, 40.0);
            }
            rope.set_down(turn % 900 < 600);
            rope.step();
            assert!(rope.knots().iter().all(|height| height.abs() < 400.0), "{turn}: {:?}", rope.knots());
            assert!((0..30).all(|index| rope.pose(index).swing.abs() <= SWING));
        }
        rope.set_down(true);
        run(&mut rope, 600);
        let knots = rope.knots();
        rope.settle();
        assert!(knots.iter().zip(rope.knots()).all(|(stepped, still)| (stepped - still).abs() < 0.05));
    }
}
