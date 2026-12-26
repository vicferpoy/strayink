//! How the line of snapshots comes out of the control window's header: one depth in points, moved by
//! a spring in fixed steps, drives everything. The page moves down by it, and what is in the page is
//! laid out where it rests and moved from there by `Live` values, so that no frame of a movement
//! builds anything.

use std::cell::{Cell, RefCell};

use rune::Live;

use crate::spring::{Spring, Steps};
pub use crate::spring::smooth;

/// How far down the line reaches, without and with a scrollbar.
const DEPTH: [f32; 2] = crate::snapshots::WINDOW.depth;
/// The depth of the line while nothing scrolls, which the page makes room for.
pub const OPEN: f32 = DEPTH[0];
/// The `(stiffness, damping)` of coming out, and of going back.
const OUT: (f32, f32) = (390.0, 32.0);
const IN: (f32, f32) = (530.0, 43.0);
/// Let a fresh push or knock reach the cord before testing for rest.
const QUIET: u32 = 5;

#[derive(Default)]
pub struct Depth {
    /// Whether the line is wanted out, and whether it has a scrollbar.
    open: bool,
    scrolls: bool,
    spring: Spring,
    /// How far down it shows.
    shown: f32,
    steps: Steps,
    quiet: u32,
    moving: bool,
}

impl Depth {
    /// Whether the line is out, or on its way there.
    pub fn open(&self) -> bool {
        self.open
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    fn goal(&self) -> f32 {
        match self.open {
            true => DEPTH[usize::from(self.scrolls)],
            false => 0.0,
        }
    }

    /// Lets the line out or takes it back, from wherever it is and at whatever speed it has.
    pub fn set_open(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.wake();
        }
    }

    /// Makes room for a scrollbar, or gives it back.
    pub fn set_scrolls(&mut self, scrolls: bool) {
        if self.scrolls != scrolls {
            self.scrolls = scrolls;
            self.wake();
        }
    }

    /// Something was done to what moves with it: it goes on until that is still too.
    pub fn wake(&mut self) {
        if !self.moving {
            self.steps = Steps::default();
        }
        (self.quiet, self.moving) = (0, true);
    }

    /// Moves on for `seconds`, taking `step` along with each of its own. False once it is still.
    pub fn advance(&mut self, seconds: f64, rope_moving: bool, mut step: impl FnMut()) -> bool {
        if !self.moving {
            return false;
        }
        let goal = self.goal();
        let mut steps = self.steps;
        steps.advance(seconds, || {
            self.spring.step(goal, if self.open { OUT } else { IN });
            step();
            self.quiet = self.quiet.saturating_add(1);
        });
        self.steps = steps;
        let near = (self.spring.at - goal).abs() < 0.125 && self.spring.velocity.abs() < 1.0;
        if self.quiet >= QUIET && near && !rope_moving {
            self.settle();
        } else {
            self.show();
        }
        self.moving
    }

    fn show(&mut self) {
        let (at, goal) = (self.spring.shown(self.blend()), self.goal());
        // Losing the scrollbar, it keeps the deeper bound until it is back above the shallower one.
        let bound = if goal <= DEPTH[0] && self.shown <= DEPTH[0] { DEPTH[0] } else { DEPTH[1] };
        let near = (at - goal).abs() < 0.035 && self.spring.velocity.abs() < 1.0;
        self.shown = if near { goal } else { at.clamp(0.0, bound) };
    }

    /// Lands where it was going, at rest.
    pub fn settle(&mut self) {
        self.spring = Spring::rest(self.goal());
        self.shown = self.goal();
        (self.steps, self.moving) = (Steps::default(), false);
    }

    /// Which moment between the last two steps is on the screen, for what takes them with it.
    pub fn blend(&self) -> f32 {
        self.steps.blend()
    }

    /// How far down the line shows, in points.
    pub fn shown(&self) -> f32 {
        self.shown
    }

    /// How fast it is coming out, in points per second.
    pub fn velocity(&self) -> f32 {
        self.spring.velocity
    }

    /// The depth the view is laid out for: where it rests, or the closed page while it travels.
    pub fn laid(&self) -> f32 {
        match self.moving {
            false => self.shown,
            true => 0.0,
        }
    }
}

type At = Box<dyn Fn(f32) -> [f32; 2]>;
type Of = Box<dyn Fn(f32) -> f32>;

enum Binding {
    Offset(Live<[f32; 2]>, At),
    Scale(Live<f32>, Of),
    Opacity(Live<f32>, Of),
}

/// What moves as the line comes out. The view registers each thing as it builds, with what it is at
/// any depth, and every frame of a movement sets it.
#[derive(Default)]
pub struct Moves {
    bindings: RefCell<Vec<Binding>>,
    /// The depth the view is laid out for, and the one that shows.
    laid: Cell<f32>,
    depth: Cell<f32>,
}

fn offset(at: &At, laid: f32, depth: f32) -> [f32; 2] {
    if depth == laid {
        return [0.0; 2];
    }
    let ([x, y], [from_x, from_y]) = (at(depth), at(laid));
    [x - from_x.round(), y - from_y.round()]
}

fn scale(size: &Of, laid: f32, depth: f32) -> f32 {
    if depth == laid { 1.0 } else { size(depth) / size(laid).round().max(1.0) }
}

