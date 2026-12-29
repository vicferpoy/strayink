//! Selecting a region: a dimmed layer over every display, to drag a rectangle on.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rune::{
    AppHandle, Color, Cursor, Cx, DisplayTarget, El, Key, KeyEvent, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Phase, Shadow, Tx,
    col, el, row,
};

use super::style::{self, Weight};
use super::State;
#[cfg(not(target_os = "linux"))]
use super::{Page, pixels};
use crate::screen;
use crate::source::{Area, Rect};
#[cfg(not(target_os = "linux"))]
use crate::source::{self, Source};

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

#[derive(Clone, Copy)]
struct Gesture {
    grab: Grab,
    held: Selection,
    moved: bool,
}

/// The layers on screen, one for each display, so that they can act together.
type Layers = Arc<Mutex<Vec<OverlayHandle<Picker>>>>;

pub struct Pickers {
    open: Layers,
    app: AppHandle<State>,
}

#[cfg(target_os = "linux")]
pub(crate) struct RegionRequest {
    pub logical: (i32, i32),
    pub shown: tokio::sync::oneshot::Sender<bool>,
    pub reply: tokio::sync::oneshot::Sender<Rect>,
}

pub struct Picker {
    #[cfg(target_os = "linux")]
    logical: [f32; 2],
    runtime: tokio::runtime::Handle,
    index: usize,
    #[cfg(not(target_os = "linux"))]
    origin: (i32, i32),
    #[cfg(target_os = "linux")]
    reply: Mutex<Option<tokio::sync::oneshot::Sender<Rect>>>,
    scale: f32,
    /// The size of the display in points.
    size: [f32; 2],
    selection: Option<Selection>,
    /// Also saved on other displays when a new drag hides their selection.
    before_drag: Option<Selection>,
    drag: Option<Gesture>,
    #[cfg(not(target_os = "linux"))]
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
    #[cfg(target_os = "linux")]
    pub fn dismiss(&self) { close(&self.open) }

    pub fn new(app: AppHandle<State>) -> Self {
        Self { open: Layers::default(), app }
    }

