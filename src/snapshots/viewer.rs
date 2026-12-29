//! The photo viewer: one snapshot over a display, or over a window's room, which grows out of its
//! print and goes back into it. It holds no snapshots of its own: whoever opens it says what to
//! show, and hears what the person does with it. A state that has one in it is [`Shows`].
//!
//! It is built when what it shows changes, and moved by `Live` values in between.
//!
//! It opens in two steps, so that the picture is never missing or seen twice: [`Viewer::show`] draws
//! it exactly over its print, and [`Viewer::start`] lets it go once the print's own is gone. It comes
//! back with [`Viewer::close`], and says [`Event::Landed`] when it is over its print again.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use rune::{Cx, El, Icon, Key, KeyEvent, Live, Phase, Pixels, Shadow, SurfaceFit, Tx, WheelEvent, el, row};

use super::clothesline::{Action, drag_item, save_dialog};
use super::theme::{self, color};
use super::{Snapshot, art};
use crate::control::style::{self, paint};

/// Where a print is: the middle and size of its paper as it shows, how it is turned, how much it is
/// enlarged, and the middle and turn of the peg that holds it.
#[derive(Clone, Copy)]
pub struct Pose {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub angle: f32,
    pub scale: f32,
    pub peg: [f32; 2],
    pub peg_angle: f32,
}

/// A snapshot and where it is in the row.
#[derive(Clone)]
pub struct Plane {
    pub index: usize,
    pub shot: Arc<Snapshot>,
    pub preview: Pixels,
}

/// What the viewer shows.
#[derive(Clone)]
pub struct Scene {
    #[cfg(target_os = "linux")]
    pub(super) save_in_control: Option<super::clothesline::Save>,
    /// The place of the current print.
    pub origin: Pose,
    pub current: usize,
    pub total: usize,
    /// The current snapshot and the ones beside it.
    pub planes: Vec<Plane>,
    /// The current picture in full, once it is decoded.
    pub full: Option<(u64, Pixels)>,
    /// How many Undo would bring back.
    pub removed: usize,
    pub copy: (&'static Icon, &'static str),
    pub save: (&'static Icon, &'static str),
}

impl Scene {
    fn plane(&self, index: usize) -> Option<&Plane> {
        self.planes.iter().find(|plane| plane.index == index)
    }

    fn id(&self) -> Option<u64> {
        self.plane(self.current).map(|plane| plane.shot.id)
    }
}

/// What the person did.
pub enum Event {
    /// Moves this many snapshots back or forward, without wrapping.
    Step(isize),
    Copy,
    /// The system is asking where to save.
    Saving,
    /// Whether the file was written, unless the person thought better of it.
    Saved(u64, Option<bool>),
    Delete,
    Undo,
    /// Back to the line, where Shift+Delete asks before clearing everything.
    Close { keys: bool, confirm_clear: bool },
    /// Cancel any question on the line when the return is reversed.
    Reopened,
    /// It is over its print again.
    Landed,
    /// Its picture is being dragged somewhere else.
    Dragged,
    /// The person went elsewhere.
    Left,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Over its print, still.
    Held,
    Open,
    Closing,
    /// Fading away, with no print to go back to.
    Gone,
    Landed,
}

/// A value on a critically damped spring, which keeps its speed when it is sent elsewhere. Exact for
/// any step, so it takes the same time on every display.
#[derive(Clone, Copy, Default)]
struct Follow {
    at: f32,
    speed: f32,
}

impl Follow {
    fn set(&mut self, at: f32) {
        *self = Self { at, speed: 0.0 };
    }

    /// Moves on `seconds` towards `goal`. True while it has not come to rest there.
    fn step(&mut self, goal: f32, omega: f32, seconds: f32) -> bool {
        if self.at == goal && self.speed == 0.0 {
            return false;
        }
        let away = self.at - goal;
        let pull = self.speed + omega * away;
        let decay = (-omega * seconds).exp();
        self.at = goal + (away + pull * seconds) * decay;
        self.speed = (self.speed - omega * pull * seconds) * decay;
        let moving = (self.at - goal).abs() > 0.001 || self.speed.abs() > 0.02;
        if !moving {
            self.set(goal);
        }
        moving
    }
}

/// The state of a view that has the viewer in it.
pub trait Shows: 'static {
    #[cfg(target_os = "linux")]
    const OVERLAY: bool = false;

    fn viewer(&mut self) -> &mut Viewer;
}

