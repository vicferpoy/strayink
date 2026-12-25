//! Where the prints hang: their size and where each one goes along the row and the cord.
//! All in points.

use super::theme::{CORD_END, GAP, MIN_PANEL, PRINT_TOP, STRIP_END};

/// The size of the print of a picture, its rim included.
pub fn print_size(width: u32, height: u32) -> [f32; 2] {
    let ratio = width as f32 / height as f32;
    [
        ((115.0 * ratio).round() + 6.0).clamp(108.0, 202.0),
        ((196.0 / ratio).round() + 6.0).clamp(62.0, 121.0),
    ]
}

/// Where each print of the row starts, oldest first, and how long the row is, with the cord left
/// bare at both ends.
pub fn strip(widths: &[f32]) -> (Vec<f32>, f32) {
    let mut left = STRIP_END;
    let lefts = widths
        .iter()
        .map(|width| {
            let at = left;
            left += width + GAP;
            at
        })
        .collect();
    (lefts, left - if widths.is_empty() { 0.0 } else { GAP } + STRIP_END)
}

/// The width of the line for a row this long, where there are `room` points across.
pub fn panel_width(row: f32, room: f32) -> f32 {
    row.max(MIN_PANEL).min(room - 24.0)
}

/// How far along the cord a point of a line this wide inside is, from 0 to 1.
fn along(x: f32, inner: f32) -> f32 {
    ((x - CORD_END) / (inner - 2.0 * CORD_END)).clamp(0.0, 1.0)
}

/// The top of a print whose middle is at `center`: lower in the middle, where the cord sags.
pub fn hang(center: f32, inner: f32) -> f32 {
    let along = along(center, inner);
    PRINT_TOP + 60.0 * along * (1.0 - along)
}

/// How solid a print is: it fades as it passes the stop at either end of the cord.
pub fn presence(center: f32, width: f32, inner: f32) -> f32 {
    let inside = (center - CORD_END).min(inner - CORD_END - center);
    (inside / (width / 2.0 + STRIP_END - CORD_END)).clamp(0.0, 1.0)
}
