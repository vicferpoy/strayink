//! The drawing model and its projection onto the screen overlay.

use std::f32::consts::{FRAC_PI_6, TAU};

use rune::{Color, LineCap, LiveShape, Shape};
use serde::{Deserialize, Serialize};

/// `[x, y, pressure]`, each in `0.0..=1.0`. Positions are relative to the screen.
pub type Sample = [f32; 3];

// Sizes are in points of the computer screen. web/app.js draws with the same ones.
const PEN_MIN_WIDTH: f32 = 1.5;
const PEN_PRESSURE_WIDTH: f32 = 7.0;
const SHAPE_WIDTH: f32 = 4.0;
const ARROW_HEAD: f32 = 22.0;

const ELLIPSE_SIDES: usize = 96;
const CURSOR_SIZE: f32 = 10.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Pen,
    Arrow,
    Rectangle,
    Ellipse,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stroke {
    pub tool: Tool,
    /// `0xRRGGBB`.
    pub color: u32,
    /// The path of a pen stroke, or the two corners a shape was dragged between.
    pub points: Vec<Sample>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Command {
    Begin { tool: Tool, color: u32 },
    Points { points: Vec<Sample> },
    End,
    Undo,
    Clear,
    Hover { at: Option<[f32; 2]> },
}

/// Layers the overlay window paints. Setting one repaints it from any thread.
#[derive(Clone, Default)]
pub struct Layers {
    pub finished: LiveShape,
    /// The stroke being drawn, kept apart so a new sample never rebuilds the finished ones.
    pub current: LiveShape,
    pub cursor: LiveShape,
}

pub struct Ink {
    /// Screen size in points.
    screen: [f32; 2],
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    layers: Layers,
}

impl Ink {
    pub fn new(screen: [f32; 2], layers: Layers) -> Self {
        Self { screen, strokes: Vec::new(), current: None, layers }
    }

    pub fn screen(&self) -> [f32; 2] {
        self.screen
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Begin { tool, color } => {
                self.finish_current();
                self.current = Some(Stroke { tool, color, points: Vec::new() });
            }
            Command::Points { points } => {
                if let Some(stroke) = &mut self.current {
                    stroke.points.extend(points);
                    if stroke.tool != Tool::Pen && stroke.points.len() > 2 {
                        stroke.points.drain(1..stroke.points.len() - 1);
                    }
                    self.paint_current();
                }
            }
            Command::End => self.finish_current(),
            Command::Undo => {
                self.finish_current();
                self.strokes.pop();
                self.paint_all();
            }
            Command::Clear => {
                self.strokes.clear();
                self.current = None;
                self.paint_all();
            }
            Command::Hover { at } => {
                let shape = at.map_or_else(Shape::new, |[x, y]| {
                    let point = self.to_points([x, y, 0.0]);
                    Shape::new()
                        .segment(point, point, CURSOR_SIZE, LineCap::Round, Color::srgb(0xffffff))
                        .segment(point, point, CURSOR_SIZE - 3.0, LineCap::Round, Color::srgb(0xe5484d))
                });
                self.layers.cursor.set(shape);
            }
        }
    }

    fn finish_current(&mut self) {
        let Some(stroke) = self.current.take() else { return };
        // A shape needs two corners; a tap with one draws nothing.
        if stroke.points.len() >= if stroke.tool == Tool::Pen { 1 } else { 2 } {
            self.strokes.push(stroke);
        }
        self.paint_all();
    }

    fn paint_all(&self) {
        self.layers.finished.update(|shape| {
            self.strokes.iter().fold(shape, |shape, stroke| self.trace(shape, stroke))
        });
        self.paint_current();
    }

    fn paint_current(&self) {
        self.layers.current.update(|shape| match &self.current {
            Some(stroke) => self.trace(shape, stroke),
            None => shape,
        });
    }

    fn trace(&self, shape: Shape, stroke: &Stroke) -> Shape {
        let color = Color::srgb(stroke.color);
        let (Some(first), Some(last)) = (stroke.points.first(), stroke.points.last()) else {
            return shape;
        };
        let (from, to) = (self.to_points(*first), self.to_points(*last));
        let line = |shape: Shape, a, b| shape.segment(a, b, SHAPE_WIDTH, LineCap::Round, color);
        match stroke.tool {
            Tool::Pen => {
                let segments = stroke.points.windows(2).map(|pair| (pair[0], pair[1]));
                std::iter::once((*first, *first)).chain(segments).fold(shape, |shape, (a, b)| {
                    let width = PEN_MIN_WIDTH + PEN_PRESSURE_WIDTH * b[2].clamp(0.0, 1.0);
                    shape.segment(self.to_points(a), self.to_points(b), width, LineCap::Round, color)
                })
            }
            Tool::Arrow => arrow_head(from, to)
                .into_iter()
                .fold(line(shape, from, to), |shape, barb| line(shape, to, barb)),
            Tool::Rectangle => {
                let corners = [from, [to[0], from[1]], to, [from[0], to[1]]];
                shape.stroke_with(corners.to_vec(), true, SHAPE_WIDTH, LineCap::Round, color)
            }
            Tool::Ellipse => {
                shape.stroke_with(ellipse(from, to), true, SHAPE_WIDTH, LineCap::Round, color)
            }
        }
    }

    fn to_points(&self, [x, y, _]: Sample) -> [f32; 2] {
        [x * self.screen[0], y * self.screen[1]]
    }
}