impl Moves {
    /// Forgets what was registered: the view is being built for `laid`, and shows at `depth`.
    pub fn begin(&self, laid: f32, depth: f32) {
        self.bindings.borrow_mut().clear();
        self.laid.set(laid);
        self.depth.set(depth);
    }

    /// The depth the view is laid out for.
    pub fn laid(&self) -> f32 {
        self.laid.get()
    }

    /// Something whose corner is at `at(depth)`: where to lay it out, and the offset to bind it to.
    pub fn place(&self, at: impl Fn(f32) -> [f32; 2] + 'static) -> ([f32; 2], Live<[f32; 2]>) {
        let at: At = Box::new(at);
        let (laid, depth) = (self.laid.get(), self.depth.get());
        let [x, y] = at(laid);
        let live = Live::new(offset(&at, laid, depth));
        self.bindings.borrow_mut().push(Binding::Offset(live.clone(), at));
        ([x.round(), y.round()], live)
    }

    /// Something that is `size(depth)` high: how high to lay it out, and the scale to bind it to.
    pub fn size(&self, size: impl Fn(f32) -> f32 + 'static) -> (f32, Live<f32>) {
        let size: Of = Box::new(size);
        let (laid, depth) = (self.laid.get(), self.depth.get());
        let height = size(laid).round();
        let live = Live::new(scale(&size, laid, depth));
        self.bindings.borrow_mut().push(Binding::Scale(live.clone(), size));
        (height, live)
    }

    pub fn opacity(&self, value: impl Fn(f32) -> f32 + 'static) -> Live<f32> {
        let live = Live::new(value(self.depth.get()));
        self.bindings.borrow_mut().push(Binding::Opacity(live.clone(), Box::new(value)));
        live
    }

    /// Moves everything to `depth`.
    pub fn set(&self, depth: f32) {
        self.depth.set(depth);
        let laid = self.laid.get();
        for binding in self.bindings.borrow().iter() {
            match binding {
                Binding::Offset(live, at) => live.set(offset(at, laid, depth)),
                Binding::Scale(live, size) => live.set(scale(size, laid, depth)),
                Binding::Opacity(live, value) => live.set(value(depth)),
            };
        }
    }
}

/// How far out the line is at `depth`, from 0 to 1, its scrollbar aside.
pub fn portion(depth: f32) -> f32 {
    (depth / DEPTH[0]).clamp(0.0, 1.0)
}

/// How far past the line without a scrollbar it is at `depth`.
pub fn past(depth: f32) -> f32 {
    (depth - DEPTH[0]).max(0.0)
}

/// How far above its place the cord with its prints is, at `depth` and `velocity`.
pub fn rail(depth: f32, velocity: f32) -> f32 {
    let lead = if velocity > 0.0 { 0.012 } else { 0.024 };
    (portion(depth) - 1.0) * (112.0 - lead * velocity)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of `seconds` until it sleeps.
    fn run(depth: &mut Depth, seconds: f64) -> usize {
        (0..10_000).take_while(|_| depth.advance(seconds, false, || {})).count()
    }

    #[test]
    fn it_comes_to_rest_exactly_where_it_was_going() {
        for seconds in [1.0 / 60.0, 1.0 / 144.0] {
            let mut depth = Depth::default();
            depth.set_open(true);
            assert!((run(&mut depth, seconds) as f64) * seconds < 1.5);
            assert_eq!((depth.shown(), depth.laid()), (DEPTH[0], DEPTH[0]));
            depth.wake();
            assert!((0..150).all(|_| depth.advance(seconds, true, || {})));
            assert!(!depth.advance(seconds, false, || {}));
            depth.set_scrolls(true);
            run(&mut depth, seconds);
            assert_eq!(depth.shown(), DEPTH[1]);
            depth.set_open(false);
            run(&mut depth, seconds);
            assert_eq!((depth.shown(), depth.laid()), (0.0, 0.0));
        }
    }

    #[test]
    fn every_frame_shows_something_new() {
        for fps in [60.0, 120.0, 144.0] {
            for open in [true, false] {
                let mut depth = Depth::default();
                depth.set_open(true);
                if !open {
                    depth.settle();
                    depth.set_open(false);
                }
                let (mut seconds, mut last) = (1.0 / 120.0, depth.shown());
                for frame in 0.. {
                    depth.advance(seconds, false, || {});
                    let shown = depth.shown();
                    let onward = if open { shown > last } else { shown < last };
                    assert!(onward, "{fps} fps, frame {frame}: {shown} after {last}");
                    (seconds, last) = (1.0 / fps, shown);
                    if (shown - depth.goal()).abs() < 2.0 {
                        break;
                    }
                }
            }
        }
    }

    #[test]
    fn it_stays_bounded_however_it_is_interrupted() {
        let mut depth = Depth::default();
        for turn in 0..500 {
            depth.set_open(turn % 2 == 0);
            depth.set_scrolls(turn % 3 == 0);
            // A stall of a minute counts as one short frame.
            let seconds = if turn % 7 == 0 { 60.0 } else { 0.004 * f64::from(turn % 11) };
            depth.advance(seconds, false, || {});
            assert!((0.0..=DEPTH[1]).contains(&depth.shown()));
        }
        depth.set_open(false);
        run(&mut depth, 1.0 / 60.0);
        assert_eq!((depth.shown(), depth.moving()), (0.0, false));
    }
}
