//! The line of snapshots in the control window: it comes out of the header, the page moves down to
//! make room, and a photo grows inside the window. It is the clothesline and the viewer the bar has,
//! hosted here. `drawer` moves it.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use rune::{AppHandle, Cx, El, Key, KeyEvent, Live, Mods, Transition, Tx, el, row};

use super::drawer::{self, Depth, Moves};
use super::style;
use super::{HEADER, State};
use crate::bar::Owner;
use crate::snapshots::viewer::{self, Event, Shows, Viewer};
use crate::snapshots::{Change, Clothesline, Embeds, Host, Snapshots, Stamp, WINDOW};

/// The key of what has the keyboard while it is on the line.
const FOCUS: &str = "line";
/// The key of the button in the header.
pub const OPENER: &str = "snapshots";

/// What leaves a photo one level, as the key does.
fn escape() -> KeyEvent {
    KeyEvent { key: Key::Escape, mods: Mods::default() }
}

pub struct Shelf {
    pub line: Clothesline,
    viewer: Viewer,
    depth: Depth,
    /// What moves with the depth.
    pub moves: Moves,
    /// The time of the last frame of a movement.
    clock: Option<f64>,
    /// What the viewer was last told.
    sent: Stamp,
    /// The width of the window, as last laid out.
    width: Cell<f32>,
    /// Set when something changed that the view doesn't have yet.
    stale: Cell<bool>,
    /// Where the keyboard goes once the photo is back, and whether to show it there.
    focus_after: Option<(&'static str, bool)>,
    /// How solid what the header keeps for the line is, and whether it can be used.
    extras: Live<f32>,
    usable: bool,
}

impl Shelf {
    pub fn new(handle: AppHandle<State>, snapshots: Snapshots, runtime: &tokio::runtime::Handle) -> Self {
        let (post, close, tell) = (handle.clone(), handle.clone(), handle);
        let host = Host {
            #[cfg(target_os = "linux")]
            save_in_control: None,
            runtime: runtime.clone(),
            post: Arc::new(move |change: Change| {
                post.update(move |state, tx| {
                    change(&mut state.shelf.line);
                    tx.animated();
                    state.moved(tx);
                })
            }),
            close: Arc::new(move || close.update(|state, tx| state.close_line(tx))),
        };
        Self {
            line: Clothesline::new(snapshots, host, WINDOW),
            viewer: Viewer::new(runtime.clone(), move |event| tell.update(move |state, tx| state.heard(event, tx))),
            depth: Depth::default(),
            moves: Moves::default(),
            clock: None,
            sent: Stamp::default(),
            width: Cell::new(super::SIZE.0),
            stale: Cell::new(false),
            focus_after: None,
            extras: Live::new(0.0),
            usable: false,
        }
    }

    /// Whether the line is out, or on its way there.
    pub fn open(&self) -> bool {
        self.depth.open()
    }

    /// Whether a photo is over the window.
    pub fn viewing(&self) -> bool {
        self.viewer.shown()
    }

    /// Where the page goes: builds `moves` for this view.
    pub fn begin(&self, width: f32) {
        self.stale.set(false);
        self.width.set(width);
        self.moves.begin(self.depth.laid(), self.depth.shown());
    }

    fn extras_at(&self) -> f32 {
        let out = drawer::smooth((drawer::portion(self.depth.shown()) - 0.35) / 0.55);
        out * (1.0 - self.viewer.darkness())
    }

    /// The line itself, behind the page. `empty` is what it says while nothing hangs from it.
    pub fn view(&self, empty: &'static str, cx: &mut Cx<State>) -> Option<El> {
        // Opening starts the drawer before the line gets its first view.
        if !self.line.out() {
            self.line.set_reduced(cx.is_reduced_motion());
        }
        self.line.out().then(|| {
            let line = el()
                .key(FOCUS)
                .focusable(true)
                .no_focus_ring()
                .size(self.width.get(), WINDOW.depth[1])
                .child(self.line.view::<State>(empty, cx));
            // Nothing of it is used while a photo is over it.
            let line = if self.viewing() { line.inert() } else { line };
            el().key("shelf").absolute(0.0, 0.0).mount_whole().transition(Transition::none()).child(line)
        })
    }

