//! The drawing model: the strokes, the history of their changes and the commands that make them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::paint::{Layers, Path, Rendered};

/// `[x, y, pressure]`, each in `0.0..=1.0`. Positions are relative to the screen.
pub type Sample = [f32; 3];

/// The sizes of written text, in points, and the most it can hold. web/text.js offers no more. Line
/// breaks don't count as characters, as the page adds some to long lines when it places them. Every
/// line but a blank one typed holds a character, so no text can need more lines than characters.
const TEXT_SIZES: std::ops::RangeInclusive<f32> = 12.0..=96.0;
const TEXT_CHARACTERS: usize = 500;
const TEXT_LINES: usize = 500;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Pen,
    Fineliner,
    Marker,
    Highlighter,
    Brush,
    Calligraphy,
    Dashed,
    Neon,
    Line,
    Arrow,
    DoubleArrow,
    Elbow,
    Rectangle,
    Rounded,
    Ellipse,
    Triangle,
    Diamond,
    Star,
    Bracket,
    Bubble,
    Check,
    Cross,
    Number,
    /// Written with a keyboard. It is made by `Command::Text`, not drawn.
    Text,
}

impl Tool {
    /// Whether it follows the path of the pen. The other tools are shapes dragged between two points.
    pub fn is_brush(self) -> bool {
        use Tool::*;
        matches!(self, Pen | Fineliner | Marker | Highlighter | Brush | Calligraphy | Dashed | Neon)
    }

    /// Whether it is a shape that can be flat: a horizontal or vertical one is still a line.
    fn is_directional(self) -> bool {
        matches!(self, Tool::Line | Tool::Arrow | Tool::DoubleArrow | Tool::Elbow)
    }
}

/// How closed shapes are filled.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    Outline,
    Tint,
    Solid,
}

/// Scale and turn the finished geometry about the first sample, then move it by a fraction
/// of the screen. Text changes size through its font instead.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Transform {
    pub offset: [f32; 2],
    pub angle: f32,
    pub scale: f32,
}

impl Transform {
    const IDENTITY: Self = Self { offset: [0.0; 2], angle: 0.0, scale: 1.0 };

    pub fn identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    fn valid(&self) -> bool {
        self.offset.iter().all(|v| v.abs() <= 2.0) && self.angle.abs() <= std::f32::consts::TAU
            && (0.05..=16.0).contains(&self.scale)
    }
}

/// Keep only the changed properties in history, even for a long brush stroke.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edit {
    Transform(Transform),
    Color(u32),
    Group(u64),
    Note { text: String, width: f32, bold: bool, background: bool, transform: Transform },
}

impl Edit {
    fn valid(&self) -> bool {
        match self {
            Self::Transform(transform) => transform.valid(),
            Self::Color(color) => *color <= 0xffffff,
            Self::Group(group) => *group < 1 << 53,
            Self::Note { text, width, transform, .. } => {
                is_text(text) && TEXT_SIZES.contains(width) && transform.valid() && transform.scale == 1.0
            }
        }
    }

    fn fits(&self, stroke: &Stroke) -> bool {
        match self {
            Self::Note { .. } => stroke.tool == Tool::Text,
            Self::Transform(transform) => stroke.tool != Tool::Text || transform.scale == 1.0,
            _ => true,
        }
    }
}

