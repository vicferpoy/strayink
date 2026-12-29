//! Connecting a tablet, with the QR code or over USB.

use std::cell::RefCell;

use qrcode::QrCode;
use rune::{Align, Color, El, Shape, Tx, canvas, col, el, row};

use super::style::{self, Weight};
use super::{State, drawer, session};
use crate::spring::mix;

const QR_SIZE: f32 = 208.0;
/// Modules of white around the code.
const QUIET_ZONE: usize = 4;
/// The longest line of the sentence under the code.
const LINE: f32 = 341.0;

fn instructions(state: &State, words: &str, color: u32) -> El {
    col()
        .items_center()
        .child(
            style::label(words, style::LEAD, color)
                .role("status")
                .max_w(LINE)
                .align(Align::Center)
                .wrap(),
        )
        .child(ways(state, "usb", "Over USB").mt(8.0))
        .children(state.hidden.then(|| {
            row()
                .gap(5.0)
                .items_center()
                .role("status")
                .child(style::glyph(&style::INK_HIDDEN, 17.0, style::HIDDEN_INK))
                .child(style::label("Ink hidden on this computer", style::PROSE, style::HIDDEN_INK))
        }))
}

pub fn offline(state: &State) -> El {
    instructions(state, "Connect this computer to a local network, or connect over USB.", style::HIDDEN_INK)
}

/// The QR code with what to do with it, placed in the column at `x`, `width` wide, of a room
/// `height` high. The code gets smaller with the line of snapshots out, so that it all fits.
pub fn code(state: &State, url: &str, [x, width]: [f32; 2], height: f32) -> El {
    let (words, color) = match state.dropped {
        true => ("Connection lost. Your device reconnects by itself, or scan the code again.", style::HIDDEN_INK),
        false => ("On the same network, scan with your phone or tablet.", style::PAPER),
    };
    let text = instructions(state, words, color).w(width);
    let code = qr(url).key("qr").label("QR code to connect");
    if state.compact() {
        let side = (height - 258.0).clamp(152.0, QR_SIZE);
        return col().items_center().gap(12.0).child(code.size(side, side)).child(text);
    }
    // What is under the code: the sentence, the ways and, while the ink is hidden, its warning.
    // A lost connection takes one more line of the sentence.
    let tail = if state.hidden { 117.0 } else { 96.0 } + if state.dropped { 26.0 } else { 0.0 };
    let over = |depth: f32| mix(22.0, 12.0, drawer::portion(depth));
    let side = move |depth: f32| QR_SIZE.min(height - depth - over(depth) - tail - 24.0);
    let top = move |depth: f32| depth + session::center(height, depth) - (side(depth) + over(depth) + tail) / 2.0;
    let moves = &state.shelf.moves;
    let (at, offset) = moves.place(move |depth| [x + (width - side(depth)) / 2.0, top(depth)]);
    let (size, scale) = moves.size(side);
    let code = code.size(size, size);
    let (below, under) = moves.place(move |depth| [x, top(depth) + side(depth) + over(depth)]);
    let text = text.absolute(below[0], below[1]).live_offset(&under);
    el().child(el().absolute(at[0], at[1]).size(size, size).origin(0.0, 0.0).live_offset(&offset).live_scale(&scale).child(code))
        .child(text)
}

pub fn usb(state: &State) -> El {
    col()
        .child(style::label("Needs USB debugging", style::LEAD, style::PAPER).key("usb-instructions"))
        .child(value(state, "Computer", "usb-command", "Copy computer command", &state.control.usb_command))
        .child(value(state, "Device", "usb-url", "Copy link", &state.control.usb_url))
        .child(ways(state, "qr-code", if state.url.is_some() { "QR code" } else { "Back" }).mt(14.0))
}

/// The switch to the other way of connecting and, when adding a tablet, the way back.
fn ways(state: &State, key: &str, other: &str) -> El {
    let done = (state.connected > 0).then(|| {
        style::button("done", "Done", "Done", None, Weight::Quiet)
            .help("Esc")
            .on_press(|state: &mut State, tx: &mut Tx| state.back(tx))
    });
    let link = (state.compact() && !state.usb && state.url.is_some()).then(|| {
        copy_button(state, "link", "Copy link", "Copy link")
            .on_press(|state: &mut State, tx: &mut Tx| {
                state.refresh_link();
                match state.url.clone() {
                    Some(url) => state.copy("link", url, tx),
                    None => tx.focus("usb", tx.by_keys()),
                }
            })
    });
    row()
        .key("ways")
        .justify_center()
        .child(style::button(key, other, other, None, Weight::Quiet).on_press(|state: &mut State, tx: &mut Tx| {
            state.usb = !state.usb;
            state.reset_copy();
            if !state.usb { state.refresh_link() }
            // The same place on the other side.
            tx.focus(if state.usb { "qr-code" } else { "usb" }, tx.by_keys());
            state.reveal_pairing(tx);
        }))
        .children(link)
        .children(done)
}

fn copy_button(state: &State, key: &str, name: &str, hint: &str) -> El {
    let (symbol, hint) = match state.copy_result.filter(|(button, _)| *button == key) {
        Some((_, true)) => (&style::CHECK, "Copied"),
        Some((_, false)) => (&style::ALERT, super::COPY_FAILED),
        None => (&style::COPY, hint),
    };
    style::icon_button(key, name, symbol, 21.0).help(hint)
}

/// Something to type on one of the two devices, with a button that copies it.
fn value(state: &State, device: &str, key: &'static str, name: &str, content: &str) -> El {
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
                    copy_button(state, key, name, "Copy")
                        .on_press(move |state: &mut State, tx: &mut Tx| state.copy(key, text.clone(), tx)),
                ),
        )
}

/// Cloning the canvas shares Rune's shape, including all the module rectangles.
fn qr(content: &str) -> El {
    thread_local! {
        static CODE: RefCell<Option<(String, El)>> = const { RefCell::new(None) };
    }
    CODE.with_borrow_mut(|cached| {
        if let Some((url, code)) = cached && url == content {
            return code.clone();
        }
        let code = canvas(qr_shape(content).view_box(QR_SIZE, QR_SIZE));
        *cached = Some((content.to_owned(), code.clone()));
        code
    })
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