    /// What the header keeps for the line while it is out, at the left of the button that opens it.
    pub fn extras(&self) -> Option<El> {
        if !self.line.out() {
            return None;
        }
        let kept = crate::snapshots::kept(&self.line).filter(|_| !self.line.shots.is_empty());
        let actions = crate::snapshots::actions::<State>(&self.line);
        if kept.is_none() && actions.is_empty() {
            return None;
        }
        let rule = el().key("rule").w(1.0).h(18.0).ml(2.0).mr(6.0).fill(style::paint(style::RULE));
        let extras = row()
            .key("extras")
            .gap(8.0)
            .items_center()
            .live_opacity(&self.extras)
            .transition(Transition::none())
            .children(kept)
            .children(actions)
            .child(rule);
        Some(if self.usable && !self.viewing() { extras } else { extras.inert() })
    }

    /// The photo, over everything under the header.
    pub fn photo(&self, [width, height]: [f32; 2], cx: &mut Cx<State>) -> Option<El> {
        self.viewing().then(|| {
            el().key("photo")
                .absolute(0.0, HEADER)
                .size(width, height)
                .mount_whole()
                .transition(Transition::none())
                .child(viewer::view(&self.viewer, [width, height], cx))
        })
    }
}

impl Embeds for State {
    fn line(&self) -> &Clothesline {
        &self.shelf.line
    }

    fn line_mut(&mut self) -> &mut Clothesline {
        &mut self.shelf.line
    }

    fn open(&mut self, id: u64, keys: bool, tx: &mut Tx) {
        let shelf = &mut self.shelf;
        if !shelf.depth.open() || shelf.line.viewing().is_some() {
            return;
        }
        shelf.line.view_picture(id);
        let Some(scene) = shelf.line.scene() else { return };
        shelf.sent = shelf.line.stamp();
        shelf.viewer.set_reduced(shelf.line.reduced());
        shelf.viewer.show(scene, keys);
        shelf.viewer.start(tx);
        // The paper goes in the same frame as the copy over it shows.
        shelf.line.take_paper();
        self.moved(tx);
    }

    fn moved(&mut self, tx: &mut Tx) {
        let shelf = &mut self.shelf;
        if !shelf.line.out() {
            return;
        }
        // Under the open picture there is nothing to watch move.
        if shelf.line.away.is_some() && !shelf.depth.moving() {
            shelf.line.settle();
        } else {
            shelf.depth.wake();
        }
        self.animate(tx);
    }
}

impl Shows for State {
    fn viewer(&mut self) -> &mut Viewer {
        &mut self.shelf.viewer
    }
}

impl State {
    /// The button in the header: it lets the line out here, or takes it back.
    pub(super) fn toggle_line(&mut self, tx: &mut Tx) {
        // With a photo out, it goes back one level.
        if self.shelf.viewing() {
            self.shelf.viewer.key::<State>(&escape(), tx);
        } else if self.shelf.open() {
            self.close_line(tx);
        } else {
            self.open_line(tx);
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn save_from_bar(&mut self, shot: Arc<crate::snapshots::Snapshot>, tx: &mut Tx) {
        let id = shot.id;
        let handle = self.handle.clone();
        self.handle.show();
        crate::snapshots::save_dialog(self.control.runtime.clone(), shot, tx, |_: &mut State| {}, move |saved| {
            let Some(saved) = saved else { return };
            handle.update(move |state, tx| {
                state.open_line(tx);
                state.shelf.line.saved_from_bar(id, saved);
            });
        });
    }

    fn open_line(&mut self, tx: &mut Tx) {
        self.control.actions.bar.give_to_window();
        let keys = tx.by_keys();
        let shelf = &mut self.shelf;
        let fresh = !shelf.line.out();
        shelf.line.show(shelf.width.get());
        shelf.depth.set_open(true);
        shelf.depth.set_scrolls(shelf.line.scrolls());
        shelf.depth.wake();
        if keys {
            if fresh {
                shelf.line.focus_newest();
            }
            tx.focus(FOCUS, false);
        }
        self.animate(tx);
    }

    /// Takes the line back, on its way out of sight.
    pub(super) fn close_line(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "linux")]
        if crate::linux::kwin::drag_wait().is_some() { return }
        if !self.shelf.open() {
            return;
        }
        self.drop_photo();
        let had_focus = tx.focus_within(FOCUS) || tx.focus_within("extras");
        self.shelf.line.retract();
        self.shelf.depth.set_open(false);
        self.control.actions.bar.window_done();
        if had_focus {
            tx.focus(OPENER, tx.by_keys());
        }
        self.animate(tx);
    }

