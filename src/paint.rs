//! How strokes are painted on the overlay. web/ink.js follows the same rules, in the same order and
//! with the same names, so both can be compared line by line. Everything is in points of the screen.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use rune::shape::Op;
use rune::{Color, El, LineCap, LiveRev, LiveShape, Shape, TextStyle, canvas, canvas_live, canvas_with_live, el, memo, text};

use crate::ink::{Fill, Sample, Stroke, Tool};
use crate::outline;

const ELLIPSE_SIDES: usize = 96;
const QUADRATIC_STEPS: usize = 12;
const BRUSH_STEP: f32 = 2.0;
const NEON_WIDTHS: [f32; 3] = [5.0, 2.5, 1.0];
const TINT_ALPHA: f32 = 0.24;
const CURSOR_SIZE: f32 = 10.0;
const TEXT_WEIGHT: f32 = 600.0;
/// From one line of a text to the next, in sizes.
const TEXT_LINE: f32 = 1.25;
/// The contrasting edge that keeps a text readable over any picture, in sizes.
const TEXT_EDGE: f32 = 1.0 / 12.0;

type Point = [f32; 2];
/// `[x, y]` in points and the pressure of the pen.
type Pressed = [f32; 3];

/// The digits of number markers, on a grid 4 wide and 7 high, and whether each line closes.
type Digit = &'static [(&'static [Point], bool)];
const DIGITS: [Digit; 10] = [
    &[(&[[1.0, 0.0], [3.0, 0.0], [4.0, 1.0], [4.0, 6.0], [3.0, 7.0], [1.0, 7.0], [0.0, 6.0], [0.0, 1.0]], true)],
    &[(&[[0.5, 1.5], [2.0, 0.0], [2.0, 7.0]], false), (&[[0.5, 7.0], [3.5, 7.0]], false)],
    &[(&[[0.0, 1.0], [1.0, 0.0], [3.0, 0.0], [4.0, 1.0], [4.0, 2.5], [0.0, 6.0], [0.0, 7.0], [4.0, 7.0]], false)],
    &[(&[[0.0, 0.0], [4.0, 0.0], [2.0, 3.0], [3.0, 3.0], [4.0, 4.0], [4.0, 6.0], [3.0, 7.0], [0.0, 7.0]], false)],
    &[(&[[3.0, 7.0], [3.0, 0.0], [0.0, 4.0], [0.0, 5.0], [4.0, 5.0]], false)],
    &[(&[[4.0, 0.0], [0.0, 0.0], [0.0, 3.0], [3.0, 3.0], [4.0, 4.0], [4.0, 6.0], [3.0, 7.0], [0.0, 7.0]], false)],
    &[(&[[4.0, 0.0], [2.0, 0.0], [0.0, 2.0], [0.0, 6.0], [1.0, 7.0], [3.0, 7.0], [4.0, 6.0], [4.0, 4.0], [3.0, 3.0], [0.0, 3.0]], false)],
    &[(&[[0.0, 0.0], [4.0, 0.0], [1.0, 7.0]], false)],
    &[
        (&[[1.0, 0.0], [3.0, 0.0], [4.0, 1.0], [4.0, 2.5], [3.0, 3.5], [1.0, 3.5], [0.0, 2.5], [0.0, 1.0]], true),
        (&[[1.0, 3.5], [0.0, 4.5], [0.0, 6.0], [1.0, 7.0], [3.0, 7.0], [4.0, 6.0], [4.0, 4.5], [3.0, 3.5]], false),
    ],
    &[(&[[4.0, 4.0], [1.0, 4.0], [0.0, 3.0], [0.0, 1.0], [1.0, 0.0], [3.0, 0.0], [4.0, 1.0], [4.0, 5.0], [2.0, 7.0], [0.0, 7.0]], false)],
];

enum Area {
    Disc(Point, f32),
    Quad([Point; 4]),
    Polygon(Vec<Point>),
}

struct Line {
    points: Vec<Point>,
    closed: bool,
}

/// What one paint of one colour and alpha covers: the union of its areas, or of its lines.
struct Layer {
    color: u32,
    alpha: f32,
    areas: Vec<Area>,
    lines: Vec<Line>,
    /// Of the lines.
    width: f32,
    /// Whether the lines have flat ends and bevelled corners instead of round ones.
    flat: bool,
}

impl Layer {
    fn areas(color: u32, alpha: f32, areas: Vec<Area>) -> Self {
        Self { color, alpha, areas, lines: Vec::new(), width: 0.0, flat: false }
    }

    fn lines(color: u32, alpha: f32, lines: Vec<Line>, width: f32) -> Self {
        Self { color, alpha, areas: Vec::new(), lines, width, flat: false }
    }

