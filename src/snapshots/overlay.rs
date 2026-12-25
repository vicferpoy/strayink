//! Where the clothesline lives for now: an overlay over the main display that it drops into. A bar
//! on the computer will take its place.

use std::borrow::{Borrow, BorrowMut};
use std::sync::{Arc, Mutex, OnceLock};

use rune::{
    App, Cx, Display, DisplayId, DisplayTarget, El, KeyEvent, KeyPolicy, OverlayHandle, OverlayInput,
    OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Sequence, Tx, el,
};
use tokio::runtime::Handle;

use super::clothesline::{Clothesline, Host};
use super::{Snapshots, theme};
use crate::screen;

/// The main display, where the line comes down.
#[derive(Clone)]
struct Place {
    id: Option<DisplayId>,
    /// Its width in points.
    width: f32,
    /// Where the line's top goes.
    top: f32,
}

impl Place {
    fn new(display: &Display) -> Self {
        // Its size comes in pixels on Windows and in points on macOS.
        let unit = if cfg!(target_os = "macos") { 1.0 } else { display.scale };
        let ((_, top), _) = display.work_area();
        // Below a bar at the top, such as the menu bar.
        let bar = (f64::from(top - display.position.1) / display.scale).max(0.0) as f32;
        let width = (display.native_bounds()[2] / unit) as f32;
        Self { id: display.id.clone(), width, top: theme::MIN_TOP.max(bar + 8.0) }
    }
}

/// The state of the overlay.
struct Shown {
    line: Clothesline,
    open: bool,
    /// Set while the line is on its way up.
    leaving: bool,
    top: f32,
    /// Counts the times the line came down, so that it drops again each time.
    reveals: u64,
    /// Counts the times it was sent away, so that only the last one hides the overlay.
    closes: u64,
}

impl Borrow<Clothesline> for Shown {
    fn borrow(&self) -> &Clothesline {
        &self.line
    }
}

impl BorrowMut<Clothesline> for Shown {
    fn borrow_mut(&mut self) -> &mut Clothesline {
        &mut self.line
    }
}

/// Opens and closes the line, from any thread.
#[derive(Clone)]
pub struct LineOverlay {
    pub snapshots: Snapshots,
    overlay: Arc<OnceLock<OverlayHandle<Shown>>>,
    place: Arc<Mutex<Option<Place>>>,
    runtime: Handle,
}

impl LineOverlay {
    /// Adds the overlay the line and the viewer are drawn on, hidden until they are called.
    pub fn new<S>(app: &mut App<S>, displays: &[Display], runtime: Handle, snapshots: Snapshots) -> Self {
        let this = Self { snapshots: snapshots.clone(), overlay: Arc::default(), place: Arc::default(), runtime };
        let options = OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            level: OverlayLevel::AboveOverlays,
            input: OverlayInput::None,
            keys: KeyPolicy::OnDemand,
            exclude_from_capture: screen::HIDE_OVERLAY,
            ..Default::default()
        };
        let mut spec = OverlaySpec::new("Strayink snapshots", (1280.0, 720.0), Shown::view)
            .options(options)
            .on_key(|shown: &mut Shown, event: &KeyEvent, tx: &mut Tx| {
                !shown.leaving && shown.line.key::<Shown>(event, tx)
            });
        // Steps the row along the cord, frame by frame, while it moves.
        spec.poll = Some(|shown: &mut Shown, now, tx: &mut Tx| shown.line.tick(now, tx));

