//! The shapes of the clothesline and its viewer: their icons, the pegs and the shadows.

use rune::{El, Icon, LineCap, Shadow, Shape, canvas};

use super::Kind;
use super::theme::color;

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
}

pub fn kind_icon(kind: Kind) -> &'static Icon {
    match kind {
        Kind::Screen => &SCREEN,
        Kind::Window => &WINDOW,
        Kind::Region => &REGION,
    }
}

/// Lifts a print with its far and near shadows.
pub fn lifted(element: El, shadows: [(f32, f32, f32); 2]) -> El {
    shadows.into_iter().fold(element, |element, (y, blur, alpha)| {
        element.box_shadow(Shadow { x: 0.0, y, blur, spread: 0.0, color: rune::Color::BLACK.alpha(alpha), inset: false })
    })
}

/// A circle as a path.
fn dot(x: f32, y: f32, radius: f32) -> String {
    let across = 2.0 * radius;
    format!("M{} {y}a{radius} {radius} 0 1 0 {across} 0a{radius} {radius} 0 1 0 -{across} 0Z", x - radius)
}

pub const PEG: (f32, f32) = (20.0, 32.0);
/// How far above its print a peg starts.
pub const PEG_ABOVE: f32 = 23.0;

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
