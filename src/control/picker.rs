//! Selecting a region: a dimmed layer over every display, to drag a rectangle on.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rune::{
    AppHandle, Color, Cursor, Cx, DisplayTarget, El, Key, KeyEvent, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Phase, Tx, col, el,
    row, text,
};

use super::style::{self, STRONG, TEXT, Weight};
use super::{State, pixels};
use crate::screen;
use crate::source::{self, Area, Rect, Source};

/// Regions can't be smaller than this, in points.
const MIN_SIDE: f32 = 40.0;
/// How close to an edge of the selection a press takes hold of it, in points.
const REACH: f32 = 12.0;
const HANDLE: f32 = 10.0;
const TOOLBAR: [f32; 2] = [290.0, 48.0];
/// How long the dimmed layers take to leave the screen before it is captured.
const HIDE_DELAY: Duration = Duration::from_millis(200);

/// A rectangle in points of a display, as `[x, y, width, height]`.
type Selection = [f32; 4];

/// What a press on the layer takes hold of.
#[derive(Clone, Copy)]
enum Grab {
    /// A new selection from where it was pressed.
    New,
    Move,
    /// The edges that follow the pointer: -1 for left or top, 1 for right or bottom.
    Resize(i8, i8),
}

#[derive(Clone)]
pub struct Pickers {
    all: Arc<OnceLock<Vec<OverlayHandle<Picker>>>>,
    /// Where each picker's display starts on the desktop.
    origins: Vec<(i32, i32)>,
}

pub struct Picker {
    index: usize,
    origin: (i32, i32),
    scale: f32,
    /// The size of the display in points.
    size: [f32; 2],
    selection: Option<Selection>,
    drag: Option<(Grab, Selection)>,
    app: AppHandle<State>,
    all: Arc<OnceLock<Vec<OverlayHandle<Picker>>>>,
}

impl Pickers {
    /// Adds a hidden picker for each of `displays` to `app`.
    pub fn new(app: &mut rune::App<State>, displays: &[rune::Display], handle: AppHandle<State>) -> Self {
        let all = Arc::new(OnceLock::new());
        let mut origins = Vec::new();
        let pickers = displays
            .iter()
            .enumerate()
            .map(|(index, display)| {
                let origin = origin(display);
                origins.push(origin);
                let (scale, size) = measure(display);
                let picker = Picker {
                    index,
                    origin,
                    scale,
                    size,
                    selection: None,
                    drag: None,
                    app: handle.clone(),
                    all: all.clone(),
                };
                let options = OverlayOptions {
                    display: display.id.clone().map_or(DisplayTarget::Primary, DisplayTarget::Id),
                    placement: Some(OverlayPlacement::FullScreen),
                    level: OverlayLevel::AboveOverlays,
                    input: OverlayInput::All,
                    keys: KeyPolicy::OnDemand,
                    exclude_from_capture: screen::HIDE_OVERLAY,
                    ..Default::default()
                };
                let name = format!("Inkpane region {}", index + 1).leak();
                let spec = OverlaySpec::new(name, (size[0], size[1]), view).options(options).on_key(key);
                app.overlay(spec, picker)
            })
            .collect();
        all.set(pickers).ok();
        Self { all, origins }
    }

    /// Shows every picker, with `current` selected on its display. That one gets the keys, so that
    /// they act on the selection; a press on another picker moves them there.
    pub fn open(&self, current: Option<Area>) {
        let selected = current.and_then(|area| self.origins.iter().position(|origin| *origin == area.origin));
        for (index, picker) in self.all.get().into_iter().flatten().enumerate() {
            let selection = current.filter(|_| selected == Some(index)).map(|area| area.points());
            picker.update(move |picker, _| {
                picker.selection = selection;
                picker.drag = None;
            });
            picker.show();
        }
        if let Some(picker) = self.all.get().and_then(|all| all.get(selected.unwrap_or(0))) {
            picker.request_keys();
        }
    }