impl Shows for Viewer {
    #[cfg(target_os = "linux")]
    const OVERLAY: bool = true;

    fn viewer(&mut self) -> &mut Viewer {
        self
    }
}

/// Where one of the pictures shows, which its elements are bound to.
struct Moving {
    /// Its paper, rim included, and the picture inside it.
    paper: Live<[f32; 4]>,
    inside: Live<[f32; 4]>,
    turn: Live<f32>,
    /// How solid the picture is, and the paper around it.
    solid: Live<f32>,
    rim: Live<f32>,
}

impl Default for Moving {
    fn default() -> Self {
        let rect = || Live::new([0.0; 4]);
        Self { paper: rect(), inside: rect(), turn: Live::new(0.0), solid: Live::new(0.0), rim: Live::new(0.0) }
    }
}

/// Everything that moves. The pictures take turns at the three places: a row index always has the
/// same one, and no two that show together share it.
struct Lives {
    pictures: [Moving; 3],
    dark: Live<f32>,
    peg: Live<f32>,
    /// How far below its place the menu is.
    menu: Live<[f32; 2]>,
    come: Live<f32>,
}

impl Default for Lives {
    fn default() -> Self {
        let pictures = Default::default();
        Self { pictures, dark: Live::new(0.0), peg: Live::new(0.0), menu: Live::new([0.0; 2]), come: Live::new(0.0) }
    }
}

/// What the view has in it: the pictures that are in sight, and whether the menu, the peg and the
/// corners of a picture on its way are.
#[derive(Clone, Copy, Default, PartialEq)]
struct Parts {
    pictures: [bool; 3],
    menu: bool,
    peg: bool,
    corners: bool,
}

pub struct Viewer {
    runtime: tokio::runtime::Handle,
    tell: Arc<dyn Fn(Event) + Send + Sync>,
    scene: Option<Scene>,
    state: State,
    /// From over the print to open.
    flight: Follow,
    /// How far the menu has come in.
    menu: Follow,
    /// The row index in the middle.
    slide: Follow,
    /// How solid everything is once there is nothing left to show.
    presence: Follow,
    /// Whether the picture shows at its own size, and how far it was moved from the middle.
    actual: bool,
    pan: [f32; 2],
    /// Where it was when the pointer took it.
    from: [f32; 2],
    /// Where the picture was at its own size, which it leaves from.
    left_from: Option<[f32; 4]>,
    keys: bool,
    saving: bool,
    clock: Option<f64>,
    reduced: Cell<bool>,
    /// The size of the room it is over, and the pixels per point of its window.
    room: Cell<[f32; 2]>,
    scale: Cell<f32>,
    live: Lives,
    built: Cell<Parts>,
}

impl Viewer {
    pub fn new(runtime: tokio::runtime::Handle, tell: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self {
            runtime,
            tell: Arc::new(tell),
            scene: None,
            state: State::Landed,
            flight: Follow::default(),
            menu: Follow::default(),
            slide: Follow::default(),
            presence: Follow::default(),
            actual: false,
            pan: [0.0; 2],
            from: [0.0; 2],
            left_from: None,
            keys: false,
            saving: false,
            clock: None,
            reduced: Cell::new(false),
            room: Cell::new([1280.0, 720.0]),
            scale: Cell::new(1.0),
            live: Lives::default(),
            built: Cell::default(),
        }
    }

    pub fn set_reduced(&self, reduced: bool) {
        self.reduced.set(reduced);
    }

    /// Draws the picture over its print, for whoever opened it with or without the keyboard.
    pub fn show(&mut self, scene: Scene, keys: bool) {
        self.state = State::Held;
        self.flight.set(0.0);
        self.menu.set(0.0);
        self.slide.set(scene.current as f32);
        self.presence.set(1.0);
        (self.actual, self.left_from, self.keys, self.saving, self.clock) = (false, None, keys, false, None);
        self.scene = Some(scene);
    }

    /// Lets the picture go from its print.
    pub fn start(&mut self, tx: &mut Tx) {
        if self.state == State::Held {
            self.state = State::Open;
            tx.wake_after(Duration::ZERO);
        }
    }

