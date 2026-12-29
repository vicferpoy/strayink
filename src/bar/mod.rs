//! The bar over what is shared: the computer's controls, folded or unfolded, wherever the person
//! puts it. It is its own overlay, which captures leave out, and never takes the keyboard or a click
//! outside what it shows. The line of snapshots comes out of it: while it is out the keys go to a
//! window of its own.

mod keys;
mod layout;
mod motion;
mod view;
mod viewing;

use std::cell::Cell;
use std::num::NonZeroIsize;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rune::raw_window_handle::{RawWindowHandle, Win32WindowHandle};
use rune::{
    App, Display, DisplayTarget, Drag, KeyEvent, KeyPolicy, Live, OverlayHandle, OverlayInput, OverlayLevel,
    OverlayOptions, OverlayPlacement, OverlaySpec, Phase, Tx,
};
use tokio::runtime;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::actions::{Action, Actions};
use crate::screen;
use crate::sharing::{self, BarMode, Status};
use crate::snapshots::viewer::Viewer;
use crate::snapshots::{BAR, Change, Clothesline, Embeds, Host, Snapshots, Stamp};
use crate::source::Source;
use motion::Motion;

// Rune destroys the Wayland data device on hide or OverlayInput::None. Keep
// the source element mounted for on_drag_end, with an empty input region.
#[cfg(target_os = "linux")]
static DRAGGING: std::sync::LazyLock<watch::Sender<bool>> = std::sync::LazyLock::new(|| watch::Sender::new(false));

#[cfg(target_os = "linux")]
pub(crate) fn dragging() -> bool { *DRAGGING.borrow() }

#[cfg(target_os = "linux")]
pub(crate) fn snapshot_drag<S: 'static>(element: rune::El, shot: Arc<crate::snapshots::Snapshot>) -> rune::El {
    element.drag_out(move |_: &S| {
        DRAGGING.send_replace(true);
        Some(crate::snapshots::drag_item(&shot))
    }).on_drag_end(|_: &mut S, _, _| { DRAGGING.send_replace(false); })
}

/// How far the pointer goes before a press becomes a drag.
const DRAG: f32 = 4.0;
/// How far above its place it comes from.
const ARRIVE: f32 = 14.0;
/// How long its overlay stays up after it is sent away, while it leaves.
const LEAVE: Duration = Duration::from_millis(500);
/// How long neither it nor the line has the focus before the person counts as gone elsewhere.
const AWAY: Duration = Duration::from_millis(100);
/// How long the folded bar says by itself that the connection was lost.
const SAID: Duration = Duration::from_secs(4);

/// What kind of thing is shared, for its icon.
#[derive(Clone, Copy, Default)]
enum Kind {
    #[default]
    Screen,
    Window,
    Region,
}

/// Reaches the bar from any thread.
#[derive(Clone, Default)]
pub struct Handle {
    overlay: Arc<OnceLock<OverlayHandle<Bar>>>,
    keys: Arc<OnceLock<OverlayHandle<keys::Keys>>>,
    owner: watch::Sender<Owner>,
}

/// Which of the two shows the line of snapshots. Only one does at a time.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Owner {
    #[default]
    Neither,
    /// The bar, over what is shared.
    Bar,
    /// The control window, under its header.
    Window,
}

impl Handle {
    #[cfg(target_os = "linux")]
    pub fn redraw_surfaces(&self) {
        self.update(|bar, _| {
            if let Some(viewer) = &bar.viewer { viewer.update(|_, _| {}); }
        });
    }

    /// Lets the line of snapshots out of the bar, or takes it back if it is out there.
    pub fn toggle_snapshots(&self) {
        self.owner.send_modify(|owner| {
            *owner = if *owner == Owner::Bar { Owner::Neither } else { Owner::Bar };
        });
    }

    /// The control window shows the line now: what the bar shows of it goes at once.
    pub fn give_to_window(&self) {
        self.owner.send_replace(Owner::Window);
        self.update(|bar, tx| bar.retire(tx));
    }

    /// The control window put its line away.
    pub fn window_done(&self) {
        self.release(Owner::Window);
    }

    pub fn owner(&self) -> watch::Receiver<Owner> {
        self.owner.subscribe()
    }

