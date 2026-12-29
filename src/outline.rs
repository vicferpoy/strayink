//! The frame that shows which area is being shared. It is a layer of the overlay, so captures
//! leave it out.

use std::f32::consts::{FRAC_PI_2, PI};

use rune::{Color, El, LineCap, Shape, Transition, canvas_with, el};

const COLOR: u32 = 0xf3f5f7;
/// The radius of the corners, close to the one of the windows of Windows 11 and macOS.
const RADIUS: f32 = 9.0;
/// How far the corners' brackets reach along each side.
const BRACKET: f32 = 26.0;
const BRACKET_WIDTH: f32 = 2.5;

/// A light hairline with dark edges just inside the area, so that it reads over any content, with a
/// bracket in each corner. Each `start` of sharing makes it fade and settle in.
pub fn outline(start: u64) -> El {
    el().key(format!("outline-{start}"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition(Transition::opacity().combined(Transition::scale(1.012)).allow_small_scale())
        .child(canvas_with(|size, _| frame(size)).w_full().h_full())
}

fn frame([width, height]: [f32; 2]) -> Shape {
    let light = Color::srgb(COLOR);
    let shadow = Color::BLACK.alpha(0.35);
    let corners = |inset: f32| [
        ([inset, inset], [1.0, 1.0], PI),
        ([width - inset, inset], [-1.0, 1.0], -FRAC_PI_2),
        ([width - inset, height - inset], [-1.0, -1.0], 0.0),
        ([inset, height - inset], [1.0, -1.0], FRAC_PI_2),
    ];
    let ring = |shape: Shape, inset: f32, line: f32, color: Color| {
        let radius = (RADIUS - inset).max(0.0);
        let points: Vec<_> = corners(inset).into_iter().flat_map(|corner| arc(corner, radius)).collect();
        shape.stroke_with(points, true, line, LineCap::Round, color)
    };
    let shape = ring(Shape::new(), 0.5, 1.0, shadow);
    let shape = ring(shape, 1.5, 1.0, light.alpha(0.7));
    let shape = ring(shape, 2.5, 1.0, shadow.alpha(0.2));

    let reach = BRACKET.min(width / 4.0).min(height / 4.0);
    let inset = BRACKET_WIDTH / 2.0 + 0.5;
    let radius = (RADIUS - inset).min(reach);
    corners(inset).into_iter().fold(shape, |shape, corner| {
        let ([x, y], [dx, dy], _) = corner;
        let vertical = [x, y + dy * reach];
        let horizontal = [x + dx * reach, y];
        // The clockwise arc starts on the vertical side at the top left and bottom right.
        let (first, last) = if dx == dy { (vertical, horizontal) } else { (horizontal, vertical) };
        let points: Vec<_> = std::iter::once(first).chain(arc(corner, radius)).chain([last]).collect();
        shape
            .stroke_with(points.clone(), false, BRACKET_WIDTH + 2.0, LineCap::Round, shadow)
            .stroke_with(points, false, BRACKET_WIDTH, LineCap::Round, light)
    })
}

/// Position, inward directions and starting angle of a clockwise quarter turn.
type Corner = ([f32; 2], [f32; 2], f32);

fn arc(([x, y], [dx, dy], from): Corner, radius: f32) -> impl Iterator<Item = [f32; 2]> {
    let center = [x + dx * radius, y + dy * radius];
    (0..=8).map(move |step| {
        let angle = from + FRAC_PI_2 * step as f32 / 8.0;
        [center[0] + radius * angle.cos(), center[1] + radius * angle.sin()]
    })
}