    /// Shows something else. `deleted` is where the snapshot that was shown used to be.
    pub fn update(&mut self, scene: Scene, deleted: Option<usize>, tx: &mut Tx) {
        let Some(old) = &self.scene else { return };
        if old.id() != scene.id() {
            (self.actual, self.left_from) = (false, None);
        }
        let current = scene.current as f32;
        if let Some(was) = deleted {
            // What takes its place comes in from the side it was on.
            self.slide.set(if scene.current == was { current - 1.0 } else { current + 1.0 });
        } else if old.id() == scene.id() {
            // Others came or went before it.
            self.slide.at += current - old.current as f32;
        } else if (current - self.slide.at).abs() > 1.0 {
            // Home, End or quick steps can leave the old picture outside the new scene.
            self.slide.set(current);
        }
        let origin = old.origin;
        self.scene = Some(Scene { origin, ..scene });
        tx.wake_after(Duration::ZERO);
    }

    /// Follows a print that moves while the picture is on its way back to it.
    pub fn aim(&mut self, origin: Pose) {
        if let (State::Closing, Some(scene)) = (self.state, &mut self.scene) {
            scene.origin = origin;
        }
    }

    /// Whether it has something to draw, from [`Self::show`] to [`Self::clear`].
    pub fn shown(&self) -> bool {
        self.scene.is_some()
    }

    /// Whether it is on its way back to its print.
    pub fn closing(&self) -> bool {
        self.state == State::Closing
    }

    /// How dark what is behind it is, from 0 to 1.
    pub fn darkness(&self) -> f32 {
        match self.scene {
            Some(_) => self.flight.at.clamp(0.0, 1.0) * self.presence.at.clamp(0.0, 1.0),
            None => 0.0,
        }
    }

    /// The person went elsewhere, unless it is to say where to save.
    pub fn left(&mut self) {
        // Even after landing, someone can switch windows before the bar presents the paper.
        if !self.saving && self.shown() {
            (self.tell)(Event::Left);
        }
    }

    /// Goes back to its print, which is at `origin` now.
    pub fn close(&mut self, origin: Pose, tx: &mut Tx) {
        let Some(scene) = &mut self.scene else { return };
        scene.origin = origin;
        let current = scene.current;
        if self.actual {
            self.left_from = self.rect_of(current);
            self.actual = false;
        }
        self.slide.set(current as f32);
        self.state = State::Closing;
        tx.wake_after(Duration::ZERO);
    }

    /// Fades away, with nothing left to go back to.
    pub fn dismiss(&mut self, tx: &mut Tx) {
        self.flight.set(self.flight.at);
        self.state = State::Gone;
        tx.wake_after(Duration::ZERO);
    }

    /// Lets go of the pictures, once it is off the screen.
    pub fn clear(&mut self) {
        self.scene = None;
        self.state = State::Landed;
    }