    /// Takes the line and a photo away at once, as when the window goes or the bar takes them.
    pub(super) fn retire_line(&mut self) {
        #[cfg(target_os = "linux")]
        if crate::linux::kwin::drag_wait().is_some() { return }
        self.drop_photo();
        let shelf = &mut self.shelf;
        if !shelf.line.out() {
            return;
        }
        shelf.line.retract();
        shelf.depth.set_open(false);
        shelf.depth.settle();
        (shelf.clock, shelf.usable) = (None, false);
        self.control.actions.bar.window_done();
        self.put_away_line();
    }

    fn put_away_line(&mut self) {
        // The bar may have taken the line while it was closing here.
        if *self.control.actions.bar.owner().borrow() == Owner::Neither {
            self.shelf.line.forget();
        }
        self.shelf.line.put_away();
    }

    fn drop_photo(&mut self) {
        let shelf = &mut self.shelf;
        if shelf.viewer.shown() {
            shelf.viewer.clear();
            shelf.line.landed();
            shelf.line.free_full();
        }
    }

    /// Takes in a change, and asks for frames while something of the line is on its way.
    fn animate(&mut self, tx: &mut Tx) {
        let shelf = &mut self.shelf;
        // A row that starts to run makes room for its scrollbar.
        shelf.depth.set_scrolls(shelf.line.scrolls());
        if shelf.line.reduced() {
            shelf.depth.settle();
            shelf.line.settle();
        }
        let rebuild = self.publish();
        if rebuild {
            self.shelf.stale.set(true);
        }
        // The page is laid out again where it shows already, so nothing may glide there.
        if self.shelf.depth.laid() != self.shelf.moves.laid() {
            tx.instant();
        }
        self.sync_viewer(None, tx);
        if self.shelf.depth.moving() {
            tx.wake_after(Duration::ZERO);
        }
    }

    /// Moves everything to where it is now. True if the view has to be built again.
    fn publish(&mut self) -> bool {
        let shelf = &mut self.shelf;
        if !shelf.depth.open() && !shelf.depth.moving() && shelf.line.out() {
            shelf.extras.set(0.0);
            shelf.usable = false;
            shelf.moves.set(0.0);
            self.put_away_line();
            return true;
        }
        let depth = shelf.depth.shown();
        shelf.line.show_at(shelf.depth.blend());
        let rail = drawer::rail(depth, shelf.depth.velocity());
        let scroller = drawer::smooth(drawer::past(depth) / 17.0);
        let rebuild = shelf.line.publish(drawer::portion(depth), rail, scroller);
        shelf.moves.set(depth);
        shelf.extras.set(shelf.extras_at());
        let usable = shelf.depth.open() && drawer::portion(depth) >= 0.52;
        let extras = std::mem::replace(&mut shelf.usable, usable) != usable;
        rebuild | extras | (shelf.depth.laid() != shelf.moves.laid())
    }

    /// One frame, `now` seconds after the app started. Says whether the view has to be built again.
    pub(super) fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        // Rune dispatches drag completion to the original element path.
        #[cfg(target_os = "linux")]
        if let Some(wait) = crate::linux::kwin::drag_wait() {
            tx.wake_after(wait);
            return false;
        }
        let mut rebuild = self.shelf.stale.replace(false);
        if self.shelf.depth.moving() {
            let shelf = &mut self.shelf;
            let elapsed = shelf.clock.map_or(1.0 / 120.0, |then| now - then);
            shelf.clock = Some(now);
            let line = &mut shelf.line;
            let rope_moving = shelf.depth.open() && line.is_moving();
            if !shelf.depth.advance(elapsed, rope_moving, || line.step()) {
                line.settle();
                shelf.clock = None;
            }
            shelf.depth.set_scrolls(shelf.line.scrolls());
            rebuild |= self.publish();
            if self.shelf.depth.laid() != self.shelf.moves.laid() {
                tx.instant();
            }
        }
        if self.shelf.viewer.shown() {
            let shelf = &mut self.shelf;
            // The print it is on its way back to can still be moving.
            if shelf.viewer.closing()
                && let Some(pose) = shelf.line.viewing().and_then(|id| shelf.line.pose(id))
            {
                shelf.viewer.aim(pose);
            }
            rebuild |= shelf.viewer.tick(now, tx);
            shelf.extras.set(shelf.extras_at());
        }
        if self.shelf.depth.moving() {
            tx.wake_after(Duration::ZERO);
        }
        rebuild
    }

