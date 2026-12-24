//! The window that pairs tablets and controls the drawing from the computer.

use qrcode::QrCode;
use rune::tok::{self, Theme, radius, type_};
use rune::{App, AppSpec, Color, Cx, El, Shape, TextStyle, Tx, canvas, col, el, text};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::server::Canvas;

const SIZE: (f32, f32) = (380.0, 480.0);
const QR_SIZE: f32 = 240.0;
const QR_QUIET_ZONE: usize = 4;
const CONNECTED: u32 = 0x30a46c;
const HEADING: TextStyle = TextStyle::new(20.0, 600.0);

pub struct Control {
    pub url: String,
    pub canvas: Canvas,
    pub tablets: watch::Receiver<usize>,
    pub runtime: Handle,
}

pub struct State {
    control: Control,
    connected: usize,
}

pub fn app(control: Control) -> App<State> {
    let spec = AppSpec {
        setup: Some(|state: &mut State, waker| {
            let mut tablets = state.control.tablets.clone();
            state.control.runtime.spawn(async move {
                while tablets.changed().await.is_ok() {
                    waker();
                }
            });
        }),
        poll: Some(|state: &mut State, _, _: &mut Tx| {
            let connected = *state.control.tablets.borrow();
            std::mem::replace(&mut state.connected, connected) != connected
        }),
        ..AppSpec::without_init("Inkpane", SIZE, view)
    };
    spec.with_state(State { control, connected: 0 })
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    let theme = tok::theme(true);
    let content = match state.connected {
        0 => pairing(&state.control.url, &theme),
        count => connected(count, &theme),
    };
    col().w_full().h_full().center().padding(24.0).fill(theme.bg).child(content)
}

fn pairing(url: &str, theme: &Theme) -> El {
    let steps = "Scan this code with its camera.\nBoth devices need to be on the same network.";
    col().items_center().gap(20.0)
        .child(heading("Connect your tablet", steps, theme))
        .child(canvas(qr_shape(url)).key("qr").size(QR_SIZE, QR_SIZE).radius(16.0).label("Pairing code"))
}

fn connected(count: usize, theme: &Theme) -> El {
    let title = match count {
        1 => "Tablet connected".to_owned(),
        _ => format!("{count} tablets connected"),
    };
    let clear = el().key("clear").role("button").label("Clear drawing").focusable(true)
        .px(20.0).h(40.0).center().radius(radius::LG)
        .fill(theme.card).border(1.0, theme.card_border).hover(theme.hover)
        .on_press(|state: &mut State| state.control.canvas.clear())
        .child(text("Clear drawing").font(type_::BODY).color(theme.text));
    col().items_center().gap(24.0)
        .child(el().size(12.0, 12.0).radius(6.0).fill(Color::srgb(CONNECTED)))
        .child(heading(&title, "This screen is being shared.\nDraw on it with the tablet's pen.", theme))
        .child(clear)
}

fn heading(title: &str, detail: &str, theme: &Theme) -> El {
    detail.lines().fold(
        col().items_center().gap(6.0).child(text(title).font(HEADING).color(theme.text)),
        |heading, line| heading.child(text(line).font(type_::BODY).color(theme.text_secondary)),
    )
}

fn qr_shape(content: &str) -> Shape {
    let code = QrCode::new(content).expect("a pairing URL fits in a QR code");
    let modules = code.width();
    let module = QR_SIZE / (modules + 2 * QR_QUIET_ZONE) as f32;
    let paper = Shape::new().rounded_rect([0.0, 0.0, QR_SIZE, QR_SIZE], 16.0, Color::srgb(0xffffff));
    code.to_colors().iter().enumerate().filter(|(_, color)| **color == qrcode::Color::Dark).fold(
        paper,
        |shape, (index, _)| {
            let x = (index % modules + QR_QUIET_ZONE) as f32 * module;
            let y = (index / modules + QR_QUIET_ZONE) as f32 * module;
            shape.rect([x, y, module, module], Color::srgb(0x000000))
        },
    )
}
