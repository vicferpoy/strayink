//! The clothesline as a piece that a view embeds: the snapshots hanging from a cord, and everything
//! that can be done with them.
//!
//! The view that embeds it keeps a [`Clothesline`] in its state, implements [`Embeds`] and gives it a
//! [`Host`]. It calls `show` when the line appears and `put_away` once it is gone, `changed` when the
//! snapshots change, `step` for every fixed step of a movement, `publish` once per frame and `key`
//! for every key, and lays out `view`.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use rune::{Color, Cx, DragItem, El, FileDialogOptions, Icon, Key, KeyEvent, Live, LiveShape, Phase, Pixels, Shape, Tx, WheelEvent};
use xcap::image;

use super::rope::{self, CORD_END, KNOTS, Rope};
use super::{Snapshot, Snapshots, art, line, theme};
use crate::screen;

/// What a snapshot's buttons do with it.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Copy,
    Save,
}

/// Something to do to the clothesline.
pub type Change = Box<dyn FnOnce(&mut Clothesline) + Send>;

/// What the clothesline needs from the view that embeds it, from any thread.
#[derive(Clone)]
pub struct Host {
    /// Makes a change later on the UI thread, then draws it.
    pub post: Arc<dyn Fn(Change) + Send + Sync>,
    /// Takes the line back.
    pub close: Arc<dyn Fn() + Send + Sync>,
}

impl Host {
    fn post(&self, change: impl FnOnce(&mut Clothesline) + Send + 'static) {
        (self.post)(Box::new(change));
    }
}

/// The state of a view that has the clothesline in it.
pub trait Embeds: 'static {
    fn line(&self) -> &Clothesline;
    fn line_mut(&mut self) -> &mut Clothesline;
    /// Something was done to the line: what has to move from it starts moving.
    fn moved(&mut self, tx: &mut Tx);
}

/// A print that exists: its picture and where it is. The view is bound to its place, so that
/// whatever moves the prints decides it, and moving them doesn't build the view again.
pub struct Print {
    pub picture: Pixels,
    /// The left of its slot on the line.
    pub slot: Live<[f32; 2]>,
    /// How far below its place at rest it hangs.
    pub drop: Live<[f32; 2]>,
    /// How far it is tipped, in radians.
    pub angle: Live<f32>,
}

impl Print {
    fn new(shot: &Snapshot) -> Self {
        Self { picture: pixels(shot.preview.clone()), slot: Live::new([0.0; 2]), drop: Live::new([0.0; 2]), angle: Live::new(0.0) }
    }
}

/// How a print rests, in radians.
pub fn resting_tilt(id: u64) -> f32 {
    theme::TILT[id as usize % theme::TILT.len()] * theme::RADIANS
}

/// The size of the print of a picture, its rim included.
pub fn print_size(width: u32, height: u32) -> [f32; 2] {
    let ratio = width as f32 / height as f32;
    [
        ((115.0 * ratio).round() + 6.0).clamp(108.0, 202.0),
        ((196.0 / ratio).round() + 6.0).clamp(62.0, 121.0),
    ]
}

/// Where each print starts along the row and how far the row can run, on a line `width` wide: a
/// short row is centered.
fn strip(shots: &[Arc<Snapshot>], width: f32) -> (Vec<f32>, f32) {
    let mut x = 0.0;
    let mut lefts: Vec<f32> = shots
        .iter()
        .map(|shot| {
            let left = x;
            x += print_size(shot.width, shot.height)[0] + theme::GAP;
            left
        })
        .collect();
    let span = (x - theme::GAP).max(0.0);
    let max = (span + 2.0 * theme::STRIP_END - width).max(0.0);
    let start = if max > 0.0 { theme::STRIP_END } else { (width - span) / 2.0 };
    lefts.iter_mut().for_each(|left| *left += start);
    (lefts, max)
}

