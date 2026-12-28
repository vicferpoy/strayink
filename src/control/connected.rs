//! The controls of the session, while tablets draw on it.

use rune::{El, Tx, col, el, row};

use super::State;
use super::style::{self, Weight};
use crate::actions::Action;

pub fn view(state: &State) -> El {
    let ink_color = if state.hidden { style::HIDDEN_INK } else { style::PAPER };
    let ink = setting("ink", "Ink on computer", !state.hidden, ink_color).on_press(|state: &mut State| {
        // Set here too, so that the switch moves with this press and not when the canvas answers.
        state.hidden = !state.hidden;
        state.control.actions.run(Action::ToggleInk);
    });
    let outline = setting("outline", "Outline on screen", state.control.sharing.outline(), style::PAPER)
        .on_press(|state: &mut State| {
            state.control.actions.run(Action::ToggleOutline);
        });

    #[cfg(target_os = "linux")]
    let outline = if state.window_session() { state.presentation_button() } else { outline };
    let clear = style::button("clear", "Clear ink", "Clear ink", Some((&style::ERASE, 18.0)), Weight::Control);
    let clear = match state.inked {
        true => clear.on_press(|state: &mut State| state.control.actions.run(Action::ClearInk)),
        false => clear.disabled(true).opacity(0.36),
    };
    let add = style::button("add", "Connect another device", "Add device", None, Weight::Control)
        .on_press(|state: &mut State, tx: &mut Tx| {
            state.pair(true);
            tx.focus("done", tx.by_keys());
        });
    let stop = style::button("stop", "Stop sharing", "Stop sharing", Some((&style::STOP, 16.0)), Weight::Control)
        .on_press(|state: &mut State, tx: &mut Tx| state.stop(tx));

    col()
        .child(ink)
        .child(outline)
        .child(el().mt(12.0).h(1.0).fill(style::paint(style::RULE)))
        .child(
            col()
                .pt(16.0)
                .gap(8.0)
                .child(row().gap(8.0).child(clear.grow(1.0).w(0.0)).child(add.grow(1.0).w(0.0)))
                .child(stop),
        )
}

/// A setting that is on or off. The whole row switches it; add its handler with `on_press`.
fn setting(key: &str, name: &str, on: bool, color: u32) -> El {
    let base = row().h(56.0).px(3.0).items_center().radius(7.0).hover_fill(style::paint(style::HOVER));
    style::pressable(base, key, name)
        .role("switch")
        .checked(on)
        // Only the thumb answers the press.
        .press_scale(1.0)
        .press_group()
        .child(style::label(name, style::SETTING, color).grow(1.0).w(0.0).a11y_hidden())
        .child(style::switch_track(on))
}