    /// Every point of the layer, with how far its ink reaches around it.
    fn points(&mut self) -> impl Iterator<Item = (&mut Point, f32)> {
        let half = self.width / 2.0;
        let areas = self.areas.iter_mut().flat_map(|area| {
            let (points, reach) = match area {
                Area::Disc(center, radius) => (std::slice::from_mut(center), *radius),
                Area::Quad(points) => (points.as_mut_slice(), 0.0),
                Area::Polygon(points) => (points.as_mut_slice(), 0.0),
            };
            points.iter_mut().map(move |point| (point, reach))
        });
        let lines = self.lines.iter_mut().flat_map(|line| &mut line.points);
        areas.chain(lines.map(move |point| (point, half)))
    }

    /// Moves the layer to the corner of a box around it, and returns that box of the screen, as
    /// `[left, top, width, height]`.
    fn fit(&mut self, finished: bool) -> [f32; 4] {
        let [mut low, mut high] = [[f32::MAX; 2], [f32::MIN; 2]];
        for (point, reach) in self.points() {
            low = std::array::from_fn(|side| low[side].min(point[side] - reach));
            high = std::array::from_fn(|side| high[side].max(point[side] + reach));
        }
        // Leave room for antialiasing. Keep the origin on a whole pixel at scales
        // in steps of 25 %, and let the canvas keep its exact position at other scales.
        // A live sheet grows in steps, so most samples update the canvas without
        // moving its origin or asking Rune to lay out the view again.
        let step = if finished { 4.0 } else { 128.0 };
        let [left, top] = low.map(|side| ((side - 1.0) / step).floor() * step);
        let [right, bottom] = high.map(|side| ((side + 1.0) / step).ceil() * step);
        for (point, _) in self.points() {
            *point = [point[0] - left, point[1] - top];
        }
        [left, top, right - left, bottom - top]
    }
}

fn line(points: Vec<Point>) -> Line {
    Line { points, closed: false }
}

fn closed(points: Vec<Point>) -> Line {
    Line { points, closed: true }
}

/// Like `toPoints` followed by `distinct` in web/ink.js, for just the new samples.
/// Keep the latest pressure at each position and return whether a sample was replaced.
fn extend(points: &mut Vec<Pressed>, samples: &[Sample], [width, height]: Point) -> bool {
    let mut replaced = false;
    for &[x, y, pressure] in samples {
        let point = [x * width, y * height, pressure.clamp(0.0, 1.0)];
        if points.last().is_some_and(|last| position(*last) == position(point)) {
            points.pop();
            replaced = true;
        }
        points.push(point);
    }
    replaced
}

fn position([x, y, _]: Pressed) -> Point {
    [x, y]
}

fn positions(points: &[Pressed]) -> Vec<Point> {
    points.iter().copied().map(position).collect()
}

fn distance(a: Point, b: Point) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn between<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|side| a[side] + (b[side] - a[side]) * t)
}

/// A line of varying width: a disc at every point and a quadrilateral between each two.
fn ribbon(points: &[Pressed], radii: &[f32]) -> Vec<Area> {
    let mut areas = Vec::with_capacity(2 * points.len());
    for (index, (&point, &r)) in points.iter().zip(radii).enumerate() {
        let [x, y] = position(point);
        if r > 0.0 {
            areas.push(Area::Disc([x, y], r));
        }
        let Some(previous) = index.checked_sub(1) else { continue };
        let [u, v] = position(points[previous]);
        let s = radii[previous];
        let length = distance([u, v], [x, y]);
        let [nx, ny] = [(v - y) / length, (x - u) / length];
        areas.push(Area::Quad([
            [u - nx * s, v - ny * s],
            [x - nx * r, y - ny * r],
            [x + nx * r, y + ny * r],
            [u + nx * s, v + ny * s],
        ]));
    }
    areas
}

fn pen_radii(points: &[Pressed], width: f32) -> Vec<f32> {
    points.iter().map(|[_, _, pressure]| width * (0.3 + 1.4 * pressure) / 2.0).collect()
}

/// Adds points so that the taper of the brush has somewhere to show.
fn subdivide(points: &[Pressed]) -> Vec<Pressed> {
    let mut result = points[..points.len().min(1)].to_vec();
    for pair in points.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        // Two points alone would both be tips, without width.
        let least = if points.len() == 2 { 2.0 } else { 1.0 };
        let steps = (distance(position(from), position(to)) / BRUSH_STEP).ceil().max(least);
        result.extend((1..=steps as usize).map(|step| between(from, to, step as f32 / steps)));
    }
    result
}

fn brush_radii(points: &[Pressed], width: f32) -> Vec<f32> {
    let mut lengths = vec![0.0];
    for pair in points.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + distance(position(pair[0]), position(pair[1])));
    }
    let total = lengths[lengths.len() - 1];
    let tip = (0.32 * total).min(2.0 * width);
    let radius = |(&[_, _, pressure], &along): (&Pressed, &f32)| {
        let taper = if total > 0.0 {
            (PI / 2.0 * (along / tip).min((total - along) / tip).clamp(0.0, 1.0)).sin()
        } else {
            1.0
        };
        width * (0.08 + 0.92 * pressure * pressure) * taper / 2.0
    };
    points.iter().zip(&lengths).map(radius).collect()
}

