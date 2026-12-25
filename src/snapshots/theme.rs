//! How the clothesline and the viewer look and move: every color, type style, size and spring.

use std::time::Duration;

use rune::{Beat, Color, Easing, Spring, SpringPair, TextStyle, Transition};

// Colors.
pub const SURFACE: u32 = 0x191b1d;
pub const RAISED: u32 = 0x222528;
pub const EDGE: u32 = 0x414448;
pub const TEXT: u32 = 0xf7f8f9;
pub const MUTED: u32 = 0xb4b8be;
/// Photo paper, the focus ring and the main action.
pub const WHITE: u32 = 0xf4f5f6;
pub const WHITE_HOVER: u32 = 0xe2e4e6;
pub const WHITE_DOWN: u32 = 0xced1d4;
/// On top of a light button.
pub const INK: u32 = 0x151719;
/// Behind a picture that doesn't fill its print.
pub const MATTE: u32 = 0x323539;
pub const HOVER: u32 = 0x393d41;
pub const DOWN: u32 = 0x56595d;
pub const BACKDROP: u32 = 0x101113;
pub const CORD: u32 = 0xadb1b5;

// Type. Numbers keep their width as they change.
pub const COUNT: TextStyle = TextStyle::new(14.0, 600.0).features("tnum");
pub const SMALL: TextStyle = TextStyle::new(13.0, 500.0).features("tnum");
pub const EMPTY: TextStyle = TextStyle::new(15.0, 500.0);

// The line.
pub const PANEL_HEIGHT: f32 = 266.0;
pub const PANEL_RADIUS: f32 = 18.0;
pub const HEADER: f32 = 52.0;
/// How far below the line its shadow still shows.
pub const SHADOW: f32 = 60.0;
/// The narrowest line.
pub const MIN_PANEL: f32 = 504.0;
/// The top of the line stays this far below the top of the display, or below a bar that is there.
pub const MIN_TOP: f32 = 64.0;
/// How far from its ends the cord is tied, inside the line.
pub const CORD_END: f32 = 21.0;

// The prints.
/// Between two prints.
pub const GAP: f32 = 26.0;
/// The cord left bare before the first print and after the last.
pub const STRIP_END: f32 = 46.0;
/// Where prints start below the top of the line, before the cord's sag.
pub const PRINT_TOP: f32 = 70.0;
/// Where the captions go, and the zone that keeps a print's buttons up.
pub const CAPTION: f32 = 224.0;
pub const ZONE: (f32, f32) = (67.0, 259.0);
/// How much wider than its print that zone is, on each side.
pub const SLOT_SIDE: f32 = 12.0;
/// How far above a print its pivot is.
pub const PIVOT: f32 = 9.0;
/// How the prints rest, in degrees, and their pegs.
pub const TILT: [f32; 8] = [-2.1, 1.9, -1.3, 1.5, -1.8, 2.2, -1.1, 1.7];
pub const PEG_TILT: [f32; 4] = [-6.0, 5.0, -4.0, 6.0];
/// How much a print under the pointer grows.
pub const LIFT: f32 = 1.075;

// Running the row along the cord. Springs here are `(period in seconds, damping)`.
/// How fast time runs for the row, against the clock. Its springs and friction below were judged by
/// eye running this much faster, so this is what keeps their feel.
pub const PACE: f32 = 143.0 / 120.0;
/// How fast a flung row slows down, per second.
pub const FRICTION: f32 = 3.2;
/// How much of a pull past an end it gives.
pub const GIVE: f32 = 0.35;
/// How far a notch of a mouse wheel takes it.
pub const NOTCH: f32 = 140.0;
/// Going where a key or the wheel asked.
pub const TRAVEL: (f32, f32) = (0.38, 1.0);
/// Coming back from past an end.
pub const STOP: (f32, f32) = (0.34, 1.0);
/// Prints closing a gap or making room.
pub const REFLOW: (f32, f32) = (0.36, 0.85);
/// The prints swinging behind the row: this much per point per second, up to a few degrees.
pub const SWING: (f32, f32) = (0.55, 0.3);
pub const SWAY_PER_SPEED: f32 = 0.000_03;
pub const SWAY_MOST: f32 = 2.5 * RADIANS;

// The viewer: the room left around the picture.
pub const SIDES: f32 = 40.0;
pub const ABOVE: f32 = 48.0;
pub const BELOW: f32 = 92.0;

// Motion. Springs take over from wherever they are, so anything can be interrupted.
/// A print straightening under the pointer.
pub const SETTLE: Spring = Spring::new(0.26, 0.15);
/// Prints and the line taking their new places.
pub const MOVE: Spring = Spring::new(0.34, 0.1);
/// Things appearing and going away.
pub const FADE: Spring = Spring::new(0.22, 0.0);
/// The line going back up, or coming back down halfway there.
pub const RETRACT: Spring = Spring::new(0.24, 0.0);
/// How long the line takes to be out of sight.
pub const EXIT: Duration = Duration::from_millis(260);
/// How far up it goes, its shadow included.
pub const GONE: f32 = -(PANEL_HEIGHT + SHADOW);
/// How long a button shows that it worked.
pub const FEEDBACK: Duration = Duration::from_millis(1600);

/// The line coming down, with a small overshoot.
pub const DROP: &[Beat] = &[
    Beat::new(0.0).translate(0.0, -272.0),
    Beat::new(0.228).translate(0.0, 3.0).easing(Easing::cubic(0.35, 0.05, 0.22, 1.0)),
    Beat::new(0.3).easing(Easing::cubic(0.42, 0.0, 0.58, 1.0)),
];
pub const RADIANS: f32 = std::f32::consts::PI / 180.0;

/// The shadows under the line, a print and the viewer's menu, each far then near, as
/// `(y, blur, opacity)`.
pub const LINE_SHADOW: [(f32, f32, f32); 2] = [(16.0, 40.0, 0.27), (2.0, 6.0, 0.2)];
pub const PRINT_SHADOW: [(f32, f32, f32); 2] = [(6.0, 12.0, 0.27), (1.0, 3.0, 0.2)];
pub const MENU_SHADOW: [(f32, f32, f32); 2] = [(12.0, 32.0, 0.2), (2.0, 6.0, 0.13)];

pub fn color(value: u32) -> Color {
    Color::srgb(value)
}

fn springs(transition: Transition) -> Transition {
    transition.springs(SpringPair::new(FADE, FADE))
}

pub fn fade() -> Transition {
    springs(Transition::opacity())
}

/// Growing in from a little smaller.
pub fn grow(from: f32) -> Transition {
    springs(Transition::scale(from))
}

/// Rising in from a little below.
pub fn rise(distance: f32) -> Transition {
    springs(Transition::offset(0.0, distance).combined(Transition::opacity()))
}