    fn take_back(&self) {
        self.release(Owner::Bar);
    }

    fn release(&self, from: Owner) {
        self.owner.send_if_modified(|owner| {
            let held = *owner == from;
            if held {
                *owner = Owner::Neither;
            }
            held
        });
    }

    /// Changes what is shown.
    fn update(&self, change: impl FnOnce(&mut Bar, &mut Tx) + Send + 'static) {
        if let Some(overlay) = self.overlay.get() {
            overlay.update(change);
        }
    }
}

/// What the bar shows of the app.
struct Model {
    /// Whether the line of snapshots is wanted out.
    out: bool,
    title: String,
    kind: Kind,
    tablets: usize,
    lost: bool,
    stalled: bool,
    hidden_ink: bool,
    inked: bool,
    outline: bool,
    snapshots: usize,
}

/// The values its elements are moved by, without building them again.
struct Moved {
    origin: Live<[f32; 2]>,
    notice: Live<[f32; 2]>,
    presence: Live<f32>,
    /// What shows the line: two frames that cut it at the edges of the surface, what is in them,
    /// and how solid it all is.
    cut: Live<[f32; 2]>,
    reveal: Live<[f32; 2]>,
    drawer: Live<[f32; 2]>,
    shade: Live<f32>,
    body: Live<[f32; 4]>,
    mark: Live<[f32; 2]>,
    eye: Live<[f32; 4]>,
    fold: Live<[f32; 2]>,
    turn: Live<f32>,
    left: Live<[f32; 2]>,
    middle: Live<[f32; 2]>,
    end: Live<[f32; 2]>,
    rest: Live<f32>,
}

impl Moved {
    fn new() -> Self {
        let at = || Live::new([0.0; 2]);
        let (body, eye) = (Live::new([0.0; 4]), Live::new([0.0; 4]));
        let (presence, turn, rest) = (Live::new(0.0), Live::new(0.0), Live::new(0.0));
        let (shade, cut, reveal, drawer) = (Live::new(0.0), at(), at(), at());
        let (origin, mark, fold, left, middle, end) = (at(), at(), at(), at(), at(), at());
        Self { origin, notice: at(), presence, cut, reveal, drawer, shade, body, mark, eye, fold, turn, left, middle, end, rest }
    }
}

/// A window of the bar that can have the focus.
#[derive(Clone, Copy)]
enum Window {
    Bar,
    Line,
}

/// The state of the bar's overlay.
pub struct Bar {
    run: Arc<dyn Fn(Action) + Send + Sync>,
    handle: Handle,
    line: Clothesline,
    /// Where a snapshot is looked at, and what it was last told.
    viewer: Option<OverlayHandle<Viewer>>,
    sent: Stamp,
    /// How many times the viewer was opened or taken away, to tell apart what was asked before.
    openings: u64,
    /// Where the overlay starts on its display, and its pixels per point.
    inset: [f32; 2],
    scale: f32,
    title: String,
    kind: Kind,
    tablets: usize,
    /// Whether the last device dropped without leaving, and none is back.
    lost: bool,
    /// Whether recording the screen keeps failing.
    stalled: bool,
    /// Until when the folded bar says by itself that the connection was lost.
    said_until: Option<Instant>,
    hidden_ink: bool,
    inked: bool,
    outline: bool,
    snapshots: usize,
    /// The part of the display it moves in, in points.
    room: [f32; 2],
    /// Where the person put its middle, or the screen's middle, and its top. It can be shown
    /// elsewhere to stay inside the screen.
    middle: Option<f32>,
    top: f32,
    /// Where it was when the pointer took it, whether it has been dragged since, and whether the
    /// drag moves where its middle was put.
    from: Option<[f32; 2]>,
    dragged: bool,
    sideways: bool,
    /// Whether it is flush with the top of the screen, which squares its top corners.
    pinned: bool,
    motion: Motion,
    reduced: Cell<bool>,
    /// The time of the last frame of a movement.
    clock: Option<f64>,
    live: Moved,
    /// Set when something moved in that the view doesn't have yet.
    stale: bool,
    /// Which of its window and the line's have the focus, and since when one that had it hasn't.
    focused: [bool; 2],
    leaving: Option<Instant>,
    /// Where its overlay was last put.
    placed: Option<(Option<rune::DisplayId>, [f32; 4])>,
}