    /// Keeps up with displays that changed resolution or scale.
    pub fn set_displays(&self, displays: &[rune::Display]) {
        for (picker, at) in self.all.get().into_iter().flatten().zip(&self.origins) {
            if let Some(display) = displays.iter().find(|display| origin(display) == *at) {
                let (scale, size) = measure(display);
                picker.update(move |picker, _| (picker.scale, picker.size) = (scale, size));
            }
        }
    }
}

/// Where a display starts on the desktop, as `source::Area` has it.
fn origin(display: &rune::Display) -> (i32, i32) {
    let [x, y, ..] = display.native_bounds();
    (x as i32, y as i32)
}

/// A display's scale and its size in points.
fn measure(display: &rune::Display) -> (f32, [f32; 2]) {
    let scale = display.scale as f32;
    (scale, [display.size.0, display.size.1].map(|side| side as f32 / scale))
}

impl Picker {
    fn hide_all(&self) {
        for picker in self.all.get().into_iter().flatten() {
            picker.hide();
        }
    }

    fn cancel(&self) {
        self.hide_all();
        self.app.focus();
    }

    /// Shares the selection, if there is one.
    fn confirm(&self) {
        let Some(selection) = self.selection else { return };
        let [x, y, width, height] = selection.map(|points| (points * self.scale).round());
        let rect = Rect { x: x as i32, y: y as i32, width: width as u32, height: height as u32 };
        let (app, origin) = (self.app.clone(), self.origin);
        self.hide_all();
        std::thread::spawn(move || {
            std::thread::sleep(HIDE_DELAY);
            let Some(display) = source::display_at(origin) else { return app.focus() };
            let source = Source::Region(display, rect);
            let preview = source::preview(source);
            app.update(move |state, _| {
                let detail = format!("{} × {}", rect.width, rect.height);
                state.share(source, "Screen region".to_owned(), detail, preview.map(pixels));
            });
            app.focus();
        });
    }

    fn drag(&mut self, phase: Phase, start: [f32; 2], at: [f32; 2]) {
        if phase == Phase::Down {
            let grab = self.selection.map_or(Grab::New, |selection| grab_at(selection, start));
            let held = match (grab, self.selection) {
                (Grab::New, _) | (_, None) => [start[0], start[1], 0.0, 0.0],
                (_, Some(selection)) => selection,
            };
            self.drag = Some((grab, held));
        }
        let Some((grab, held)) = self.drag else { return };
        let delta = [at[0] - start[0], at[1] - start[1]];
        // A press that hasn't moved yet keeps the selection as it is.
        if delta != [0.0, 0.0] {
            self.selection = Some(dragged(grab, held, delta, self.size));
            self.clear_others();
        }
        if phase == Phase::Up {
            self.drag = None;
            self.selection = self.selection.filter(|[.., width, height]| *width >= MIN_SIDE && *height >= MIN_SIDE);
        }
    }

    /// There is only one selection among all displays.
    fn clear_others(&self) {
        let others = self.all.get().into_iter().flatten().enumerate();
        for (_, picker) in others.filter(|(index, _)| *index != self.index) {
            picker.update_if(|picker, _| picker.selection.take().is_some());
        }
    }

    /// Arrow keys move the selection, or resize it with Shift.
    fn nudge(&mut self, dx: f32, dy: f32, resize: bool) {
        let step = 1.0 / self.scale;
        let [width, height] = self.size;
        let selection = self.selection.unwrap_or([width / 4.0, height / 4.0, width / 2.0, height / 2.0]);
        let grab = if resize { Grab::Resize(1, 1) } else { Grab::Move };
        let [x, y, w, h] = dragged(grab, selection, [dx * step, dy * step], self.size);
        self.selection = Some([x, y, w.max(MIN_SIDE), h.max(MIN_SIDE)]);
        self.clear_others();
    }
}