/// Where the two barbs of an arrow end. Short arrows get a smaller head.
fn arrow_head(from: [f32; 2], to: [f32; 2]) -> [[f32; 2]; 2] {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let size = ARROW_HEAD.min(dx.hypot(dy) / 2.0);
    let back = dy.atan2(dx) + std::f32::consts::PI;
    [back - FRAC_PI_6, back + FRAC_PI_6].map(|angle| [to[0] + size * angle.cos(), to[1] + size * angle.sin()])
}

/// The outline of the ellipse inscribed between two opposite corners.
fn ellipse(from: [f32; 2], to: [f32; 2]) -> Vec<[f32; 2]> {
    let center = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
    let radius = [(to[0] - from[0]) / 2.0, (to[1] - from[1]) / 2.0];
    (0..ELLIPSE_SIDES)
        .map(|side| {
            let angle = TAU * side as f32 / ELLIPSE_SIDES as f32;
            [center[0] + radius[0] * angle.cos(), center[1] + radius[1] * angle.sin()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink() -> (Ink, Layers) {
        let layers = Layers::default();
        (Ink::new([1000.0, 500.0], layers.clone()), layers)
    }

    fn draw(ink: &mut Ink, tool: Tool, points: &[Sample]) {
        ink.apply(Command::Begin { tool, color: 0xff0000 });
        for point in points {
            ink.apply(Command::Points { points: vec![*point] });
        }
        ink.apply(Command::End);
    }

    fn assert_close(actual: [f32; 2], expected: [f32; 2]) {
        let distance = (actual[0] - expected[0]).hypot(actual[1] - expected[1]);
        assert!(distance < 0.01, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn samples_scale_to_the_screen_and_pressure_sets_the_width() {
        let (mut ink, layers) = ink();
        ink.apply(Command::Begin { tool: Tool::Pen, color: 0x00ff00 });
        ink.apply(Command::Points { points: vec![[0.1, 0.2, 0.0], [0.5, 1.0, 1.0]] });

        let green = Color::srgb(0x00ff00);
        let thick = PEN_MIN_WIDTH + PEN_PRESSURE_WIDTH;
        let expected = Shape::new()
            .segment([100.0, 100.0], [100.0, 100.0], PEN_MIN_WIDTH, LineCap::Round, green)
            .segment([100.0, 100.0], [500.0, 500.0], thick, LineCap::Round, green);
        assert_eq!(layers.current.get(), expected);
        assert!(layers.finished.get().is_empty());
    }

    #[test]
    fn a_finished_stroke_moves_to_the_finished_layer() {
        let (mut ink, layers) = ink();
        draw(&mut ink, Tool::Pen, &[[0.0, 0.0, 0.5], [1.0, 1.0, 0.5]]);
        assert!(layers.current.get().is_empty());
        assert!(!layers.finished.get().is_empty());
    }

    #[test]
    fn dragging_a_shape_keeps_only_its_two_corners() {
        let (mut ink, layers) = ink();
        draw(&mut ink, Tool::Rectangle, &[[0.1, 0.1, 0.5], [0.3, 0.9, 0.5], [0.2, 0.4, 0.5]]);
        assert_eq!(ink.strokes()[0].points, [[0.1, 0.1, 0.5], [0.2, 0.4, 0.5]]);

        let corners = vec![[100.0, 50.0], [200.0, 50.0], [200.0, 200.0], [100.0, 200.0]];
        let red = Color::srgb(0xff0000);
        let expected = Shape::new().stroke_with(corners, true, SHAPE_WIDTH, LineCap::Round, red);
        assert_eq!(layers.finished.get(), expected);
    }

    #[test]
    fn a_tap_with_a_shape_draws_nothing() {
        let (mut ink, layers) = ink();
        draw(&mut ink, Tool::Arrow, &[[0.5, 0.5, 0.5]]);
        assert!(ink.strokes().is_empty() && layers.current.get().is_empty());
    }

    #[test]
    fn an_ellipse_touches_the_middle_of_each_side_of_its_box() {
        let outline = ellipse([100.0, 100.0], [300.0, 200.0]);
        assert_close(outline[0], [300.0, 150.0]);
        assert_close(outline[ELLIPSE_SIDES / 4], [200.0, 200.0]);
        assert_close(outline[ELLIPSE_SIDES / 2], [100.0, 150.0]);
    }

    #[test]
    fn an_arrow_head_points_at_the_end_and_shrinks_on_short_arrows() {
        let [upper, lower] = arrow_head([0.0, 0.0], [100.0, 0.0]);
        assert!(upper[0] < 100.0 && lower[0] < 100.0);
        assert_close(upper, [lower[0], -lower[1]]);

        let [barb, _] = arrow_head([0.0, 0.0], [10.0, 0.0]);
        assert!((barb[0] - 10.0).hypot(barb[1]) < 5.01);
    }

    #[test]
    fn undo_removes_only_the_last_stroke() {
        let (mut ink, layers) = ink();
        draw(&mut ink, Tool::Pen, &[[0.0, 0.0, 0.5]]);
        let one_stroke = layers.finished.get();
        draw(&mut ink, Tool::Ellipse, &[[0.5, 0.5, 0.5], [0.6, 0.6, 0.5]]);
        ink.apply(Command::Undo);
        assert_eq!(layers.finished.get(), one_stroke);
    }

    #[test]
    fn clear_also_drops_the_stroke_being_drawn() {
        let (mut ink, layers) = ink();
        draw(&mut ink, Tool::Pen, &[[0.0, 0.0, 0.5]]);
        ink.apply(Command::Begin { tool: Tool::Pen, color: 0 });
        ink.apply(Command::Points { points: vec![[0.5, 0.5, 0.5]] });
        ink.apply(Command::Clear);
        ink.apply(Command::Points { points: vec![[0.6, 0.6, 0.5]] });
        assert!(ink.strokes().is_empty());
        assert!(layers.finished.get().is_empty() && layers.current.get().is_empty());
    }

    #[test]
    fn hover_shows_the_cursor_until_the_pen_leaves() {
        let (mut ink, layers) = ink();
        ink.apply(Command::Hover { at: Some([0.5, 0.5]) });
        assert!(!layers.cursor.get().is_empty());
        ink.apply(Command::Hover { at: None });
        assert!(layers.cursor.get().is_empty());
    }
}