    /// One frame, `now` seconds after the app started. Says whether the view has to be built again.
    pub fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(scene) = &self.scene else { return false };
        if matches!(self.state, State::Held | State::Landed) {
            self.clock = None;
            return false;
        }
        let current = scene.current as f32;
        let seconds = self.clock.map_or(1.0 / 120.0, |then| (now - then).min(0.05) as f32);
        self.clock = Some(now);
        let closing = self.state == State::Closing;
        let goal = match self.state {
            State::Closing => 0.0,
            State::Gone => self.flight.at,
            _ => 1.0,
        };
        let present = if self.state == State::Gone { 0.0 } else { 1.0 };
        if self.reduced.get() {
            self.flight.set(goal);
            self.menu.set(if self.state == State::Open { 1.0 } else { 0.0 });
            self.slide.set(current);
            self.presence.set(present);
        }
        // The menu comes once it is nearly dark, and leaves before anything else.
        let menu = if self.state == State::Open && self.flight.at > 0.76 { 1.0 } else { 0.0 };
        let mut moving = self.flight.step(goal, if closing { 27.0 } else { 24.0 }, seconds);
        moving |= self.menu.step(menu, if menu > 0.0 { 32.0 } else { 46.0 }, seconds);
        moving |= self.slide.step(current, 29.0, seconds);
        moving |= self.presence.step(present, 24.0, seconds);
        if moving {
            tx.wake_after(Duration::ZERO);
        } else {
            self.clock = None;
            if matches!(self.state, State::Closing | State::Gone) {
                self.state = State::Landed;
                (self.tell)(Event::Landed);
            }
        }
        self.publish();
        self.parts() != self.built.get()
    }

    /// Escape, the close button or a press beside the picture.
    fn leave(&mut self) {
        (self.tell)(Event::Close { keys: self.keys, confirm_clear: false });
    }

    /// A press on the picture or beside it: it reverses the way back, and otherwise closes, unless
    /// the person is looking around the picture at its own size.
    fn press(&mut self, tx: &mut Tx) {
        let zoomed = self.actual
            && self.scene.as_ref().and_then(|scene| scene.plane(scene.current)).is_some_and(|plane| self.sizes(&plane.shot).1 < 1.0);
        match self.state {
            State::Closing => self.reopen(tx),
            State::Held | State::Open if !zoomed => self.leave(),
            _ => {}
        }
    }

    fn reopen(&mut self, tx: &mut Tx) {
        self.actual = self.left_from.take().is_some();
        self.state = State::Open;
        (self.tell)(Event::Reopened);
        tx.wake_after(Duration::ZERO);
    }

    fn step(&mut self, delta: isize) {
        if self.state == State::Open {
            (self.tell)(Event::Step(delta));
        }
    }

    fn copy(&mut self) {
        (self.tell)(Event::Copy);
    }

    fn delete(&mut self) {
        if self.state == State::Open {
            (self.tell)(Event::Delete);
        }
    }

    fn undo(&mut self) {
        // While the last photo fades, only the line knows what can be restored.
        (self.tell)(Event::Undo);
    }

    fn save<S: Shows>(&mut self, tx: &mut Tx) {
        let Some(shot) = self.scene.as_ref().and_then(|scene| scene.plane(scene.current)).map(|plane| plane.shot.clone())
        else {
            return;
        };
        #[cfg(target_os = "linux")]
        if let Some(save) = self.scene.as_ref().and_then(|scene| scene.save_in_control.as_ref()) {
            return save(shot);
        }
        let id = shot.id;
        self.saving = true;
        (self.tell)(Event::Saving);
        let tell = self.tell.clone();
        save_dialog(
            self.runtime.clone(),
            shot,
            tx,
            |state: &mut S| state.viewer().saving = false,
            move |saved| tell(Event::Saved(id, saved)),
        );
    }

    pub fn key<S: Shows>(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.scene.is_none() {
            return false;
        }
        self.keys = true;
        // A key held down does these once: the one that opened it must not close it again.
        if tx.key_repeat() && matches!(event.key, Key::Enter | Key::Escape | Key::Delete) {
            return true;
        }
        match event.key {
            Key::Escape => self.leave(),
            Key::Enter if self.state == State::Closing => self.reopen(tx),
            Key::Enter => self.leave(),
            Key::Left => self.step(-1),
            Key::Right => self.step(1),
            Key::Home => self.step(isize::MIN),
            Key::End => self.step(isize::MAX),
            Key::Delete if event.mods.shift => {
                if matches!(self.state, State::Open | State::Closing | State::Landed) {
                    (self.tell)(Event::Close { keys: true, confirm_clear: true });
                }
            }
            Key::Delete => self.delete(),
            _ if event.is_command('z') => self.undo(),
            _ if event.is_command('c') => self.copy(),
            _ if event.is_command('s') => self.save::<S>(tx),
            _ => return false,
        }
        true
    }

    /// The room for the picture: left, top, width and height.
    fn area(&self) -> [f32; 4] {
        let [width, height] = self.room.get();
        [theme::SIDES, theme::ABOVE, width - 2.0 * theme::SIDES, height - theme::ABOVE - theme::BELOW]
    }

    /// The size of a picture at its own size, and how much it has to shrink to fit.
    fn sizes(&self, shot: &Snapshot) -> ([f32; 2], f32) {
        let scale = self.scale.get();
        let own = [shot.width as f32 / scale, shot.height as f32 / scale];
        let [_, _, width, height] = self.area();
        (own, (width / own[0]).min(height / own[1]).min(1.0))
    }

    /// How far the picture can be moved from the middle at its own size.
    fn clamped(&self, pan: [f32; 2]) -> [f32; 2] {
        let Some(plane) = self.scene.as_ref().and_then(|scene| scene.plane(scene.current)) else { return [0.0; 2] };
        let (own, _) = self.sizes(&plane.shot);
        let [_, _, width, height] = self.area();
        let most = [(own[0] - width).max(0.0) / 2.0, (own[1] - height).max(0.0) / 2.0];
        [pan[0].clamp(-most[0], most[0]), pan[1].clamp(-most[1], most[1])]
    }

    /// Where a snapshot rests in the viewer: middle and size.
    fn rect_of(&self, index: usize) -> Option<[f32; 4]> {
        let plane = self.scene.as_ref()?.plane(index)?;
        let (own, fit) = self.sizes(&plane.shot);
        let [x, y, width, height] = self.area();
        let zoomed = self.actual && fit < 1.0;
        let [dx, dy] = if zoomed { self.clamped(self.pan) } else { [0.0; 2] };
        let shrink = if zoomed { 1.0 } else { fit };
        Some([x + width / 2.0 + dx, y + height / 2.0 + dy, own[0] * shrink, own[1] * shrink])
    }

    fn pan_by(&mut self, drag: &mut rune::Drag) {
        match drag.phase {
            Phase::Down => self.from = self.pan,
            Phase::Move => self.pan = self.clamped([self.from[0] + drag.dx, self.from[1] + drag.dy]),
            Phase::Up => {}
        }
    }

    fn wheel(&mut self, event: WheelEvent) {
        if self.actual {
            let [x, y] = self.pan;
            self.pan = self.clamped([x + event.dx, y + event.dy]);
        }
    }
}