pub struct Clothesline {
    host: Host,
    snapshots: Snapshots,
    /// Set from `show` to `put_away`.
    out: bool,
    /// The snapshots on the line, oldest first.
    pub shots: Vec<Arc<Snapshot>>,
    /// How many Undo would bring back.
    pub removed: usize,
    /// The one that was used last.
    selected: u64,
    pub hovered: Option<u64>,
    /// The one the keyboard is on, once it has been used.
    pub cursor: Option<u64>,
    /// Whether it is asking before clearing everything.
    pub confirming: bool,
    /// How many arrived out of sight since the newest end was last looked at.
    pub arrived: usize,
    /// Set while the system asks where to save.
    pub saving: bool,
    /// How wide the line is.
    pub width: f32,
    rope: Rope,
    /// The cord and its two ends.
    pub wire: LiveShape,
    /// Where the handle of the scrollbar is.
    pub handle: Live<[f32; 2]>,
    /// How far above its place the cord with its prints still is, and how solid the header and what
    /// is read under the prints are.
    pub rail: Live<[f32; 2]>,
    pub titles: Live<f32>,
    pub readout: Live<f32>,
    /// The prints that exist, which are the ones the view draws.
    pub prints: HashMap<u64, Print>,
    /// Whether the line is down and the row at rest, which a print needs to straighten.
    calm: bool,
    /// What was just done with a snapshot and whether it worked, shown on its button for a moment.
    done: Option<(u64, Action, bool)>,
    dones: u64,
    /// Whether the system asks for less motion.
    reduced: Cell<bool>,
}

impl Clothesline {
    pub fn new(snapshots: Snapshots, host: Host) -> Self {
        Self {
            host,
            snapshots,
            out: false,
            shots: Vec::new(),
            removed: 0,
            selected: 0,
            hovered: None,
            cursor: None,
            confirming: false,
            arrived: 0,
            saving: false,
            width: 1000.0,
            rope: Rope::default(),
            wire: LiveShape::default(),
            handle: Live::new([0.0; 2]),
            rail: Live::new([0.0; 2]),
            titles: Live::new(0.0),
            readout: Live::new(0.0),
            prints: HashMap::new(),
            calm: false,
            done: None,
            dones: 0,
            reduced: Cell::new(false),
        }
    }

    /// The line itself, `width` by `depth` points.
    pub fn view<S: Embeds>(&self, cx: &mut Cx<S>) -> El {
        self.reduced.set(cx.is_reduced_motion());
        line::view::<S>(self)
    }

    /// Takes the line back.
    pub fn close(&self) {
        (self.host.close)();
    }

    /// Whether it is showing or on its way.
    pub fn out(&self) -> bool {
        self.out
    }

    /// Whether it has more prints than fit, and so a scrollbar.
    pub fn scrolls(&self) -> bool {
        self.rope.max() > 0.0
    }

    /// How far down it reaches.
    pub fn depth(&self) -> f32 {
        if self.scrolls() { theme::DEPTH_SCROLLING } else { theme::DEPTH }
    }

    /// Starts letting the line out, `width` wide, at its newest end.
    pub fn show(&mut self, width: f32) {
        if !self.out {
            (self.hovered, self.cursor, self.done, self.confirming, self.arrived) = (None, None, None, false, 0);
            self.out = true;
            self.width = width;
            self.shots = self.snapshots.kept();
            self.removed = self.snapshots.removed();
            self.selected = self.shots.last().map_or(0, |shot| shot.id);
            self.hang();
            self.rope.jump(self.rope.max());
        }
        self.rope.set_down(true);
    }

    /// Lets it start going away.
    pub fn retract(&mut self) {
        (self.hovered, self.cursor, self.confirming) = (None, None, false);
        self.rope.set_down(false);
    }

    /// Drops everything that was only needed while it showed.
    pub fn put_away(&mut self) {
        self.out = false;
        self.done = None;
        self.shots.clear();
        self.prints.clear();
        self.rope = Rope::default();
    }

    /// Fits the line to a width.
    pub fn fit(&mut self, width: f32) {
        if self.out && self.width != width {
            self.width = width;
            self.hang();
            self.settle();
        }
    }

    fn hang(&mut self) {
        let (lefts, max) = strip(&self.shots, self.width);
        let prints = self.shots.iter().zip(lefts).map(|(shot, left)| {
            let [width, height] = print_size(shot.width, shot.height);
            rope::Print { id: shot.id, left, width, height, rest: resting_tilt(shot.id) }
        });
        self.rope.hang(self.width, max, prints);
        if self.reduced.get() {
            self.settle();
        }
    }

    /// One fixed step of the movement.
    pub fn step(&mut self) {
        if self.out {
            self.rope.step();
        }
    }

    /// Lands where it was going, at rest.
    pub fn settle(&mut self) {
        if self.out {
            self.rope.settle();
        }
    }

    /// Tells it that the bar it hangs from moved.
    pub fn push(&mut self, x: f32, y: f32) {
        if self.out && !self.reduced.get() {
            self.rope.push(x, y);
        }
    }

