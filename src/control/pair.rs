//! Connecting a tablet, with the QR code or over USB.

use qrcode::QrCode;
use rune::{Align, Color, El, Shape, Tx, canvas, col, row};

use super::State;
use super::style::{self, Weight};

const QR_SIZE: f32 = 208.0;
/// Modules of white around the code.
const QUIET_ZONE: usize = 4;
/// The longest line of the sentence under the code.
const LINE: f32 = 341.0;

pub fn code(state: &State) -> El {
    let (words, color) = match state.dropped {
        true => ("Connection lost. Your device reconnects by itself, or scan the code again.", style::HIDDEN_INK),
        false => ("On the same network, scan with your phone or tablet.", style::PAPER),
    };
    col()
        .items_center()
        .child(
            canvas(qr_shape(&state.control.url))
                .key("qr")
                .size(QR_SIZE, QR_SIZE)
                .label("QR code to connect"),
        )
        .child(
            style::label(words, style::LEAD, color)
                .role("status")
                .mt(22.0)
                .max_w(LINE)
                .align(Align::Center)
                .wrap(),
        )
        .child(ways(state, "usb", "Over USB"))
        .children(state.hidden.then(|| {
            row()
                .mt(6.0)
                .gap(5.0)
                .items_center()
                .role("status")
                .child(style::glyph(&style::HIDDEN, 17.0, style::HIDDEN_INK))
                .child(style::label("Ink hidden on this computer", style::PROSE, style::HIDDEN_INK))
        }))
}

pub fn usb(state: &State) -> El {
    col()
        .child(style::label("Needs USB debugging", style::LEAD, style::PAPER))
        .child(value(state, "Computer", "usb-command", "Copy computer command", &state.control.usb_command))
        .child(value(state, "Device", "usb-url", "Copy link", &state.control.usb_url))
        .child(ways(state, "qr-code", "QR code"))
}

/// The switch to the other way of connecting and, when adding a tablet, the way back.
fn ways(state: &State, key: &str, other: &str) -> El {
    let done = (state.connected > 0).then(|| {
        style::button("done", "Done", "Done", None, Weight::Quiet)
            .help("Esc")
            .on_press(|state: &mut State, tx: &mut Tx| state.back(tx))
    });
    row()
        .key("ways")
        .mt(14.0)
        .justify_center()
        .child(style::button(key, other, other, None, Weight::Quiet).on_press(|state: &mut State, tx: &mut Tx| {
            state.usb = !state.usb;
            state.copied = None;
            // The same place on the other side.
            tx.focus(if state.usb { "qr-code" } else { "usb" }, tx.by_keys());
        }))
        .children(done)
}

/// Something to type on one of the two devices, with a button that copies it.
fn value(state: &State, device: &str, key: &'static str, name: &str, content: &str) -> El {
    let copied = state.copied == Some(key);
    let symbol = if copied { &style::CHECK } else { &style::COPY };
    let text = content.to_owned();
    col()
        .mt(14.0)
        .gap(5.0)
        // Read out with what it names, below.
        .child(style::label(device, style::PROSE, style::SECONDARY).a11y_hidden())
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    style::label(content, style::CONTROL, style::PAPER)
                        .label(format!("{device}: {content}"))
                        .grow(1.0)
                        .w(0.0)
                        .truncate_middle()
                        .help_when_truncated(content),
                )
                .child(
                    style::icon_button(key, name, symbol, 21.0)
                        .help(if copied { "Copied" } else { "Copy" })
                        .on_press(move |state: &mut State, tx: &mut Tx| state.copy(key, text.clone(), tx)),
                ),
        )
}

fn qr_shape(content: &str) -> Shape {
    let code = QrCode::new(content).expect("a pairing URL fits in a QR code");
    let modules = code.width();
    let module = QR_SIZE / (modules + 2 * QUIET_ZONE) as f32;
    let paper = Shape::new().rounded_rect([0.0, 0.0, QR_SIZE, QR_SIZE], 6.0, Color::WHITE);
    let dark = code.to_colors().into_iter().enumerate().filter(|(_, color)| *color == qrcode::Color::Dark);
    dark.fold(paper, |shape, (index, _)| {
        let x = (index % modules + QUIET_ZONE) as f32 * module;
        let y = (index / modules + QUIET_ZONE) as f32 * module;
        shape.rect([x, y, module, module], Color::BLACK)
    })
}
