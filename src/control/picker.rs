//! Selecting a region: a dimmed layer over every display, to drag a rectangle on.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rune::{
    AppHandle, Color, Cursor, Cx, DisplayTarget, El, Key, KeyEvent, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Phase, Shadow, Tx,
    col, el, row,
};

use super::style::{self, Weight};
use super::{Page, State, pixels};
use crate::screen;
use crate::source::{self, Area, Rect, Source};

/// Regions can't be smaller than this, in points.
const MIN_SIDE: f32 = 40.0;
/// How close to an edge of the selection a press takes hold of it, in points.
const REACH: f32 = 12.0;
const HANDLE: f32 = 12.0;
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

/// The layers on screen, one for each display, so that they can act together.
type Layers = Arc<Mutex<Vec<OverlayHandle<Picker>>>>;

pub struct Pickers {
    open: Layers,
    app: AppHandle<State>,
}

pub struct Picker {
    runtime: tokio::runtime::Handle,
    index: usize,
    origin: (i32, i32),
    scale: f32,
    /// The size of the display in points.
    size: [f32; 2],
    selection: Option<Selection>,
    drag: Option<(Grab, Selection)>,
    app: AppHandle<State>,
    open: Layers,
}

fn lock(layers: &Layers) -> MutexGuard<'_, Vec<OverlayHandle<Picker>>> {
    layers.lock().expect("no code panics while holding the layers")
}

/// Takes the layers off the screen.
fn close(layers: &Layers) {
    lock(layers).drain(..).for_each(|layer| layer.close());
}

impl Pickers {
    pub fn new(app: AppHandle<State>) -> Self {
        Self { open: Layers::default(), app }
    }