        let (post, close) = (this.clone(), this.clone());
        let host = Host {
            post: Arc::new(move |change| post.update(move |shown, _| change(&mut shown.line))),
            close: Arc::new(move || close.set_open(false)),
        };
        let line = Clothesline::new(snapshots, host);
        let shown = Shown { line, open: false, leaving: false, top: theme::MIN_TOP, reveals: 0, closes: 0 };
        let overlay = app.overlay(spec, shown);
        overlay.set_suspend_during_file_dialog(true);
        this.overlay.set(overlay).ok();
        this.set_displays(displays);
        this.follow();
        this
    }

    /// Keeps up with snapshots being added.
    fn follow(&self) {
        let mut changes = self.snapshots.changes();
        let this = self.clone();
        self.runtime.spawn(async move {
            while changes.changed().await.is_ok() {
                this.update(|shown, tx| shown.line.changed(tx));
            }
        });
    }

    pub fn set_displays(&self, displays: &[Display]) {
        let main = displays.iter().find(|display| display.primary).or(displays.first());
        *self.place.lock().expect("no code panics while holding the place") = main.map(Place::new);
    }

    /// Brings the line down or sends it back up.
    pub fn set_open(&self, open: bool) {
        let this = self.clone();
        self.update(move |shown, tx| match open {
            true => this.open(shown),
            false => this.close(shown, tx),
        });
    }

    /// Opens the line if it is away, and sends it away if it is not.
    pub fn toggle(&self) {
        let this = self.clone();
        self.update(move |shown, tx| match shown.open && !shown.leaving {
            true => this.close(shown, tx),
            false => this.open(shown),
        });
    }

    fn open(&self, shown: &mut Shown) {
        let Some(overlay) = self.overlay.get() else { return };
        if !shown.open {
            let Some(place) = self.place.lock().expect("no code panics while holding the place").clone() else { return };
            shown.line.show(place.width);
            (shown.open, shown.top) = (true, place.top);
            shown.reveals += 1;
            overlay.set_display(place.id.map_or(DisplayTarget::Primary, DisplayTarget::Id));
        }
        shown.leaving = false;
        overlay.set_input(OverlayInput::Regions);
        overlay.show();
        overlay.request_keys();
    }

    fn close(&self, shown: &mut Shown, tx: &mut Tx) {
        let Some(overlay) = self.overlay.get() else { return };
        if !shown.open || shown.leaving {
            return;
        }
        // Clicks go elsewhere while it leaves, and keys do nothing: `release_keys` alone leaves them
        // coming on Windows and macOS.
        overlay.set_input(OverlayInput::None);
        overlay.release_keys();
        tx.blur();
        shown.leaving = true;
        shown.closes += 1;
        let (this, number) = (self.clone(), shown.closes);
        self.runtime.spawn(async move {
            tokio::time::sleep(theme::EXIT).await;
            let hide = this.clone();
            this.update(move |shown, _| {
                if shown.leaving && shown.closes == number {
                    (shown.open, shown.leaving) = (false, false);
                    shown.line.put_away();
                    if let Some(overlay) = hide.overlay.get() {
                        overlay.hide();
                    }
                }
            });
        });
    }

    /// Changes what is shown, from any thread.
    fn update(&self, change: impl FnOnce(&mut Shown, &mut Tx) + Send + 'static) {
        if let Some(overlay) = self.overlay.get() {
            // Nothing in the window caused it, and it still has to move.
            overlay.update(move |shown, tx| {
                tx.animated();
                change(shown, tx);
                shown.line.animate(tx);
            });
        }
    }
}

impl Shown {
    fn view(&self, cx: &mut Cx<Shown>) -> El {
        let (width, height) = cx.window_size();
        let reduced = cx.is_reduced_motion();
        // The line stays under the viewer, so that it is there as the viewer leaves.
        el().w_full()
            .h_full()
            .on_window_focus(|shown: &mut Shown, focused, tx: &mut Tx| shown.line.activate(focused, tx))
            .children(self.open.then(|| self.drop_in(width, reduced, cx)))
            .children(self.open.then(|| self.line.viewer::<Shown>([width, height])).flatten())
    }

    /// The line at the top of a display `display` points wide, coming down or going up.
    fn drop_in(&self, display: f32, reduced: bool, cx: &mut Cx<Shown>) -> El {
        let width = self.line.width();
        let offset = if self.leaving { theme::GONE } else { 0.0 };
        let mut panel = self
            .line
            .view(cx)
            .key(format!("panel-{}", self.reveals))
            .mount_whole()
            .offset(0.0, offset)
            .offset_motion(theme::RETRACT);
        if !reduced {
            panel = panel.sequence(Sequence::new(theme::DROP));
        }
        // Only what is over the line takes clicks: it stays put while the line moves.
        let area = el()
            .key("area")
            .absolute(((display - width) / 2.0).round(), 0.0)
            .size(width, theme::PANEL_HEIGHT)
            .animate_layout()
            .frame_motion(theme::MOVE)
            .hit()
            .child(panel);
        // Nothing of the line or its shadow ever shows above its top.
        el().key("below-top")
            .absolute(0.0, self.top)
            .size(display, theme::PANEL_HEIGHT + theme::SHADOW)
            .clip_y()
            .child(area)
    }
}
