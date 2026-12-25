//! The clothesline as a piece that a view embeds: the latest snapshots hanging from a cord, the
//! viewer for one of them, and everything that can be done with them.
//!
//! The view that embeds it keeps a [`Clothesline`] in its state and gives it a [`Host`]. It calls
//! `show` when the line appears and `put_away` once it is gone, `changed` when the snapshots
//! change, `tick` every frame and `key` for every key, and lays out `view` and `viewer`.

use std::borrow::BorrowMut;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use rune::{Cx, DragItem, El, FileDialogOptions, HelpLook, Icon, Key, KeyEvent, Live, Phase, Pixels, Tx, WheelEvent};
use xcap::image;

use super::scroll::{Glide, Scroll};
use super::{Snapshot, Snapshots, art, layout, line, theme, viewer};
use crate::screen;

const ID: &str = "snapshot-";

/// What a snapshot's buttons do with it.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Copy,
    Save,
}

/// Something to do to the clothesline.
pub type Change = Box<dyn FnOnce(&mut Clothesline) + Send>;

/// What the clothesline needs from the view that embeds it.
#[derive(Clone)]
pub struct Host {
    /// Makes a change later on the UI thread, then draws it. It can be called from any thread.
    pub post: Arc<dyn Fn(Change) + Send + Sync>,
    /// Puts the line away.
    pub close: Arc<dyn Fn() + Send + Sync>,
}

impl Host {
    fn post(&self, change: impl FnOnce(&mut Clothesline) + Send + 'static) {
        (self.post)(Box::new(change));
    }
}

/// A print that exists: its picture and where it is. The view is bound to its place, so that
/// whatever moves the prints decides it, and moving them doesn't build the view again.
pub struct Print {
    pub picture: Pixels,
    /// The left of its slot on the line.
    pub slot: Live<[f32; 2]>,
    /// How far below the top of its slot it hangs.
    pub hang: Live<[f32; 2]>,
    /// How far it is tipped, in radians.
    pub angle: Live<f32>,
    /// How solid it is.
    pub presence: Live<f32>,
}

impl Print {
    fn new(shot: &Snapshot) -> Self {
        Self {
            picture: pixels(shot.preview.clone()),
            slot: Live::new([0.0; 2]),
            hang: Live::new([0.0; 2]),
            angle: Live::new(0.0),
            presence: Live::new(1.0),
        }
    }
}

/// How a print rests, in radians.
pub fn resting_tilt(id: u64) -> f32 {
    theme::TILT[id as usize % theme::TILT.len()] * theme::RADIANS
}

/// The row of prints and the line it runs on.
pub struct Strip {
    /// Where each print starts along the row, and how wide it is.
    pub lefts: Vec<f32>,
    pub widths: Vec<f32>,
    /// Where the row starts while it is shorter than the line.
    pub origin: f32,
    /// The width of the line, and how far the row can run on it.
    pub width: f32,
    pub max: f32,
}

impl Strip {
    /// How these snapshots hang where there are `room` points across.
    pub fn new(shots: &[Arc<Snapshot>], room: f32) -> Self {
        let widths: Vec<f32> = shots.iter().map(|shot| layout::print_size(shot.width, shot.height)[0]).collect();
        let (lefts, row) = layout::strip(&widths);
        let width = layout::panel_width(row, room);
        let inner = width - 2.0;
        Self { lefts, widths, origin: ((inner - row) / 2.0).max(0.0), width, max: (row - inner).max(0.0) }
    }

    /// Where a print starts on the line when the row has run `at`.
    pub fn left(&self, index: usize, at: f32) -> f32 {
        self.origin + self.lefts[index] - at
    }
}

pub fn print_key(id: u64) -> String {
    format!("{ID}{id}")
}

