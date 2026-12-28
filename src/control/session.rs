//! What is shared, on the left, and on the right how to connect a tablet or, once one is
//! connected, the controls.

use rune::{El, Transition, Tx, col, el, row};

use super::style::{self, Weight};
use super::{Mode, SIDE, State, connected, drawer, pair, picture_id};
use crate::sharing::{Shared, Status};
use crate::source::Source;
use crate::spring::mix;

/// Where the middle of what shows is at each depth of the line of snapshots, in a room `height`
/// high, from its top.
pub fn center(height: f32, depth: f32) -> f32 {
    (height - depth) / 2.0 - 29.0 * (1.0 - drawer::portion(depth))
}

pub fn view(state: &State, [width, height]: [f32; 2]) -> El {
    let Status::Sharing(shared) = &state.status else { return el() };
    let content = width - 2.0 * SIDE;
    let gap = (width * 0.05).clamp(36.0, 68.0).round();
    let left = ((content - gap) * 1.3 / 2.3).round();
    let right = content - gap - left;
    let x = width - SIDE - right;

    let (key, panel) = match (state.connected > 0 && !state.adding, state.usb) {
        (false, false) => ("pair", pair::code(state, [x, right], height)),
        (connected, _) => {
            let (key, panel) = match connected {
                true => ("connected", connected::view(state)),
                false => ("usb", pair::usb(state)),
            };
            // It takes twice the height of the middle, with the panel in its own middle.
            let moves = &state.shelf.moves;
            let laid = center(height, moves.laid());
            let (at, offset) = moves.place(move |depth| [x, depth + center(height, depth) - laid]);
            let middle = col()
                .absolute(at[0], at[1])
                .size(right, 2.0 * laid)
                .justify_center()
                .live_offset(&offset)
                .child(panel.w(right));
            (key, el().child(middle))
        }
    };
    // Only this side changes while the source stays the same.
    let panel = panel
        .key(key)
        .absolute(0.0, 0.0)
        .size(width, height)
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
        .transition_motion(style::ARRIVE, style::fade(0.125));
    el().child(source(state, shared, left, [width, height]))
        .child(el().key("actions").absolute(0.0, 0.0).size(width, height).child(panel))
}

/// The shared source: its picture, its name and what the tablet sees of it.
fn source(state: &State, shared: &Shared, left: f32, [width, height]: [f32; 2]) -> El {
    let id = picture_id(shared.source);
    // The picture gets lower with the line out, and what is under it closes up.
    let big = (left * 9.0 / 16.0).round();
    #[cfg(target_os = "linux")]
    let big = big.min(height - 184.0);
    // The Linux window privacy note can wrap onto a second line.
    #[cfg(target_os = "linux")]
    let extra = if matches!(shared.source, Source::Window(_)) { 19.0 } else { 0.0 };
    #[cfg(not(target_os = "linux"))]
    let extra = 0.0;
    let low = big.min(height - drawer::OPEN - 121.0 - extra);
    let high = move |depth: f32| mix(big, low, drawer::portion(depth)) - drawer::past(depth);
    let wide = move |depth: f32| left * high(depth) / big;
    let over = move |depth: f32| mix(20.0, 14.0, drawer::portion(depth));
    let under = move |depth: f32| mix(17.0, 10.0, drawer::portion(depth));
    // The names are 46 high and the line about privacy 19.
    let top = move |depth: f32| {
        center(height, depth) - (high(depth) + over(depth) + 46.0 + under(depth) + 19.0 + extra) / 2.0
    };
    let x = move |depth: f32| SIDE + (left - wide(depth)) / 2.0;

    let moves = &state.shelf.moves;
    let (at, offset) = moves.place(move |depth| [x(depth), depth + top(depth)]);
    let (laid, scale) = moves.size(high);
    let size = [(left * laid / big).round(), laid];
    let (names_at, names_offset) = moves.place(move |depth| [x(depth), depth + top(depth) + high(depth) + over(depth)]);
    let (privacy_at, privacy_offset) =
        moves.place(move |depth| [x(depth), depth + top(depth) + high(depth) + over(depth) + 46.0 + under(depth)]);
    // The button stays at the picture's right edge as it narrows.
    let (_, change_offset) = moves.place(move |depth| [wide(depth), 0.0]);

    // What the line under the name shows, and how it is read out.
    let detail = match shared.source {
        Source::Window(_) => (shared.detail != shared.title).then(|| [shared.detail.clone(), shared.detail.clone()]),
        Source::Display(_) | Source::Region(..) => {
            let rect = shared.area.rect;
            Some([format!("{} × {}", rect.width, rect.height), format!("{} by {} pixels", rect.width, rect.height)])
        }
    };
    let mode = Mode::of(shared.source);
    let (note, color) = match state.stalled {
        true => ("Can’t capture the screen. Trying again…", style::HIDDEN_INK),
        false => (mode.privacy(), style::SECONDARY),
    };
    let privacy = style::label(note, style::SMALL, color);
    #[cfg(target_os = "linux")]
    let privacy = privacy.w(size[0]).wrap();
    let names = col()
        .grow(1.0)
        .w(0.0)
        .child(
            style::label(shared.title.as_str(), style::SESSION_NAME, style::PAPER)
                .truncate()
                .help_when_truncated(shared.title.as_str()),
        )
        .children(detail.map(|[detail, name]| {
            style::label(detail.as_str(), style::SMALL, style::SECONDARY)
                .label(name)
                .mt(3.0)
                .truncate()
                .help_when_truncated(detail)
        }));
    let change = style::button("change", "Change what is shared", "Change", None, Weight::Raised)
        .live_offset(&change_offset)
        .on_press(move |state: &mut State, tx: &mut Tx| state.choose(mode, tx));
    #[cfg(not(target_os = "linux"))]
    let preview = state.preview.as_ref();
    #[cfg(target_os = "linux")]
    let preview = None;
    let picture = style::picture(preview, mode.symbol(), size)
        .key(id.clone())
        .matched(id)
        .matched_motion(style::SOURCE_TRAVEL);
    el().key("source")
        .role("group")
        .label(format!("Sharing {}", shared.title))
        .absolute(0.0, 0.0)
        .size(width, height)
        .child(
            el().absolute(at[0], at[1])
                .size(size[0], size[1])
                .origin(0.0, 0.0)
                .live_offset(&offset)
                .live_scale(&scale)
                .child(picture),
        )
        .child(
            row()
                .absolute(names_at[0], names_at[1])
                .w(size[0])
                .gap(16.0)
                .items_center()
                .live_offset(&names_offset)
                .child(names)
                .child(change),
        )
        .child(
            privacy.absolute(privacy_at[0], privacy_at[1])
                .live_offset(&privacy_offset),
        )
}
