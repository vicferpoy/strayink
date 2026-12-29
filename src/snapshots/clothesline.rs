//! The clothesline as a piece that a view embeds: the snapshots hanging from a cord, and everything
//! that can be done with them.
//!
//! The view that embeds it keeps a [`Clothesline`] in its state, implements [`Embeds`] and gives it a
//! [`Host`] and the [`Setting`] it hangs in. It calls `show` when the line appears and `put_away`
//! once it is gone, `changed` when the snapshots change, `step` for every fixed step of a movement,
//! `publish` once per frame and `key` for every key, and lays out `view`. It also opens the viewer,
//! from `pose` and `scene`, tells the line what was done there with `heard`, and calls `landed` once
//! the picture is back.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use rune::{
    ClipboardContent, ClipboardImage, Color, Cx, DragItem, El, FileDialogOptions, Icon, Key, KeyEvent,
    Live, LiveShape, Phase, Pixels, Shape, Tx, WheelEvent,
};
use xcap::image;

use super::rope::{self, CORD_END, KNOTS, Rope};
use super::theme::{self, Setting};
use super::viewer::{Event, Plane, Pose, Scene};
use super::{Snapshot, Snapshots, art, line};
use crate::control::style;
use crate::spring::{Spring, smooth};

/// What a snapshot's buttons do with it.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Copy,
    Save,
}

/// Something to do to the clothesline.
pub type Change = Box<dyn FnOnce(&mut Clothesline) + Send>;

#[cfg(target_os = "linux")]
pub(super) type Save = Arc<dyn Fn(Arc<Snapshot>) + Send + Sync>;

/// What the clothesline needs from the view that embeds it, from any thread.
#[derive(Clone)]
pub struct Host {
    #[cfg(target_os = "linux")]
    pub save_in_control: Option<Save>,
    pub runtime: tokio::runtime::Handle,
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
    #[cfg(target_os = "linux")]
    const OVERLAY: bool = false;

    fn line(&self) -> &Clothesline;
    fn line_mut(&mut self) -> &mut Clothesline;
    /// Opens a snapshot in the viewer, asked with the keyboard or the pointer.
    fn open(&mut self, id: u64, keys: bool, tx: &mut Tx);
    /// Something was done to the line: what has to move from it starts moving.
    fn moved(&mut self, tx: &mut Tx);
}

/// A print that exists: its picture and where it is. The view is bound to its place, so that
/// whatever moves the prints decides it, and moving them doesn't build the view again.
pub struct Print {
    shot: Arc<Snapshot>,
    /// Marked when published this frame, including while leaving.
    keep: bool,
    pub picture: Pixels,
    pub fall: Live<[f32; 2]>,
    pub opacity: Live<f32>,
    /// The left of its slot on the line.
    pub slot: Live<[f32; 2]>,
    /// How far below its place at rest it hangs.
    pub drop: Live<[f32; 2]>,
    /// How far it is tipped, in radians.
    pub angle: Live<f32>,
    /// Scale and straightening share one spring so a flight can start partway through either.
    lift: Spring,
    target: f32,
    pub scale: Live<f32>,
    pub straighten: Live<f32>,
}

impl Print {
    fn new(shot: &Arc<Snapshot>) -> Self {
        Self {
            shot: shot.clone(),
            keep: false,
            picture: shot.preview.clone(),
            slot: Live::new([0.0; 2]),
            drop: Live::new([0.0; 2]),
            angle: Live::new(0.0),
            lift: Spring::default(),
            target: 0.0,
            scale: Live::new(1.0),
            straighten: Live::new(0.0),
            fall: Live::new([0.0; 2]),
            opacity: Live::new(1.0),
        }
    }

    fn lifting(&self) -> bool {
        (self.lift.at - self.target).abs() > 0.001 || self.lift.velocity.abs() > 0.02
    }

    fn show_lift(&self, blend: f32) {
        let lift = self.lift.shown(blend);
        self.scale.set(1.0 + lift * (theme::LIFT - 1.0));
        self.straighten.set(-resting_tilt(self.shot.id) * lift);
    }