impl Bar {
    fn new(
        run: Arc<dyn Fn(Action) + Send + Sync>,
        actions: &Actions,
        snapshots: Snapshots,
        viewer: Option<OverlayHandle<Viewer>>,
        runtime: runtime::Handle,
    ) -> Self {
        let handle = actions.bar.clone();
        let (post, close) = (handle.clone(), handle.clone());
        let host = Host {
            // Stopping capture hides both overlays. Rune cancels a dialog owned by
            // either one on explicit hide, so hand the selected PNG to the main window.
            #[cfg(target_os = "linux")]
            save_in_control: Some({
                let window = actions.window.clone();
                Arc::new(move |shot| {
                    crate::linux::kwin::before_external_window();
                    window.update(move |state, tx| state.save_from_bar(shot, tx));
                })
            }),
            runtime,
            post: Arc::new(move |change: Change| {
                post.update(move |bar, tx| {
                    change(&mut bar.line);
                    tx.animated();
                    bar.moved(tx);
                })
            }),
            close: Arc::new(move || close.take_back()),
        };
        let line = Clothesline::new(snapshots, host, BAR);
        Self {
            run,
            handle,
            line,
            viewer,
            sent: Stamp::default(),
            openings: 0,
            inset: [0.0; 2],
            scale: 1.0,
            title: String::new(),
            kind: Kind::default(),
            tablets: 0,
            lost: false,
            stalled: false,
            said_until: None,
            hidden_ink: false,
            inked: false,
            outline: true,
            snapshots: 0,
            room: [1280.0, 720.0],
            middle: None,
            top: 0.0,
            from: None,
            dragged: false,
            sideways: false,
            pinned: true,
            motion: Motion::default(),
            reduced: Cell::new(false),
            clock: None,
            live: Moved::new(),
            stale: false,
            focused: [false; 2],
            leaving: None,
            placed: None,
        }
    }

    fn run(&self, action: Action) {
        (self.run)(action);
    }

    /// How wide the ink switch, or what takes its place, is once unfolded.
    fn eye_width(&self) -> f32 {
        match (self.tablets > 0, self.lost) {
            (true, _) => layout::EYE,
            (false, true) => layout::LOST,
            (false, false) => layout::NARROW,
        }
    }

    fn place(&self) -> layout::Place {
        let depth = if self.line.out() { self.line.depth() * self.motion.drawer() } else { 0.0 };
        let middle = self.middle.unwrap_or(self.room[0] / 2.0);
        layout::place(self.room, middle, self.top, self.motion.unfolded(), depth)
    }

    /// Moves the elements to where they are now. True if the view has to be built again.
    fn publish(&mut self) -> bool {
        self.line.show_at(self.motion.blend());
        let place = self.place();
        let parts = layout::parts(self.room, place, self.eye_width());
        let presence = self.motion.presence();
        let live = &self.live;
        live.origin.set([place.x, place.y - ARRIVE * (1.0 - presence)]);
        live.notice.set(layout::notice(self.room, place));
        live.presence.set(presence);
        live.body.set([0.0, 0.0, place.width, place.height + place.depth]);
        // One frame cuts the line at the left and the other at the right and the bottom, and what
        // they hold moves back by as much, so that it stays centered in the surface.
        let (narrower, shorter) = (layout::open_width(self.room) - place.width, Clothesline::DEEPEST - place.depth);
        live.cut.set([0.0, place.height]);
        live.reveal.set([-narrower, -shorter]);
        live.drawer.set([narrower / 2.0, shorter]);
        live.shade.set(((self.motion.unfolded() - 0.75) * 4.0).clamp(0.0, 1.0));
        live.mark.set(parts.mark);
        live.eye.set(parts.eye);
        live.fold.set(parts.fold);
        live.turn.set(std::f32::consts::PI * self.motion.unfolded());
        live.left.set(parts.left);
        live.middle.set(parts.middle);
        live.end.set(parts.end);
        live.rest.set(parts.rest);
        let pinned = place.y < 0.5;
        let squared = std::mem::replace(&mut self.pinned, pinned) != pinned;
        self.line.publish_from_bar(self.motion.drawer()) || squared
    }