fn grab_at([x, y, width, height]: Selection, [px, py]: [f32; 2]) -> Grab {
    let inside = px >= x - REACH && px <= x + width + REACH && py >= y - REACH && py <= y + height + REACH;
    if !inside {
        return Grab::New;
    }
    let edge = |at: f32, low: f32, high: f32| {
        let (to_low, to_high) = ((at - low).abs(), (at - high).abs());
        match to_low.min(to_high) <= REACH {
            true if to_low < to_high => -1,
            true => 1,
            false => 0,
        }
    };
    match (edge(px, x, x + width), edge(py, y, y + height)) {
        (0, 0) => Grab::Move,
        (horizontal, vertical) => Grab::Resize(horizontal, vertical),
    }
}

/// The selection `held` when the drag started, after moving `delta`, kept inside the display.
fn dragged(grab: Grab, held: Selection, delta: [f32; 2], size: [f32; 2]) -> Selection {
    let [x, y, width, height] = held;
    if let Grab::Move = grab {
        let x = (x + delta[0]).clamp(0.0, (size[0] - width).max(0.0));
        let y = (y + delta[1]).clamp(0.0, (size[1] - height).max(0.0));
        return [x, y, width, height];
    }
    let (horizontal, vertical) = match grab {
        Grab::Resize(horizontal, vertical) => (horizontal, vertical),
        _ => (1, 1),
    };
    let axis = |from: f32, length: f32, side: i8, delta: f32, limit: f32| {
        let (mut low, mut high) = (from, from + length);
        match side {
            -1 => low += delta,
            1 => high += delta,
            _ => {}
        }
        let (low, high) = (low.min(high).max(0.0), low.max(high).min(limit));
        (low, (high - low).max(0.0))
    };
    let (x, width) = axis(x, width, horizontal, delta[0], size[0]);
    let (y, height) = axis(y, height, vertical, delta[1], size[1]);
    [x, y, width, height]
}

fn key(picker: &mut Picker, event: &KeyEvent, _: &mut Tx) -> bool {
    let shift = event.mods.shift;
    match event.key {
        Key::Escape => picker.cancel(),
        Key::Enter => picker.confirm(),
        Key::Left => picker.nudge(-1.0, 0.0, shift),
        Key::Right => picker.nudge(1.0, 0.0, shift),
        Key::Up => picker.nudge(0.0, -1.0, shift),
        Key::Down => picker.nudge(0.0, 1.0, shift),
        _ => return false,
    }
    true
}

fn view(picker: &Picker, cx: &mut Cx<Picker>) -> El {
    let (width, height) = cx.window_size();
    let dim = Color::srgb(0x05060a).alpha(0.55);
    let shade = |key: &str, x: f32, y: f32, w: f32, h: f32| {
        el().key(key).pin(Some(x), Some(y), None, None).size(w.max(0.0), h.max(0.0)).fill(dim)
    };
    let root = el()
        .w_full()
        .h_full()
        .key("layer")
        .hit()
        .cursor(Cursor::Crosshair)
        .on_drag(|picker: &mut Picker, drag, tx: &mut Tx| {
            tx.instant();
            picker.drag(drag.phase, [drag.start_x, drag.start_y], [drag.x, drag.y]);
        });
    let Some([x, y, w, h]) = picker.selection else {
        return root.child(shade("all", 0.0, 0.0, width, height)).child(hint(width, height));
    };

    let accent = Color::srgb(STRONG);
    let root = root
        .child(shade("top", 0.0, 0.0, width, y))
        .child(shade("bottom", 0.0, y + h, width, height - y - h))
        .child(shade("left", 0.0, y, x, h))
        .child(shade("right", x + w, y, width - x - w, h))
        .child(
            // Not quite clear, so that it takes the pointer everywhere.
            el().key("selection")
                .pin(Some(x), Some(y), None, None)
                .size(w, h)
                .fill(Color::WHITE.alpha(0.004))
                .border(1.5, accent)
                .cursor(Cursor::Move),
        );
    let handles = [
        (0.0, 0.0, Cursor::ResizeNwse),
        (0.5, 0.0, Cursor::ResizeNs),
        (1.0, 0.0, Cursor::ResizeNesw),
        (1.0, 0.5, Cursor::ResizeEw),
        (1.0, 1.0, Cursor::ResizeNwse),
        (0.5, 1.0, Cursor::ResizeNs),
        (0.0, 1.0, Cursor::ResizeNesw),
        (0.0, 0.5, Cursor::ResizeEw),
    ];
    let root = handles.into_iter().enumerate().fold(root, |root, (index, (along, down, cursor))| {
        let (cx, cy) = (x + w * along, y + h * down);
        root.child(
            el().key(format!("handle-{index}"))
                .pin(Some(cx - HANDLE / 2.0), Some(cy - HANDLE / 2.0), None, None)
                .size(HANDLE, HANDLE)
                .radius(3.0)
                .fill(Color::WHITE)
                .border(1.5, accent)
                .cursor(cursor),
        )
    });
    root.child(readout(picker, [x, y, w, h])).child(toolbar([x, y, w, h], width, height))
}

