//! How the clothesline looks and moves: its own colors, type, sizes and springs. It shares the rest
//! with the bar it hangs from.

use std::time::Duration;

use rune::{Color, Spring, SpringPair, TextStyle, Transition};

// Colors.
/// Photo paper.
pub const WHITE: u32 = 0xf4f5f6;
/// Behind a picture that doesn't fill its print, and its buttons.
pub const MATTE: u32 = 0x323539;
pub const CORD: u32 = 0xadb1b5;

// Type. Numbers keep their width as they change.
pub const SMALL: TextStyle = TextStyle::new(13.0, 500.0).features("tnum");

// The line, in points from its top: the bottom of the bar's tools, or of the window's header.

/// Where the parts of the line are in each of the places it hangs. What hangs from the cord keeps
/// its place under it in both.
#[derive(Clone, Copy)]
pub struct Setting {
    /// The height of a header of its own, 0 where the window's header holds what it would.
    pub header: f32,
    /// Where the cord is at its ends once it is down.
    pub cord: f32,
    /// The scrollbar: its top, how high its target is and where the middle of its track is in it.
    pub scrub: [f32; 3],
    /// How far down the line reaches, without and with a scrollbar.
    pub depth: [f32; 2],
}

/// Under the window's header, which has what the line would keep in one.
pub const WINDOW: Setting = Setting { header: 0.0, cord: 21.0, scrub: [206.0, 24.0, 12.0], depth: [219.0, 236.0] };

/// Under the bar's tools.
pub const BAR: Setting = Setting { header: 48.0, cord: 61.0, scrub: [253.0, 19.0, 9.5], depth: [259.0, 276.0] };

/// Two 36-point tool rows plus their outer padding leave 254 points on a short desktop.
/// Keep the print actions clear of the scrollbar, which starts 192 below the cord.
pub const SHORT_BAR: Setting = Setting { header: 36.0, cord: 42.0, scrub: [234.0, 19.0, 9.5], depth: [240.0, 254.0] };

// Under the cord: where the slots of the prints start and end, where the top of a print on a taut
// cord would be, where the captions go and what is said when there are none.
pub const SLOT: f32 = 4.0;
pub const SLOT_END: f32 = 192.0;
pub const PRINT_Y: f32 = 9.0;
pub const CAPTION: f32 = 159.0;
pub const EMPTY_Y: f32 = 63.0;
/// How far from the sides the scrollbar is, and its colors.
pub const TRACK_SIDE: f32 = 34.0;
pub const TRACK: u32 = 0x484a4e;
pub const HANDLE: u32 = 0xc3c4c6;
/// How far above its place the cord and the prints start as the line comes out of the bar.
pub const RAIL_TRAVEL: f32 = 148.0;
pub const TITLE: TextStyle = TextStyle::new(16.0, 595.0).lh(21.0);

// The prints.
/// Between two prints.
pub const GAP: f32 = 26.0;
/// The cord left bare before the first print and after the last of a row that runs.
pub const STRIP_END: f32 = 46.0;
/// How much wider than its print a slot is, on each side.
pub const SLOT_SIDE: f32 = 12.0;
/// How far above a print its pivot is.
pub const PIVOT: f32 = 9.0;
/// How the prints rest, in degrees, and their pegs.
pub const TILT: [f32; 8] = [-2.1, 1.9, -1.3, 1.5, -1.8, 2.2, -1.1, 1.7];
pub const PEG_TILT: [f32; 4] = [-6.0, 5.0, -4.0, 6.0];
/// How far the paper slips below its peg on deletion.
pub const FALL: f32 = 36.0;
/// How much a print under the pointer grows.
pub const LIFT: f32 = 1.075;
/// How fast a print is knocked, in radians per second: as it arrives, and as the pointer comes over
/// it.
pub const ARRIVAL: f32 = 1.35;
pub const HOVERED: f32 = 0.43;

// Motion. Springs take over from wherever they are, so anything can be interrupted.
/// A print straightening under the pointer: there in 150 ms.
pub const SETTLE: Spring = Spring::new(0.15, 0.0);
/// Things appearing and going away.
pub const FADE: Spring = Spring::new(0.22, 0.0);
/// How long a button shows that it worked.
pub const FEEDBACK: Duration = Duration::from_millis(1600);

// The viewer.
pub const BACKDROP: u32 = 0x101113;
/// The rim of its menu.
pub const EDGE: u32 = 0x414448;
/// The room left around the picture.
pub const SIDES: f32 = 32.0;
pub const ABOVE: f32 = 30.0;
pub const BELOW: f32 = 98.0;
/// Between a picture and the next one as they pass.
pub const BETWEEN: f32 = 16.0;
/// Where the top of the menu is, from the bottom, and how far it rises as it comes.
pub const MENU_FROM_BOTTOM: f32 = 72.0;
pub const MENU_RISE: f32 = 9.0;
/// How fast a print is knocked as its picture comes back to it, in radians per second.
pub const LANDING: f32 = 0.54;
pub const MENU_SHADOW: [(f32, f32, f32); 2] = [(12.0, 32.0, 0.2), (2.0, 6.0, 0.13)];

pub const RADIANS: f32 = std::f32::consts::PI / 180.0;

/// The shadows under a print, far then near, as `(y, blur, opacity)`.
pub const PRINT_SHADOW: [(f32, f32, f32); 2] = [(6.0, 12.0, 0.27), (1.0, 3.0, 0.2)];

pub fn color(value: u32) -> Color {
    Color::srgb(value)
}

fn springs(transition: Transition) -> Transition {
    transition.springs(SpringPair::new(FADE, FADE))
}

pub fn fade() -> Transition {
    springs(Transition::opacity())
}