    /// Takes in a change, and asks for frames while something of the bar is on its way.
    fn animate(&mut self, tx: &mut Tx) {
        if self.reduced.get() {
            self.motion.settle();
            self.line.settle();
            self.put_away();
        }
        self.stale |= self.publish();
        if self.motion.moving() {
            tx.wake_after(Duration::ZERO);
        }
    }

    /// Drops the line once it is all the way back.
    fn put_away(&mut self) {
        #[cfg(target_os = "linux")]
        if dragging() { return }
        if self.line.out() && !self.motion.line() && self.motion.drawer() == 0.0 {
            if *self.handle.owner.borrow() == Owner::Neither {
                self.line.forget();
            }
            self.line.put_away();
            self.stale = true;
        }
    }

    /// One frame of a movement, `now` seconds after the app started. Says whether the view has to
    /// be built again.
    fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.left(tx);
        if let Some(until) = self.said_until {
            match until.checked_duration_since(Instant::now()).filter(|wait| !wait.is_zero()) {
                Some(wait) => tx.wake_after(wait),
                None => (self.said_until, self.stale) = (None, true),
            }
        }
        if !self.motion.moving() {
            self.clock = None;
            return std::mem::take(&mut self.stale);
        }
        let elapsed = self.clock.map_or(1.0 / 120.0, |then| now - then);
        self.clock = Some(now);
        let line = &mut self.line;
        let travel = layout::open_width(self.room) - layout::FOLDED[0];
        let rope_moving = self.motion.line() && line.is_moving();
        if !self.motion.advance(elapsed, travel, rope_moving, || line.step()) {
            self.line.settle();
        }
        self.put_away();
        let rebuild = self.publish() | std::mem::take(&mut self.stale);
        match self.motion.moving() {
            true => tx.wake_after(Duration::ZERO),
            false => self.clock = None,
        }
        rebuild
    }

    fn toggle(&mut self, tx: &mut Tx) {
        self.motion.set_open(!self.motion.open());
        // Folding takes the line back.
        if !self.motion.open() {
            self.line.retract();
            self.handle.take_back();
        }
        self.animate(tx);
    }

    /// The control window took the line: what shows of it here goes at once, and keeps what Undo
    /// would bring back.
    fn retire(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "linux")]
        if dragging() { return }
        if !self.line.out() {
            return;
        }
        self.drop_viewer();
        self.line.retract();
        self.motion.set_line(false);
        self.motion.settle();
        self.line.put_away();
        self.stale = true;
        self.animate(tx);
    }

    fn set_line(&mut self, out: bool, tx: &mut Tx) {
        match out {
            true => self.line.show(layout::open_width(self.room)),
            false => {
                self.drop_viewer();
                self.line.retract();
            }
        }
        self.motion.set_line(out);
        // What it has to draw changes with it.
        self.stale = true;
        self.animate(tx);
    }

    fn key(&mut self, event: &KeyEvent, repeat: bool, tx: &mut Tx) {
        if self.motion.line() {
            match self.line.key::<Bar>(event, repeat, tx) {
                Some(id) => self.open_viewer(id, true, tx),
                None => self.moved(tx),
            }
        }
    }

    /// The bar or the line's window got or lost the focus.
    ///
    /// The bar asks not to be activated, but Windows activates it anyway on a press while the line's
    /// window is in front, so the focus moving between the two is nobody leaving.
    fn focus(&mut self, window: Window, focused: bool, tx: &mut Tx) {
        self.focused[window as usize] = focused;
        if !focused {
            self.leaving = Some(Instant::now());
            tx.wake_after(AWAY);
        }
    }

    /// Gives the keys back to the line after such a press, once the pointer moves with no button
    /// held. Doing it during the press would cancel the click or drag.
    fn hand_back(&mut self) {
        if self.focused[Window::Bar as usize]
            && self.motion.line()
            && self.line.viewing().is_none()
            && !self.line.saving
            && let Some(keys) = self.handle.keys.get()
        {
            keys.request_keys();
        }
    }

    /// Returns the keyboard to the window that had it before the line came out, unless the person
    /// has already put it elsewhere. Windows would leave it on the bar.
    fn give_back(&self, window: NonZeroIsize) {
        if self.focused != [false; 2] {
            rune::bring_window_to_front(RawWindowHandle::Win32(Win32WindowHandle::new(window)));
        }
    }

    /// Takes the line back once the focus has stayed elsewhere, and so has the person, unless they
    /// are choosing where to save or went to the viewer.
    fn left(&mut self, tx: &mut Tx) {
        let Some(since) = self.leaving else { return };
        if let Some(wait) = AWAY.checked_sub(since.elapsed()).filter(|wait| !wait.is_zero()) {
            tx.wake_after(wait);
            return;
        }
        self.leaving = None;
        if self.focused == [false; 2] && !self.line.saving && self.line.viewing().is_none() {
            self.handle.take_back();
        }
    }

    /// Follows the pointer that took the bar by its mark, its grip or a blank part.
    fn drag(&mut self, drag: &mut Drag, tx: &mut Tx) {
        match drag.phase {
            Phase::Down => {
                let place = self.place();
                (self.from, self.dragged) = (Some([place.x, place.y]), false);
                // A bar that had to move to fit the screen shows elsewhere than where it was put,
                // and only a drag to the side puts it somewhere else.
                let put = self.middle.unwrap_or(self.room[0] / 2.0);
                self.sideways = (place.x + place.width / 2.0 - put).abs() < 0.5;
                tx.live_only();
            }
            Phase::Move => {
                let Some([x, y]) = self.from else { return };
                self.dragged |= drag.dx.hypot(drag.dy) >= DRAG;
                if !self.dragged {
                    tx.live_only();
                    return;
                }
                let before = self.place();
                let width = before.width;
                let left = (x + drag.dx).clamp(0.0, (self.room[0] - width).max(0.0));
                self.sideways |= (left - x).abs() >= DRAG;
                if self.sideways {
                    self.middle = Some(left + width / 2.0);
                }
                let height = before.height + before.depth;
                let top = (y + drag.dy).clamp(0.0, (self.room[1] - height).max(0.0));
                self.top = if top < layout::SNAP { 0.0 } else { top };
                // What hangs from it feels the movement.
                if self.motion.line() {
                    let after = self.place();
                    self.line.push(after.x - before.x, after.y - before.y);
                    self.motion.wake();
                    tx.wake_after(Duration::ZERO);
                }
                if !self.publish() {
                    tx.live_only();
                }
            }
            Phase::Up => {
                self.from = None;
                tx.live_only();
            }
        }
    }

    /// Shows what the app is doing now, on a screen of `room`, coming in if it was away.
    fn follow(&mut self, model: Model, room: [f32; 2], tx: &mut Tx) {
        (self.title, self.kind, self.tablets) = (model.title, model.kind, model.tablets);
        if model.lost && !self.lost {
            self.said_until = Some(Instant::now() + SAID);
            tx.wake_after(SAID);
        }
        (self.lost, self.stalled) = (model.lost, model.stalled);
        (self.hidden_ink, self.inked, self.outline, self.snapshots) =
            (model.hidden_ink, model.inked, model.outline, model.snapshots);
        self.room = room;
        self.motion.set_shown(true);
        // Something elsewhere changed it, and what changed still has to move.
        tx.animated();
        self.line.fit_bar(layout::open_width(room), layout::short(room));
        if self.line.changed() {
            self.motion.wake();
        }
        if self.motion.line() != model.out {
            self.set_line(model.out, tx);
        } else {
            self.animate(tx);
        }
        self.sync_viewer(None);
    }

    fn leave(&mut self, tx: &mut Tx) {
        self.from = None;
        self.motion.set_shown(false);
        self.set_line(false, tx);
    }
}

