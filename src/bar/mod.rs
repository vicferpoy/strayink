//! The bar over what is shared: the computer's controls, folded or unfolded, wherever the person
//! puts it. It is its own overlay, which captures leave out, and never takes the keyboard or a click
//! outside what it shows.

mod layout;
mod motion;
mod view;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use rune::{
    App, Display, DisplayTarget, Drag, KeyPolicy, Live, OverlayHandle, OverlayInput, OverlayLevel,
    OverlayOptions, OverlayPlacement, OverlaySpec, Phase, Tx,
};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::actions::{Action, Actions};
use crate::screen;
use crate::sharing::{self, BarMode, Status};
use crate::snapshots::Snapshots;
use crate::source::Source;
use motion::Motion;

/// How far the pointer goes before a press becomes a drag.
const DRAG: f32 = 4.0;
/// How far above its place it comes from.
const ARRIVE: f32 = 14.0;
/// How long its overlay stays up after it is sent away, while it leaves.
const LEAVE: Duration = Duration::from_millis(500);

/// What kind of thing is shared, for its icon.
#[derive(Clone, Copy, Default)]
enum Kind {
    #[default]
    Screen,
    Window,
    Region,
}

/// What the bar shows of the app.
struct Model {
    title: String,
    kind: Kind,
    tablets: usize,
    hidden_ink: bool,
    inked: bool,
    outline: bool,
    snapshots: usize,
}

/// The values its elements are moved by, without building them again.
struct Moved {
    origin: Live<[f32; 2]>,
    presence: Live<f32>,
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
        Self { origin: at(), presence, body, mark: at(), eye, fold: at(), turn, left: at(), middle: at(), end: at(), rest }
    }
}

/// The state of the bar's overlay.
pub struct Bar {
    run: Arc<dyn Fn(Action) + Send + Sync>,
    title: String,
    kind: Kind,
    tablets: usize,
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
    /// Where it was when the pointer took it, and whether it has been dragged since.
    from: Option<[f32; 2]>,
    dragged: bool,
    /// Whether it is flush with the top of the screen, which squares its top corners.
    pinned: bool,
    motion: Motion,
    reduced: Cell<bool>,
    /// The time of the last frame of a movement.
    clock: Option<f64>,
    live: Moved,
    /// Where its overlay was last put.
    placed: Option<(Option<rune::DisplayId>, [f32; 4])>,
}

impl Bar {
    fn new(run: Arc<dyn Fn(Action) + Send + Sync>) -> Self {
        Self {
            run,
            title: String::new(),
            kind: Kind::default(),
            tablets: 0,
            hidden_ink: false,
            inked: false,
            outline: true,
            snapshots: 0,
            room: [1280.0, 720.0],
            middle: None,
            top: 0.0,
            from: None,
            dragged: false,
            pinned: true,
            motion: Motion::default(),
            reduced: Cell::new(false),
            clock: None,
            live: Moved::new(),
            placed: None,
        }
    }

    fn run(&self, action: Action) {
        (self.run)(action);
    }

    fn place(&self) -> layout::Place {
        layout::place(self.room, self.middle.unwrap_or(self.room[0] / 2.0), self.top, self.motion.unfolded())
    }

    /// Moves the elements to where they are now. True if the view has to be built again.
    fn publish(&mut self) -> bool {
        let place = self.place();
        let parts = layout::parts(self.room, place, self.tablets > 0);
        let presence = self.motion.presence();
        let live = &self.live;
        live.origin.set([place.x, place.y - ARRIVE * (1.0 - presence)]);
        live.presence.set(presence);
        live.body.set([0.0, 0.0, place.width, place.height]);
        live.mark.set(parts.mark);
        live.eye.set(parts.eye);
        live.fold.set(parts.fold);
        live.turn.set(std::f32::consts::PI * self.motion.unfolded());
        live.left.set(parts.left);
        live.middle.set(parts.middle);
        live.end.set(parts.end);
        live.rest.set(parts.rest);
        let pinned = place.y < 0.5;
        std::mem::replace(&mut self.pinned, pinned) != pinned
    }

    /// Takes in a change, and asks for frames while something of the bar is on its way.
    fn animate(&mut self, tx: &mut Tx) {
        if self.reduced.get() {
            self.motion.settle();
        }
        self.publish();
        if self.motion.moving() {
            tx.wake_after(Duration::ZERO);
        }
    }

