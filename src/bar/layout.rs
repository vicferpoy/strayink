//! Where the bar is and where each of its parts goes, from how unfolded it is. In points.

/// The height of its compact buttons, and the width of the ones that stay while it is folded.
pub const COMPACT: f32 = 32.0;
pub const NARROW: f32 = 32.0;
pub const MARK: f32 = 22.0;
pub const FOLDED: [f32; 2] = [108.0, 38.0];
const HEIGHT: f32 = 56.0;
/// The ink switch unfolded, and the group beside it.
pub const EYE: f32 = 115.0;
/// What takes its place once the last device is lost.
pub const LOST: f32 = 156.0;
pub const MIDDLE: f32 = 300.0;
/// Where the name of what is shared starts.
const SOURCE: f32 = 73.0;
/// The top edge sticks to the top of the screen when it comes this close.
pub const SNAP: f32 = 10.0;

/// Whether there is room for the words of Stop sharing on a screen this wide.
pub fn labelled(room: [f32; 2]) -> bool {
    room[0] >= 1071.0
}

/// The width of the group at the end, before the chevron.
pub fn end(room: [f32; 2]) -> f32 {
    if labelled(room) { 230.0 } else { 100.0 }
}

/// The width of the unfolded bar on a screen this wide: a little is kept free on each side.
pub fn open_width(room: [f32; 2]) -> f32 {
    (room[0] - 2.0 * (room[0] / 32.0).clamp(12.0, 64.0)).floor().max(FOLDED[0])
}

/// Where the middle group starts when unfolded, with the eye `eye` points wide before it.
fn eye_start(width: f32, eye: f32) -> f32 {
    (width - eye - MIDDLE - 11.0) / 2.0
}

/// How wide the name of what is shared can be, with the eye `eye` points wide.
pub fn source_room(room: [f32; 2], eye: f32) -> f32 {
    // Its button also has an icon, a swap mark and padding.
    (eye_start(open_width(room), eye) - SOURCE - 12.0 - 65.0).clamp(40.0, 280.0)
}

#[derive(Clone, Copy)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// The height of its tools.
    pub height: f32,
    /// How far the line reaches below them.
    pub depth: f32,
    unfolded: f32,
}

/// The bar on a screen of `room`, `unfolded` from 0 to 1, with its line reaching `depth` below it,
/// where its middle was put at `middle` and its top at `top`. It stays inside the screen: a line
/// that doesn't fit lifts it for as long as it is out.
pub fn place(room: [f32; 2], middle: f32, top: f32, unfolded: f32, depth: f32) -> Place {
    let open = open_width(room);
    let at = |width: f32| (middle - width / 2.0).clamp(0.0, (room[0] - width).max(0.0));
    let width = FOLDED[0] + (open - FOLDED[0]) * unfolded;
    let height = FOLDED[1] + (HEIGHT - FOLDED[1]) * unfolded;
    let (folded_x, open_x) = (at(FOLDED[0]), at(open));
    let x = folded_x + (open_x - folded_x) * unfolded;
    let y = top.clamp(0.0, (room[1] - height - depth).max(0.0));
    Place { x, y, width, height, depth, unfolded }
}

/// The parts of the bar, from its top left corner.
pub struct Parts {
    pub mark: [f32; 2],
    pub eye: [f32; 4],
    pub fold: [f32; 2],
    pub left: [f32; 2],
    pub middle: [f32; 2],
    pub end: [f32; 2],
    /// How solid what only the unfolded bar has is.
    pub rest: f32,
}

/// The eye is `eye` points wide once unfolded: it grows with the bar when it has words to show.
pub fn parts(room: [f32; 2], place: Place, eye: f32) -> Parts {
    let open = open_width(room);
    let p = place.unfolded;
    // What only the unfolded bar has comes in at the end, once there is room for it.
    let start = if open < 945.0 { 0.92 } else { 0.72 };
    let u = ((p - start) / (1.0 - start)).clamp(0.0, 1.0);
    let rest = u * u * (3.0 - 2.0 * u);
    let eye_at = eye_start(open, eye);
    let compact = (place.height - COMPACT) / 2.0;
    let tall = (place.height - 36.0) / 2.0;
    let (eye_x, eye_width) = (38.0 + (eye_at - 38.0) * p, NARROW + (eye - NARROW) * rest);
    // The middle group comes in from the middle, and never over the eye on its way.
    let middle = (eye_at + eye + 11.0 - (open - place.width) / 2.0).max(eye_x + eye_width + 11.0);
    Parts {
        mark: [4.0 + 32.0 * p, compact],
        eye: [eye_x, compact, eye_width, COMPACT],
        fold: [72.0 + (open - 114.0) * p, compact],
        left: [4.0, tall],
        middle: [middle, tall],
        end: [place.width - end(room) - 51.0, tall],
        rest,
    }
}