pub struct Clothesline {
    host: Host,
    pub snapshots: Snapshots,
    /// Set from `show` to `put_away`.
    shown: bool,
    /// The snapshots on the line, oldest first. While a print is in use it lags behind what there
    /// is, so that no button changes its picture.
    pub shots: Vec<Arc<Snapshot>>,
    /// How many there are now.
    pub count: usize,
    /// How many Undo would bring back.
    pub removed: usize,
    /// The one the keyboard goes to, and the one the viewer shows.
    pub selected: u64,
    pub hovered: Option<u64>,
    /// The print, or button of one, that was reached with the keyboard: the snapshot and which part
    /// of it.
    pub focused: Option<(u64, u8)>,
    /// Whether the window that embeds the line has the keys. Without them no print is in use.
    active: bool,
    pub viewing: bool,
    /// Whether the keyboard was used to open the viewer, or in it.
    keys_in_viewer: bool,
    /// How many points across the line has.
    room: f32,
    /// The prints that exist, which are the ones the view draws.
    pub prints: HashMap<u64, Print>,
    /// The picture the viewer shows, once it is decoded.
    pub full: Option<(u64, Pixels)>,
    /// Set while a picture is being decoded: one at a time, however fast the viewer is stepped.
    decoding: bool,
    /// What was just done with a snapshot and whether it worked, shown on its button for a moment.
    done: Option<(u64, Action, bool)>,
    dones: u64,
    /// What was selected before the last removal.
    before_removal: u64,
    pub scroll: Scroll,
    /// How far each print still is from its new place after the row changed.
    shifts: HashMap<u64, Glide>,
    /// Set from a change to what is on the line until it moves again. Only then do prints come and
    /// go with a movement of their own: scrolling them in or out of sight shows nothing.
    pub rearranged: bool,
    /// The ones that change brought.
    pub appeared: HashSet<u64>,
    /// The time of the last frame of a movement.
    frame: Option<f64>,
    /// Whether the system asks for less motion.
    reduced: Cell<bool>,
}

impl Clothesline {
    pub fn new(snapshots: Snapshots, host: Host) -> Self {
        Self {
            host,
            snapshots,
            shown: false,
            shots: Vec::new(),
            count: 0,
            removed: 0,
            selected: 0,
            hovered: None,
            focused: None,
            active: true,
            viewing: false,
            keys_in_viewer: false,
            room: 1280.0,
            prints: HashMap::new(),
            full: None,
            decoding: false,
            done: None,
            dones: 0,
            before_removal: 0,
            scroll: Scroll::default(),
            shifts: HashMap::new(),
            rearranged: false,
            appeared: HashSet::new(),
            frame: None,
            reduced: Cell::new(false),
        }
    }