fn calligraphy_radii(points: &[Pressed], width: f32) -> Vec<f32> {
    let radius = |index: usize| {
        let a = position(points[index.saturating_sub(1)]);
        let b = position(points[(index + 1).min(points.len() - 1)]);
        let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
        let nib = if distance(a, b) > 0.0 { 0.2 + 0.8 * (angle + PI / 4.0).sin().abs() } else { 1.0 };
        width * nib / 2.0
    };
    (0..points.len()).map(radius).collect()
}

/// The dashes of a path, 2.5 widths long every 5 widths of its length.
fn dashes(points: &[Pressed], width: f32) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut start = 0.0;
    for pair in points.windows(2) {
        let (from, to) = (position(pair[0]), position(pair[1]));
        let length = distance(from, to);
        let end = start + length;
        let at = |along: f32| between(from, to, (along - start) / length);
        let mut j = (start / (5.0 * width)).floor();
        while j * 5.0 * width < end {
            let (on, off) = (j * 5.0 * width, (5.0 * j + 2.5) * width);
            let (first, last) = (start.max(on), end.min(off));
            j += 1.0;
            if last <= first {
                continue;
            }
            // A dash that goes on from the previous segment continues its line.
            if on < start && let Some(dash) = lines.last_mut() {
                dash.points.push(at(last));
            } else {
                lines.push(line(vec![at(first), at(last)]));
            }
        }
        start = end;
    }
    lines
}

/// The points of a quadratic curve after `from`.
fn quadratic(from: Point, control: Point, to: Point) -> impl Iterator<Item = Point> {
    (1..=QUADRATIC_STEPS).map(move |step| {
        let s = step as f32 / QUADRATIC_STEPS as f32;
        std::array::from_fn(|side| {
            (1.0 - s).powi(2) * from[side] + 2.0 * s * (1.0 - s) * control[side] + s * s * to[side]
        })
    })
}

/// The outline of a box with corners rounded by `z`. `tail` hangs from the bottom side.
fn rounded_box([left, top, right, bottom]: [f32; 4], z: f32, tail: &[Point]) -> Vec<Point> {
    let mut points = vec![[left + z, top], [right - z, top]];
    points.extend(quadratic([right - z, top], [right, top], [right, top + z]));
    points.push([right, bottom - z]);
    points.extend(quadratic([right, bottom - z], [right, bottom], [right - z, bottom]));
    points.extend_from_slice(tail);
    points.push([left + z, bottom]);
    points.extend(quadratic([left + z, bottom], [left, bottom], [left, bottom - z]));
    points.push([left, top + z]);
    points.extend(quadratic([left, top + z], [left, top], [left + z, top]));
    // The last corner ends where the outline starts.
    points.pop();
    points
}

fn arrow_head(tip: Point, tail: Point, width: f32, limit: f32) -> Line {
    let length = (5.5 * width).min(limit * distance(tail, tip));
    let angle = (tip[1] - tail[1]).atan2(tip[0] - tail[0]);
    let arm = |side: f32| {
        let turned = angle + side * PI / 6.0;
        [tip[0] - length * turned.cos(), tip[1] - length * turned.sin()]
    };
    line(vec![arm(-1.0), tip, arm(1.0)])
}