impl Embeds for Bar {
    #[cfg(target_os = "linux")]
    const OVERLAY: bool = true;

    fn line(&self) -> &Clothesline {
        &self.line
    }

    fn line_mut(&mut self) -> &mut Clothesline {
        &mut self.line
    }

    fn open(&mut self, id: u64, keys: bool, tx: &mut Tx) {
        self.open_viewer(id, keys, tx);
    }

    fn moved(&mut self, tx: &mut Tx) {
        // Under the open picture there is nothing to watch move: what changes there while the line
        // is still is put straight at rest.
        if self.line.away.is_some() && !self.motion.moving() {
            self.line.settle();
        } else {
            self.motion.wake();
        }
        self.animate(tx);
        self.sync_viewer(None);
    }
}

/// The window in front, which has the keyboard. Only Windows needs it given back.
#[cfg(not(windows))]
fn in_front() -> Option<NonZeroIsize> { None }

#[cfg(windows)]
fn in_front() -> Option<NonZeroIsize> {
    let windows = xcap::Window::all().ok()?;
    let front = windows.iter().find(|window| window.is_focused().unwrap_or(false))?;
    // Window handles are 32 bits, extended by their sign.
    NonZeroIsize::new(front.id().ok()? as i32 as isize)
}

/// The usable part of a display, in points from its corner. Ask on the UI thread: macOS only
/// answers there.
fn usable(display: &Display) -> [f32; 4] {
    let ((x, y), (width, height)) = display.work_area();
    let scale = display.scale as f32;
    [(x - display.position.0) as f32, (y - display.position.1) as f32, width as f32, height as f32]
        .map(|pixels| pixels / scale)
}

