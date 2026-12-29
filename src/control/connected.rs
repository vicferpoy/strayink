//! The controls of the session, while tablets draw on it.

use rune::{El, Tx, col, el, row};

use super::State;
use super::style::{self, Weight};
use crate::actions::Action;

pub fn view(state: &State, short: bool) -> El {
    let height = if short { 36.0 } else { 56.0 };
    let ink_color = if state.hidden { style::HIDDEN_INK } else { style::PAPER };
    let ink = setting("ink", "Ink on computer", !state.hidden, ink_color, height).on_press(|state: &mut State| {
        // Set here too, so that the switch moves with this press and not when the canvas answers.
        state.hidden = !state.hidden;
        state.control.actions.run(Action::ToggleInk);
    });
    let outline = setting("outline", "Outline on screen", state.control.sharing.outline(), style::PAPER, height)
        .on_press(|state: &mut State| {
            state.control.actions.run(Action::ToggleOutline);
        });

    #[cfg(target_os = "linux")]
    let outline = col().children((!state.window_session()).then_some(outline)).child(state.presentation_button());
    let clear = style::button("clear", "Clear ink", "Clear ink", Some((&style::ERASE, 18.0)), Weight::Control);
    let clear = match state.inked {
        true => clear.on_press(|state: &mut State| state.control.actions.run(Action::ClearInk)),
        false => clear.disabled(true).opacity(0.36),
    };
    let add = style::button("add", "Connect another device", "Add device", None, Weight::Control)
        .on_press(|state: &mut State, tx: &mut Tx| {
            state.pair(Some("add"));
            tx.focus("done", tx.by_keys());
            state.reveal_pairing(tx);
        });
    col()
        .child(ink)
        .child(outline)
        .child(el().mt(if short { 8.0 } else { 12.0 }).h(1.0).fill(style::paint(style::RULE)))
        .child(
            col()
                .pt(if short { 8.0 } else { 16.0 })
                .gap(8.0)
                .child(row().gap(8.0).child(clear.grow(1.0).w(0.0)).child(add.grow(1.0).w(0.0)))
                .children((!state.compact()).then(stop)),
        )
}

pub fn stop() -> El {
    style::button("stop", "Stop sharing", "Stop sharing", Some((&style::STOP, 16.0)), Weight::Control)
        .on_press(|state: &mut State, tx: &mut Tx| state.stop(tx))
}

/// A setting that is on or off. The whole row switches it; add its handler with `on_press`.
fn setting(key: &str, name: &str, on: bool, color: u32, height: f32) -> El {
    let base = row().h(height).px(3.0).items_center().radius(7.0).hover_fill(style::paint(style::HOVER));
    style::pressable(base, key, name)
        .role("switch")
        .checked(on)
        // Only the thumb answers the press.
        .press_scale(1.0)
        .press_group()
        .child(style::label(name, style::SETTING, color).grow(1.0).w(0.0).a11y_hidden())
        .child(style::switch_track(on))
}