impl Viewer {
    fn parts(&self) -> Parts {
        let Some(scene) = &self.scene else { return Parts::default() };
        let mut pictures = [false; 3];
        for plane in &scene.planes {
            pictures[plane.index % 3] |= (plane.index as f32 - self.slide.at).abs() < 1.0;
        }
        let flight = self.flight.at.max(0.0);
        Parts {
            pictures,
            menu: self.menu.at > 0.0,
            // It stays behind, so it is drawn only while the paper is still under it.
            peg: flight < 0.5 && self.rect_of(scene.current).is_some(),
            corners: flight != 1.0,
        }
    }

    /// Moves the elements to where things are now.
    fn publish(&self) {
        let Some(scene) = &self.scene else { return };
        let (flight, presence) = (self.flight.at.max(0.0), self.presence.at.clamp(0.0, 1.0));
        self.live.dark.set(flight.min(1.0) * presence);
        let [width, _] = self.room.get();
        let origin = scene.origin;
        let from = [origin.center[0], origin.center[1], origin.size[0], origin.size[1]];
        for plane in &scene.planes {
            let current = plane.index == scene.current;
            let Some(rest) = self.rect_of(plane.index) else { continue };
            let rest = self.left_from.filter(|_| current).unwrap_or(rest);
            // Only the current one comes from a print: the others pass by it, open.
            let flight = if current { flight } else { 1.0 };
            let [x, y, w, h]: [f32; 4] = std::array::from_fn(|i| from[i] + (rest[i] - from[i]) * flight);
            let paper = (1.0 - flight).clamp(0.0, 1.0);
            let aside = (plane.index as f32 - self.slide.at) * (width + theme::BETWEEN);
            let shrink = 1.0 - 0.07 * (1.0 - presence);
            let (w, h) = (w.max(1.0) * shrink, h.max(1.0) * shrink);
            let (x, y) = (x + aside - w / 2.0, y - h / 2.0);
            let rim = 3.0 * origin.scale * paper;
            let moving = &self.live.pictures[plane.index % 3];
            moving.paper.set([x, y, w, h]);
            moving.inside.set([x + rim, y + rim, w - 2.0 * rim, h - 2.0 * rim]);
            moving.turn.set(origin.angle * paper);
            moving.solid.set(presence);
            moving.rim.set(paper * presence);
        }
        if let Some(rect) = self.rect_of(scene.current) {
            let away = flight * ((rect[0] - origin.center[0]).hypot(rect[1] - origin.center[1]));
            self.live.peg.set((1.0 - away / 20.0).clamp(0.0, 1.0) * presence);
        }
        let come = self.menu.at.clamp(0.0, 1.0);
        self.live.menu.set([0.0, theme::MENU_RISE * (1.0 - come)]);
        self.live.come.set(come * presence);
    }
}