    /// Moves the elements to where things are now, with the line `portion` of the way out. True if
    /// the view has to be built again: the prints that exist move without that.
    pub fn publish(&mut self, portion: f32) -> bool {
        if !self.out {
            return false;
        }
        let calm = portion > 1.0 - 4.0 / theme::DEPTH
            && (self.rope.goal() - self.rope.scroll()).abs() < 2.0
            && self.rope.ends().abs() <= 1.0;
        let calm_changed = std::mem::replace(&mut self.calm, calm) != calm;
        self.rope.lift(self.hovered.filter(|_| calm));

        let (width, ends) = (self.width, self.rope.ends());
        let rail = (portion - 1.0) * theme::RAIL_TRAVEL;
        self.rail.set([0.0, rail]);
        // The title comes as the screws pass under it, and the rest as the line arrives.
        self.titles.set(smooth((theme::ROPE + ends + rail - 43.0) / 18.0));
        self.readout.set(smooth((portion - 0.875) / 0.125));
        let points: Vec<[f32; 2]> =
            (0..KNOTS).map(|i| [self.rope.knot_x(i), theme::ROPE + self.rope.knots()[i]]).collect();
        self.wire.update(|shape| draw_wire(shape, points, [CORD_END, width - CORD_END], theme::ROPE + ends));
        let handle = self.handle_width();
        let at = if self.rope.max() > 0.0 { self.rope.scroll() / self.rope.max() } else { 0.0 };
        self.handle.set([at * (self.track_width() - handle), 0.0]);

        // The ones in sight and their neighbors, and the one the keyboard is on.
        let in_sight = |index: &usize| {
            let left = self.rope.pose(*index).left;
            left <= width + 34.0 && left + print_size(self.shots[*index].width, self.shots[*index].height)[0] >= -22.0
        };
        let count = self.shots.len();
        let first = (0..count).find(in_sight).map_or(0, |index| index.saturating_sub(1));
        let end = (0..count).rfind(in_sight).map_or(0, |index| (index + 2).min(count));
        let cursor = self.cursor.and_then(|id| self.index(id)).filter(|index| !(first..end).contains(index));
        let built: Vec<usize> = (first..end).chain(cursor).collect();

        let before = self.prints.len();
        self.prints.retain(|id, _| built.iter().any(|&index| self.shots[index].id == *id));
        let mut changed = self.prints.len() != before;
        for index in built {
            let shot = &self.shots[index];
            let pose = self.rope.pose(index);
            let print = self.prints.entry(shot.id).or_insert_with(|| {
                changed = true;
                Print::new(shot)
            });
            print.slot.set([pose.left - theme::SLOT_SIDE, 0.0]);
            print.drop.set([0.0, pose.drop]);
            print.angle.set(resting_tilt(shot.id) + pose.swing);
        }
        changed || calm_changed
    }

    /// Whether the line is down and the row at rest.
    pub fn calm(&self) -> bool {
        self.calm
    }

    /// Whether the system asks for less motion.
    pub fn reduced(&self) -> bool {
        self.reduced.get()
    }

    /// The width of the scrollbar's track, and of its handle.
    pub fn track_width(&self) -> f32 {
        self.width - 2.0 * theme::TRACK_SIDE
    }

    pub fn handle_width(&self) -> f32 {
        (self.track_width() * self.width / (self.width + self.rope.max())).round().max(42.0)
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.shots.iter().position(|shot| shot.id == id)
    }

    fn at_newest(&self) -> bool {
        self.rope.goal() >= self.rope.max() - 1.0
    }