    /// The line itself, as wide as `width` says.
    pub fn view<S: BorrowMut<Clothesline> + 'static>(&self, cx: &mut Cx<S>) -> El {
        cx.help_look(HelpLook::system(true));
        self.reduced.set(cx.is_reduced_motion());
        line::view::<S>(self)
    }

    /// The viewer over an area of this size, while a snapshot is open in it.
    pub fn viewer<S: BorrowMut<Clothesline> + 'static>(&self, size: [f32; 2]) -> Option<El> {
        self.viewing.then(|| viewer::view::<S>(self, size))
    }

    /// The width of the line.
    pub fn width(&self) -> f32 {
        self.strip().width
    }

    /// Asks the host to put the line away.
    pub fn close(&self) {
        (self.host.close)();
    }

    /// Whether a print is straightened, with its buttons under it.
    pub fn is_hot(&self, id: u64) -> bool {
        // Prints passing under the pointer don't straighten.
        (self.hovered == Some(id) && !self.scroll.moving())
            || self.focused.is_some_and(|(focused, _)| focused == id)
            || self.done.is_some_and(|(done, ..)| done == id)
    }

    /// The icon and name of a button, which for a moment after using it says how it went.
    pub fn face(&self, id: u64, action: Action) -> (&'static Icon, &'static str) {
        let worked = self.done.filter(|done| (done.0, done.1) == (id, action)).map(|done| done.2);
        match (action, worked) {
            (Action::Copy, None) => (&art::COPY, "Copy"),
            (Action::Save, None) => (&art::SAVE, "Save as…"),
            (Action::Copy, Some(true)) => (&art::CHECK, "Copied"),
            (Action::Save, Some(true)) => (&art::CHECK, "Saved"),
            (Action::Copy, Some(false)) => (&art::ALERT, "Couldn’t copy. Try Save as…"),
            (Action::Save, Some(false)) => (&art::ALERT, "Couldn’t save. Try again."),
        }
    }

    pub fn run<S: BorrowMut<Clothesline> + 'static>(&mut self, action: Action, id: u64, tx: &mut Tx) {
        match action {
            Action::Copy => self.copy(id),
            Action::Save => self.save::<S>(id, tx),
        }
    }

    pub fn strip(&self) -> Strip {
        Strip::new(&self.shots, self.room)
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.shots.iter().position(|shot| shot.id == id)
    }

    /// The snapshot the viewer shows or the keyboard is on.
    pub fn current(&self) -> Option<&Arc<Snapshot>> {
        self.shots.iter().find(|shot| shot.id == self.selected)
    }

    /// The prints that exist: the ones in sight and their neighbors, and the one the keyboard is on.
    fn built(&self, strip: &Strip) -> Vec<usize> {
        let at = self.scroll.at();
        let in_sight = |index: &usize| {
            let left = strip.left(*index, at);
            left < strip.width && left + strip.widths[*index] > 0.0
        };
        let count = self.shots.len();
        let first = (0..count).find(in_sight).map_or(0, |index| index.saturating_sub(1));
        let end = (0..count).rfind(in_sight).map_or(0, |index| (index + 2).min(count));
        let selected = self.index(self.selected).filter(|index| !(first..end).contains(index));
        (first..end).chain(selected).collect()
    }

    /// Starts showing the line, at its newest end, where there are `room` points across.
    pub fn show(&mut self, room: f32) {
        self.room = room;
        (self.shown, self.viewing, self.active) = (true, false, true);
        (self.hovered, self.focused, self.done) = (None, None, None);
        self.take(self.snapshots.kept());
        self.selected = self.shots.last().map_or(0, |shot| shot.id);
        self.shifts.clear();
        self.settle();
        let max = self.strip().max;
        self.scroll.set_max(max);
        self.scroll.jump(max);
        self.load();
    }

    /// Drops everything that was only needed while it showed.
    pub fn put_away(&mut self) {
        (self.shown, self.viewing) = (false, false);
        self.done = None;
        self.scroll.jump(0.0);
        self.shifts.clear();
        self.shots.clear();
        self.prints.clear();
        self.full = None;
    }

    fn take(&mut self, shots: Vec<Arc<Snapshot>>) {
        self.shots = shots;
        self.count = self.shots.len();
        self.removed = self.snapshots.removed();
    }

    /// Ends the change to what is on the line. Says whether there was one.
    fn settle(&mut self) -> bool {
        self.appeared.clear();
        std::mem::take(&mut self.rearranged)
    }

    /// Changes the row, sliding the prints that stay from where they were to their new places.
    fn rearrange(&mut self, shots: Vec<Arc<Snapshot>>) {
        let old = self.strip();
        let was: HashMap<u64, f32> = self.shots.iter().enumerate().map(|(i, shot)| (shot.id, old.left(i, 0.0))).collect();
        self.take(shots);
        self.rearranged = true;
        self.appeared = self.shots.iter().map(|shot| shot.id).filter(|id| !was.contains_key(id)).collect();
        let strip = self.strip();
        self.scroll.set_max(strip.max);
        if self.reduced.get() {
            self.scroll.jump(self.scroll.at());
            self.shifts.clear();
        } else {
            for (index, shot) in self.shots.iter().enumerate() {
                let Some(was) = was.get(&shot.id) else { continue };
                let moved = was - strip.left(index, 0.0) + self.shifts.get(&shot.id).map_or(0.0, |shift| shift.at);
                if moved != 0.0 {
                    self.shifts.insert(shot.id, Glide::from(moved));
                }
            }
        }
        self.load();
    }

    /// Puts the prints that exist where they are now, and drops the others. Says whether they are
    /// not the same ones as before: only then does the view have to be built again.
    pub fn load(&mut self) -> bool {
        let strip = self.strip();
        let built = self.built(&strip);
        let before = self.prints.len();
        self.prints.retain(|id, _| built.iter().any(|&index| self.shots[index].id == *id));
        let mut changed = self.prints.len() != before;
        let (at, sway, inner) = (self.scroll.at(), self.scroll.sway(), strip.width - 2.0);
        for index in built {
            let shot = &self.shots[index];
            let x = strip.left(index, at) + self.shifts.get(&shot.id).map_or(0.0, |shift| shift.at);
            let width = strip.widths[index];
            let center = x + width / 2.0;
            let print = self.prints.entry(shot.id).or_insert_with(|| {
                changed = true;
                Print::new(shot)
            });
            print.slot.set([x - theme::SLOT_SIDE, 0.0]);
            print.hang.set([0.0, layout::hang(center, inner) - theme::ZONE.0]);
            print.angle.set(resting_tilt(shot.id) + sway);
            print.presence.set(layout::presence(center, width, inner));
        }
        changed
    }

    /// Follows the hand or the wheel. The view is only built again if there is more to it than
    /// a row that was already running.
    fn run_on(&mut self, was_moving: bool, tx: &mut Tx) {
        let settled = self.settle();
        if !self.load() && was_moving && !settled {
            tx.live_only();
        }
        self.animate(tx);
    }

    /// Whether the keyboard is on a print or one of its buttons.
    fn keyboard_on_print(&self) -> bool {
        self.active && self.focused.is_some()
    }

    /// Whether a print is in use, so that the row waits with what changed.
    fn waiting(&self) -> bool {
        !self.viewing && (self.hovered.is_some() || self.keyboard_on_print()) && !self.shots.is_empty()
    }

    /// Takes in a snapshot that was added, removed or brought back.
    pub fn changed(&mut self, tx: &mut Tx) {
        if !self.shown {
            return;
        }
        let kept = self.snapshots.kept();
        self.count = kept.len();
        self.removed = self.snapshots.removed();
        if !self.waiting() {
            self.catch_up(kept, tx);
        }
    }

    /// Rebuilds the row with what there is now, running to a snapshot that just arrived unless the
    /// keyboard is on a print.
    fn catch_up(&mut self, kept: Vec<Arc<Snapshot>>, tx: &mut Tx) {
        let newest = kept.last().map(|shot| shot.id);
        let arrived = newest.filter(|id| self.shots.iter().all(|shot| shot.id < *id));
        self.rearrange(kept);
        if let Some(id) = arrived.filter(|_| !self.viewing && !self.keyboard_on_print()) {
            // A print with focus stays the one tab stop, or the focus would fall on another button.
            if !tx.focused().is_some_and(|key| key.starts_with(ID)) {
                self.selected = id;
            }
            self.bring(id);
        }
        self.animate(tx);
    }

    /// Catches up if the row was left behind while a print was in use.
    pub fn thaw(&mut self, tx: &mut Tx) {
        let kept = self.snapshots.kept();
        if self.shown && !kept.iter().map(|shot| shot.id).eq(self.shots.iter().map(|shot| shot.id)) {
            self.catch_up(kept, tx);
        }
    }

    /// Catches up unless something still holds the row back.
    fn release(&mut self, tx: &mut Tx) {
        if !self.waiting() {
            self.thaw(tx);
        }
    }

    /// The window that embeds the line got the keys or lost them.
    pub fn activate(&mut self, active: bool, tx: &mut Tx) {
        self.active = active;
        self.release(tx);
    }

    /// Runs the row until a print is well in sight.
    fn bring(&mut self, id: u64) {
        let Some(index) = self.index(id) else { return };
        let strip = self.strip();
        let (left, width) = (strip.left(index, 0.0), strip.widths[index]);
        let (least, most) = (left + width + theme::STRIP_END - (strip.width - 2.0), left - theme::STRIP_END);
        let to = self.scroll.at().clamp(least.min(most), most);
        if to != self.scroll.at() {
            match self.reduced.get() {
                true => self.scroll.jump(to),
                false => self.scroll.go(to),
            }
        }
        self.load();
    }

    pub fn moving(&self) -> bool {
        self.scroll.moving() || !self.shifts.is_empty()
    }

    /// Asks for frames while something of the row is on its way.
    pub fn animate(&self, tx: &mut Tx) {
        if self.moving() {
            tx.wake_after(Duration::ZERO);
        }
    }

    /// One frame of the movement, `now` seconds after the app started. Says whether the view has to
    /// be built again: the prints that exist move without that.
    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.moving() {
            self.frame = None;
            return false;
        }
        // A long gap means the movement just started.
        let seconds = self.frame.map(|then| (now - then) as f32).filter(|gap| *gap < 0.1).unwrap_or(1.0 / 120.0);
        self.frame = Some(now);
        let settled = self.settle();
        let was_running = self.scroll.moving();
        self.scroll.step(seconds.min(1.0 / 30.0));
        self.shifts.retain(|_, shift| shift.step(seconds.min(1.0 / 30.0)));
        self.animate(tx);
        // A print under the pointer straightens once the row stops.
        self.load() || settled || was_running != self.scroll.moving()
    }

    /// The wheel or a trackpad over the line, on either axis.
    pub fn wheel(&mut self, event: WheelEvent, tx: &mut Tx) {
        // The wheel says where content moves to, so scrolling down reports a negative distance.
        let delta = -if event.dx.abs() > event.dy.abs() { event.dx } else { event.dy };
        if delta == 0.0 || self.strip().max == 0.0 {
            return;
        }
        let was_moving = self.scroll.moving();
        match (event.notch, self.reduced.get()) {
            (true, false) => self.scroll.go_by(delta.signum() * theme::NOTCH),
            (true, true) => self.scroll.jump(self.scroll.at() + delta.signum() * theme::NOTCH),
            (false, false) => self.scroll.nudge(delta),
            (false, true) => self.scroll.jump(self.scroll.at() + delta),
        }
        self.run_on(was_moving, tx);
    }

    /// The pointer pulling the bare cord.
    pub fn pull(&mut self, drag: &mut rune::Drag, tx: &mut Tx) {
        let was_moving = self.scroll.moving();
        match drag.phase {
            Phase::Down => {
                drag.data = self.scroll.at();
                self.scroll.grab();
            }
            Phase::Move => self.scroll.follow(drag.data - drag.dx, -drag.velocity[0]),
            Phase::Up => {
                let velocity = if drag.cancelled || self.reduced.get() { 0.0 } else { -drag.velocity[0] };
                self.scroll.release(velocity);
            }
        }
        self.run_on(was_moving, tx);
    }

    pub fn hover(&mut self, id: u64, over: bool, tx: &mut Tx) {
        // Prints passing under the pointer don't change.
        if self.scroll.moving() {
            tx.live_only();
        }
        if over {
            self.hovered = Some(id);
        } else if self.hovered == Some(id) {
            self.hovered = None;
        }
    }

    pub fn focus(&mut self, id: u64, part: u8, focused: bool) {
        if focused {
            self.focused = Some((id, part));
        } else if self.focused == Some((id, part)) {
            self.focused = None;
        }
    }

    /// A print or one of its buttons lost the focus. Unless it went to another of them, the row can
    /// catch up.
    pub fn leave(&mut self, tx: &mut Tx) {
        let on_print = |key: &str| [ID, "copy-", "save-"].iter().any(|prefix| key.starts_with(prefix));
        if !tx.focused().is_some_and(on_print) {
            self.release(tx);
        }
    }

    /// Selects a snapshot and puts focus on its print, with the ring only for whoever is using the
    /// keyboard.
    fn select(&mut self, id: u64, keyboard: bool, tx: &mut Tx) {
        self.selected = id;
        self.bring(id);
        self.animate(tx);
        if !self.viewing {
            // A print that has focus already doesn't report it again.
            if keyboard {
                self.focused = Some((id, 0));
            }
            tx.focus(print_key(id), keyboard);
        }
    }

    /// Moves one snapshot back or forward, without wrapping.
    pub fn step(&mut self, delta: isize, keyboard: bool, tx: &mut Tx) {
        self.thaw(tx);
        let Some(index) = self.index(self.selected) else { return };
        let next = index.saturating_add_signed(delta).min(self.shots.len() - 1);
        let id = self.shots[next].id;
        self.select(id, keyboard, tx);
        if self.viewing {
            self.open_picture();
        }
    }

    pub fn open_viewer(&mut self, id: u64, tx: &mut Tx) {
        self.keys_in_viewer = self.keyboard_on_print();
        (self.viewing, self.selected, self.hovered, self.focused) = (true, id, None, None);
        self.open_picture();
        tx.focus("viewer-copy", false);
    }

    /// Decodes the picture the viewer is on, off the UI thread.
    fn open_picture(&mut self) {
        let Some(shot) = self.current().cloned() else { return };
        if self.full.as_ref().is_some_and(|(id, _)| *id == shot.id) {
            return;
        }
        self.full = None;
        if self.decoding {
            return;
        }
        self.decoding = true;
        let host = self.host.clone();
        std::thread::spawn(move || {
            let picture = image::load_from_memory(&shot.png).ok().map(|picture| pixels(picture.into_rgba8()));
            host.post(move |line| {
                line.decoding = false;
                if !line.viewing {
                    return;
                }
                if line.selected == shot.id {
                    line.full = picture.map(|picture| (shot.id, picture));
                } else {
                    // It moved on meanwhile.
                    line.open_picture();
                }
            });
        });
    }

    /// Back to the line, on the same snapshot.
    pub fn close_viewer(&mut self, keyboard: bool, tx: &mut Tx) {
        (self.viewing, self.full) = (false, None);
        self.select(self.selected, keyboard, tx);
    }

    /// Escape in the viewer. `focus_visible` doesn't say there that the keys are in use, and someone
    /// with the pointer who presses it is not on the print.
    pub fn escape_viewer(&mut self, tx: &mut Tx) {
        self.close_viewer(self.keys_in_viewer, tx);
    }

    pub fn remove(&mut self, id: u64, keyboard: bool, tx: &mut Tx) {
        let Some(index) = self.index(id) else { return };
        self.before_removal = id;
        self.snapshots.remove(id);
        (self.hovered, self.focused) = (None, None);
        self.rearrange(self.snapshots.kept());
        // Its successor takes its place, or else the one before it.
        match self.shots.get(index).or(self.shots.last()).map(|shot| shot.id) {
            Some(next) => {
                self.select(next, keyboard, tx);
                if self.viewing {
                    self.open_picture();
                }
            }
            None => {
                (self.viewing, self.full) = (false, None);
                tx.focus("undo", keyboard);
            }
        }
        self.animate(tx);
    }

    pub fn clear(&mut self, tx: &mut Tx) {
        self.before_removal = self.selected;
        self.snapshots.clear();
        (self.hovered, self.focused) = (None, None);
        self.rearrange(self.snapshots.kept());
        tx.focus("undo", tx.focus_visible());
    }

    pub fn undo(&mut self, keyboard: bool, tx: &mut Tx) {
        if self.removed == 0 {
            return;
        }
        let restored = self.snapshots.undo();
        (self.hovered, self.focused) = (None, None);
        self.rearrange(self.snapshots.kept());
        let selected = if restored.contains(&self.before_removal) { self.before_removal } else { self.selected };
        self.select(selected, keyboard, tx);
        if self.viewing {
            self.open_picture();
        }
    }

    fn tell(&mut self, id: u64, action: Action, worked: bool) {
        self.done = Some((id, action, worked));
        self.dones += 1;
        let (host, number) = (self.host.clone(), self.dones);
        std::thread::spawn(move || {
            std::thread::sleep(theme::FEEDBACK);
            // A later action has its own moment.
            host.post(move |line| {
                if line.dones == number {
                    line.done = None;
                }
            });
        });
    }

    /// Puts a snapshot on the computer's clipboard.
    pub fn copy(&mut self, id: u64) {
        let Some(shot) = self.shots.iter().find(|shot| shot.id == id).cloned() else { return };
        let host = self.host.clone();
        std::thread::spawn(move || {
            let copied = image::load_from_memory(&shot.png)
                .map_err(Into::into)
                .and_then(|picture| screen::copy_image(picture.into_rgba8()))
                .map_err(|error| eprintln!("copy failed: {error}"))
                .is_ok();
            host.post(move |line| line.tell(id, Action::Copy, copied));
        });
    }

    /// Writes a snapshot where the person says.
    pub fn save<S: BorrowMut<Clothesline> + 'static>(&mut self, id: u64, tx: &mut Tx) {
        let Some(shot) = self.shots.iter().find(|shot| shot.id == id).cloned() else { return };
        let options = FileDialogOptions {
            title: "Save snapshot".into(),
            file_name: Some(file_name(&shot)),
            ..Default::default()
        }
        .filter("PNG image", &["png"]);
        tx.save_file(options, move |state: &mut S, answer, _| {
            let line: &mut Clothesline = state.borrow_mut();
            let path = match answer {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(error) => {
                    eprintln!("could not ask where to save: {error}");
                    line.tell(id, Action::Save, false);
                    return;
                }
            };
            let host = line.host.clone();
            std::thread::spawn(move || {
                let saved = std::fs::write(path, &shot.png).map_err(|error| eprintln!("could not save: {error}")).is_ok();
                host.post(move |line| line.tell(id, Action::Save, saved));
            });
        });
    }

    /// What dragging a print or the picture in the viewer carries: the picture, and a file of it for
    /// what takes only files, such as a folder. The file is written if it is dropped there.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let shot = self.shots.iter().find(|shot| shot.id == id)?.clone();
        let item = DragItem::new().png(shot.png.to_vec());
        Some(item.promise_bytes(file_name(&shot), move || Ok(shot.png.to_vec())))
    }

    pub fn key<S: BorrowMut<Clothesline> + 'static>(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.keys_in_viewer |= self.viewing;
        // The snapshot the keys act on.
        let acted = if self.viewing { Some(self.selected) } else { self.focused.map(|(id, _)| id) };
        match event.key {
            Key::Escape => self.close(),
            // The first arrow only shows where the keyboard is.
            // `focus_visible` doesn't know yet that the keys are in use, so these say so.
            Key::Left | Key::Right if !self.viewing && self.focused.is_none() => self.step(0, true, tx),
            Key::Left => self.step(-1, true, tx),
            Key::Right => self.step(1, true, tx),
            Key::Home if !self.viewing => self.step(isize::MIN, true, tx),
            Key::End if !self.viewing => self.step(isize::MAX, true, tx),
            Key::Delete if !tx.key_repeat() => {
                if let Some(id) = acted {
                    self.remove(id, true, tx);
                }
            }
            _ if event.is_command('z') => self.undo(true, tx),
            _ if event.is_command('c') => self.copy(acted.unwrap_or(self.selected)),
            _ if event.is_command('s') => self.save::<S>(acted.unwrap_or(self.selected), tx),
            _ => return false,
        }
        true
    }
}

pub fn pixels(picture: image::RgbaImage) -> Pixels {
    let (width, height) = picture.dimensions();
    Pixels::from_rgba(width, height, picture.into_raw())
}

/// `Strayink-HHmm-NNN.png`, with the time it was taken and its number in the session.
fn file_name(shot: &Snapshot) -> String {
    format!("Strayink-{}-{:03}.png", shot.time.replace(':', ""), shot.id + 1)
}