    fn settle_lift(&mut self) {
        self.lift = Spring::rest(self.target);
        self.show_lift(1.0);
    }

    fn publish(&mut self, pose: rope::Pose) {
        self.keep = true;
        self.slot.set([pose.left - theme::SLOT_SIDE, 0.0]);
        self.drop.set([0.0, pose.drop]);
        self.angle.set(resting_tilt(self.shot.id) + pose.swing);
        self.fall.set([0.0, theme::FALL * pose.fall]);
        self.opacity.set(1.0 - pose.fall);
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

/// See [`Clothesline::stamp`].
pub type Stamp = (Option<u64>, Option<usize>, usize, bool, usize, Option<(&'static str, &'static str)>);

pub struct Clothesline {
    host: Host,
    snapshots: Snapshots,
    pub setting: Setting,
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
    /// The one the viewer is on, from the press on its print until the picture is back in it.
    viewing: Option<u64>,
    /// The print whose paper is in the viewer, and so is not drawn on the line.
    pub away: Option<u64>,
    /// The picture the viewer is on in full, once decoded, reusing one handle so its atlas slot
    /// is reused across photos instead of accumulating one page per photo.
    full_id: Option<u64>,
    full_loaded: bool,
    full_pixels: Pixels,
    decoding: bool,
    /// How wide the line is.
    pub width: f32,
    rope: Rope,
    /// The cord and its two ends.
    pub wire: LiveShape,
    last_wire: Option<(f32, f32, [f32; KNOTS])>,
    points: Vec<[f32; 2]>,
    /// Where the handle of the scrollbar is.
    pub handle: Live<[f32; 2]>,
    /// How far above its place the cord with its prints still is, and how solid its own header,
    /// what is read under the prints and the scrollbar are.
    pub rail: Live<[f32; 2]>,
    pub titles: Live<f32>,
    pub readout: Live<f32>,
    pub scroller: Live<f32>,
    /// What `rail` was last set to, for `pose`.
    railed: f32,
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
    pub fn new(snapshots: Snapshots, host: Host, setting: Setting) -> Self {
        Self {
            host,
            snapshots,
            setting,
            out: false,
            shots: Vec::new(),
            removed: 0,
            selected: 0,
            hovered: None,
            cursor: None,
            confirming: false,
            arrived: 0,
            saving: false,
            viewing: None,
            away: None,
            full_id: None,
            full_loaded: false,
            full_pixels: Pixels::new(),
            decoding: false,
            width: 1000.0,
            rope: Rope::default(),
            wire: LiveShape::default(),
            last_wire: None,
            points: Vec::with_capacity(KNOTS),
            handle: Live::new([0.0; 2]),
            rail: Live::new([0.0; 2]),
            titles: Live::new(0.0),
            readout: Live::new(0.0),
            scroller: Live::new(0.0),
            railed: 0.0,
            prints: HashMap::new(),
            calm: false,
            done: None,
            dones: 0,
            reduced: Cell::new(false),
        }
    }

    /// The line itself, `width` points by the deepest it reaches, which says `empty` while nothing
    /// hangs from it.
    pub fn view<S: Embeds>(&self, empty: &'static str, cx: &mut Cx<S>) -> El {
        self.set_reduced(cx.is_reduced_motion());
        line::view::<S>(self, empty)
    }

    pub fn set_reduced(&self, reduced: bool) {
        self.reduced.set(reduced);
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

    /// The furthest down it reaches from the bar, which is how much room its view takes there.
    pub const DEEPEST: f32 = theme::BAR.depth[1];

    /// How far down it shows: a row that starts to run makes room for its scrollbar.
    pub fn depth(&self) -> f32 {
        let [depth, scrolling] = self.setting.depth;
        depth + (scrolling - depth) * self.rope.scrollbar()
    }

    /// Which moment between the last two steps is shown, from 0 to 1. Set it before reading where
    /// things are.
    pub fn show_at(&mut self, blend: f32) {
        self.rope.show_at(blend);
        for print in self.prints.values() {
            print.show_lift(blend);
        }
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

    /// Releases the decoded full-size picture once no viewer is showing it.
    pub fn free_full(&mut self) {
        if self.viewing.is_none() && std::mem::take(&mut self.full_loaded) {
            self.full_pixels.set(0, 0, Vec::new());
        }
    }

    /// Drops everything that was only needed while it showed.
    pub fn put_away(&mut self) {
        self.out = false;
        self.done = None;
        (self.viewing, self.away, self.full_id) = (None, None, None);
        self.free_full();
        self.shots.clear();
        self.prints.clear();
        self.last_wire = None;
        self.rope = Rope::default();
    }

    /// A change of height alone can move the cord without changing any of its knots.
    pub fn fit_bar(&mut self, width: f32, short: bool) {
        let setting = if short { theme::SHORT_BAR } else { theme::BAR };
        if self.setting.cord != setting.cord {
            self.setting = setting;
            self.last_wire = None;
        }
        if self.out && self.width != width {
            self.width = width;
            self.hang();
            self.settle();
        }
    }

    /// Hangs it again at a width, without stopping what moves. A row that was at its newest end
    /// stays there.
    pub fn rehang(&mut self, width: f32) {
        if self.out && self.width != width {
            let newest = self.at_newest();
            self.width = width;
            self.hang();
            if newest {
                self.rope.jump(self.rope.max());
            }
        }
    }

    /// Puts the keyboard on the newest snapshot, for a line that was let out with a key.
    pub fn focus_newest(&mut self) {
        self.cursor = self.shots.last().map(|shot| shot.id);
    }

    fn hang(&mut self) {
        let (lefts, max) = strip(&self.shots, self.width);
        let prints = self.shots.iter().zip(lefts).map(|(shot, left)| {
            let [width, height] = print_size(shot.width, shot.height);
            rope::Print { id: shot.id, left, width, height, rest: resting_tilt(shot.id) }
        });
        self.rope.hang(self.width, max, prints);
        self.saw_newest();
        if self.reduced.get() {
            self.settle();
        }
    }

    /// One fixed step of the movement.
    pub fn step(&mut self) {
        if self.out {
            self.rope.step();
            for print in self.prints.values_mut().filter(|print| print.lifting()) {
                print.lift.step(print.target, (theme::SETTLE.stiffness(), theme::SETTLE.damping()));
                if !print.lifting() {
                    print.lift = Spring::rest(print.target);
                }
            }
        }
    }

    pub fn is_moving(&self) -> bool {
        self.out && (self.rope.is_moving() || self.prints.values().any(Print::lifting))
    }

    /// Lands where it was going, at rest.
    pub fn settle(&mut self) {
        if self.out {
            self.rope.settle();
            for print in self.prints.values_mut() {
                print.settle_lift();
            }
            // Always draw the exact final shape, even if the last step was imperceptible.
            self.last_wire = None;
        }
    }

    /// Tells it that the bar it hangs from moved.
    pub fn push(&mut self, x: f32, y: f32) {
        if self.out && !self.reduced.get() {
            self.rope.push(x, y);
        }
    }

    /// Undo lasts until the line closes, including a move between hosts.
    pub fn forget(&self) {
        self.snapshots.forget_removed();
    }

    /// [`Self::publish`] for a line `portion` of the way out of the bar.
    pub fn publish_from_bar(&mut self, portion: f32) -> bool {
        self.publish(portion, (portion - 1.0) * theme::RAIL_TRAVEL, smooth((portion - 0.875) / 0.125))
    }

    /// Moves the elements to where things are now, with the line `portion` of the way out, the cord
    /// `rail` points below its place and the scrollbar `scroller` solid. True if the view has to be
    /// built again: the prints that exist move without that.
    pub fn publish(&mut self, portion: f32, rail: f32, scroller: f32) -> bool {
        if !self.out {
            return false;
        }
        let calm = portion > 1.0 - 4.0 / self.setting.depth[0]
            && (self.rope.goal() - self.rope.scroll()).abs() < 2.0
            && self.rope.ends().abs() <= 1.0;
        let calm_changed = std::mem::replace(&mut self.calm, calm) != calm;
        self.rope.lift(self.hovered.filter(|_| calm));

        let ends = self.rope.ends();
        self.railed = rail;
        self.rail.set([0.0, rail]);
        // The title comes as the screws pass under it, and the rest as the line arrives.
        self.titles.set(smooth(1.0 + (ends + rail) / 18.0));
        let readout = smooth((portion - 0.875) / 0.125);
        let empty = if self.shots.is_empty() {
            self.rope.leaving().map(|(_, pose)| pose.fall).fold(1.0, f32::min)
        } else {
            1.0
        };
        self.readout.set(readout * empty);
        self.scroller.set(scroller);
        self.publish_wire();
        let handle = self.handle_width();
        let at = if self.rope.max() > 0.0 { self.rope.scroll() / self.rope.max() } else { 0.0 };
        self.handle.set([at * (self.track_width() - handle), 0.0]);

        // The ones in sight and their neighbors, and the one the keyboard is on.
        let visible = self.rope.visible();
        let cursor = self.cursor.and_then(|id| self.index(id)).filter(|index| !visible.contains(index));
        let before = self.prints.len();
        let mut changed = false;
        for index in visible.chain(cursor) {
            let shot = &self.shots[index];
            let pose = self.rope.pose(index);
            let target = if self.is_hot(shot.id) { 1.0 } else { 0.0 };
            let print = self.prints.entry(shot.id).or_insert_with(|| {
                changed = true;
                Print::new(shot)
            });
            print.target = target;
            if self.reduced.get() || self.away == Some(shot.id) {
                print.settle_lift();
            }
            print.publish(pose);
        }
        for (id, pose) in self.rope.leaving() {
            if let Some(print) = self.prints.get_mut(&id) {
                print.publish(pose);
            }
        }
        self.prints.retain(|_, print| std::mem::take(&mut print.keep));
        changed || self.prints.len() != before || calm_changed
    }

    fn publish_wire(&mut self) {
        let (width, ends, knots) = (self.width, self.rope.ends(), self.rope.knots());
        if let Some((old_width, old_ends, old_knots)) = self.last_wire
            && (width - old_width).abs() < 0.02 && (ends - old_ends).abs() < 0.02
            && knots.iter().zip(old_knots).all(|(y, old)| (y - old).abs() < 0.02)
        {
            return;
        }
        self.last_wire = Some((width, ends, knots));
        let cord = self.setting.cord;
        self.points.clear();
        self.points.extend(knots.into_iter().enumerate().map(|(i, y)| [self.rope.knot_x(i), cord + y]));
        self.wire.update(|shape| draw_wire(shape, &self.points, [CORD_END, width - CORD_END], cord + ends));
    }

    pub fn leaving(&self) -> impl Iterator<Item = &Arc<Snapshot>> {
        self.rope.leaving().filter_map(|(id, _)| self.prints.get(&id).map(|print| &print.shot))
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

    pub(super) fn index(&self, id: u64) -> Option<usize> {
        self.shots.binary_search_by_key(&id, |shot| shot.id).ok()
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
            (Action::Copy, None) => (&style::COPY, "Copy"),
            (Action::Save, None) => (&style::SAVE, "Save as…"),
            (Action::Copy, Some(true)) => (&style::CHECK, "Copied"),
            (Action::Save, Some(true)) => (&style::CHECK, "Saved"),
            (Action::Copy, Some(false)) => (&style::ALERT, "Couldn’t copy. Try Save as…"),
            (Action::Save, Some(false)) => (&style::ALERT, "Couldn’t save. Try again."),
        }
    }

    pub fn viewing(&self) -> Option<u64> {
        self.viewing
    }

    /// Takes a snapshot to the viewer.
    pub fn view_picture(&mut self, id: u64) {
        if self.index(id).is_none() {
            return;
        }
        (self.viewing, self.selected, self.confirming) = (Some(id), id, false);
        self.open_picture();
    }

    /// Keep a hovered print straight and enlarged until the viewer has taken its pose.
    pub fn take_paper(&mut self) {
        self.away = self.viewing;
        self.hovered = None;
    }

    /// Where a print is as it shows, from the top left corner of the line.
    pub fn pose(&self, id: u64) -> Option<Pose> {
        let index = self.index(id)?;
        let shot = &self.shots[index];
        let [width, height] = print_size(shot.width, shot.height);
        let at = self.rope.pose(index);
        let swing = resting_tilt(id) + at.swing;
        // Take off from the last frame. On return the hidden paper is already at its target.
        let (angle, scale) = match self.prints.get(&id) {
            Some(print) if self.away != Some(id) => (swing + print.straighten.get(), print.scale.get()),
            _ if self.is_hot(id) => (at.swing, theme::LIFT),
            _ => (swing, 1.0),
        };
        let top = self.setting.cord + theme::PRINT_Y + self.railed;
        let pivot = [at.left + width / 2.0, top + at.drop - theme::PIVOT];
        let below = |angle: f32, far: f32| [pivot[0] - far * angle.sin(), pivot[1] + far * angle.cos()];
        Some(Pose {
            center: below(angle, scale * (height / 2.0 + theme::PIVOT) + theme::FALL * at.fall),
            size: [width * scale, height * scale],
            angle,
            scale,
            peg: below(swing, theme::PIVOT - art::PEG_ABOVE + art::PEG.1 / 2.0),
            peg_angle: swing + peg_tilt(id),
        })
    }

    /// What the viewer shows now. Its pose is relative to the line.
    pub fn scene(&self) -> Option<Scene> {
        let id = self.viewing?;
        let current = self.index(id)?;
        let planes = (current.saturating_sub(1)..(current + 2).min(self.shots.len()))
            .map(|index| {
                let shot = self.shots[index].clone();
                let preview = shot.preview.clone();
                Plane { index, shot, preview }
            })
            .collect();
        Some(Scene {
            #[cfg(target_os = "linux")]
            save_in_control: self.host.save_in_control.clone(),
            origin: self.pose(id)?,
            current,
            total: self.shots.len(),
            planes,
            full: self.full_id.filter(|&full| full == id).map(|id| (id, self.full_pixels.clone())),
            removed: self.removed,
            copy: self.face(id, Action::Copy),
            save: self.face(id, Action::Save),
        })
    }

    /// Changes when the viewer has something new to show.
    pub fn stamp(&self) -> Stamp {
        let id = self.viewing;
        let faces = id.map(|id| (self.face(id, Action::Copy).1, self.face(id, Action::Save).1));
        let full = self.full_id.is_some();
        (id, id.and_then(|id| self.index(id)), self.shots.len(), full, self.removed, faces)
    }

    /// Has the row where a print is in sight, at rest. It is for while the viewer covers it.
    fn stage(&mut self, id: u64) {
        self.bring(id);
        self.settle();
    }

    /// The system answered where to save, and the file was written or not.
    pub fn saved(&mut self, id: u64, saved: Option<bool>) {
        self.saving = false;
        if let Some(saved) = saved {
            self.tell(id, Action::Save, saved);
        }
    }

    #[cfg(target_os = "linux")]
    pub fn saved_from_bar(&mut self, id: u64, saved: bool) {
        self.selected = id;
        self.bring(id);
        self.tell(id, Action::Save, saved);
    }

    /// Moves the viewer `delta` snapshots along, without wrapping.
    pub fn look(&mut self, delta: isize) {
        let Some(from) = self.viewing.and_then(|id| self.index(id)) else { return };
        let to = from.saturating_add_signed(delta).min(self.shots.len() - 1);
        let id = self.shots[to].id;
        if Some(id) != self.viewing {
            self.view_picture(id);
            self.stage(id);
        }
    }

    /// Removes what the viewer shows. Says where it was; the viewer moves to what takes its place,
    /// or has nothing left.
    pub fn remove_viewed(&mut self) -> Option<usize> {
        let id = self.viewing?;
        let index = self.index(id)?;
        self.remove(id);
        match self.shots.get(index).or(self.shots.last()).map(|shot| shot.id) {
            Some(next) => {
                self.view_picture(next);
                self.stage(next);
            }
            None => (self.viewing, self.full_id) = (None, None),
        }
        Some(index)
    }

    /// Brings back what was removed, and shows it.
    pub fn undo_viewed(&mut self) {
        if self.removed == 0 {
            return;
        }
        self.undo();
        let id = self.selected;
        self.view_picture(id);
        self.stage(id);
    }

    /// Does to the line what was asked for in the viewer. Gives where the snapshot it showed was, if
    /// that one is gone. Closing it, and what follows, is for whoever has the viewer.
    pub fn heard(&mut self, event: &Event, tx: &mut Tx) -> Option<usize> {
        let mut deleted = None;
        match *event {
            Event::Step(delta) => self.look(delta),
            Event::Copy => {
                if let Some(id) = self.viewing {
                    self.copy(id, tx);
                }
            }
            Event::Saving => self.saving = true,
            Event::Saved(id, saved) => self.saved(id, saved),
            Event::Delete => deleted = self.remove_viewed(),
            Event::Undo if !self.confirming => match self.viewing {
                Some(_) => self.undo_viewed(),
                None => self.undo(),
            },
            Event::Reopened => self.ask(false),
            _ => {}
        }
        // The paper that is away is the one of what is shown.
        if self.away.is_some() {
            self.away = self.viewing;
        }
        deleted
    }

    /// Gets the line ready for the picture to come back, `keys` if the keyboard was used: the print
    /// is in sight and still.
    pub fn close_viewer(&mut self, keys: bool, confirm_clear: bool) {
        if confirm_clear {
            self.shift_delete();
        } else {
            self.ask(false);
        }
        let Some(id) = self.viewing else { return };
        self.cursor = keys.then_some(id);
        self.hovered = None;
        self.stage(id);
    }

    /// The picture is back in its print, which feels it.
    pub fn landed(&mut self) {
        if let Some(id) = self.viewing.take()
            && !self.reduced.get()
        {
            self.rope.knock(id, theme::LANDING);
        }
        (self.away, self.full_id) = (None, None);
    }

    /// Decodes the picture the viewer is on, off the UI thread, one at a time.
    fn open_picture(&mut self) {
        let Some(shot) = self.viewing.and_then(|id| self.index(id)).map(|index| self.shots[index].clone()) else {
            return;
        };
        if self.full_id == Some(shot.id) {
            return;
        }
        self.full_id = None;
        if std::mem::replace(&mut self.decoding, true) {
            return;
        }
        let host = self.host.clone();
        self.host.runtime.spawn_blocking(move || {
            let picture = image::load_from_memory(&shot.png).ok().map(|picture| {
                let rgba = picture.into_rgba8();
                let (width, height) = rgba.dimensions();
                (width, height, rgba.into_raw())
            });
            host.post(move |line| {
                line.decoding = false;
                if line.viewing == Some(shot.id) {
                    if let Some((width, height, rgba)) = picture {
                        line.full_pixels.set(width, height, rgba);
                        line.full_loaded = true;
                        line.full_id = Some(shot.id);
                    }
                } else {
                    // It moved on meanwhile.
                    line.open_picture();
                }
            });
        });
    }

    pub fn run<S: Embeds>(&mut self, action: Action, id: u64, tx: &mut Tx) {
        self.selected = id;
        match action {
            Action::Copy => self.copy(id, tx),
            Action::Save => self.save::<S>(id, tx),
        }
    }

    /// Takes in a snapshot that was added, removed or brought back.
    pub fn changed(&mut self) -> bool {
        self.refresh(&[])
    }

    fn refresh(&mut self, restored: &[u64]) -> bool {
        if !self.out {
            return false;
        }
        let kept = self.snapshots.kept();
        self.removed = self.snapshots.removed();
        if kept.iter().map(|shot| shot.id).eq(self.shots.iter().map(|shot| shot.id)) {
            return false;
        }
        // The newest end is followed only by someone who is looking at it and using nothing.
        let follow = self.at_newest() && self.hovered.is_none() && self.cursor.is_none() && self.viewing.is_none();
        let arrived: Vec<u64> = kept
            .iter()
            .map(|shot| shot.id)
            .filter(|id| self.shots.last().is_none_or(|newest| *id > newest.id) && !restored.contains(id))
            .collect();
        self.shots = kept;
        self.confirming &= !self.shots.is_empty();
        self.hovered = self.hovered.filter(|id| self.index(*id).is_some());
        self.cursor = self.cursor.filter(|id| self.index(*id).is_some());
        self.hang();
        let Some(&newest) = arrived.last() else { return true };
        // What it asked about is no longer what is there.
        self.confirming = false;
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
            false if !self.at_newest() => self.arrived += arrived.len(),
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

    /// Remember the pointer even during travel. Only a change of load wakes the cord.
    pub fn hover(&mut self, id: u64, over: bool) -> bool {
        if (self.hovered == Some(id)) == over {
            return false;
        }
        self.hovered = over.then_some(id);
        if !self.calm {
            return false;
        }
        if over && !self.reduced() {
            self.rope.knock(id, theme::HOVERED);
        }
        true
    }

    pub fn remove(&mut self, id: u64) {
        let Some(index) = self.index(id) else { return };
        if self.away != Some(id) && !self.reduced() {
            self.rope.detach(index);
        }
        self.snapshots.remove(id);
        self.confirming = false;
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

    /// A second press can reach either the returning photo or the line itself.
    fn shift_delete(&mut self) {
        match self.confirming {
            true => self.clear(),
            false => self.ask(true),
        }
    }

    pub fn clear(&mut self) {
        self.snapshots.clear();
        (self.viewing, self.away, self.full_id) = (None, None, None);
        (self.hovered, self.cursor, self.confirming, self.arrived) = (None, None, false, 0);
        self.changed();
    }

    pub fn undo(&mut self) {
        if self.removed == 0 {
            return;
        }
        let restored = self.snapshots.undo();
        let returning = match restored.as_slice() {
            [id] if !self.reduced() && !self.rope.leaving().any(|(gone, _)| gone == *id) => Some(*id),
            _ => None,
        };
        self.hovered = None;
        self.refresh(&restored);
        if let Some(index) = returning.and_then(|id| self.index(id)) {
            self.rope.restore(index);
        }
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
        self.host.runtime.spawn(async move {
            tokio::time::sleep(theme::FEEDBACK).await;
            // A later action has its own moment.
            host.post(move |line| {
                if line.dones == number {
                    line.done = None;
                }
            });
        });
    }

    /// Puts a snapshot on the computer's clipboard.
    fn copy(&mut self, id: u64, tx: &mut Tx) {
        let Some(shot) = self.shots.iter().find(|shot| shot.id == id) else { return };
        let Some(image) = ClipboardImage::from_png(shot.png.clone()) else {
            return self.tell(id, Action::Copy, false);
        };
        let host = self.host.clone();
        let content = ClipboardContent::new("").with_image(image);
        tx.copy_rich_then_erased(content, move |_, result, _| {
            host.post(move |line| line.tell(id, Action::Copy, result.is_ok()));
        });
    }

    /// Writes a snapshot where the person says.
    pub fn save<S: Embeds>(&mut self, id: u64, tx: &mut Tx) {
        let Some(shot) = self.shots.iter().find(|shot| shot.id == id).cloned() else { return };
        #[cfg(target_os = "linux")]
        if let Some(save) = &self.host.save_in_control { return save(shot) }
        self.saving = true;
        let host = self.host.clone();
        save_dialog(
            self.host.runtime.clone(),
            shot,
            tx,
            |state: &mut S| state.line_mut().saving = false,
            move |saved| {
                if let Some(saved) = saved {
                    host.post(move |line| line.tell(id, Action::Save, saved));
                }
            },
        );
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

    /// What a key does to the line. Gives the snapshot it asks to open, if it does.
    pub fn key<S: Embeds>(&mut self, event: &KeyEvent, repeat: bool, tx: &mut Tx) -> Option<u64> {
        // The snapshot the keys act on.
        let acted = self.cursor.or(Some(self.selected)).filter(|id| self.index(*id).is_some());
        match event.key {
            Key::Escape if self.confirming => self.confirming = false,
            Key::Escape => self.close(),
            // Cancel is the one that is highlighted.
            Key::Enter if self.confirming => self.confirming = false,
            // Asked for with the keyboard, it takes the same keys again.
            Key::Delete if event.mods.shift && !repeat => self.shift_delete(),
            _ if self.confirming => {}
            Key::Enter => return self.cursor,
            Key::Left => self.walk(-1),
            Key::Right => self.walk(1),
            Key::Home => self.walk(isize::MIN),
            Key::End => self.walk(isize::MAX),
            Key::Delete if !repeat && !event.mods.shift => {
                if let Some(id) = self.cursor {
                    self.remove(id);
                }
            }
            _ if event.is_command('z') => self.undo(),
            _ if event.is_command('c') => {
                if let Some(id) = acted {
                    self.copy(id, tx);
                }
            }
            _ if event.is_command('s') => {
                if let Some(id) = acted {
                    self.save::<S>(id, tx);
                }
            }
            _ => {}
        }
        None
    }
}

/// What dragging a snapshot carries: the picture, and a file of it for what takes only files, such
/// as a folder. The file is written if it is dropped there.
pub fn drag_item(shot: &Arc<Snapshot>) -> DragItem {
    #[cfg(target_os = "linux")]
    crate::linux::kwin::before_external_window();
    let shot = shot.clone();
    let item = DragItem::new().png(shot.png.to_vec());
    #[cfg(target_os = "linux")]
    if !crate::linux::temp::can_promise() { return item }
    item.promise_bytes(file_name(&shot), move || Ok(shot.png.to_vec()))
}

/// Asks where to save a snapshot and writes it there. `answered` runs as the dialog closes, and
/// `done`, from any thread, once it is known whether the file was written: `None` if the person
/// didn't want it after all.
pub fn save_dialog<S: 'static>(
    runtime: tokio::runtime::Handle,
    shot: Arc<Snapshot>,
    tx: &mut Tx,
    answered: impl FnOnce(&mut S) + 'static,
    done: impl FnOnce(Option<bool>) + Send + 'static,
) {
    #[cfg(target_os = "linux")]
    let dialog = crate::linux::kwin::dialog();
    let options = FileDialogOptions {
        title: "Save snapshot".into(),
        file_name: Some(file_name(&shot)),
        ..Default::default()
    }
    .filter("PNG image", &["png"]);
    tx.save_file(options, move |state: &mut S, answer, _| {
        #[cfg(target_os = "linux")]
        drop(dialog);
        answered(state);
        match answer {
            Ok(Some(path)) => {
                runtime.spawn_blocking(move || {
                    let saved = std::fs::write(path, &shot.png).map_err(|error| eprintln!("could not save: {error}"));
                    done(Some(saved.is_ok()));
                });
            }
            Ok(None) => done(None),
            Err(error) => {
                eprintln!("could not ask where to save: {error}");
                done(Some(false));
            }
        }
    });
}

pub fn peg_tilt(id: u64) -> f32 {
    theme::PEG_TILT[id as usize % theme::PEG_TILT.len()] * theme::RADIANS
}

/// The cord through its knots, with a screw at each end.
fn draw_wire(shape: Shape, points: &[[f32; 2]], ends: [f32; 2], height: f32) -> Shape {
    // Rune stores segments inline in the recycled shape. A stroke would take the points buffer.
    let wire = points.windows(2).fold(shape, |shape, pair| {
        shape.segment(pair[0], pair[1], 1.6, rune::LineCap::Round, Color::srgb(theme::CORD))
    });
    ends.into_iter().fold(wire, |shape, x| {
        [(4.5, 0x858a90), (3.5, 0x34383c), (1.8, 0xd2d5d9)].into_iter().fold(shape, |shape, (radius, color)| {
            shape.rounded_rect([x - radius, height - radius, 2.0 * radius, 2.0 * radius], radius, Color::srgb(color))
        })
    })
}

/// `Strayink-HHmmss-NNN.png`, with the time it was taken and its number in the session.
fn file_name(shot: &Snapshot) -> String {
    format!("Strayink-{}-{:03}.png", shot.time.replace(':', ""), shot.id + 1)
}