    /// Puts a layer over each of `displays`, with `current` selected on its own. That one gets the
    /// keys, so that they act on the selection; a press on another layer moves them there.
    pub fn open(&self, displays: &[rune::Display], current: Option<Area>, runtime: &tokio::runtime::Handle) {
        close(&self.open);
        let selected = current.and_then(|area| displays.iter().position(|display| origin(display) == area.origin));
        for (index, display) in displays.iter().enumerate() {
            let (scale, size) = measure(display);
            let picker = Picker {
                runtime: runtime.clone(),
                index,
                origin: origin(display),
                scale,
                size,
                selection: current.filter(|_| selected == Some(index)).map(|area| area.points()),
                drag: None,
                app: self.app.clone(),
                open: self.open.clone(),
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
            let layer = self.app.overlay(move || {
                let spec = OverlaySpec::new("Strayink region", (size[0], size[1]), view);
                (spec.options(options).on_key(key), picker)
            });
            layer.show();
            if index == selected.unwrap_or(0) {
                layer.request_keys();
            }
            lock(&self.open).push(layer);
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
    fn cancel(&self) {
        close(&self.open);
        self.app.focus();
    }

    /// Shares the selection, if there is one.
    fn confirm(&self, by_keys: bool) {
        let Some(selection) = self.selection else { return };
        let [x, y, width, height] = selection.map(|points| (points * self.scale).round());
        let rect = Rect { x: x as i32, y: y as i32, width: width as u32, height: height as u32 };
        let (app, origin) = (self.app.clone(), self.origin);
        close(&self.open);
        self.runtime.spawn(async move {
            tokio::time::sleep(HIDE_DELAY).await;
            let capture = tokio::task::spawn_blocking(move || {
                let source = Source::Region(source::display_at(origin)?, rect);
                Some((source, source::preview(source)))
            });
            let Ok(Some((source, preview))) = capture.await else { return app.focus() };
            app.update(move |state, tx| {
                let detail = format!("{} × {}", rect.width, rect.height);
                // From another window, so no input of this one asks for the motion.
                tx.animated();
                state.share(source, "Region".to_owned(), detail, preview.map(pixels), tx);
                // This window is still minimized, so the focus has to wait until it draws. It also
                // doesn't know whether a key confirmed over there.
                if state.page == Page::Session {
                    tx.focus_when_shown("change", by_keys);
                }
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
        for (_, picker) in lock(&self.open).iter().enumerate().filter(|(index, _)| *index != self.index) {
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

fn key(picker: &mut Picker, event: &KeyEvent, tx: &mut Tx) -> bool {
    let shift = event.mods.shift;
    match event.key {
        Key::Escape => picker.cancel(),
        Key::Enter => picker.confirm(tx.by_keys()),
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
    cx.help_look(style::help_look());
    // Lighter while there is nothing selected, to leave more of what there is to choose from.
    let dim = Color::srgb(0x121316).alpha(if picker.selection.is_some() { 0.5 } else { 0.47 });
    let shade = |key: &str, x: f32, y: f32, w: f32, h: f32| {
        el().key(key).pin(Some(x), Some(y), None, None).size(w.max(0.0), h.max(0.0)).fill(dim)
    };
    let root = el()
        .w_full()
        .h_full()
        .key("layer")
        .label(format!("Select region, screen {}", picker.index + 1))
        .hit()
        .cursor(Cursor::Crosshair)
        .on_drag(|picker: &mut Picker, drag, tx: &mut Tx| {
            tx.instant();
            picker.drag(drag.phase, [drag.start_x, drag.start_y], [drag.x, drag.y]);
        });
    let Some([x, y, w, h]) = picker.selection else {
        let hint = style::label("Drag to select", style::CONTROL, style::PAPER).label("Drag to select a region");
        return root
            .child(shade("all", 0.0, 0.0, width, height))
            .child(toolbar(48.0, width, [Some(hint), Some(cancel()), None]));
    };

    let root = root
        .child(shade("top", 0.0, 0.0, width, y))
        .child(shade("bottom", 0.0, y + h, width, height - y - h))
        .child(shade("left", 0.0, y, x, h))
        .child(shade("right", x + w, y, width - x - w, h))
        .child(
            // A dark hairline around the white one, so that it reads over any content.
            el().key("edge")
                .pin(Some(x - 1.0), Some(y - 1.0), None, None)
                .size(w + 2.0, h + 2.0)
                .border(1.0, Color::BLACK),
        )
        .child(
            // Not quite clear, so that it takes the pointer everywhere.
            el().key("selection")
                .pin(Some(x), Some(y), None, None)
                .size(w, h)
                .fill(Color::WHITE.alpha(0.004))
                .border(2.0, Color::WHITE)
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
                .radius(2.0)
                .fill(Color::WHITE)
                .border(1.0, Color::srgb(0x303235))
                .cursor(cursor),
        )
    });
    let root = root.child(readout(picker, [x, y, w, h]));
    // Out of the way while the selection is being dragged.
    if picker.drag.is_some() {
        return root;
    }
    // Under the selection, or over it when there is no room.
    let top = if y + h + 71.0 < height { y + h + 10.0 } else { (y - 65.0).max(5.0) };
    let share = style::button("confirm", "Share region", "Share", None, Weight::Light)
        .help("Enter")
        .on_press(|picker: &mut Picker, tx: &mut Tx| picker.confirm(tx.by_keys()));
    root.child(toolbar(top, width, [None, Some(cancel()), Some(share)]))
}

/// The size of the selection in pixels, inside its top left corner.
fn readout(picker: &Picker, [x, y, width, height]: Selection) -> El {
    let pixels = |points: f32| (points * picker.scale).round() as u32;
    let (width, height) = (pixels(width), pixels(height));
    row()
        .key("size")
        .pin(Some(x + 4.0), Some(y + 4.0), None, None)
        .px(8.0)
        .py(3.0)
        .radius(4.0)
        .fill(style::paint(style::GROUND))
        .label(format!("{width} by {height} pixels"))
        // The app's default features don't reach a layer created while it runs.
        .child(style::label(format!("{width} × {height}"), style::SMALL.features("'tnum' 1"), style::PAPER))
}

fn cancel() -> El {
    style::button("cancel", "Cancel", "Cancel", None, Weight::Plain)
        .help("Esc")
        .on_press(|picker: &mut Picker| picker.cancel())
}

/// The floating bar with what to do, in the middle of the display at `top`.
fn toolbar(top: f32, width: f32, contents: [Option<El>; 3]) -> El {
    let shadow = |y: f32, blur: f32| Shadow { y, blur, color: Color::BLACK.alpha(0.2), ..Shadow::default() };
    let bar = row()
        .key("toolbar")
        .pl(16.0)
        .pr(8.0)
        .py(6.0)
        .gap(14.0)
        .min_h(48.0)
        .items_center()
        .radius(11.0)
        .fill(style::paint(style::SURFACE))
        .border(1.0, Color::WHITE.alpha(0.14))
        .box_shadow(shadow(8.0, 24.0))
        .box_shadow(shadow(1.0, 4.0))
        .hit()
        .cursor(Cursor::Default)
        .label("Region actions")
        .children(contents.into_iter().flatten());
    col().key("place").pin(Some(0.0), Some(top), None, None).w(width).items_center().child(bar)
}