    /// Whether a print is straightened, with its buttons under it.
    pub fn is_hot(&self, id: u64) -> bool {
        // Prints passing under the pointer, or still falling, don't straighten.
        (self.hovered == Some(id) && self.calm)
            || self.cursor == Some(id)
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

    pub fn run<S: Embeds>(&mut self, action: Action, id: u64, tx: &mut Tx) {
        self.selected = id;
        match action {
            Action::Copy => self.copy(id),
            Action::Save => self.save::<S>(id, tx),
        }
    }

    /// Takes in a snapshot that was added, removed or brought back.
    pub fn changed(&mut self) -> bool {
        if !self.out {
            return false;
        }
        let kept = self.snapshots.kept();
        self.removed = self.snapshots.removed();
        if kept.iter().map(|shot| shot.id).eq(self.shots.iter().map(|shot| shot.id)) {
            return false;
        }
        // The newest end is followed only by someone who is looking at it and using nothing.
        let follow = self.at_newest() && self.hovered.is_none() && self.cursor.is_none();
        let arrived: Vec<u64> = kept
            .iter()
            .map(|shot| shot.id)
            .filter(|id| self.shots.last().is_none_or(|newest| *id > newest.id))
            .collect();
        self.shots = kept;
        self.confirming &= !self.shots.is_empty();
        self.hovered = self.hovered.filter(|id| self.index(*id).is_some());
        self.cursor = self.cursor.filter(|id| self.index(*id).is_some());
        self.hang();
        let Some(&newest) = arrived.last() else { return true };
        if self.rope.ends() > -10.0 && !self.reduced.get() {
            for &id in &arrived {
                self.rope.knock(id, theme::ARRIVAL);
            }
        }
        match follow {
            true => {
                self.selected = newest;
                self.run_to(self.rope.max());
            }
            false if self.rope.max() > 0.0 => self.arrived += arrived.len(),
            false => {}
        }
        true
    }

    fn run_to(&mut self, to: f32) {
        match self.reduced.get() {
            true => self.rope.jump(to),
            false => self.rope.run_to(to),
        }
        self.saw_newest();
    }

    fn drag_to(&mut self, to: f32) {
        match self.reduced.get() {
            true => self.rope.jump(to),
            false => self.rope.drag_to(to),
        }
        self.saw_newest();
    }

    fn saw_newest(&mut self) {
        if self.at_newest() {
            self.arrived = 0;
        }
    }

    /// Runs to the newest snapshot.
    pub fn latest(&mut self) {
        self.run_to(self.rope.max());
    }

    /// Runs the row until a print is well in sight.
    fn bring(&mut self, id: u64) {
        let Some(index) = self.index(id) else { return };
        let (lefts, _) = strip(&self.shots, self.width);
        let width = print_size(self.shots[index].width, self.shots[index].height)[0];
        let (least, most) = (lefts[index] + width + theme::STRIP_END - self.width, lefts[index] - theme::STRIP_END);
        self.run_to(self.rope.goal().clamp(least.min(most), most));
    }

    /// The wheel or a trackpad over the line, on either axis.
    pub fn wheel(&mut self, event: WheelEvent) {
        // The wheel says where content moves to, so scrolling down reports a negative distance.
        let delta = -if event.dx.abs() > event.dy.abs() { event.dx } else { event.dy };
        if delta == 0.0 || !self.scrolls() || self.confirming {
            return;
        }
        // A trackpad moves the row itself, with the momentum the system gives it.
        match event.notch {
            true => self.run_to(self.rope.goal() + delta * if delta.abs() >= 90.0 { 3.0 } else { 1.0 }),
            false => self.drag_to(self.rope.goal() + delta),
        }
    }

    /// The pointer pulling the bare cord.
    pub fn pull(&mut self, drag: &mut rune::Drag) {
        match drag.phase {
            Phase::Down => drag.data = self.rope.scroll(),
            Phase::Move => self.drag_to(drag.data - drag.dx),
            Phase::Up => {}
        }
    }

    /// The pointer on the scrollbar: a press off the handle brings the handle to it.
    pub fn scrub(&mut self, drag: &mut rune::Drag) {
        let room = (self.track_width() - self.handle_width()).max(1.0);
        let per = self.rope.max() / room;
        match drag.phase {
            Phase::Down => {
                let handle = self.rope.scroll() / per.max(f32::EPSILON);
                if drag.x < handle || drag.x > handle + self.handle_width() {
                    self.drag_to((drag.x - self.handle_width() / 2.0) * per);
                }
                drag.data = self.rope.goal();
            }
            Phase::Move => self.drag_to(drag.data + drag.dx * per),
            Phase::Up => {}
        }
    }

    pub fn hover(&mut self, id: u64, over: bool) {
        if over {
            self.hovered = Some(id);
            if self.calm && !self.reduced.get() {
                self.rope.knock(id, theme::HOVERED);
            }
        } else if self.hovered == Some(id) {
            self.hovered = None;
        }
    }

    pub fn remove(&mut self, id: u64) {
        let Some(index) = self.index(id) else { return };
        self.snapshots.remove(id);
        self.hovered = None;
        // Its successor takes the keyboard's place, or else the one before it.
        let had_cursor = self.cursor.is_some();
        self.changed();
        let next = self.shots.get(index).or(self.shots.last()).map(|shot| shot.id);
        self.cursor = next.filter(|_| had_cursor);
        self.selected = next.unwrap_or(0);
    }

    /// Asks before clearing everything, or stops asking.
    pub fn ask(&mut self, ask: bool) {
        self.confirming = ask && !self.shots.is_empty();
    }

    pub fn clear(&mut self) {
        self.snapshots.clear();
        (self.hovered, self.cursor, self.confirming, self.arrived) = (None, None, false, 0);
        self.changed();
    }

    pub fn undo(&mut self) {
        if self.removed == 0 {
            return;
        }
        let restored = self.snapshots.undo();
        self.hovered = None;
        self.changed();
        if let Some(&id) = restored.last() {
            self.selected = id;
            self.cursor = self.cursor.map(|_| id);
            self.bring(id);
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
    pub fn save<S: Embeds>(&mut self, id: u64, tx: &mut Tx) {
        let Some(shot) = self.shots.iter().find(|shot| shot.id == id).cloned() else { return };
        let options = FileDialogOptions {
            title: "Save snapshot".into(),
            file_name: Some(file_name(&shot)),
            ..Default::default()
        }
        .filter("PNG image", &["png"]);
        self.saving = true;
        tx.save_file(options, move |state: &mut S, answer, _| {
            let line = state.line_mut();
            line.saving = false;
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

    /// What dragging a print carries: the picture, and a file of it for what takes only files, such
    /// as a folder. The file is written if it is dropped there.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let shot = self.shots.iter().find(|shot| shot.id == id)?.clone();
        let item = DragItem::new().png(shot.png.to_vec());
        Some(item.promise_bytes(file_name(&shot), move || Ok(shot.png.to_vec())))
    }

    /// Moves the keyboard `delta` prints along, without wrapping. The first time only shows where it
    /// is.
    fn walk(&mut self, delta: isize) {
        let from = self.cursor.and_then(|id| self.index(id));
        let at = match from {
            Some(at) => at.saturating_add_signed(delta),
            None if delta == isize::MIN => 0,
            None if delta == isize::MAX => usize::MAX,
            None => self.index(self.selected).unwrap_or(usize::MAX),
        };
        let Some(shot) = self.shots.get(at.min(self.shots.len().saturating_sub(1))) else { return };
        let id = shot.id;
        (self.cursor, self.selected) = (Some(id), id);
        self.bring(id);
    }

    /// What a key does to the line.
    pub fn key<S: Embeds>(&mut self, event: &KeyEvent, repeat: bool, tx: &mut Tx) {
        // The snapshot the keys act on.
        let acted = self.cursor.or(Some(self.selected)).filter(|id| self.index(*id).is_some());
        match event.key {
            Key::Escape if self.confirming => self.confirming = false,
            Key::Escape => self.close(),
            Key::Enter if self.confirming => self.clear(),
            _ if self.confirming => {}
            Key::Left => self.walk(-1),
            Key::Right => self.walk(1),
            Key::Home => self.walk(isize::MIN),
            Key::End => self.walk(isize::MAX),
            Key::Delete if !repeat => {
                if let Some(id) = self.cursor {
                    self.remove(id);
                }
            }
            _ if event.is_command('z') => self.undo(),
            _ if event.is_command('c') => {
                if let Some(id) = acted {
                    self.copy(id);
                }
            }
            _ if event.is_command('s') => {
                if let Some(id) = acted {
                    self.save::<S>(id, tx);
                }
            }
            _ => {}
        }
    }
}

/// From 0 to 1, easing at both ends.
fn smooth(at: f32) -> f32 {
    let at = at.clamp(0.0, 1.0);
    at * at * (3.0 - 2.0 * at)
}

/// The cord through its knots, with a screw at each end.
fn draw_wire(shape: Shape, points: Vec<[f32; 2]>, ends: [f32; 2], height: f32) -> Shape {
    ends.into_iter().fold(shape.stroke(points, 1.6, Color::srgb(theme::CORD)), |shape, x| {
        [(4.5, 0x858a90), (3.5, 0x34383c), (1.8, 0xd2d5d9)].into_iter().fold(shape, |shape, (radius, color)| {
            shape.rounded_rect([x - radius, height - radius, 2.0 * radius, 2.0 * radius], radius, Color::srgb(color))
        })
    })
}

pub fn pixels(picture: image::RgbaImage) -> Pixels {
    let (width, height) = picture.dimensions();
    Pixels::from_rgba(width, height, picture.into_raw())
}

/// `Inkpane-HHmm-NNN.png`, with the time it was taken and its number in the session.
fn file_name(shot: &Snapshot) -> String {
    format!("Inkpane-{}-{:03}.png", shot.time.replace(':', ""), shot.id + 1)
}