    /// Puts a layer over each of `displays`, with `current` selected on its own. That one gets the
    /// keys, so that they act on the selection; a press on another layer moves them there.
    pub fn open(&self, displays: &[rune::Display], current: Option<Area>, runtime: &tokio::runtime::Handle,
        #[cfg(target_os = "linux")] request: RegionRequest,
    ) {
        #[cfg(target_os = "linux")]
        let (mut reply, mut shown) = (Some(request.reply), Some(request.shown));
        close(&self.open);
        let selected = current.and_then(|area| displays.iter().position(|display| origin(display) == area.origin));
        for (index, display) in displays.iter().enumerate() {
            let (scale, size) = measure(display);
            let picker = Picker {
                runtime: runtime.clone(),
                index,
                #[cfg(not(target_os = "linux"))]
                origin: origin(display),
                #[cfg(target_os = "linux")]
                reply: Mutex::new(reply.take()),
                #[cfg(target_os = "linux")]
                logical: [request.logical.0 as f32, request.logical.1 as f32],
                scale,
                size,
                selection: current.filter(|_| selected == Some(index)).map(|area| area.points()),
                before_drag: None,
                drag: None,
                #[cfg(not(target_os = "linux"))]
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
            #[cfg(target_os = "linux")]
            if let Some(shown) = shown.take() {
                layer.after_presented(move |_, outcome, _| { let _ = shown.send(outcome.is_presented()); });
            }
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

#[cfg(target_os = "linux")]
fn region_pixels([x, y, w, h]: Selection, [width, height]: [f32; 2], scale: f32) -> Selection {
    // Round the endpoints, not the length independently of the origin.
    let [left, top, right, bottom] = [x, y, (x + w).min(width), (y + h).min(height)].map(|p| (p * scale).round());
    [left, top, right - left, bottom - top]
}

// Wayland can clamp the pointer to the last logical point. Only snap an edge
// dragged out to that point. Keyboard adjustments still move one physical pixel.
#[cfg(target_os = "linux")]
fn edge_delta(grab: Grab, held: Selection, start: [f32; 2], at: [f32; 2], logical: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let sides = match grab {
        Grab::New => [1, 1],
        Grab::Resize(x, y) => [x, y],
        Grab::Move => [0, 0],
    };
    std::array::from_fn(|i| {
        let delta = at[i] - start[i];
        let last = logical[i] - 1.0;
        if sides[i] == 1 && delta > 0.0 && at[i] >= last && held[i] + held[i + 2] + delta >= last {
            size[i] - held[i] - held[i + 2]
        } else {
            delta
        }
    })
}

impl Picker {
    fn cancel(&self) {
        #[cfg(target_os = "linux")]
        self.reply.lock().unwrap().take();
        close(&self.open);
        #[cfg(not(target_os = "linux"))]
        self.app.focus();
    }

    /// Shares the selection, if there is one.
    fn confirm(&self, by_keys: bool) {
        let Some(selection) = self.selection.filter(valid) else { return };
        #[cfg(not(target_os = "linux"))]
        let [x, y, width, height] = selection.map(|points| (points * self.scale).round());
        #[cfg(target_os = "linux")]
        let [x, y, width, height] = region_pixels(selection, self.size, self.scale);
        let rect = Rect { x: x as i32, y: y as i32, width: width as u32, height: height as u32 };
        #[cfg(not(target_os = "linux"))]
        let (app, origin) = (self.app.clone(), self.origin);
        #[cfg(target_os = "linux")]
        let reply = self.reply.lock().unwrap().take();
        close(&self.open);
        self.runtime.spawn(async move {
            tokio::time::sleep(HIDE_DELAY).await;
            #[cfg(target_os = "linux")]
            {
                let _ = by_keys;
                if let Some(done) = reply { let _ = done.send(rect); }
            }
            #[cfg(not(target_os = "linux"))]
            {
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
            }
        });
    }

    fn drag(&mut self, event: &rune::Drag) {
        let start = [event.start_x, event.start_y];
        let at = [event.x, event.y];
        if event.phase == Phase::Down {
            let grab = self.selection.map_or(Grab::New, |selection| grab_at(selection, start));
            let held = match (grab, self.selection) {
                (Grab::New, _) | (_, None) => [start[0], start[1], 0.0, 0.0],
                (_, Some(selection)) => selection,
            };
            self.drag = Some(Gesture { grab, held, moved: false });
        }
        let Some(Gesture { grab, held, moved }) = self.drag else { return };
        if event.cancelled() {
            self.drag = None;
            if moved { self.selection = self.before_drag.take() }
            self.other_displays(|layer| {
                // Escape returns the keys to the selection. A focus loss must not take them back.
                let keys = event.escaped().then(|| layer.clone());
                layer.update_if(move |picker, _| {
                    if moved { picker.selection = picker.before_drag.take() }
                    if picker.selection.is_none() { return false }
                    if let Some(layer) = keys { layer.request_keys() }
                    moved
                });
            });
            return;
        }
        #[cfg(not(target_os = "linux"))]
        let delta = [at[0] - start[0], at[1] - start[1]];
        #[cfg(target_os = "linux")]
        let delta = edge_delta(grab, held, start, at, self.logical, self.size);
        // A click keeps the selection. A drag back to the start still updates it.
        if moved || delta != [0.0, 0.0] {
            if !moved {
                self.before_drag = self.selection;
                self.clear_others();
                self.drag = Some(Gesture { grab, held, moved: true });
            }
            self.selection = Some(dragged(grab, held, delta, self.size));
        }
        if event.phase == Phase::Up {
            self.drag = None;
            self.selection = self.selection.filter(valid);
        }
    }

    fn other_displays(&self, update: impl Fn(&OverlayHandle<Picker>)) {
        for (index, layer) in lock(&self.open).iter().enumerate() {
            if index != self.index { update(layer) }
        }
    }

    /// There is only one selection among all displays.
    fn clear_others(&self) {
        self.other_displays(|layer| {
            layer.update_if(|picker, _| {
                picker.before_drag = picker.selection.take();
                picker.before_drag.is_some()
            });
        });
    }

    /// Arrow keys move the selection, or resize it with Shift.
    fn nudge(&mut self, dx: f32, dy: f32, resize: bool) {
        if self.drag.is_some() { return }
        let step = 1.0 / self.scale;
        let [width, height] = self.size;
        let selection = self.selection.unwrap_or([width / 4.0, height / 4.0, width / 2.0, height / 2.0]);
        let grab = if resize { Grab::Resize(1, 1) } else { Grab::Move };
        let [x, y, w, h] = dragged(grab, selection, [dx * step, dy * step], self.size);
        self.selection = Some([x, y, w.max(MIN_SIDE), h.max(MIN_SIDE)]);
        self.clear_others();
    }
}

fn valid([.., width, height]: &Selection) -> bool {
    *width >= MIN_SIDE && *height >= MIN_SIDE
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
            picker.drag(drag);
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
    #[cfg(not(target_os = "linux"))]
    let [width, height] = [width, height].map(|points| (points * picker.scale).round() as u32);
    #[cfg(target_os = "linux")]
    let [_, _, width, height] = region_pixels([x, y, width, height], picker.size, picker.scale).map(|p| p as u32);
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

#[cfg(all(test, target_os = "linux"))]
#[test]
fn fractional_region_stays_inside_the_granted_display() {
    assert_eq!(region_pixels([101., 101., 1179., 619.], [1280., 720.], 1.5), [152., 152., 1768., 928.]);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn fractional_drag_reaches_the_last_pixel_without_snapping_keyboard_steps() {
    let scale = 1366.0 / 1093.0;
    let size = [1366.0 / scale, 768.0 / scale];
    let logical = [1093.0, 614.0];
    let start = [584., 256.];
    let held = [584., 256., 0., 0.];
    let drag = |at| dragged(Grab::New, held, edge_delta(Grab::New, held, start, at, logical, size), size);
    let edge = drag([1092., 613.]);
    assert_eq!(region_pixels(edge, size, scale), [730., 320., 636., 448.]);
    assert_eq!(region_pixels(drag([1091., 612.]), size, scale), [730., 320., 634., 445.]);
    // Grabbing a resize handle off center must not pull the edge across the gap.
    let offset = edge_delta(Grab::Resize(1, 1), [584., 256., 500., 350.], [1090., 612.], [1092., 613.], logical, size);
    assert_eq!(offset, [2., 1.]);
    let smaller = dragged(Grab::Resize(1, 1), edge, [-1.0 / scale; 2], size);
    assert_eq!(region_pixels(smaller, size, scale), [730., 320., 635., 447.]);
}