fn ungrouped(group: &u64) -> bool {
    *group == 0
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stroke {
    /// Picked by the tablet that drew it.
    pub id: u64,
    pub tool: Tool,
    /// `0xRRGGBB`.
    pub color: u32,
    /// In points of the computer screen. The size of a text.
    pub width: f32,
    /// `0.0..=1.0`. Shapes are always opaque.
    pub opacity: f32,
    pub fill: Fill,
    /// What a number marker shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The path of a brush stroke, the two points a shape was dragged between, or where a text is.
    pub points: Vec<Sample>,
    /// What a text says, its lines apart by `\n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Transform::identity")]
    pub transform: Transform,
    #[serde(skip_serializing_if = "ungrouped")]
    group: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    /// Dropped when the stroke moves into history and rebuilt if it returns.
    #[serde(skip)]
    rendered: Option<Arc<Rendered>>,
}

impl Stroke {
    fn exchange(&mut self, edit: &mut Edit) {
        use std::mem::swap;
        match edit {
            Edit::Transform(transform) => swap(&mut self.transform, transform),
            Edit::Color(color) => swap(&mut self.color, color),
            Edit::Group(group) => return swap(&mut self.group, group),
            Edit::Note { text, width, bold, background, transform } => {
                swap(self.text.as_mut().expect("only notes have text"), text);
                swap(&mut self.width, width);
                swap(&mut self.bold, bold);
                swap(&mut self.background, background);
                swap(&mut self.transform, transform);
            }
        }
        self.rendered = None;
    }

    fn render(&mut self, screen: [f32; 2]) -> Arc<Rendered> {
        if let Some(rendered) = &self.rendered && rendered.screen == screen {
            return rendered.clone();
        }
        let rendered = Arc::new(Rendered::new(self, screen));
        self.rendered = Some(rendered.clone());
        rendered
    }

    /// Whether it leaves a mark. A tap with a shape doesn't, except for a number marker.
    pub fn draws(&self) -> bool {
        let (Some(a), Some(b)) = (self.points.first(), self.points.last()) else { return false };
        if self.tool.is_brush() || matches!(self.tool, Tool::Number | Tool::Text) {
            true
        } else if self.tool.is_directional() {
            a[0] != b[0] || a[1] != b[1]
        } else {
            a[0] != b[0] && a[1] != b[1]
        }
    }
}

/// A change to the finished strokes, kept to take another one back. Indices are ascending.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Insert(Vec<(usize, Stroke)>),
    Remove(Vec<usize>),
    Edit(Vec<(usize, Edit)>),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Command {
    Begin { id: u64, tool: Tool, color: u32, width: f32, opacity: f32, fill: Fill },
    Points { points: Vec<Sample> },
    End,
    /// Drops the stroke in progress.
    Cancel,
    /// A finished text, whose first line starts at `at`, halfway up. It leaves the stroke in progress
    /// alone.
    Text { id: u64, color: u32, size: f32, at: [f32; 2], text: String },
    /// One gesture, by stroke id. The sender recognizes its own edit by the ticket.
    Edit { ticket: u64, changes: Vec<(u64, Edit)> },
    /// Removes some strokes in one step of the history.
    Erase { ids: Vec<u64> },
    Undo,
    Redo,
    Clear,
    Hover { at: Option<[f32; 2]> },
    /// Whether the computer shows the drawing. Tablets always do.
    Visibility { visible: bool },
    /// What is shared is something else now, of this size in points, so the drawing and its history
    /// are dropped. Only the computer sends it.
    Share { share: u32, screen: [f32; 2] },
    /// What is shared now has this size in points, or nothing is shared. Only the computer sends it.
    Screen { screen: Option<[f32; 2]> },
}

impl Command {
    /// Whether its measures are ones the page sends. Others could take forever to paint.
    pub fn is_valid(&self) -> bool {
        let unit = |value: &f32| (0.0..=1.0).contains(value);
        match self {
            Command::Begin { tool, color, width, opacity, .. } => {
                *tool != Tool::Text && *color <= 0xffffff && (1.0..=64.0).contains(width) && unit(opacity)
            }
            Command::Text { color, size, at, text, .. } => {
                *color <= 0xffffff && TEXT_SIZES.contains(size) && at.iter().all(unit) && is_text(text)
            }
            Command::Edit { changes, .. } => !changes.is_empty() && changes.iter().all(|(_, edit)| edit.valid()),
            Command::Points { points } => points.iter().flatten().all(unit),
            Command::Hover { at } => at.iter().flatten().all(unit),
            _ => true,
        }
    }
}

/// Whether it is a text the page sends: something to read, within the limits, and nothing that only
/// one side would take for a line break.
fn is_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().filter(|&c| c != '\n').count() <= TEXT_CHARACTERS
        && text.split('\n').count() <= TEXT_LINES
        && !text.chars().any(|c| (c.is_control() && c != '\n') || matches!(c, '\u{2028}' | '\u{2029}'))
}

pub struct Ink {
    /// Changes only when a new source starts, even if it is the same size as the last one.
    pub share: u32,
    /// Size in points of what is shared, if something is.
    screen: Option<[f32; 2]>,
    /// From bottom to top.
    strokes: Vec<Stroke>,
    /// The steps that undo and redo perform, the next one last.
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// One stroke per connection. Stroke IDs alone can collide between tablets.
    current: BTreeMap<u64, (Stroke, Path)>,
    /// While unset the overlay paints nothing, so nobody at the computer notices the drawing.
    visible: bool,
    layers: Layers,
}