    /// Sends the viewer what changed on the line. `deleted` is where the snapshot it shows was.
    fn sync_viewer(&mut self, deleted: Option<usize>, tx: &mut Tx) {
        let shelf = &mut self.shelf;
        let stamp = shelf.line.stamp();
        if stamp == shelf.sent {
            return;
        }
        shelf.sent = stamp;
        if shelf.viewer.shown()
            && let Some(scene) = shelf.line.scene()
        {
            shelf.viewer.update(scene, deleted, tx);
            shelf.stale.set(true);
        }
    }

    /// What was done in the viewer.
    fn heard(&mut self, event: Event, tx: &mut Tx) {
        if !self.shelf.viewer.shown() {
            return;
        }
        let shelf = &mut self.shelf;
        let mut deleted = None;
        match event {
            Event::Close { keys, confirm_clear } => {
                shelf.line.close_viewer(keys, confirm_clear);
                if let Some(scene) = shelf.line.scene() {
                    shelf.viewer.close(scene.origin, tx);
                    shelf.focus_after = Some((FOCUS, false));
                } else if confirm_clear {
                    shelf.viewer.dismiss(tx);
                    shelf.focus_after = Some(("undo", keys));
                }
            }
            Event::Landed => {
                shelf.viewer.clear();
                shelf.line.landed();
                shelf.line.free_full();
                shelf.depth.wake();
                if let Some((key, ring)) = shelf.focus_after.take() {
                    tx.focus(key, ring);
                }
            }
            // The drag is the system's from here, and there is no way back to the print to show.
            Event::Dragged => self.drop_photo(),
            Event::Left => {}
            event => {
                deleted = shelf.line.heard(&event, tx);
                if matches!(event, Event::Delete) && shelf.line.viewing().is_none() {
                    shelf.viewer.dismiss(tx);
                    shelf.focus_after = Some(("undo", tx.by_keys()));
                } else if matches!(event, Event::Undo) && shelf.line.viewing().is_none() {
                    shelf.focus_after = Some((FOCUS, false));
                }
            }
        }
        self.shelf.stale.set(true);
        self.sync_viewer(deleted, tx);
        tx.animated();
        self.moved(tx);
    }

    /// Takes in snapshots that were added, removed or brought back.
    pub(super) fn snapshots_changed(&mut self, tx: &mut Tx) {
        if self.shelf.line.out() && self.shelf.line.changed() {
            self.shelf.stale.set(true);
            self.moved(tx);
        }
    }

    /// Hangs the line again at the window's width.
    pub(super) fn resized(&mut self, width: f32, tx: &mut Tx) {
        if self.shelf.line.out() && self.shelf.line.width != width {
            self.shelf.line.rehang(width);
            self.shelf.stale.set(true);
            self.moved(tx);
        } else {
            tx.live_only();
        }
    }

    /// Escape, one level at a time. False once there is nothing of the line left to leave.
    pub(super) fn escape_line(&mut self, tx: &mut Tx) -> bool {
        if self.shelf.viewing() {
            self.shelf.viewer.key::<State>(&escape(), tx);
        } else if !self.shelf.open() {
            return false;
        } else if self.shelf.line.confirming {
            self.shelf.line.ask(false);
            self.moved(tx);
        } else {
            self.close_line(tx);
        }
        true
    }

    /// A key nothing else took: the photo's, or the line's while the keyboard is on it.
    pub(super) fn line_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.shelf.viewing() {
            return self.shelf.viewer.key::<State>(event, tx);
        }
        if !self.shelf.open() || !(tx.focus_within(FOCUS) || tx.focus_within(OPENER) || tx.focus_within("extras")) {
            return false;
        }
        let repeat = tx.key_repeat();
        match self.shelf.line.key::<State>(event, repeat, tx) {
            Some(id) => self.open(id, true, tx),
            None => self.moved(tx),
        }
        true
    }
}