    /// One frame of a movement, `now` seconds after the app started. Says whether the view has to
    /// be built again.
    fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.motion.moving() {
            self.clock = None;
            return false;
        }
        let elapsed = self.clock.map_or(1.0 / 120.0, |then| now - then);
        self.clock = Some(now);
        self.motion.advance(elapsed, layout::open_width(self.room) - layout::FOLDED[0]);
        let rebuild = self.publish();
        match self.motion.moving() {
            true => tx.wake_after(Duration::ZERO),
            false => self.clock = None,
        }
        rebuild
    }

    fn toggle(&mut self, tx: &mut Tx) {
        self.motion.set_open(!self.motion.open());
        self.animate(tx);
    }

    /// Follows the pointer that took the bar by its mark, its grip or a blank part.
    fn drag(&mut self, drag: &mut Drag, tx: &mut Tx) {
        match drag.phase {
            Phase::Down => {
                let place = self.place();
                (self.from, self.dragged) = (Some([place.x, place.y]), false);
                tx.live_only();
            }
            Phase::Move => {
                let Some([x, y]) = self.from else { return };
                self.dragged |= drag.dx.hypot(drag.dy) >= DRAG;
                if !self.dragged {
                    tx.live_only();
                    return;
                }
                let width = self.place().width;
                self.middle = Some((x + drag.dx).clamp(0.0, (self.room[0] - width).max(0.0)) + width / 2.0);
                let height = self.place().height;
                let top = (y + drag.dy).clamp(0.0, (self.room[1] - height).max(0.0));
                self.top = if top < layout::SNAP { 0.0 } else { top };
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
        (self.hidden_ink, self.inked, self.outline, self.snapshots) =
            (model.hidden_ink, model.inked, model.outline, model.snapshots);
        self.room = room;
        self.motion.set_shown(true);
        // Something elsewhere changed it, and what changed still has to move.
        tx.animated();
        self.animate(tx);
    }

    fn leave(&mut self, tx: &mut Tx) {
        self.from = None;
        self.motion.set_shown(false);
        self.animate(tx);
    }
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
    runtime: &Handle,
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
    let mut spec = OverlaySpec::new("Inkpane bar", (1280.0, 720.0), view::view).options(options);
    spec.poll = Some(Bar::tick);
    let run = {
        let actions = actions.clone();
        Arc::new(move |action| actions.run(action))
    };
    let overlay = app.overlay(spec, Bar::new(run));

    let sharing = actions.sharing.clone();
    let canvas = actions.canvas;
    let mut status = sharing.status();
    let mut on_screen = sharing.on_screen();
    let mut visibility = canvas.visibility();
    let mut inked = canvas.inked();
    let mut taken = snapshots.changes();
    runtime.spawn(async move {
        let mut shown = false;
        let mut hide_at = None;
        loop {
            let now = status.borrow_and_update().clone();
            let screen = *on_screen.borrow_and_update();
            let connected = *tablets.borrow_and_update();
            let shared = match now {
                Status::Sharing(shared) => Some(shared),
                Status::Idle | Status::Lost(_) => None,
            };
            if shared.is_some() && connected > 0 && screen.bar == BarMode::Waiting {
                sharing.set_bar(BarMode::Shown);
            }
            let wanted = shared.filter(|_| screen.bar == BarMode::Shown).and_then(|shared| {
                let displays = sharing.displays();
                let display = sharing::display_of(&displays, shared.area)?.clone();
                let kind = match shared.source {
                    Source::Display(_) => Kind::Screen,
                    Source::Window(_) => Kind::Window,
                    Source::Region(..) => Kind::Region,
                };
                let model = Model {
                    title: shared.title,
                    kind,
                    tablets: connected,
                    hidden_ink: !*visibility.borrow_and_update(),
                    inked: *inked.borrow_and_update(),
                    outline: screen.outline,
                    snapshots: snapshots.kept().len(),
                };
                Some((display, model))
            });
            match wanted {
                Some((display, model)) => {
                    follow(&overlay, display, model);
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
            let changed = tokio::select! {
                changed = status.changed() => changed,
                changed = on_screen.changed() => changed,
                changed = tablets.changed() => changed,
                changed = visibility.changed() => changed,
                changed = inked.changed() => changed,
                changed = taken.changed() => changed,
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
fn follow(overlay: &OverlayHandle<Bar>, display: Display, model: Model) {
    let handle = overlay.clone();
    overlay.update(move |bar, tx| {
        let [x, y, width, height] = usable(&display);
        let placed = (display.id.clone(), [x, y, width, height]);
        if bar.placed.as_ref() != Some(&placed) {
            handle.set_display(display.id.map_or(DisplayTarget::Primary, DisplayTarget::Id));
            handle.set_placement(Some(OverlayPlacement::Rect { x, y, width, height }));
            bar.placed = Some(placed);
        }
        bar.follow(model, [width, height], tx);
    });
}