/// The viewer over a room of `[width, height]` points, which starts at the corner of its parent.
pub fn view<S: Shows>(viewer: &Viewer, [width, height]: [f32; 2], cx: &mut Cx<S>) -> El {
    cx.help_look(style::help_look());
    viewer.set_reduced(cx.is_reduced_motion());
    viewer.room.set([width, height]);
    viewer.scale.set(cx.env().scale);
    // Everything moves by the values here, so that whatever comes or goes does so at once.
    let root = el().size(width, height).instant_changes();
    let Some(scene) = &viewer.scene else { return root };
    viewer.publish();
    let parts = viewer.parts();
    viewer.built.set(parts);
    let dark = el()
        .key("dark")
        .absolute(0.0, 0.0)
        .size(width, height)
        .fill(color(theme::BACKDROP))
        .live_opacity(&viewer.live.dark)
        .hit()
        .on_press(|state: &mut S, tx: &mut Tx| state.viewer().press(tx));

    let pictures = scene
        .planes
        .iter()
        .filter(|plane| parts.pictures[plane.index % 3] && (plane.index as f32 - viewer.slide.at).abs() < 1.0)
        .flat_map(|plane| picture::<S>(viewer, scene, plane, parts.corners));

    let origin = scene.origin;
    let peg = parts.peg.then(|| {
        art::peg()
            .key("peg")
            .absolute(origin.peg[0] - art::PEG.0 / 2.0, origin.peg[1] - art::PEG.1 / 2.0)
            .rotate(origin.peg_angle)
            .live_opacity(&viewer.live.peg)
    });

    let menu = parts.menu.then(|| {
        let menu = row()
            .key("menu-place")
            .absolute(0.0, height - theme::MENU_FROM_BOTTOM)
            .w(width)
            .justify_center()
            .live_offset(&viewer.live.menu)
            .live_opacity(&viewer.live.come)
            .child(menu_bar::<S>(viewer, scene));
        if viewer.state == State::Open { menu } else { menu.inert() }
    });
    root.role("dialog")
        .label("Snapshot viewer")
        .child(dark)
        .children(pictures)
        .children(peg)
        .children(menu)
}

/// A snapshot on its way between its print and the middle, or beside it: the paper, what is behind
/// a picture that doesn't fill it, and the picture, which takes the pointer.
fn picture<S: Shows>(viewer: &Viewer, scene: &Scene, plane: &Plane, corners: bool) -> impl Iterator<Item = El> {
    let moving = &viewer.live.pictures[plane.index % 3];
    // Corners can't move: they are those of the print on its way, and gone once it is open.
    let framed = corners || plane.index != scene.current;
    let round = if framed { scene.origin.scale } else { 0.0 };
    let id = plane.shot.id;
    // The open picture has no rim. The first frame back rebuilds it with its shadows.
    let frame = framed.then(|| {
        let paper = el()
            .key(format!("paper-{id}"))
            .absolute(0.0, 0.0)
            .radius(7.0 * round)
            .fill(color(theme::WHITE))
            .live_rect(&moving.paper)
            .live_rotation(&moving.turn)
            .live_opacity(&moving.rim);
        let paper = theme::PRINT_SHADOW.into_iter().fold(paper, |paper, (y, blur, alpha)| {
            let shade = rune::Color::BLACK.alpha(alpha);
            paper.box_shadow(Shadow { x: 0.0, y, blur, spread: 0.0, color: shade, inset: false })
        });
        let matte = el()
            .key(format!("matte-{id}"))
            .absolute(0.0, 0.0)
            .radius(4.0 * round)
            .fill(color(theme::MATTE))
            .live_rect(&moving.inside)
            .live_rotation(&moving.turn)
            .live_opacity(&moving.rim);
        [paper, matte]
    });

    let pixels = scene.full.as_ref().filter(|(full, _)| *full == id).map_or(&plane.preview, |(_, full)| full);
    let shot = plane.shot.clone();
    let picture = el()
        .key(format!("picture-{id}"))
        .absolute(0.0, 0.0)
        .radius(4.0 * round)
        .clip_rounded(4.0 * round)
        .pixels_fit(pixels, SurfaceFit::Fit)
        .live_rect(&moving.inside)
        .live_rotation(&moving.turn)
        .live_opacity(&moving.solid)
        .hit()
        .label(format!("Snapshot, {} by {} pixels", plane.shot.width, plane.shot.height))
        .on_press(|state: &mut S, tx: &mut Tx| state.viewer().press(tx))
        .on_wheel(|state: &mut S, event, _: &mut Tx| {
            state.viewer().wheel(event);
            true
        });
    let picture = match viewer.actual {
        true => picture
            .cursor(rune::Cursor::Grab)
            .on_drag(|state: &mut S, drag, _: &mut Tx| state.viewer().pan_by(drag)),
        #[cfg(target_os = "linux")]
        false if S::OVERLAY => crate::bar::snapshot_drag::<S>(picture, shot).drag_threshold(4.0),
        false => {
            let tell = viewer.tell.clone();
            let picture = picture.drag_out(move |_: &S| {
                #[cfg(not(target_os = "linux"))]
                tell(Event::Dragged);
                #[cfg(target_os = "linux")]
                crate::linux::kwin::control_drag(true);
                Some(drag_item(&shot))
            });
            #[cfg(target_os = "linux")]
            let picture = picture.on_drag_end(move |_: &mut S, _, _| {
                crate::linux::kwin::control_drag(false);
                tell(Event::Dragged);
            });
            picture.drag_threshold(4.0)
        }
    };
    frame.into_iter().flatten().chain([picture])
}