/// The lines of the shape dragged from `a` to `b`.
fn outline(tool: Tool, a: Point, b: Point, width: f32) -> Vec<Line> {
    let ([x, y], [u, v]) = (a, b);
    let (left, top) = (x.min(u), y.min(v));
    let (w, h) = ((u - x).abs(), (v - y).abs());
    let m = w.min(h);
    let normal = |coordinates: &[Point]| -> Vec<Point> {
        coordinates.iter().map(|[s, t]| [left + s * w, top + t * h]).collect()
    };
    match tool {
        Tool::Line => vec![line(vec![a, b])],
        Tool::Arrow => vec![line(vec![a, b]), arrow_head(b, a, width, 0.48)],
        Tool::DoubleArrow => {
            vec![line(vec![a, b]), arrow_head(b, a, width, 0.4), arrow_head(a, b, width, 0.4)]
        }
        Tool::Elbow => {
            if m == 0.0 {
                return outline(Tool::Arrow, a, b, width);
            }
            let z = (3.0 * width).min(m / 2.0);
            let before = [x, v - (v - y).signum() * z];
            let after = [x + (u - x).signum() * z, v];
            let mut points = vec![a, before];
            points.extend(quadratic(before, [x, v], after));
            points.push(b);
            vec![line(points), arrow_head(b, after, width, 0.48)]
        }
        Tool::Rectangle => vec![closed(normal(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]))],
        Tool::Rounded => {
            let z = (0.2 * m).min(5.0 * width);
            vec![closed(rounded_box([left, top, left + w, top + h], z, &[]))]
        }
        Tool::Ellipse => {
            let points: Vec<Point> = (0..ELLIPSE_SIDES)
                .map(|side| {
                    let angle = TAU * side as f32 / ELLIPSE_SIDES as f32;
                    [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin()]
                })
                .collect();
            vec![closed(normal(&points))]
        }
        Tool::Triangle => vec![closed(normal(&[[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]))],
        Tool::Diamond => vec![closed(normal(&[[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]))],
        Tool::Star => {
            let points: Vec<Point> = (0..10)
                .map(|index| {
                    let angle = index as f32 * PI / 5.0;
                    let r = if index % 2 == 1 { 0.44 } else { 1.0 };
                    [
                        0.5 + 0.5 * r * angle.sin() / (TAU / 5.0).sin(),
                        (1.0 - r * angle.cos()) / (1.0 + (PI / 5.0).cos()),
                    ]
                })
                .collect();
            vec![closed(normal(&points))]
        }
        Tool::Bracket => vec![
            line(normal(&[[0.22, 0.0], [0.0, 0.0], [0.0, 1.0], [0.22, 1.0]])),
            line(normal(&[[0.78, 0.0], [1.0, 0.0], [1.0, 1.0], [0.78, 1.0]])),
        ],
        Tool::Bubble => {
            let base = top + 0.76 * h;
            let tail = normal(&[[0.48, 0.76], [0.22, 1.0], [0.28, 0.76]]);
            let z = (0.2 * m).min(5.0 * width);
            vec![closed(rounded_box([left, top, left + w, base], z, &tail))]
        }
        Tool::Check => vec![line(normal(&[[0.0, 0.51], [0.36, 1.0], [1.0, 0.0]]))],
        Tool::Cross => vec![
            line(normal(&[[0.0, 0.0], [1.0, 1.0]])),
            line(normal(&[[1.0, 0.0], [0.0, 1.0]])),
        ],
        Tool::Pen
        | Tool::Fineliner
        | Tool::Marker
        | Tool::Highlighter
        | Tool::Brush
        | Tool::Calligraphy
        | Tool::Dashed
        | Tool::Neon
        | Tool::Number
        | Tool::Text => Vec::new(),
    }
}

/// White or nearly black, whichever stands out from `color`.
fn contrast(color: u32) -> u32 {
    let [red, green, blue] = [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as f32);
    if 0.299 * red + 0.587 * green + 0.114 * blue > 155.0 { 0x121416 } else { 0xffffff }
}

/// A disc with a number in it.
fn marker([u, v]: Point, number: u32, color: u32, width: f32) -> Vec<Layer> {
    let digits: Vec<usize> = number.to_string().bytes().map(|digit| usize::from(digit - b'0')).collect();
    let s = (0.75 * width).clamp(2.5, 5.0);
    let w = (6 * digits.len() - 2) as f32;
    let radius = (6.0 * s).max((w / 2.0 + 2.0) * s);
    let ink = contrast(color);
    let lines = digits.iter().enumerate().flat_map(|(index, &digit)| {
        DIGITS[digit].iter().map(move |&(path, closed)| {
            let points = path
                .iter()
                .map(|[x, y]| [u - w * s / 2.0 + (6.0 * index as f32 + x) * s, v + (y - 3.5) * s])
                .collect();
            Line { points, closed }
        })
    });
    vec![
        Layer::areas(color, 1.0, vec![Area::Disc([u, v], radius)]),
        Layer::lines(ink, 1.0, lines.collect(), 1.14 * s),
    ]
}

/// What a stroke paints, from bottom to top, given its distinct points in screen coordinates.
fn layers(stroke: &Stroke, points: &[Pressed]) -> Vec<Layer> {
    if !stroke.draws() {
        return Vec::new();
    }
    let Stroke { tool, color, width, opacity, fill, .. } = *stroke;
    let (first, last) = (position(points[0]), position(points[points.len() - 1]));
    let single = points.len() == 1;
    // A line of constant width, or a dot for a single point.
    let constant = |ink, alpha, size: f32| {
        if single {
            Layer::areas(ink, alpha, vec![Area::Disc(first, size / 2.0)])
        } else {
            Layer::lines(ink, alpha, vec![line(positions(points))], size)
        }
    };

    match tool {
        Tool::Pen => vec![Layer::areas(color, opacity, ribbon(points, &pen_radii(points, width)))],
        Tool::Fineliner | Tool::Marker => vec![constant(color, opacity, width)],
        Tool::Highlighter => {
            if !single {
                return vec![Layer { flat: true, ..constant(color, opacity, width) }];
            }
            let ([x, y], half) = (first, width / 2.0);
            let square = vec![[x - half, y - half], [x + half, y - half], [x + half, y + half], [x - half, y + half]];
            vec![Layer::areas(color, opacity, vec![Area::Polygon(square)])]
        }
        Tool::Brush => {
            let fine = subdivide(points);
            vec![Layer::areas(color, opacity, ribbon(&fine, &brush_radii(&fine, width)))]
        }
        Tool::Calligraphy => {
            vec![Layer::areas(color, opacity, ribbon(points, &calligraphy_radii(points, width)))]
        }
        Tool::Dashed => {
            if single {
                vec![constant(color, opacity, width)]
            } else {
                vec![Layer::lines(color, opacity, dashes(points, width), width)]
            }
        }
        Tool::Neon => {
            let core = [16, 8, 0].iter().fold(0, |core, shift| {
                let channel = ((color >> shift) & 0xff) as f32;
                core | (((0.45 * channel + 0.55 * 255.0 + 0.5).floor() as u32) << shift)
            });
            vec![
                constant(color, 0.16 * opacity, NEON_WIDTHS[0] * width),
                constant(color, 0.7 * opacity, NEON_WIDTHS[1] * width),
                constant(core, opacity, NEON_WIDTHS[2] * width),
            ]
        }
        Tool::Number => marker(last, stroke.number.unwrap_or(1), color, width),
        // Rune lays out text itself, so a text is a sheet of its own kind.
        Tool::Text => Vec::new(),
        Tool::Line
        | Tool::Arrow
        | Tool::DoubleArrow
        | Tool::Elbow
        | Tool::Rectangle
        | Tool::Rounded
        | Tool::Ellipse
        | Tool::Triangle
        | Tool::Diamond
        | Tool::Star
        | Tool::Bracket
        | Tool::Bubble
        | Tool::Check
        | Tool::Cross => {
            let lines = outline(tool, first, last, width);
            let fills = matches!(
                tool,
                Tool::Rectangle | Tool::Rounded | Tool::Ellipse | Tool::Triangle | Tool::Diamond | Tool::Star | Tool::Bubble
            );
            let inside = (fills && fill != Fill::Outline).then(|| {
                let alpha = if fill == Fill::Tint { TINT_ALPHA } else { 1.0 };
                Layer::areas(color, alpha, vec![Area::Polygon(lines[0].points.clone())])
            });
            inside.into_iter().chain([Layer::lines(color, 1.0, lines, width)]).collect()
        }
    }
}

/// The triangles of an open line with flat ends and bevelled corners. Rune can work them out too,
/// but untangles the line first, which takes too long for a long one.
fn flat_line(points: &[Point], width: f32, previous: &mut Option<Point>, triangles: &mut Vec<Point>) {
    triangles.reserve(18 * points.len());
    for pair in points.windows(2) {
        let ([x, y], [u, v]) = (pair[0], pair[1]);
        let length = distance([x, y], [u, v]);
        // Moving the layer to its box can round two neighbouring points into one.
        if length == 0.0 {
            continue;
        }
        let half = width / 2.0 / length;
        let [mut nx, mut ny] = [(y - v) * half, (u - x) * half];
        if let Some([mx, my]) = *previous {
            if (mx - nx).abs() + (my - ny).abs() > 0.05 {
                triangles.extend([[x, y], [x + mx, y + my], [x + nx, y + ny]]);
                triangles.extend([[x, y], [x - nx, y - ny], [x - mx, y - my]]);
            } else {
                // Rune would paint a speck for a bevel this thin. Without one, the corners have to
                // be the same ones, or a seam shows.
                [nx, ny] = [mx, my];
            }
        }
        // Split along the middle, so that every edge at a corner is shared and leaves no seam.
        for side in [1.0, -1.0] {
            let [ox, oy] = [nx * side, ny * side];
            triangles.extend([[x, y], [x + ox, y + oy], [u + ox, v + oy]]);
            triangles.extend([[x, y], [u + ox, v + oy], [u, v]]);
        }
        *previous = Some([nx, ny]);
    }
}

/// Adds everything a layer covers to `shape` in one opaque colour, or one translucent area.
fn emit(mut shape: Shape, layer: &Layer, color: Color, normal: &mut Option<Point>) -> Shape {
    // All the discs precede one triangle list. Rune detects shared edges only within that list.
    let mut tail = if matches!(shape.ops.last(), Some(Op::Tris(_))) {
        shape.ops.pop()
    } else {
        None
    };
    let mut fresh = Vec::new();
    let triangles = match &mut tail {
        Some(Op::Tris(tris)) => &mut tris.points,
        _ => &mut fresh,
    };
    for area in &layer.areas {
        match area {
            &Area::Disc(center, radius) => {
                shape = shape.segment(center, center, 2.0 * radius, LineCap::Round, color);
            }
            // A tip without width leaves one of the two triangles flat, and Rune would still draw
            // a speck of antialiasing for it.
            &Area::Quad([a, b, c, d]) => {
                if b != c {
                    triangles.extend([a, b, c]);
                }
                if a != d {
                    triangles.extend([a, c, d]);
                }
            }
            Area::Polygon(points) => shape = shape.fill(points.clone(), color),
        }
    }
    for line in &layer.lines {
        if layer.flat {
            flat_line(&line.points, layer.width, normal, triangles);
        } else {
            shape = shape.stroke_with(line.points.clone(), line.closed, layer.width, LineCap::Round, color);
        }
    }
    if let Some(tail) = tail {
        shape.ops.push(tail);
        shape
    } else if fresh.is_empty() {
        shape
    } else {
        shape.triangles(fresh, [color])
    }
}

/// A written text: its lines as typed, the first one starting at `at`, halfway up.
#[derive(Clone, Debug, PartialEq)]
struct Note {
    text: String,
    at: Point,
    size: f32,
    color: u32,
    angle: f32,
    bold: bool,
    background: bool,
}

impl Note {
    /// One element for each line, so that Rune never decides where one breaks.
    fn view(&self) -> El {
        let [x, y] = self.at;
        let (sin, cos) = self.angle.sin_cos();
        let (line, edge) = (self.size * TEXT_LINE, self.size * TEXT_EDGE);
        let weight = if self.bold { 800.0 } else { TEXT_WEIGHT };
        let behind = Color::srgb(contrast(self.color));
        let lines = self.text.split('\n').enumerate().filter(|(_, written)| !written.is_empty());
        el().absolute(0.0, 0.0).w_full().h_full().children(lines.map(|(index, written)| {
            let down = index as f32 * line;
            let words = text(written.to_string())
                .font(TextStyle::new(self.size, weight).lh(line))
                // The control window asks for figures of one width, which the tablet doesn't draw.
                .font_features([(*b"tnum", 0)])
                .color(Color::srgb(self.color));
            let (words, pad) = if self.background {
                (words.fill(behind).px(2.0 * edge).radius(edge), 2.0 * edge)
            } else {
                (words.text_stroke(edge, behind), 0.0)
            };
            words.absolute(x - down * sin - pad * cos, y + down * cos - pad * sin - line / 2.0)
                .origin(0.0, 0.5).rotate(self.angle)
        }))
    }
}

/// What a sheet holds: the shapes of some strokes, or a text.
#[derive(Debug, PartialEq)]
enum Content {
    Ink(Shape),
    Text(Note),
}

/// Strokes painted together and faded as one, in a box `[left, top, width, height]` of the screen.
#[derive(Debug, PartialEq)]
struct Sheet {
    content: Content,
    opacity: f32,
    area: [f32; 4],
}

/// One layer per sheet, so that its alpha applies just once. Fit opaque layers
/// too, so a change damages only the part of the window the ink can touch.
fn sheets(stroke: &Stroke, screen: Point, path: &mut Path, finished: bool) -> Vec<Sheet> {
    let whole = [0.0, 0.0, screen[0], screen[1]];
    let Some(&first) = path.points.first() else { return Vec::new() };
    let [x, y] = position(first);
    let crate::ink::Transform { offset, angle, scale } = stroke.transform;
    let at = [x + offset[0] * screen[0], y + offset[1] * screen[1]];
    if let Some(written) = &stroke.text {
        let note = Note {
            text: written.clone(), at, size: stroke.width, color: stroke.color,
            angle, bold: stroke.bold, background: stroke.background,
        };
        return vec![Sheet { content: Content::Text(note), opacity: 1.0, area: whole }];
    }
    let mut sheets: Vec<Sheet> = Vec::new();
    path.normal = None;
    for mut layer in layers(stroke, &path.points) {
        // Turn the finished outlines, not the two corners that describe a shape.
        if !stroke.transform.identity() {
            let (sin, cos) = angle.sin_cos();
            for (p, _) in layer.points() {
                let (u, v) = (p[0] - x, p[1] - y);
                *p = [at[0] + scale * (u * cos - v * sin), at[1] + scale * (u * sin + v * cos)];
            }
            layer.width *= scale;
            for area in &mut layer.areas {
                if let Area::Disc(_, radius) = area { *radius *= scale; }
            }
        }
        // A single area doesn't overlap itself, so its colour can carry the alpha.
        let single = layer.lines.is_empty() && layer.areas.len() == 1;
        let (alpha, opacity) = if single { (layer.alpha, 1.0) } else { (1.0, layer.alpha) };
        let color = Color::srgb(layer.color).alpha(alpha);
        let area = layer.fit(finished);
        let content = Content::Ink(emit(Shape::new(), &layer, color, &mut path.normal));
        sheets.push(Sheet { content, opacity, area });
    }
    sheets
}

/// Cached on the finished stroke itself because tablet ids can repeat.
#[derive(Debug, PartialEq)]
pub struct Rendered {
    pub screen: Point,
    revision: u64,
    sheets: Vec<Sheet>,
}

impl Rendered {
    pub fn new(stroke: &Stroke, screen: Point) -> Self {
        let mut path = Path::default();
        extend(&mut path.points, &stroke.points, screen);
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let revision = NEXT.fetch_add(1, Ordering::Relaxed);
        Self { screen, revision, sheets: sheets(stroke, screen, &mut path, true) }
    }

    /// Adding one stroke must not copy all the earlier strokes into a new canvas.
    fn show(mut view: El, finished: &[Arc<Self>]) -> El {
        for stroke in finished {
            for (index, sheet) in stroke.sheets.iter().enumerate() {
                let id = format!("finished-{}-{index}", stroke.revision);
                view = view.child(memo(id, stroke.revision, || {
                    let [left, top, width, height] = sheet.area;
                    let layer = el().absolute(left, top).size(width, height);
                    let layer = match &sheet.content {
                        Content::Text(note) => layer.child(note.view()),
                        // Rounding the tighter box would shift the ink on pen-up.
                        Content::Ink(ink) => layer.pixel_snap(false).child(canvas(ink.clone()).w_full().h_full()),
                    };
                    layer.layer_opacity(sheet.opacity)
                }));
            }
        }
        view
    }
}

/// The distinct points of the current stroke and the last normal actually used by flat_line.
#[derive(Default)]
pub struct Path {
    points: Vec<Pressed>,
    normal: Option<Point>,
}

impl Path {
    pub fn clear(&mut self) {
        self.points.clear();
        self.normal = None;
    }

    pub fn draw(&mut self, pen: u64, stroke: &Stroke, screen: Point, start: usize, overlay: &Layers) {
        if start == 0 || !stroke.tool.is_brush() {
            self.clear();
        }
        let count = self.points.len();
        let samples = if count == 0 { &stroke.points[..] } else { &stroke.points[start..] };
        let replaced = extend(&mut self.points, samples, screen);
        let constant = matches!(stroke.tool, Tool::Highlighter | Tool::Marker | Tool::Fineliner | Tool::Neon);
        if constant && count > 0 && self.points.len() == count {
            return;
        }
        // A dot can carry its own alpha. Once it becomes a line the whole sheet has to fade.
        let incremental = constant || (stroke.tool == Tool::Pen && !replaced);
        if count >= 2 && incremental {
            let drawing = lock(&overlay.drawing);
            if let Some(current) = drawing.current.get(&pen)
                && current.iter().enumerate().all(|(index, ink)| {
                ink.contains(&self.points[count..], brush_reach(stroke.tool, stroke.width, index))
            }) {
                if !samples.is_empty() { self.append(stroke, count, current) }
                return;
            }
        }
        overlay.show_current(pen, sheets(stroke, screen, self, false));
    }

    fn append(&mut self, stroke: &Stroke, count: usize, sheets: &[LiveInk]) {
        let points = &self.points[count - 1..];
        for ink in sheets {
            let [left, top, ..] = ink.area;
            let local = |&[x, y, pressure]: &Pressed| [x - left, y - top, pressure];
            let mut shape = lock(&ink.shape);
            match stroke.tool {
                Tool::Fineliner | Tool::Marker | Tool::Neon => {
                    // Preserve Rune's original round stroke, including all three widths of neon.
                    let [Op::Stroke { points: line, .. }] = shape.ops.as_mut_slice() else { unreachable!() };
                    line.extend(points[1..].iter().map(local).map(position));
                }
                Tool::Pen | Tool::Highlighter => {
                    let local = points.iter().map(local).collect::<Vec<_>>();
                    let mut layer = layers(stroke, &local).pop().unwrap();
                    if stroke.tool == Tool::Pen {
                        // The joining point's disc was already there.
                        layer.areas.remove(0);
                    }
                    *shape = emit(std::mem::take(&mut shape), &layer, Color::srgb(stroke.color), &mut self.normal);
                }
                _ => unreachable!(),
            }
            drop(shape);
            ink.rev.bump();
        }
    }
}

/// Like brushReach in web/ink.js, including one point for antialiasing.
fn brush_reach(tool: Tool, width: f32, index: usize) -> f32 {
    let radius = match tool {
        Tool::Neon => NEON_WIDTHS[index] / 2.0,
        Tool::Pen => 0.85,
        _ => 0.5,
    };
    radius * width + 1.0
}

/// LiveShape::update clears its buffer. Keep the growing shape here instead, and let Rune
/// take its copy once per frame, even when several packets arrive between frames.
#[derive(Clone)]
struct LiveInk {
    shape: Arc<Mutex<Shape>>,
    rev: LiveRev,
    opacity: f32,
    area: [f32; 4],
}

impl LiveInk {
    fn contains(&self, points: &[Pressed], reach: f32) -> bool {
        let [left, top, width, height] = self.area;
        points.iter().all(|&[x, y, _]| x - reach >= left && x + reach <= left + width
            && y - reach >= top && y + reach <= top + height)
    }

    fn view(&self) -> El {
        let shape = self.shape.clone();
        canvas_with_live(&self.rev, move |_, _, mut buffer| {
            buffer.ops.clone_from(&lock(&shape).ops);
            buffer
        })
    }
}

#[derive(Default)]
struct Drawing {
    finished: Arc<Vec<Arc<Rendered>>>,
    edits: u64,
    current: BTreeMap<u64, Vec<LiveInk>>,
}

/// What the overlay window paints. Changing it repaints the window from any thread.
#[derive(Clone, Default)]
pub struct Layers {
    drawing: Arc<Mutex<Drawing>>,
    cursor: LiveShape,
    at: Option<Point>,
    /// Which start of sharing the outline is shown for, if it is shown.
    pub outline: Option<u64>,
    /// Makes the window lay out its elements again, once there is one.
    rebuild: Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>,
}

impl Layers {
    /// Calls `rebuild` whenever the window needs other elements than it has.
    pub fn on_rebuild(&self, rebuild: impl Fn() + Send + Sync + 'static) {
        self.rebuild.set(Box::new(rebuild)).ok();
    }

    fn rebuild(&self) {
        if let Some(rebuild) = self.rebuild.get() {
            rebuild();
        }
    }

    pub fn show_finished(&self, change: impl FnOnce(&mut Vec<Arc<Rendered>>)) {
        let mut drawing = lock(&self.drawing);
        change(Arc::make_mut(&mut drawing.finished));
        // An edit can replace any earlier stroke while keeping the last one.
        drawing.edits += 1;
        drop(drawing);
        self.rebuild();
    }

    pub fn add(&self, stroke: Arc<Rendered>, pen: Option<u64>) {
        let mut drawing = lock(&self.drawing);
        // Hand the stroke over in one frame, or a translucent stroke could be seen twice.
        if let Some(pen) = pen {
            drawing.current.remove(&pen);
        }
        Arc::make_mut(&mut drawing.finished).push(stroke);
        drop(drawing);
        self.rebuild();
    }

    pub fn clear_current(&self, pen: u64) {
        let removed = lock(&self.drawing).current.remove(&pen);
        if removed.is_some() { self.rebuild(); }
    }

    pub fn clear_pens(&self) {
        let mut drawing = lock(&self.drawing);
        if drawing.current.is_empty() { return }
        drawing.current.clear();
        drop(drawing);
        self.rebuild();
    }

    fn show_current(&self, pen: u64, next: Vec<Sheet>) {
        let mut drawing = lock(&self.drawing);
        let sheets = drawing.current.entry(pen).or_default();
        let same = sheets.len() == next.len()
            && sheets.iter().zip(&next).all(|(old, new)| old.opacity == new.opacity && old.area == new.area);
        if same {
            for (ink, new) in sheets.iter().zip(next) {
                let Content::Ink(shape) = new.content else { unreachable!() };
                *lock(&ink.shape) = shape;
                ink.rev.bump();
            }
        } else {
            *sheets = next.into_iter().map(|Sheet { content, opacity, area }| {
                let Content::Ink(shape) = content else { unreachable!() };
                LiveInk { shape: Arc::new(Mutex::new(shape)), rev: LiveRev::new(), opacity, area }
            }).collect();
            drop(drawing);
            self.rebuild();
        }
    }

    /// Shows where the pen hovers, or nothing.
    pub fn point(&mut self, at: Option<Point>) {
        if self.at == at {
            return;
        }
        self.at = at;
        self.cursor.update(|shape| {
            let Some(point) = at else { return shape };
            shape.segment(point, point, CURSOR_SIZE, LineCap::Round, Color::srgb(0xffffff))
                .segment(point, point, CURSOR_SIZE - 3.0, LineCap::Round, Color::srgb(0xe5484d))
        });
    }

    /// The content of the overlay window.
    pub fn view(&self) -> El {
        // The outline goes under the ink, so that the pen can draw over it, and stays while the ink
        // is hidden.
        self.ink(el().w_full().h_full().children(self.outline.map(outline::outline)))
    }

    #[cfg(target_os = "linux")]
    pub fn presentation(&self) -> El {
        self.ink(el().w_full().h_full())
    }

    fn ink(&self, mut view: El) -> El {
        let drawing = lock(&self.drawing);
        let finished = drawing.finished.clone();
        let edits = drawing.edits;
        let current = drawing.current.clone();
        drop(drawing);
        // Rune can reuse one raster of the older ink while the pen moves. Fold
        // recent strokes into it eight at a time to avoid redrawing the entire
        // history on every pen-up, without allocating a texture per stroke.
        const BATCH: usize = 8;
        let (base, recent) = finished.split_at(finished.len() / BATCH * BATCH);
        if let Some(last) = base.last() {
            view = view.child(memo("finished-base", (last.revision, edits), || {
                let layer = el().absolute(0.0, 0.0).w_full().h_full().cache();
                Rendered::show(layer, base)
            }));
        }
        view = Rendered::show(view, recent);
        for (pen, sheets) in current {
            for (index, ink) in sheets.iter().enumerate() {
                let [left, top, width, height] = ink.area;
                // Fade the parent. Fading the canvas would darken overlapping triangles.
                view = view.child(el().absolute(left, top).size(width, height).pixel_snap(false).key(format!("current-{pen}-{index}"))
                    .child(ink.view().w_full().h_full()).layer_opacity(ink.opacity));
            }
        }
        view.child(canvas_live(&self.cursor).key("cursor").absolute(0.0, 0.0).w_full().h_full())
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().expect("no code panics while holding the drawing")
}
