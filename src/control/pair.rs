//! The second screen: connect a tablet with the QR code or over USB.

use qrcode::QrCode;
use rune::{Color, El, Pixels, Shape, Tx, canvas, col, el, row, spacer, text};

use super::style::{self, STRONG, FAINT, MUTED, TEXT, WARNING, Weight};
use super::{State, connected};
use crate::sharing::Status;

const QR_SIZE: f32 = 248.0;
const QR_QUIET_ZONE: usize = 3;

pub fn view(state: &State) -> El {
    col()
        .grow(1.0)
        .min_h(0.0)
        .px(4.0)
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .justify_center()
                .items_center()
                .gap(48.0)
                .child(code(state))
                .child(instructions(state)),
        )
}

/// The QR code and what the app is waiting for.
fn code(state: &State) -> El {
    let waiting = match state.connected {
        // With no tablet left, the drawing stays hidden and this window still says so.
        0 if state.hidden => connected::hidden_notice(),
        0 => row()
            .gap(8.0)
            .items_center()
            .child(style::dot(WARNING))
            .child(text("Waiting for your tablet…").font(style::BODY).color(Color::srgb(MUTED))),
        _ => row().child(
            style::button("done", "Done", Some(&style::CHECK), Weight::Secondary)
                .on_press(|state: &mut State| state.show_code = false),
        ),
    };
    col()
        .gap(20.0)
        .items_center()
        .child(
            el().padding(10.0)
                .radius(22.0)
                .fill(Color::WHITE)
                .child(
                    canvas(qr_shape(&state.control.url))
                        .key("qr")
                        .size(QR_SIZE, QR_SIZE)
                        .label("Pairing code"),
                ),
        )
        .child(waiting)
}

fn instructions(state: &State) -> El {
    col()
        .w(430.0)
        .gap(18.0)
        .child(style::heading(
            "Connect your tablet",
            "Its browser is all it needs. There is nothing to install.",
        ))
        .children(sharing(state))
        .child(
            col()
                .gap(12.0)
                .child(step(1, "Join the same network as this computer."))
                .child(step(2, "Scan the code with the tablet's camera and open the link.")),
        )
        .child(el().h(1.0).fill(style::wash(0.07)))
        .child(usb(state))
}

/// What is being shared, and a way to change it.
fn sharing(state: &State) -> Option<El> {
    let Status::Sharing(shared) = &state.status else { return None };
    Some(
        style::panel()
            .key("sharing")
            .padding(8.0)
            .child(
                row()
                    .gap(12.0)
                    .items_center()
                    .child(miniature(state.preview.as_ref()))
                    .child(
                        col()
                            .grow(1.0)
                            .w(0.0)
                            .gap(2.0)
                            .child(text(shared.title.as_str()).font(style::LABEL).color(Color::srgb(TEXT)).truncate())
                            .child(
                                text(format!("Sharing · {}", connected::summary(shared)))
                                    .font(style::SMALL)
                                    .color(Color::srgb(MUTED))
                                    .truncate(),
                            ),
                    )
                    .child(connected::change()),
            ),
    )
}

fn miniature(preview: Option<&Pixels>) -> El {
    el().w(84.0).child(style::thumbnail(preview, &style::DISPLAY, 52.0).w(84.0))
}

fn step(number: u32, content: &str) -> El {
    row()
        .gap(12.0)
        .items_center()
        .child(
            el().size(24.0, 24.0)
                .center()
                .radius(12.0)
                .fill(Color::srgb(STRONG).alpha(0.16))
                .child(text(number.to_string()).font(style::LABEL).color(Color::srgb(STRONG))),
        )
        .child(text(content).font(style::BODY).color(Color::srgb(TEXT)).grow(1.0).wrap())
}

fn usb(state: &State) -> El {
    col()
        .gap(8.0)
        .child(
            row()
                .gap(8.0)
                .items_baseline()
                .child(text("Or over USB").font(style::LABEL).color(Color::srgb(TEXT)))
                .child(spacer())
                .child(text("Faster, needs USB debugging").font(style::SMALL).color(Color::srgb(FAINT))),
        )
        .child(copyable(state, "usb-command", "Run here", &state.control.usb_command))
        .child(copyable(state, "usb-url", "Open there", &state.control.usb_url))
}

/// A line of text with a button that copies it.
fn copyable(state: &State, key: &'static str, caption: &str, content: &str) -> El {
    let copied = state.copied == Some(key);
    let symbol = if copied { &style::CHECK } else { &style::COPY };
    let value = content.to_owned();
    let copy = style::pressable(el().size(28.0, 28.0).center().radius(7.0), key, format!("Copy: {caption}"))
        .help(if copied { "Copied" } else { "Copy" })
        .child(rune::icon(symbol, 15.0).color(Color::srgb(if copied { style::SUCCESS } else { MUTED })))
        .on_press(move |state: &mut State, tx: &mut Tx| {
            tx.copy(value.clone());
            state.copied = Some(key);
        });
    row()
        .h(36.0)
        .pl(12.0)
        .pr(4.0)
        .gap(10.0)
        .items_center()
        .radius(9.0)
        .fill(Color::srgb(style::WELL))
        .border(1.0, style::wash(0.06))
        .child(text(caption).font(style::SMALL).color(Color::srgb(FAINT)).w(68.0))
        .child(text(content).font(style::CODE.mono()).color(Color::srgb(MUTED)).grow(1.0).w(0.0).truncate_middle())
        .child(copy)
}

fn qr_shape(content: &str) -> Shape {
    let code = QrCode::new(content).expect("a pairing URL fits in a QR code");
    let modules = code.width();
    let module = QR_SIZE / (modules + 2 * QR_QUIET_ZONE) as f32;
    let paper = Shape::new().rounded_rect([0.0, 0.0, QR_SIZE, QR_SIZE], 12.0, Color::WHITE);
    let dark = code.to_colors().into_iter().enumerate().filter(|(_, color)| *color == qrcode::Color::Dark);
    dark.fold(paper, |shape, (index, _)| {
        let x = (index % modules + QR_QUIET_ZONE) as f32 * module;
        let y = (index / modules + QR_QUIET_ZONE) as f32 * module;
        shape.rect([x, y, module, module], Color::srgb(0x0e0f13))
    })
}
