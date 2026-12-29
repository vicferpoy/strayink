//! Where the bar is and where each of its parts goes, from how unfolded it is. In points.

/// The height of its compact buttons, and the width of the ones that stay while it is folded.
pub const COMPACT: f32 = 32.0;
pub const NARROW: f32 = 32.0;
pub const MARK: f32 = 22.0;
pub const FOLDED: [f32; 2] = [108.0, 38.0];
/// The box that centers what the folded bar says by itself.
pub const NOTICE: [f32; 2] = [240.0, 31.0];
const HEIGHT: f32 = 56.0;
const STACKED_HEIGHT: f32 = 88.0;
/// The ink switch unfolded, and the group beside it.
pub const EYE: f32 = 115.0;
/// What takes its place once the last device is lost.
pub const LOST: f32 = 156.0;
const MIDDLE: f32 = 300.0;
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

/// The lost-device message is wider than the ink switch. Reserve space for either
/// before choosing a single row, so losing a device never moves the drawer.
pub fn stacked(room: [f32; 2]) -> bool {
    open_width(room) < 860.0
}

/// Leave room for the entire drawer, even when the row of snapshots scrolls.
pub fn short(room: [f32; 2]) -> bool {
    let tools = if stacked(room) { STACKED_HEIGHT } else { HEIGHT };
    // Wayland reports the whole output as its work area, including Plasma's panel.
    // Allow room for the panel without restricting where the bar can be dragged.
    let panel = if cfg!(target_os = "linux") { 48.0 } else { 0.0 };
    room[1] < tools + crate::snapshots::Clothesline::DEEPEST + panel
}

pub fn middle_width(room: [f32; 2]) -> f32 {
    if stacked(room) { (open_width(room) - 180.0).clamp(270.0, MIDDLE) } else { MIDDLE }
}

/// Where the middle group starts when unfolded, with the eye `eye` points wide before it.
fn eye_start(room: [f32; 2], eye: f32) -> f32 {
    let width = open_width(room);
    let group = eye + MIDDLE + 11.0;
    ((width - group) / 2.0).min(width - end(room) - 63.0 - group)
}

/// How wide the name of what is shared can be, with the eye `eye` points wide.
pub fn source_room(room: [f32; 2], eye: f32) -> f32 {
    // Its button also has an icon, a swap mark and padding.
    let open = open_width(room);
    let limit = if stacked(room) {
        // At the start of the fade the right group is still moving out.
        FOLDED[0] + (open - FOLDED[0]) * 0.92 - end(room) - 51.0
    } else {
        eye_start(room, eye)
    };
    (limit - SOURCE - 12.0 - 65.0).clamp(40.0, 280.0)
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
    let high = if !stacked(room) { HEIGHT } else if short(room) { 74.0 } else { STACKED_HEIGHT };
    let height = FOLDED[1] + (high - FOLDED[1]) * unfolded;
    let (folded_x, open_x) = (at(FOLDED[0]), at(open));
    let x = folded_x + (open_x - folded_x) * unfolded;
    let y = top.clamp(0.0, (room[1] - height - depth).max(0.0));
    Place { x, y, width, height, depth, unfolded }
}

/// The notice follows the folded bar, staying inside the display as the bar moves.
pub fn notice(room: [f32; 2], place: Place) -> [f32; 2] {
    let [width, height] = NOTICE;
    let below = FOLDED[1] + 7.0;
    let y = if place.y + below + height > room[1] { -(height + 7.0) } else { below };
    let x = ((FOLDED[0] - width) / 2.0).min(room[0] - place.x - width).max(-place.x);
    [x, y]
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
    let stacked = stacked(room);
    let start = if open < 945.0 { 0.92 } else { 0.72 };
    let u = ((p - start) / (1.0 - start)).clamp(0.0, 1.0);
    let rest = u * u * (3.0 - 2.0 * u);
    let end_x = place.width - end(room) - 51.0;
    let fold_x = 72.0 + (open - 114.0) * p;
    if stacked {
        // Source and window actions above, switches and snapshot actions below.
        // The second row travels with the bottom edge, clear of the drawer.
        let eye_at = ((open - eye - 11.0 - middle_width(room)) / 2.0).max(4.0);
        // Pass to the right of the mark until the rows separate.
        let across = (p / 0.8).min(1.0);
        let x = 38.0 + (eye_at.max(70.0) - 38.0) * across
            + (eye_at - 70.0).min(0.0) * ((p - 0.8) / 0.2).max(0.0);
        let tight = short(room);
        let top = if tight { 1.0 } else { 4.0 };
        let y = 3.0 + (if tight { 36.0 } else { 43.0 }) * p;
        let middle = x + eye + 11.0;
        let rest = rest.min(((place.width - middle - middle_width(room)) / 6.0).clamp(0.0, 1.0));
        return Parts {
            mark: [4.0 + 32.0 * p, 3.0 + (top - 1.0) * p],
            eye: [x, y, NARROW + (eye - NARROW) * rest, COMPACT],
            fold: [fold_x, 3.0 + (top - 1.0) * p],
            left: [0.0, top],
            middle: [middle, y - 2.0],
            end: [end_x, top],
            rest,
        };
    }
    let eye_at = eye_start(room, eye);
    let compact = (place.height - COMPACT) / 2.0;
    let tall = (place.height - 36.0) / 2.0;
    let eye_x = 38.0 + (eye_at - 38.0) * p;
    // The full label and switch appear together. Keep their hit areas apart even
    // when the longer loss message or labelled Stop button joins mid-fold.
    let left_gap = eye_x - SOURCE - 65.0 - source_room(room, eye);
    let right_gap = end_x - eye_x - eye - 11.0 - MIDDLE;
    let rest = rest.min((left_gap.min(right_gap) / 12.0).clamp(0.0, 1.0));
    let eye_width = NARROW + (eye - NARROW) * rest;
    Parts {
        mark: [4.0 + 32.0 * (p / start).min(1.0), compact],
        eye: [eye_x, compact, eye_width, COMPACT],
        fold: [fold_x, compact],
        left: [4.0, tall],
        middle: [eye_x + eye + 11.0, tall],
        end: [end_x, tall],
        rest,
    }
}
