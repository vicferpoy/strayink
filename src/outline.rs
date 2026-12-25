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
    let ring = |shape: Shape, inset: f32, line: f32, color: Color| {
        let points = rounded([inset, inset, width - inset, height - inset], (RADIUS - inset).max(0.0));
        shape.stroke_with(points, true, line, LineCap::Round, color)
    };
    let shape = ring(Shape::new(), 0.5, 1.0, shadow);
    let shape = ring(shape, 1.5, 1.0, light.alpha(0.7));
    let shape = ring(shape, 2.5, 1.0, shadow.alpha(0.2));

    let reach = BRACKET.min(width / 4.0).min(height / 4.0);
    let inset = BRACKET_WIDTH / 2.0 + 0.5;
    let corners = [
        ([inset, inset], [1.0, 1.0], PI),
        ([width - inset, inset], [-1.0, 1.0], -FRAC_PI_2),
        ([width - inset, height - inset], [-1.0, -1.0], 0.0),
        ([inset, height - inset], [1.0, -1.0], FRAC_PI_2),
    ];
    corners.into_iter().fold(shape, |shape, ([x, y], [dx, dy], from)| {
        let radius = (RADIUS - inset).min(reach);
        let center = [x + dx * radius, y + dy * radius];
        let arc = (0..=8).map(|step| {
            let angle = from + FRAC_PI_2 * step as f32 / 8.0;
            [center[0] + radius * angle.cos(), center[1] + radius * angle.sin()]
        });
        // Each quarter turns clockwise, so it starts on the vertical side in two of the corners.
        let (first, last) = if dx == dy { ([x, y + dy * reach], [x + dx * reach, y]) } else { ([x + dx * reach, y], [x, y + dy * reach]) };
        let points: Vec<[f32; 2]> = std::iter::once(first).chain(arc).chain([last]).collect();
        shape
            .stroke_with(points.clone(), false, BRACKET_WIDTH + 2.0, LineCap::Round, shadow)
            .stroke_with(points, false, BRACKET_WIDTH, LineCap::Round, light)
    })
}

/// The points around a rectangle with rounded corners, from `[left, top, right, bottom]`.
fn rounded([left, top, right, bottom]: [f32; 4], radius: f32) -> Vec<[f32; 2]> {
    let corners = [
        ([left + radius, top + radius], PI),
        ([right - radius, top + radius], -FRAC_PI_2),
        ([right - radius, bottom - radius], 0.0),
        ([left + radius, bottom - radius], FRAC_PI_2),
    ];
    corners
        .into_iter()
        .flat_map(|([x, y], from)| {
            (0..=8).map(move |step| {
                let angle = from + FRAC_PI_2 * step as f32 / 8.0;
                [x + radius * angle.cos(), y + radius * angle.sin()]
            })
        })
        .collect()
}
