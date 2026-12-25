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
    /// Whether the computer shows the drawing. Tablets always do.
    Visibility { visible: bool },
    /// What is shared now has this size in points, or nothing is shared. Only the computer sends it.
    Screen { screen: Option<[f32; 2]> },
}

/// Layers the overlay window paints. Setting one repaints it from any thread.
#[derive(Clone, Default)]
pub struct Layers {
    pub finished: LiveShape,
    /// The stroke being drawn, kept apart so a new sample never rebuilds the finished ones.
    pub current: LiveShape,
    pub cursor: LiveShape,
    /// Which start of sharing the outline is shown for, if it is shown.
    pub outline: Option<u64>,
}

pub struct Ink {
    /// Size in points of what is shared, if something is.
    screen: Option<[f32; 2]>,
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    /// While unset the overlay paints nothing, so nobody at the computer notices the drawing.
    visible: bool,
    layers: Layers,
}

impl Ink {
    pub fn new(layers: Layers) -> Self {
        Self { screen: None, strokes: Vec::new(), current: None, visible: true, layers }
    }

    pub fn screen(&self) -> Option<[f32; 2]> {
        self.screen
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    pub fn visible(&self) -> bool {
        self.visible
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
                let shape = at.filter(|_| self.visible).map_or_else(Shape::new, |[x, y]| {
                    let point = self.to_points([x, y, 0.0]);
                    Shape::new()
                        .segment(point, point, CURSOR_SIZE, LineCap::Round, Color::srgb(0xffffff))
                        .segment(point, point, CURSOR_SIZE - 3.0, LineCap::Round, Color::srgb(0xe5484d))
                });
                self.layers.cursor.set(shape);
            }
            Command::Visibility { visible } => {
                self.visible = visible;
                if !visible {
                    self.layers.cursor.set(Shape::new());
                }
                self.paint_all();
            }
            Command::Screen { screen } => {
                self.screen = screen;
                self.layers.cursor.set(Shape::new());
                self.paint_all();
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
        let strokes = if self.visible { self.strokes.as_slice() } else { &[] };
        self.layers.finished.update(|shape| {
            strokes.iter().fold(shape, |shape, stroke| self.trace(shape, stroke))
        });
        self.paint_current();
    }

    fn paint_current(&self) {
        self.layers.current.update(|shape| match self.current.as_ref().filter(|_| self.visible) {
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
        // With nothing shared the overlay is hidden, so what is painted then doesn't matter.
        let [width, height] = self.screen.unwrap_or_default();
        [x * width, y * height]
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