/// Adds the overlay of the bar, which shows up over what is shared once a device has connected.
pub fn install<S>(
    app: &mut App<S>,
    runtime: &runtime::Handle,
    actions: Actions,
    mut tablets: watch::Receiver<usize>,
    snapshots: Snapshots,
) {
    let options = OverlayOptions {
        placement: Some(OverlayPlacement::Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 }),
        level: OverlayLevel::AboveOverlays,
        input: OverlayInput::None,
        keys: KeyPolicy::None,
        exclude_from_capture: screen::HIDE_OVERLAY,
        ..Default::default()
    };
    let mut spec = OverlaySpec::new("Strayink bar", (1280.0, 720.0), view::view).options(options);
    spec.poll = Some(Bar::tick);
    let handle = actions.bar.clone();
    let run = {
        let actions = actions.clone();
        Arc::new(move |action| actions.run(action))
    };
    let viewer = viewing::install(app, handle.clone(), runtime.clone());
    let bar = Bar::new(run, &actions, snapshots.clone(), Some(viewer.clone()), runtime.clone());
    let overlay = app.overlay(spec, bar);
    overlay.set_suspend_during_file_dialog(true);
    handle.overlay.set(overlay.clone()).ok();
    let keys = keys::install(app, handle.clone());
    handle.keys.set(keys.clone()).ok();

    let sharing = actions.sharing.clone();
    let canvas = actions.canvas;
    let mut status = sharing.status();
    let mut on_screen = sharing.on_screen();
    let mut visibility = canvas.visibility();
    let mut inked = canvas.inked();
    let mut taken = snapshots.changes();
    let mut lost = canvas.lost();
    let mut stalled = canvas.stalled().subscribe();
    let mut owner = handle.owner();
    runtime.spawn(async move {
        let mut shown = false;
        // What it was like last time, to see what changed.
        let (mut was_sharing, mut was_hidden, mut was_out) = (false, false, false);
        let mut hide_at = None;
        // What had the keyboard before the line came out.
        let mut before = None;
        loop {
            let now = status.borrow_and_update().clone();
            #[cfg(target_os = "linux")]
            if dragging() {
                keys.release_keys();
                viewer.release_keys();
                overlay.update(|_, _| {});
                viewer.update(|_, _| {});
                let mut drag = DRAGGING.subscribe();
                // A disconnected compositor can lose the source and its callback.
                if tokio::time::timeout(crate::linux::kwin::DRAG_LIMIT, drag.wait_for(|active| !active)).await.is_err() {
                    DRAGGING.send_replace(false);
                }
                // A returning viewer may already have landed while its hide was deferred.
                viewing::put_away(&viewer);
                continue;
            }
            let screen = *on_screen.borrow_and_update();
            let connected = *tablets.borrow_and_update();
            let shared = match now {
                #[cfg(target_os = "linux")]
                Status::Sharing(ref shared) if matches!(shared.source, Source::Window(_)) => None,
                Status::Sharing(shared) => Some(shared),
                Status::Idle | Status::Lost(_) => None,
            };
            let hidden = screen.bar == BarMode::Hidden;
            // Hiding the bar or stopping takes the line with it.
            if (hidden && !was_hidden) || (shared.is_none() && was_sharing) {
                handle.take_back();
            }
            (was_sharing, was_hidden) = (shared.is_some(), hidden);
            let owns = *owner.borrow_and_update();
            let line = owns == Owner::Bar;
            // Asking for the snapshots brings the bar, and so does the first device.
            let asked = line && !was_out;
            if shared.is_some() && screen.bar != BarMode::Shown && (asked || (connected > 0 && !hidden)) {
                sharing.set_bar(BarMode::Shown);
            }
            let wanted = shared.filter(|_| screen.bar == BarMode::Shown || line).and_then(|shared| {
                let displays = sharing.displays();
                let display = sharing::display_of(&displays, shared.area)?;
                let kind = match shared.source {
                    Source::Display(_) => Kind::Screen,
                    Source::Window(_) => Kind::Window,
                    Source::Region(..) => Kind::Region,
                };
                let model = Model {
                    out: line,
                    title: shared.title,
                    kind,
                    tablets: connected,
                    lost: *lost.borrow_and_update() && connected == 0,
                    stalled: *stalled.borrow_and_update(),
                    hidden_ink: !*visibility.borrow_and_update(),
                    inked: *inked.borrow_and_update(),
                    outline: screen.outline,
                    snapshots: snapshots.kept().len(),
                };
                Some((display.clone(), model))
            });
            match wanted {
                Some((display, model)) => {
                    follow(&overlay, &keys, &viewer, display, model);
                    if !shown {
                        overlay.set_input(OverlayInput::Regions);
                        overlay.show();
                    }
                    (shown, hide_at) = (true, None);
                }
                None if shown => {
                    // Clicks go to what is below while it leaves.
                    overlay.set_input(OverlayInput::None);
                    overlay.update(|bar, tx| bar.leave(tx));
                    (shown, hide_at) = (false, Some(Instant::now() + LEAVE));
                }
                None => {}
            }
            if line != was_out {
                match line {
                    true => {
                        before = in_front();
                        keys.show();
                        keys.request_keys();
                    }
                    false => {
                        // The control window has the keyboard already when it takes the line over.
                        if let Some(window) = before.take().filter(|_| owns != Owner::Window) {
                            overlay.update(move |bar, _| bar.give_back(window));
                        }
                        keys.release_keys();
                        keys.hide();
                    }
                }
                was_out = line;
            }
            let changed = tokio::select! {
                changed = owner.changed() => changed,
                changed = status.changed() => changed,
                changed = on_screen.changed() => changed,
                changed = tablets.changed() => changed,
                changed = visibility.changed() => changed,
                changed = inked.changed() => changed,
                changed = taken.changed() => changed,
                changed = lost.changed() => changed,
                changed = stalled.changed() => changed,
                () = tokio::time::sleep_until(hide_at.unwrap_or_else(Instant::now)), if hide_at.is_some() => {
                    overlay.hide();
                    hide_at = None;
                    Ok(())
                }
            };
            if changed.is_err() {
                break;
            }
        }
    });
}