impl Ink {
    pub fn new(layers: Layers) -> Self {
        let (strokes, undo, redo) = Default::default();
        Self { share: 0, screen: None, strokes, undo, redo, current: BTreeMap::new(), visible: true, layers }
    }

    pub fn screen(&self) -> Option<[f32; 2]> {
        self.screen
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    /// The steps that undo and redo perform.
    pub fn history(&self) -> (&[Step], &[Step]) {
        (&self.undo, &self.redo)
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn drawing(&self, pen: u64) -> bool {
        self.current.contains_key(&pen)
    }

    pub fn active(&self) -> Vec<(u64, Stroke)> {
        self.current.iter().map(|(&pen, (stroke, _))| (pen, stroke.clone())).collect()
    }

    /// Changes the drawing. web/app.js follows the same rules in `apply`.
    pub fn apply(&mut self, pen: u64, command: Command) {
        match command {
            Command::Begin { id, tool, color, width, opacity, fill } => {
                self.finish_current(pen);
                let number = (tool == Tool::Number).then(|| self.next_number());
                let points = Vec::new();
                let stroke = Stroke {
                    id, tool, color, width, opacity, fill, number, points, text: None, rendered: None,
                    transform: Transform::IDENTITY, group: 0, bold: false, background: false,
                };
                self.current.insert(pen, (stroke, Path::default()));
            }
            Command::Points { points } => {
                let screen = self.painted();
                if let Some((stroke, path)) = self.current.get_mut(&pen) {
                    let start = stroke.points.len();
                    stroke.points.extend(points);
                    // A shape keeps the two corners it is dragged between.
                    if !stroke.tool.is_brush() && stroke.points.len() > 2 {
                        stroke.points.drain(1..stroke.points.len() - 1);
                    }
                    if let Some(screen) = screen {
                        path.draw(pen, stroke, screen, start, &self.layers);
                    }
                }
            }
            Command::End => self.finish_current(pen),
            Command::Cancel => {
                self.current.remove(&pen);
                self.layers.clear_current(pen);
            }
            Command::Text { id, color, size, at: [x, y], text } => {
                let (tool, fill, points) = (Tool::Text, Fill::Outline, vec![[x, y, 0.5]]);
                let (width, opacity, number, text) = (size, 1.0, None, Some(text));
                self.add(Stroke {
                    id, tool, color, width, opacity, fill, number, points, text, rendered: None,
                    transform: Transform::IDENTITY, group: 0, bold: false, background: false,
                }, None);
            }
            Command::Edit { changes, .. } => {
                // A stale or ambiguous selection must not edit just part of a group.
                let count = changes.len();
                let mut by_id: HashMap<_, _> = changes.into_iter().map(|(id, edit)| (id, Some(edit))).collect();
                if by_id.len() != count { return; }
                let mut edits = Vec::new();
                for (index, stroke) in self.strokes.iter().enumerate() {
                    if let Some(slot) = by_id.get_mut(&stroke.id) {
                        let Some(edit) = slot.take() else { return };
                        if !edit.fits(stroke) { return; }
                        edits.push((index, edit));
                    }
                }
                if edits.len() == count {
                    self.change(Step::Edit(edits));
                }
            }
            Command::Erase { ids } => {
                let indices: Vec<usize> = (0..self.strokes.len())
                    .filter(|&index| ids.contains(&self.strokes[index].id))
                    .collect();
                if !indices.is_empty() {
                    self.change(Step::Remove(indices));
                }
            }
            Command::Undo => {
                self.finish_current(pen);
                if let Some(step) = self.undo.pop() {
                    let back = self.perform(step);
                    self.redo.push(back);
                }
            }
            Command::Redo => {
                self.finish_current(pen);
                if let Some(step) = self.redo.pop() {
                    let back = self.perform(step);
                    self.undo.push(back);
                }
            }
            Command::Clear => {
                self.current.clear();
                self.layers.clear_pens();
                if !self.strokes.is_empty() {
                    self.change(Step::Remove((0..self.strokes.len()).collect()));
                }
            }
            Command::Hover { at } => {
                let at = at.filter(|_| self.visible);
                let [width, height] = self.screen.unwrap_or_default();
                self.layers.point(at.map(|[x, y]| [x * width, y * height]));
            }
            Command::Visibility { visible } => {
                self.visible = visible;
                if !visible {
                    self.layers.point(None);
                }
                self.paint_all();
            }
            Command::Screen { screen: Some(screen) } => {
                self.screen = Some(screen);
                self.layers.point(None);
                self.paint_all();
            }
            Command::Share { .. } | Command::Screen { screen: None } => {
                self.screen = if let Command::Share { screen, share } = command {
                    self.share = share;
                    Some(screen)
                } else {
                    None
                };
                self.current.clear();
                self.layers.clear_pens();
                self.strokes.clear();
                self.undo.clear();
                self.redo.clear();
                self.layers.point(None);
                self.paint_all();
            }
        }
    }

    /// Performs a step of the history and returns the one that takes it back.
    fn perform(&mut self, step: Step) -> Step {
        match step {
            Step::Edit(mut edits) => {
                for (index, edit) in &mut edits {
                    self.strokes[*index].exchange(edit);
                }
                self.paint_all();
                Step::Edit(edits)
            }
            Step::Insert(strokes) => {
                let indices: Vec<_> = strokes.iter().map(|(index, _)| *index).collect();
                for (index, stroke) in strokes {
                    self.strokes.insert(index, stroke);
                }
                if let Some(screen) = self.painted() {
                    let restored: Vec<_> = indices.iter().map(|&index| self.strokes[index].render(screen)).collect();
                    self.layers.show_finished(|finished| {
                        for (&index, rendered) in indices.iter().zip(restored) {
                            finished.insert(index, rendered);
                        }
                    });
                }
                Step::Remove(indices)
            }
            Step::Remove(indices) => {
                if self.painted().is_some() {
                    self.layers.show_finished(|finished| {
                        for &index in indices.iter().rev() {
                            finished.remove(index);
                        }
                    });
                }
                let mut removed = Vec::with_capacity(indices.len());
                for index in indices.into_iter().rev() {
                    let mut stroke = self.strokes.remove(index);
                    stroke.rendered = None;
                    removed.push((index, stroke));
                }
                removed.reverse();
                Step::Insert(removed)
            }
        }
    }

    /// Performs a step that undo can take back. It drops what was there to redo.
    fn change(&mut self, step: Step) {
        let back = self.perform(step);
        self.undo.push(back);
        self.redo.clear();
    }

    /// One more than the highest number marker there is.
    fn next_number(&self) -> u32 {
        1 + self.strokes.iter().filter_map(|stroke| stroke.number).max().unwrap_or(0)
    }

    fn finish_current(&mut self, pen: u64) {
        let Some((mut stroke, _)) = self.current.remove(&pen) else { return };
        if stroke.draws() {
            if stroke.tool == Tool::Number {
                stroke.number = Some(self.next_number());
            }
            self.add(stroke, Some(pen));
        } else {
            self.layers.clear_current(pen);
        }
    }

    /// Puts a finished stroke on top, as a step of the history.
    fn add(&mut self, mut stroke: Stroke, pen: Option<u64>) {
        if let Some(screen) = self.painted() {
            let rendered = stroke.render(screen);
            self.layers.add(rendered, pen);
        }
        self.strokes.push(stroke);
        self.undo.push(Step::Remove(vec![self.strokes.len() - 1]));
        self.redo.clear();
    }

    /// The size to paint the drawing at, unless the overlay shows none of it.
    fn painted(&self) -> Option<[f32; 2]> {
        // With nothing shared there is no size, and the overlay is hidden.
        self.screen.filter(|_| self.visible)
    }

    fn paint_all(&mut self) {
        let screen = self.painted();
        // Build the new geometry and drop the old one outside the overlay's lock.
        let mut next = match screen {
            Some(screen) => self.strokes.iter_mut().map(|stroke| stroke.render(screen)).collect(),
            None => Vec::new(),
        };
        self.layers.show_finished(|finished| std::mem::swap(finished, &mut next));
        if let Some(screen) = screen {
            for (&pen, (stroke, path)) in &mut self.current {
                path.draw(pen, stroke, screen, 0, &self.layers);
            }
        } else {
            self.layers.clear_pens();
        }
    }
}