/// What to do, while nothing is selected.
fn hint(width: f32, height: f32) -> El {
    col()
        .key("hint")
        .pin(Some(0.0), Some(height * 0.16), None, None)
        .w(width)
        .items_center()
        .child(
            row()
                .gap(14.0)
                .pl(18.0)
                .pr(8.0)
                .h(52.0)
                .items_center()
                .radius(14.0)
                .fill(Color::srgb(style::SURFACE))
                .border(1.0, style::wash(0.12))
                .shadow(10.0, 32.0, Color::BLACK.alpha(0.45))
                .hit()
                .cursor(Cursor::Default)
                .child(text("Drag to select a region").font(style::HEADING).color(Color::srgb(TEXT)))
                .child(
                    style::button("cancel", "Cancel  Esc", None, Weight::Secondary)
                        .on_press(|picker: &mut Picker| picker.cancel()),
                ),
        )
}

/// The size of the selection in pixels, above its top left corner.
fn readout(picker: &Picker, [x, y, width, height]: Selection) -> El {
    let pixels = |points: f32| (points * picker.scale).round() as u32;
    let size = format!("{} × {}", pixels(width), pixels(height));
    // Inside the selection when there is no room above it.
    let top = if y >= 36.0 { y - 32.0 } else { y + 10.0 };
    let left = if y >= 36.0 { x } else { x + 10.0 };
    row()
        .key("size")
        .pin(Some(left), Some(top), None, None)
        .h(24.0)
        .px(9.0)
        .items_center()
        .radius(7.0)
        .fill(Color::srgb(style::SURFACE))
        .border(1.0, style::wash(0.12))
        .child(text(size).font(style::LABEL.features("tnum")).color(Color::srgb(TEXT)))
}

/// Confirm or cancel, under the selection, or wherever there is room.
fn toolbar([x, y, width, height]: Selection, screen_width: f32, screen_height: f32) -> El {
    let [bar_width, bar_height] = TOOLBAR;
    let left = (x + width - bar_width).clamp(8.0, (screen_width - bar_width - 8.0).max(8.0));
    let below = y + height + 12.0;
    let above = y - bar_height - 12.0;
    let top = if below + bar_height <= screen_height - 8.0 {
        below
    } else if above >= 8.0 {
        above
    } else {
        y + height - bar_height - 12.0
    };
    row()
        .key("toolbar")
        .pin(Some(left), Some(top), None, None)
        .size(bar_width, bar_height)
        .gap(6.0)
        .items_center()
        .justify_center()
        .radius(14.0)
        .fill(Color::srgb(style::SURFACE))
        .border(1.0, style::wash(0.12))
        .shadow(10.0, 32.0, Color::BLACK.alpha(0.45))
        .hit()
        .cursor(Cursor::Default)
        .label("Selection")
        .child(
            style::button("cancel", "Cancel  Esc", None, Weight::Quiet)
                .on_press(|picker: &mut Picker| picker.cancel()),
        )
        .child(
            style::button("confirm", "Share region  ↵", Some(&style::CHECK), Weight::Primary)
                .on_press(|picker: &mut Picker| picker.confirm()),
        )
}
