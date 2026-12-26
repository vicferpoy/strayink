//! The shapes of the clothesline and its viewer: their pegs and shadows, and the icons of what was
//! shared.

use std::sync::OnceLock;

use rune::{El, Icon, LineCap, Shadow, Shape, canvas};

use super::Kind;
use super::theme::color;
use crate::icons::{DISPLAY, REGION, WINDOW};

pub fn kind_icon(kind: Kind) -> &'static Icon {
    match kind {
        Kind::Screen => &DISPLAY,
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
    static SHAPE: OnceLock<Shape> = OnceLock::new();
    let shape = SHAPE.get_or_init(|| {
        Shape::new()
            .fill_svg("M7 3h7q2 0 2 3l-1 22q0 2-2 2H7Z", color(0x111315).alpha(0.45))
            .fill_svg("M7 1h6q2 0 2 2l-1 23q0 2-2 2H8q-2 0-2-2L5 3q0-2 2-2Z", color(0xe1e2dd))
            .stroke_svg("M7 1h6q2 0 2 2l-1 23q0 2-2 2H8q-2 0-2-2L5 3q0-2 2-2Z", 0.7, LineCap::Round, color(0x575b5c))
            .stroke_svg("M13 3l-1 23", 1.7, LineCap::Round, color(0xb3b6b5))
            .stroke_svg("M10 1.5V9", 1.35, LineCap::Round, color(0x707577))
            .fill_svg(&dot(10.0, 14.0, 3.0), color(0x62676b))
            .fill_svg(&dot(10.0, 14.0, 1.45), color(0xe3e5e4))
            .view_box(PEG.0, PEG.1)
    });
    canvas(shape.clone()).size(PEG.0, PEG.1).a11y_hidden()
}