/// A square button of the menu with only its symbol, `light` for the one that stands out.
fn button(key: &str, name: &str, symbol: &'static Icon, light: bool) -> El {
    let ink = if light { style::GROUND } else { style::PAPER };
    let base = row().size(36.0, 36.0).center().radius(7.0);
    let base = if light { base.fill(paint(style::PAPER)) } else { base.hover_fill(paint(style::HOVER)) };
    style::pressable(base, key, name.to_owned()).help(name.to_owned()).child(style::glyph(symbol, 18.0, ink))
}

fn menu_bar<S: Shows>(viewer: &Viewer, scene: &Scene) -> El {
    let (number, total) = (scene.current + 1, scene.total);
    let step = |key, name, symbol, enabled: bool, delta: isize| {
        let button = button(key, name, symbol, false);
        match enabled {
            true => button.on_press(move |state: &mut S| state.viewer().step(delta)),
            false => button.disabled(true).opacity(0.36),
        }
    };
    let position = row()
        .min_w(48.0)
        .center()
        .label(format!("{number} of {total}"))
        .child(style::label(format!("{number} / {total}"), theme::SMALL, style::PAPER).a11y_hidden());
    // Only a picture that had to shrink has another size to show.
    let shrunk = scene.plane(scene.current).is_some_and(|plane| viewer.sizes(&plane.shot).1 < 1.0);
    let (words, name) = if viewer.actual { ("Fit", "Fit to screen") } else { ("100%", "Actual size, 100%") };
    let zoom = style::pressable(row().size(52.0, 36.0).center().radius(7.0), "zoom", name.to_owned())
        .child(style::label(words, style::CONTROL, style::PAPER).a11y_hidden());
    let zoom = match shrunk {
        true => zoom.hover_fill(paint(style::HOVER)).on_press(|state: &mut S| {
            let viewer = state.viewer();
            viewer.actual = !viewer.actual;
            viewer.pan = [0.0; 2];
        }),
        false => zoom.disabled(true).opacity(0.36),
    };
    let separator = || el().w(1.0).h(18.0).mx(4.0).fill(paint(style::RULE));
    let action = |action: Action| {
        let (key, (symbol, name)) = match action {
            Action::Copy => ("viewer-copy", scene.copy),
            Action::Save => ("viewer-save", scene.save),
        };
        button(key, name, symbol, action == Action::Copy).on_press(move |state: &mut S, tx: &mut Tx| match action {
            Action::Copy => state.viewer().copy(),
            Action::Save => state.viewer().save::<S>(tx),
        })
    };
    let undo = (scene.removed > 0).then(|| {
        button("viewer-undo", "Undo delete", &style::UNDO, false).on_press(|state: &mut S| state.viewer().undo())
    });
    let surface = row()
        .key("menu")
        .padding(6.0)
        .gap(4.0)
        .items_center()
        .radius(11.0)
        .fill(paint(style::SURFACE))
        .border(1.0, color(theme::EDGE))
        .hit()
        // Its blank parts are not the backdrop.
        .on_press(|_: &mut S| {})
        .child(step("previous", "Previous snapshot", &style::LEFT, scene.current > 0, -1))
        .child(position)
        .child(step("next", "Next snapshot", &style::RIGHT, number < total, 1))
        .child(separator())
        .child(zoom)
        .child(action(Action::Copy))
        .child(action(Action::Save))
        .child(button("delete", "Delete snapshot", &style::TRASH, false).on_press(|state: &mut S| state.viewer().delete()))
        .children(undo)
        .child(separator())
        .child(button("close-viewer", "Close viewer", &style::CLOSE, false).on_press(|state: &mut S| state.viewer().leave()));
    art::lifted(surface, theme::MENU_SHADOW)
}
