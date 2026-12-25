//! The shapes of the clothesline and the viewer: icons, buttons, cord and pegs.

use rune::{Cursor, El, Icon, LineCap, Shadow, Shape, canvas, el, icon, row};

use super::Kind;
use super::theme::{self, color};

macro_rules! icons {
    ($($name:ident => $body:literal),* $(,)?) => {
        $(pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>",
            ),
        };)*
    };
}

icons! {
    CLOSE => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
    LEFT => r#"<path d="M15 5l-7 7 7 7"/>"#,
    RIGHT => r#"<path d="M9 5l7 7-7 7"/>"#,
    COPY => r#"<path d="M9 9h11v12H9zM5 15H3V3h11v2"/>"#,
    SAVE => r#"<path d="M12 3v12m-5-5l5 5 5-5M4 15v5h16v-5"/>"#,
    TRASH => r#"<path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7"/>"#,
    UNDO => r#"<path d="M8 4L3 9l5 5M3 9h12a5 5 0 0 1 0 10h-4"/>"#,
    CHECK => r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#,
    ALERT => r#"<path d="M12 4l9 16H3zM12 10v4M12 17.2v.1"/>"#,
    SCREEN => r#"<path d="M2 4h20v13H2zM12 17v4M7 21h10"/>"#,
    WINDOW => r#"<path d="M3 4h18v16H3zM3 9h18M7 6.5h.2"/>"#,
    REGION => r#"<path d="M3 9V4h5M16 4h5v5M21 15v5h-5M8 20H3v-5"/>"#,
    CAMERA => r#"<path d="M3 7h4l2-3h6l2 3h4v13H3zM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0"/>"#,
}

pub fn kind_icon(kind: Kind) -> &'static Icon {
    match kind {
        Kind::Screen => &SCREEN,
        Kind::Window => &WINDOW,
        Kind::Region => &REGION,
    }
}

/// What a button looks like at rest.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Quiet,
    /// The main action.
    Primary,
    Raised,
}

/// A button showing only `symbol`. `name` says what it does, on hover and to a screen reader. Add
/// its handler.
pub fn button(key: &str, name: &str, symbol: &'static Icon, look: Look, enabled: bool) -> El {
    let (fill, ink) = match look {
        Look::Quiet => (rune::Color::TRANSPARENT, theme::TEXT),
        Look::Primary => (color(theme::WHITE), theme::INK),
        Look::Raised => (color(theme::MATTE), theme::TEXT),
    };
    // A new symbol, such as a check after copying, grows in over the old one.
    let symbol = icon(symbol, 18.0).color(color(ink)).key(symbol.name).transition(theme::grow(0.5));
    let base = row()
        .key(key.to_owned())
        .size(34.0, 32.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .focus_ring(2.0, 2.0, color(theme::WHITE))
        .child(symbol);
    if !enabled {
        return base.opacity(0.34);
    }
    let (hover, press) = match look {
        Look::Primary => (theme::WHITE_HOVER, theme::WHITE_DOWN),
        _ => (theme::HOVER, theme::DOWN),
    };
    base.focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_fill(color(hover))
        .press_fill(color(press))
}

/// The thin line between groups of buttons.
pub fn separator() -> El {
    el().w(1.0).h(18.0).mx(5.0).fill(color(theme::EDGE))
}

/// Lifts a floating surface with its far and near shadows.
pub fn lifted(element: El, shadows: [(f32, f32, f32); 2]) -> El {
    shadows.into_iter().fold(element, |element, (y, blur, alpha)| {
        element.box_shadow(Shadow { x: 0.0, y, blur, spread: 0.0, color: rune::Color::BLACK.alpha(alpha), inset: false })
    })
}

/// The cord the prints hang from, across a line `width` wide inside its border, with a stop at
/// each end.
pub fn cord(width: f32) -> El {
    let ends = [theme::CORD_END, width - theme::CORD_END];
    let path = format!("M{} 13Q{} 43 {} 13", ends[0], width / 2.0, ends[1]);
    let shape = ends.into_iter().fold(
        Shape::new().stroke_svg(&path, 1.6, LineCap::Round, color(theme::CORD)),
        |shape, x| {
            shape
                .fill_svg(&dot(x, 13.0, 4.5), color(0x858a90))
                .fill_svg(&dot(x, 13.0, 3.5), color(0x34383c))
                .fill_svg(&dot(x, 13.0, 1.8), color(0xd2d5d9))
        },
    );
    canvas(shape).key("cord").absolute(0.0, 48.0).size(width, 44.0).a11y_hidden()
}

fn dot(x: f32, y: f32, radius: f32) -> String {
    let across = 2.0 * radius;
    format!("M{} {y}a{radius} {radius} 0 1 0 {across} 0a{radius} {radius} 0 1 0 -{across} 0Z", x - radius)
}

pub const PEG: (f32, f32) = (20.0, 32.0);

/// A narrow peg with a split handle and a hinge.
pub fn peg() -> El {
    let shape = Shape::new()
        .fill_svg("M7 3h7q2 0 2 3l-1 22q0 2-2 2H7Z", color(0x111315).alpha(0.45))
        .fill_svg("M7 1h6q2 0 2 2l-1 23q0 2-2 2H8q-2 0-2-2L5 3q0-2 2-2Z", color(0xe1e2dd))
        .stroke_svg("M7 1h6q2 0 2 2l-1 23q0 2-2 2H8q-2 0-2-2L5 3q0-2 2-2Z", 0.7, LineCap::Round, color(0x575b5c))
        .stroke_svg("M13 3l-1 23", 1.7, LineCap::Round, color(0xb3b6b5))
        .stroke_svg("M10 1.5V9", 1.35, LineCap::Round, color(0x707577))
        .fill_svg(&dot(10.0, 14.0, 3.0), color(0x62676b))
        .fill_svg(&dot(10.0, 14.0, 1.45), color(0xe3e5e4))
        .view_box(PEG.0, PEG.1);
    canvas(shape).size(PEG.0, PEG.1).a11y_hidden()
}
