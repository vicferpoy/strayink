//! What is shared, on the left, and on the right how to connect a tablet or, once one is
//! connected, the controls.

use rune::{El, Transition, Tx, col, el, row};

use super::style::{self, Weight};
use super::{Mode, SIDE, State, connected, pair, picture_id};
use crate::sharing::{Shared, Status};
use crate::source::Source;

pub fn view(state: &State, [width, _]: [f32; 2]) -> El {
    let Status::Sharing(shared) = &state.status else { return el() };
    let content = width - 2.0 * SIDE;
    let gap = (width * 0.05).clamp(36.0, 68.0).round();
    let left = ((content - gap) * 1.3 / 2.3).round();
    let right = content - gap - left;

    let (key, panel) = match (state.connected > 0 && !state.adding, state.usb) {
        (true, _) => ("connected", connected::view(state)),
        (false, false) => ("pair", pair::code(state)),
        (false, true) => ("usb", pair::usb(state)),
    };
    // Only this side changes while the source stays the same. It takes the whole height, with the
    // panel in its middle, so that one of another height doesn't drift while it arrives.
    let panel = col()
        .key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .justify_center()
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
        .transition_motion(style::ARRIVE, style::fade(0.125))
        .child(panel.w(right));
    row()
        .px(SIDE)
        .pb(58.0)
        .gap(gap)
        .items_center()
        .child(source(state, shared, left))
        .child(el().key("actions").w(right).h_full().child(panel))
}

/// The shared source: its picture, its name and what the tablet sees of it.
fn source(state: &State, shared: &Shared, width: f32) -> El {
    let id = picture_id(shared.source);
    let size = [width, (width * 9.0 / 16.0).round()];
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
    col()
        .key("source")
        .role("group")
        .label(format!("Sharing {}", shared.title))
        .w(width)
        .child(
            style::picture(state.preview.as_ref(), mode.symbol(), size)
                .key(id.clone())
                .matched(id)
                .matched_motion(style::SOURCE_TRAVEL),
        )
        .child(
            row().mt(20.0).gap(16.0).items_center().child(names).child(
                style::button("change", "Change what is shared", "Change", None, Weight::Raised)
                    .on_press(move |state: &mut State, tx: &mut Tx| state.choose(mode, tx)),
            ),
        )
        .child(style::label(note, style::SMALL, color).mt(17.0))
}