/// Puts the overlay over the usable part of `display` and shows `model` on it.
fn follow(
    overlay: &OverlayHandle<Bar>,
    keys: &OverlayHandle<keys::Keys>,
    viewer: &OverlayHandle<Viewer>,
    display: Display,
    model: Model,
) {
    let (handle, keys, viewer) = (overlay.clone(), keys.clone(), viewer.clone());
    overlay.update(move |bar, tx| {
        let [x, y, width, height] = usable(&display);
        let placed = (display.id.clone(), [x, y, width, height]);
        if bar.placed.as_ref() != Some(&placed) {
            let target = display.id.map_or(DisplayTarget::Primary, DisplayTarget::Id);
            handle.set_display(target.clone());
            handle.set_placement(Some(OverlayPlacement::Rect { x, y, width, height }));
            keys.set_display(target.clone());
            keys.set_placement(Some(keys::at([x, y])));
            // What the viewer had to go back to is not there.
            bar.drop_viewer();
            let scale = display.scale as f32;
            let (across, down) = display.size;
            viewer.set_display(target);
            viewer.set_placement(Some(viewing::over([across as f32 / scale, down as f32 / scale])));
            (bar.inset, bar.scale) = ([x, y], scale);
            bar.placed = Some(placed);
        }
        bar.follow(model, [width, height], tx);
    });
}
