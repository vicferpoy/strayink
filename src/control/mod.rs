//! The window that chooses what to share, pairs tablets and controls the drawing.

mod choose;
mod connected;
mod drawer;
mod pair;
mod picker;
#[cfg(target_os = "linux")]
#[path = "../linux/control.rs"]
mod linux;
mod session;
mod shelf;
pub(crate) mod style;

use std::time::Duration;

#[cfg(not(target_os = "linux"))]
use rune::Pixels;
use rune::{
    App, AppHandle, AppSpec, CloseResponse, Cx, El, Icon, Titlebar, Transition, Tray, Tx, el, row, spacer,
};
use tokio::runtime::Handle;
use tokio::sync::watch;
#[cfg(not(target_os = "linux"))]
use xcap::image::RgbaImage;

use crate::actions::{Action, Actions};
use crate::bar::Owner;
use crate::server::{self, Canvas, PORT};
use crate::sharing::{BarMode, OnScreen, Sharing, Status};
use crate::snapshots::Snapshots;
#[cfg(not(target_os = "linux"))]
use crate::source::{self, Choice};
use crate::source::Source;
use crate::{NAME, tray};
use picker::Pickers;
use shelf::Shelf;

const SIZE: (f32, f32) = (940.0, 680.0);
// The viewer toolbar with Undo fits across. Below the header the 236-point rail leaves 16 points.
const MIN_SIZE: (f32, f32) = (480.0, 328.0);

fn fit(size: (f32, f32), displays: &[rune::Display], opening: bool) -> (f32, f32) {
    let Some(display) = displays.iter().find(|d| d.primary).or(displays.first()) else { return size };
    let (w, h) = display.work_area().1;
    let points = |pixels: u32| (f64::from(pixels) / display.scale).floor() as f32;
    // Keep an already placed window flush with the edge. Wayland doesn't
    // report the work area, so allow for a panel when fitting to a new output.
    let margin = if opening { 24.0 } else { 0.0 };
    let vertical = if cfg!(target_os = "linux") { 72.0 } else { margin };
    (size.0.min(points(w) - margin).max(MIN_SIZE.0), size.1.min(points(h) - vertical).max(MIN_SIZE.1))
}

/// The band with the logo, which is the window's title bar.
const HEADER: f32 = 76.0;
/// The room left and right of what the window shows.
const SIDE: f32 = 36.0;
/// How long the copy button shows the result.
const COPIED_FOR: Duration = Duration::from_millis(1500);
const COPY_FAILED: &str = "Couldn't copy. Try again.";

pub struct Control {
    /// The pairing token stays the same when the computer changes networks.
    pub token: std::sync::Arc<str>,
    /// The address a tablet connected by USB uses.
    pub usb_url: String,
    /// The command that forwards the port over USB.
    pub usb_command: String,
    pub canvas: Canvas,
    pub tablets: watch::Receiver<usize>,
    pub runtime: Handle,
    pub sharing: Sharing,
    /// The snapshots taken from tablets.
    pub snapshots: Snapshots,
    pub actions: Actions,
    #[cfg(target_os = "linux")]
    pub layers: crate::paint::Layers,
}

/// What the window shows.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    /// Picking what to share.
    Choose,
    /// Sharing: pairing a tablet, or the controls once one is connected.
    Session,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Screen,
    Window,
    Region,
}

impl Mode {
    /// In the order of their tabs.
    const ALL: [Mode; 3] = [Mode::Screen, Mode::Window, Mode::Region];

    fn of(source: Source) -> Self {
        match source {
            Source::Display(_) => Mode::Screen,
            Source::Window(_) => Mode::Window,
            Source::Region(..) => Mode::Region,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::Screen => "Screen",
            Mode::Window => "Window",
            Mode::Region => "Region",
        }
    }

    /// What stands in for a source of this kind that has no picture.
    fn symbol(self) -> &'static Icon {
        match self {
            Mode::Screen => &style::DISPLAY,
            Mode::Window => &style::WINDOW,
            Mode::Region => &style::REGION,
        }
    }

    /// What the tablet gets to see of a source of this kind.
    fn privacy(self) -> &'static str {
        match self {
            Mode::Screen => "Only what you choose is shared.",
            // The window is cut out of its display, so whatever covers it is shared too.
            #[cfg(not(target_os = "linux"))]
            Mode::Window => "Anything on top of this window is shared too.",
            #[cfg(target_os = "linux")]
            Mode::Window => crate::linux::copy::CLEAN_PRIVACY,
            Mode::Region => "Everything inside the region is shared.",
        }
    }
}

/// A source in the list, ready to draw.
#[cfg(not(target_os = "linux"))]
#[derive(Clone)]
struct Card {
    source: Source,
    title: String,
    detail: String,
    thumbnail: Option<Pixels>,
}

#[cfg(not(target_os = "linux"))]
impl From<Choice> for Card {
    fn from(choice: Choice) -> Self {
        let thumbnail = choice.thumbnail.map(pixels);
        Self { source: choice.source, title: choice.title, detail: choice.detail, thumbnail }
    }
}

#[cfg(not(target_os = "linux"))]
fn pixels(image: RgbaImage) -> Pixels {
    let (width, height) = image.dimensions();
    Pixels::from_rgba(width, height, image.into_raw())
}

/// Ties together the picture of a source in the list and in the session, so that it travels
/// from one place to the other.
fn picture_id(source: Source) -> String {
    format!("picture-{source:?}")
}

/// At most one thumbnail job shares the blocking pool with screen encoding.
#[cfg(not(target_os = "linux"))]
enum Listing {
    Idle,
    Running,
    /// Once the current job finishes, list the latest tab once.
    Again,
    /// The window was hidden while the job was running.
    Discard,
}

pub struct State {
    control: Control,
    handle: AppHandle<State>,
    pickers: Pickers,
    #[cfg(target_os = "linux")]
    linux: linux::Desktop,
    #[cfg(not(target_os = "linux"))]
    compact: std::cell::Cell<bool>,
    page: Page,
    mode: Mode,
    /// Which way the tabs were last switched, -1 or 1, for the contents to follow. 0 if the list
    /// was opened some other way.
    direction: f32,
    /// The displays and windows to pick from, `None` until they are listed.
    #[cfg(not(target_os = "linux"))]
    screens: Option<Vec<Card>>,
    #[cfg(not(target_os = "linux"))]
    windows: Option<Vec<Card>>,
    #[cfg(not(target_os = "linux"))]
    listing: Listing,
    status: Status,
    /// What the shared source looked like when it was chosen.
    #[cfg(not(target_os = "linux"))]
    preview: Option<Pixels>,
    /// The title of a source that went away, until another one is chosen.
    lost: Option<String>,
    connected: usize,
    /// Whether the last device dropped without leaving, and none is back.
    dropped: bool,
    /// Whether recording the screen keeps failing.
    stalled: bool,
    snapshots: usize,
    /// How many Undo would bring back.
    removed: usize,
    /// The line of snapshots under the header.
    shelf: Shelf,
    /// How high the footer of the chooser was last laid out.
    footer: f32,
    /// Whether the drawing is hidden on this computer.
    hidden: bool,
    /// Whether there is anything drawn.
    inked: bool,
    /// What shows over what is shared.
    on_screen: OnScreen,
    /// Where to return after adding another device.
    pairing_from: Option<&'static str>,
    /// Show how to connect over USB in place of the QR code.
    usb: bool,
    /// The network pairing address, absent until there is an IPv4 route.
    url: Option<String>,
    /// The pairing button and whether the clipboard accepted its text.
    copy_result: Option<(&'static str, bool)>,
    copies: u64,
    /// The icon next to the clock, if the system took it.
    tray: Option<Tray>,
    /// What the menu of the icon was last made for: the bar, while something is shared.
    tray_menu: Option<(Option<BarMode>, bool)>,
    /// Set once the window went away by itself for what is shared now, or the person brought it
    /// back: it doesn't go away again.
    retired: bool,
}

impl State {
    /// Lists what can be shared in the current mode, off the UI thread.
    #[cfg(not(target_os = "linux"))]
    fn list(&mut self) {
        let mode = self.mode;
        if mode == Mode::Region {
            return;
        }
        if !matches!(self.listing, Listing::Idle) {
            self.listing = Listing::Again;
            return;
        }
        self.listing = Listing::Running;
        let handle = self.handle.clone();
        self.control.runtime.spawn_blocking(move || {
            let choices = if mode == Mode::Screen { source::displays() } else { source::windows() };
            handle.update(move |state, _| {
                let listing = std::mem::replace(&mut state.listing, Listing::Idle);
                if state.page != Page::Choose || matches!(listing, Listing::Discard) {
                    return;
                }
                if matches!(listing, Listing::Again) {
                    return state.list();
                }
                let cards = Some(choices.into_iter().map(Card::from).collect());
                match mode {
                    Mode::Screen => state.screens = cards,
                    _ => state.windows = cards,
                }
            });
        });
    }

    /// Lists again from nothing, so that it shows.
    #[cfg(not(target_os = "linux"))]
    fn refresh(&mut self) {
        match self.mode {
            Mode::Screen => self.screens = None,
            _ => self.windows = None,
        }
        self.list();
    }

    fn compact_layout(&self) -> &std::cell::Cell<bool> {
        #[cfg(target_os = "linux")]
        { &self.linux.compact }
        #[cfg(not(target_os = "linux"))]
        { &self.compact }
    }

    fn compact(&self) -> bool {
        self.compact_layout().get()
    }

    /// Goes to a page and takes the focus there. Left alone, it lands on the close button, where
    /// Enter would quit.
    fn go(&mut self, page: Page, tx: &mut Tx) {
        if page != self.page {
            self.reset_copy();
            let key = match page {
                Page::Choose => self.mode.name(),
                Page::Session => "change",
            };
            if self.compact() && self.shelf.line.out() {
                tx.focus_when_shown(key, tx.by_keys());
            } else {
                tx.focus(key, tx.by_keys());
            }
        }
        self.page = page;
    }

    fn select_tab(&mut self, mode: Mode, tx: &mut Tx) {
        #[cfg(target_os = "linux")]
        {
            self.linux.error = None;
            self.check_kwin(mode);
        }
        let at = |mode| Mode::ALL.iter().position(|other| *other == mode).unwrap_or(0) as f32;
        self.direction = match self.page {
            Page::Choose => (at(mode) - at(self.mode)).clamp(-1.0, 1.0),
            Page::Session => 0.0,
        };
        self.mode = mode;
        self.go(Page::Choose, tx);
    }

    fn choose(&mut self, mode: Mode, tx: &mut Tx) {
        self.select_tab(mode, tx);
        #[cfg(not(target_os = "linux"))]
        // Nobody looks at thumbnails in a hidden window, and `show` takes new ones.
        if self.handle.is_visible() {
            self.list();
        }
    }

    /// Goes to the chooser, to share something else.
    pub fn change(&mut self, tx: &mut Tx) {
        if self.compact() { self.close_line(tx) }
        let mode = match &self.status {
            Status::Sharing(shared) => Mode::of(shared.source),
            Status::Idle | Status::Lost(_) => self.mode,
        };
        // The bar and tray call show next, which refreshes this tab even if already visible.
        self.select_tab(mode, tx);
    }

    /// Brings the window back, to stay.
    pub fn show(&mut self, token: Option<String>) {
        #[cfg(target_os = "linux")]
        self.cancel_portal(None);
        self.retired = true;
        if self.page == Page::Choose {
            #[cfg(target_os = "linux")]
            self.check_kwin(self.mode);
            #[cfg(not(target_os = "linux"))]
            self.list();
        }
        if self.page == Page::Session {
            self.refresh_link();
        }
        match token {
            Some(token) => self.handle.activate(token),
            None => self.handle.open(),
        }
        // What was hidden comes back with the window.
        if self.status.area().is_some() && self.control.sharing.on_screen().borrow().bar == BarMode::Hidden {
            if self.connected > 0 {
                self.control.actions.run(Action::ShowBar);
            } else {
                self.control.sharing.set_bar(BarMode::Waiting);
            }
        }
    }

    /// Whether there is a sure way to bring a hidden window back.
    fn has_tray(&self) -> bool {
        self.tray.as_ref().is_some_and(|tray| tray.host_shown() == Some(true))
    }

    fn hide(&mut self) {
        #[cfg(not(target_os = "linux"))]
        {
            if !matches!(self.listing, Listing::Idle) {
                self.listing = Listing::Discard;
            }
            self.screens = None;
            self.windows = None;
        }
        self.handle.hide();
    }

    /// Takes the window off the screen. Without the icon next to the clock it couldn't be reached
    /// again, so the app quits instead.
    fn close(&mut self) {
        #[cfg(target_os = "linux")]
        if self.linux.pending.is_some() { return self.cancel_portal(None) }
        // It comes back with the line closed.
        self.retire_line();
        match self.has_tray() {
            true => self.hide(),
            false => self.control.actions.run(Action::Quit),
        }
    }

    /// Takes the window, the bar and the outline off the screen, while everything goes on. Without
    /// the icon next to the clock the window could only be reached from the taskbar, so it goes there.
    pub fn minimize(&mut self, tx: &mut Tx) {
        self.retire_line();
        if !self.has_tray() {
            tx.minimize();
            return;
        }
        self.retired = true;
        self.hide();
        if self.status.area().is_some() {
            self.control.actions.run(Action::HideBar);
        }
    }

    /// Once a device draws on what is shared, the window has nothing left to do. It goes once for
    /// each thing that is shared.
    fn retire(&mut self) {
        if cfg!(target_os = "linux") && matches!(&self.status, Status::Sharing(s) if matches!(s.source, Source::Window(_))) {
            return;
        }
        if self.connected > 0 && self.status.area().is_some() && !self.retired && self.has_tray() {
            self.retired = true;
            // Not while someone is looking at the snapshots in it.
            if !self.shelf.open() {
                self.retire_line();
                self.hide();
            }
        }
    }

    fn add_tray(&mut self) {
        match tray::new(self.control.actions.clone()) {
            Ok(tray) => self.tray = Some(tray),
            Err(error) => eprintln!("no icon next to the clock: {error}"),
        }
        self.sync_tray();
    }

    fn sync_tray(&mut self) {
        let bar = self.status.area().map(|_| self.on_screen.bar);
        let Some(tray) = &self.tray else { return };
        let controls = !cfg!(target_os = "linux")
            || !matches!(&self.status, Status::Sharing(s) if matches!(s.source, Source::Window(_)));
        if self.tray_menu != Some((bar, controls)) {
            tray.set_menu(tray::menu(bar, controls));
            self.tray_menu = Some((bar, controls));
        }
    }

    pub fn repaint_tray(&self) {
        if let Some(Err(error)) = self.tray.as_ref().map(|tray| tray.set_icon(tray::icon())) {
            eprintln!("could not repaint the icon next to the clock: {error}");
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn share(&mut self, source: Source, title: String, detail: String, preview: Option<Pixels>, tx: &mut Tx) {
        if self.control.sharing.start(source, title, detail) {
            // A successful retry ends the previous loss even if the follower has
            // already lost the new window with the same title.
            self.lost = None;
            let status = self.control.sharing.status().borrow().clone();
            if status.area().is_none() {
                self.update(tx);
                return;
            }
            self.preview = preview;
            self.pair(None);
            self.go(Page::Session, tx);
            self.status = status;
            self.retired = false;
            self.sync_tray();
            self.retire();
        } else {
            // It went away since it was listed, and its card goes with the new list.
            tx.focus(self.mode.name(), tx.by_keys());
            self.list();
        }
    }

    fn stop(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "linux")]
        self.linux.close();
        self.control.actions.run(Action::StopSharing);
        self.status = Status::Idle;
        self.stopped(tx);
    }

    /// Goes back to the chooser once nothing is shared.
    fn stopped(&mut self, tx: &mut Tx) {
        #[cfg(not(target_os = "linux"))]
        { self.preview = None; }
        self.lost = None;
        self.pair(None);
        self.choose(if cfg!(target_os = "linux") { Mode::Window } else { Mode::Screen }, tx);
    }

    /// Shows how to connect a tablet, or goes back to the controls.
    fn pair(&mut self, from: Option<&'static str>) {
        self.pairing_from = from;
        self.usb = false;
        self.reset_copy();
        self.refresh_link();
    }

    fn refresh_link(&mut self) {
        let url = server::lan_address().filter(|host| !host.is_loopback() && !host.is_unspecified())
            .map(|host| format!("http://{host}:{PORT}/#{}", self.control.token));
        if self.url != url {
            self.url = url;
            if !self.usb { self.reset_copy() }
        }
    }

    /// Goes to how to connect a tablet.
    pub fn connect(&mut self, tx: &mut Tx) {
        if self.compact() { self.close_line(tx) }
        // A bar press can arrive after the source disappeared.
        if self.status.area().is_none() { return }
        self.pair(Some("tablets"));
        self.go(Page::Session, tx);
        self.reveal_pairing(tx);
    }

    /// Adding a device can leave the column scrolled to the bottom of the controls.
    /// Keep keyboard focus in view. On a tap, reveal the code or the first USB instruction.
    fn reveal_pairing(&self, tx: &mut Tx) {
        if self.compact() && !tx.by_keys() {
            let target = match (self.usb, self.url.is_some()) {
                (true, _) => "usb-instructions",
                (false, true) => "qr",
                (false, false) => "offline",
            };
            tx.scroll_into_view(target);
        }
    }

    /// Back from adding a tablet, or from the USB side of pairing, to the button that led there.
    fn back(&mut self, tx: &mut Tx) {
        let from = if self.connected > 0 { self.pairing_from } else { self.usb.then_some("usb") };
        self.pair(None);
        if let Some(key) = from {
            tx.focus(key, tx.by_keys());
        }
    }

    fn escape(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "linux")]
        if self.linux.pending.is_some() { return self.cancel_portal(Some(tx)) }
        if self.escape_line(tx) {
            return;
        }
        match self.page {
            Page::Choose if self.status.area().is_some() => self.go(Page::Session, tx),
            Page::Choose => {}
            Page::Session => self.back(tx),
        }
    }

    /// Which side a session shows: the controls or the way to connect, over USB or not, with a way
    /// back or not.
    fn panel(&self) -> (bool, bool, bool) {
        (self.connected > 0 && self.pairing_from.is_none(), self.usb, self.connected > 0)
    }

    #[cfg(not(target_os = "linux"))]
    fn is_shared(&self, source: Source) -> bool {
        matches!(&self.status, Status::Sharing(shared) if shared.source == source)
    }

    fn reset_copy(&mut self) {
        self.copy_result = None;
        self.copies += 1;
    }

    fn copy(&mut self, key: &'static str, content: String, tx: &mut Tx) {
        self.reset_copy();
        let copies = self.copies;
        tx.copy_then(content, move |state: &mut State, result, tx| {
            // A new request or a different panel supersedes both the result and its timer.
            if state.copies != copies { return }
            let copied = result.is_ok();
            state.copy_result = Some((key, copied));
            tx.announce(if copied { "Copied" } else { COPY_FAILED }, rune::LiveRegion::Polite);
            let handle = state.handle.clone();
            state.control.runtime.spawn(async move {
                tokio::time::sleep(COPIED_FOR).await;
                handle.update(move |state, _| {
                    if state.copies == copies {
                        state.copy_result = None;
                    }
                });
            });
        });
    }

    /// Lets the person drag a rectangle on any display.
    #[cfg(not(target_os = "linux"))]
    fn select_region(&mut self, tx: &mut Tx) {
        let current = match &self.status {
            Status::Sharing(shared) if matches!(shared.source, Source::Region(..)) => Some(shared.area),
            _ => None,
        };
        // Out of the way, so that what is under this window can be selected.
        tx.minimize();
        self.pickers.open(&self.control.sharing.displays(), current, &self.control.runtime);
    }

    /// Takes in what changed elsewhere. Returns whether there is anything new to show.
    fn update(&mut self, tx: &mut Tx) -> bool {
        let connected = *self.control.tablets.borrow();
        let dropped = connected == 0 && *self.control.canvas.lost().borrow();
        let stalled = *self.control.canvas.stalled().borrow();
        let hidden = !*self.control.canvas.visibility().borrow();
        let inked = *self.control.canvas.inked().borrow();
        let snapshots = self.control.snapshots.kept().len();
        let removed = self.control.snapshots.removed();
        // The bar's button took the line.
        let taken = *self.control.actions.bar.owner().borrow() == Owner::Bar && self.shelf.line.out();
        if taken {
            self.retire_line();
        }
        let on_screen = *self.control.sharing.on_screen().borrow();
        let touched = on_screen != self.on_screen
            || connected != self.connected
            || dropped != self.dropped
            || stalled != self.stalled
            || hidden != self.hidden
            || inked != self.inked
            || snapshots != self.snapshots
            || removed != self.removed;
        if touched {
            // A tablet did it, not an input here, and it moves all the same.
            tx.animated();
        }
        let panel = self.panel();
        if connected > self.connected {
            self.pair(None);
        }
        if connected == 0 && self.connected > 0 && self.page == Page::Session {
            self.refresh_link();
            if self.compact() { self.close_line(tx) }
        }
        let joined = connected > 0 && self.connected == 0;
        (self.connected, self.hidden, self.inked, self.snapshots) = (connected, hidden, inked, snapshots);
        self.removed = removed;
        self.on_screen = on_screen;
        (self.dropped, self.stalled) = (dropped, stalled);

        let status = self.control.sharing.status().borrow().clone();
        #[cfg(target_os = "linux")]
        let shared = self.sync_linux(&status, tx);
        let area = |status: &Status| status.area().map(|area| area.size());
        let lost = matches!(status, Status::Lost(_)) && self.lost.is_none();
        // Something else than this window stopped it.
        let stopped = matches!(status, Status::Idle) && !matches!(self.status, Status::Idle);
        #[cfg(not(target_os = "linux"))]
        let shared = status.area().is_some() && self.status.area().is_none();
        let mut changed = taken || touched || lost || stopped || shared || area(&status) != area(&self.status);
        // A retry can start and fail between updates, changing the reason without leaving Lost.
        if let Status::Lost(title) = &status && self.lost.as_ref() != Some(title) {
            changed = true;
            self.lost = Some(title.clone());
            #[cfg(not(target_os = "linux"))]
            { self.preview = None; }
        }
        self.status = status;
        if self.compact() && (lost || stopped) { self.close_line(tx) }
        if stopped {
            self.stopped(tx);
        }
        if lost {
            #[cfg(not(target_os = "linux"))]
            let was_visible = self.handle.is_visible();
            self.choose(self.mode, tx);
            // Also when the list was open already: the card that had the focus may be gone.
            tx.focus_when_shown(self.mode.name(), tx.by_keys());
            // Say why, without taking the keyboard from whoever is working.
            self.handle.show();
            #[cfg(not(target_os = "linux"))]
            if !was_visible {
                self.list();
            }
        } else if self.page == Page::Session && self.panel() != panel && tx.focus_within("actions") {
            // The button that had the focus leaves with its side.
            tx.focus("change", tx.by_keys());
        }
        self.sync_tray();
        if joined || shared {
            self.retire();
        }
        self.snapshots_changed(tx);
        // With no device and nothing to bring back, an empty line has no reason to stay.
        if self.shelf.open() && self.connected == 0 && self.snapshots == 0 && self.removed == 0 && touched {
            self.close_line(tx);
        }
        changed
    }
}

/// The control window, with its region pickers.
pub fn install(app: App<State>, control: Control) -> App<State> {
    let handle = app.handle();
    let pickers = Pickers::new(handle.clone());
    #[cfg(target_os = "linux")]
    let (app, linux) = linux::Desktop::install(app, &control);
    #[cfg(target_os = "linux")]
    let native = linux.native.clone();
    #[cfg(not(target_os = "linux"))]
    let (app, native) = {
        let (created, native) = watch::channel(None);
        (app.on_window(move |handle| { created.send_replace(Some(handle.clone())); }), native)
    };
    let sharing = control.sharing.clone();
    let follow = move |_: &rune::DisplayEvent, displays: &[rune::Display]| {
        sharing.set_displays(displays.to_vec());
        if let Some(window) = native.borrow().as_ref()
            && window.placement().is_none_or(|p| !p.maximized && !p.full_screen && !p.minimized)
            && let Some(size) = window.outer_size() {
            let current = window.display();
            let fit = fit(size, current.as_ref().map_or(displays, std::slice::from_ref), false);
            if fit != size { window.resize_instant(fit) }
        }
    };
    let shelf = Shelf::new(handle.clone(), control.snapshots.clone(), &control.runtime);
    let app = app
        .on_network_change(|state, _, tx| {
            let online = state.url.is_some();
            state.refresh_link();
            if !state.usb && online != state.url.is_some() {
                match tx.focused() {
                    Some("link" | "usb") => tx.focus("usb", tx.by_keys()),
                    Some("done") => tx.focus("done", tx.by_keys()),
                    _ => {}
                }
            }
        })
        .on_close_request(|state, _| {
            state.close();
            CloseResponse::Defer
        })
        .on_reopen(|state, _, _| {
            state.show(None);
            true
        });
    app.on_displays(follow).init(move || State {
        control,
        handle,
        pickers,
        #[cfg(target_os = "linux")]
        linux,
        #[cfg(not(target_os = "linux"))]
        compact: Default::default(),
        page: Page::Choose,
        mode: if cfg!(target_os = "linux") { Mode::Window } else { Mode::Screen },
        direction: 0.0,
        #[cfg(not(target_os = "linux"))]
        screens: None,
        #[cfg(not(target_os = "linux"))]
        windows: None,
        #[cfg(not(target_os = "linux"))]
        listing: Listing::Idle,
        status: Status::Idle,
        #[cfg(not(target_os = "linux"))]
        preview: None,
        lost: None,
        connected: 0,
        dropped: false,
        stalled: false,
        snapshots: 0,
        removed: 0,
        shelf,
        footer: 0.0,
        hidden: false,
        inked: false,
        on_screen: OnScreen { outline: true, bar: BarMode::Waiting },
        pairing_from: None,
        usb: false,
        url: None,
        copy_result: None,
        copies: 0,
        tray: None,
        tray_menu: None,
        retired: false,
    })
}

pub fn app(displays: &[rune::Display]) -> App<State> {
    let size = fit(SIZE, displays, true);
    let spec = AppSpec {
        fonts: &[style::FONT],
        // The overlays inherit these. The mono slot too, so that nothing brings a second family.
        families: (style::FAMILY, style::FAMILY),
        setup: Some(|state: &mut State, _| {
            // Only once the event loop runs can the icon be added.
            state.add_tray();
            let window = state.handle.clone();
            let mut tablets = state.control.tablets.clone();
            let mut status = state.control.sharing.status();
            let mut visibility = state.control.canvas.visibility();
            let mut inked = state.control.canvas.inked();
            let mut snapshots = state.control.snapshots.changes();
            let mut lost = state.control.canvas.lost();
            let mut stalled = state.control.canvas.stalled().subscribe();
            let mut on_screen = state.control.sharing.on_screen();
            let mut owner = state.control.actions.bar.owner();
            state.control.runtime.spawn(async move {
                loop {
                    let changed = tokio::select! {
                        changed = tablets.changed() => changed,
                        changed = status.changed() => changed,
                        changed = visibility.changed() => changed,
                        changed = inked.changed() => changed,
                        changed = snapshots.changed() => changed,
                        changed = lost.changed() => changed,
                        changed = stalled.changed() => changed,
                        changed = on_screen.changed() => changed,
                        changed = owner.changed() => changed,
                    };
                    if changed.is_err() {
                        break;
                    }
                    // Unlike a waker and a poll, this also runs while the window is hidden.
                    window.update_if(|state, tx| state.update(tx));
                }
            });
            #[cfg(not(target_os = "linux"))]
            state.list();
        }),
        min_size: Some(MIN_SIZE),
        poll: Some(|state, now, tx| state.tick(now, tx)),
        on_key: Some(|state, event, tx| state.line_key(event, tx)),
        ..AppSpec::without_init(NAME, size, view)
    };
    App::new(spec)
        // Closing the window leaves the app running, next to the clock.
        .keep_running()
        // The header is the title bar, with a close button of its own.
        .titlebar(Titlebar::new(HEADER).controls(false))
        // It has thumbnails of everything there is to share, which a shared display would show.
        .exclude_from_capture(crate::screen::HIDE_OVERLAY)
        // Figures of one width, so that sizes and counts don't move as they change.
        .family_features(style::FAMILY, "'tnum' 1, 'lnum' 1")
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let (width, height) = cx.window_size();
    #[cfg(target_os = "linux")]
    if state.linux.pending.is_some() {
        return state.marker(width, height).on_escape(|state: &mut State, tx: &mut Tx| state.cancel_portal(Some(tx)));
    }
    #[cfg(target_os = "linux")]
    if crate::linux::kwin::checking() { return crate::linux::kwin::marker() }
    cx.help_look(style::help_look());
    let room = [width, height - HEADER];
    state.compact_layout().set(width < 820.0 || height < 640.0);
    state.shelf.begin(width);
    let waiting = state.connected > 0 && state.removed == 0;
    let line = state.shelf.view(if waiting { "Tap Snapshot on your device." } else { "No snapshots" }, cx);
    // What the page stands on covers the line behind it, down from a rule that shows as it does.
    let backdrop = line.is_some().then(|| {
        let moves = &state.shelf.moves;
        let (at, offset) = moves.place(|depth| [0.0, depth]);
        let seam = moves.opacity(|depth| drawer::smooth(depth / 90.0));
        el().key("backdrop")
            .absolute(at[0], at[1])
            .size(room[0], room[1])
            .fill(style::paint(style::GROUND))
            .hit()
            .mount_whole()
            .transition(Transition::none())
            .live_offset(&offset)
            .child(
                el().absolute(SIDE, 0.0)
                    .size(room[0] - 2.0 * SIDE, 1.0)
                    .fill(style::paint(style::RULE))
                    .live_opacity(&seam),
            )
    });
    // In a compact window the line needs the page to itself. Keep the header,
    // the viewer and the line active, and let a press below the prints dismiss it.
    let backdrop = if state.compact() {
        backdrop.map(|el| el.on_press(|state: &mut State, tx: &mut Tx| state.close_line(tx)))
    } else { backdrop };
    let (name, page) = match state.page {
        Page::Choose => ("choose", choose::view(state, room)),
        Page::Session => ("session", session::view(state, room)),
    };
    // Pages lie on each other, so that the one leaving doesn't push the one arriving.
    let page = page
        .key(name)
        .absolute(0.0, 0.0)
        .size(room[0], room[1])
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .transition_motion(style::DETAILS_ARRIVE, style::fade(0.125));
    let page = el().key("page").absolute(0.0, 0.0).size(room[0], room[1]).child(page);
    let page = if state.shelf.viewing() { page.inert() } else { page };
    let page = if state.compact() && line.is_some() {
        let opacity = state.shelf.moves.opacity(|depth| 1.0 - drawer::smooth(depth / 90.0));
        page.inert().a11y_hidden().live_opacity(&opacity)
    } else { page };
    let below = el()
        .key("below")
        .absolute(0.0, HEADER)
        .size(room[0], room[1])
        .clip_y()
        .children(line)
        .children(backdrop)
        .child(page);
    let root = el();
    // With Reduce Motion, Rune drops movement but still fades what arrives. The design wants it there
    // at once.
    let root = if cx.is_reduced_motion() { root.instant_changes() } else { root };
    let root = root.w_full()
        .h_full()
        .fill(style::paint(style::GROUND))
        .on_escape(|state: &mut State, tx: &mut Tx| state.escape(tx))
        .on_layout_tx(|state: &mut State, [_, _, width, _], tx: &mut Tx| state.resized(width, tx))
        .child(below)
        .children(state.shelf.photo(room, cx))
        .child(header(state, width));
    #[cfg(target_os = "linux")]
    let root = linux::resize_edges(root);
    root
}

fn header(state: &State, width: f32) -> El {
    let shared = state.status.area().is_some();
    // Adding one needs something to share.
    let tablets = shared.then(|| {
        let tablets = tablets(state);
        if state.shelf.viewing() { tablets.inert() } else { tablets }
    });
    let opener = opener(state);
    // Keep the entire inline confirmation together, below the title bar actions.
    let stacked = width < 820.0 && state.shelf.line.out();
    let extras = state.shelf.extras().map(|actions| {
        if stacked { actions.absolute(24.0, 42.0) } else { actions }
    });
    let divider = (tablets.is_some() || opener.is_some())
        .then(|| el().key("divider").w(1.0).h(18.0).mx(6.0).fill(style::paint(style::RULE)));
    row()
        .key("header")
        .absolute(0.0, 0.0)
        .size(width, HEADER)
        .pl(if width < 820.0 { 24.0 } else { SIDE })
        .pr(if width < 820.0 { 12.0 } else { 23.0 })
        .pb(if stacked { 28.0 } else { 0.0 })
        .gap(6.0)
        .items_center()
        .window_drag()
        .child(style::lockup(28.0))
        .child(spacer())
        .children(extras)
        .children(opener)
        .children(tablets)
        .children(divider)
        .child(
            style::icon_button("minimize", "Minimize", &style::AWAY, 21.0)
                .help("Minimize")
                .on_press(|state: &mut State| state.control.actions.run(Action::Minimize)),
        )
        .child(
            style::icon_button("close", "Close window", &style::CLOSE, 21.0)
                .help("Close window")
                .on_press(|state: &mut State| state.close()),
        )
}

/// Lets the snapshots taken from tablets out and takes them back, and says how many there are. It
/// is there once there are some, or a device to take them.
fn opener(state: &State) -> Option<El> {
    let count = state.snapshots;
    if count == 0 && state.removed == 0 && state.connected == 0 && !state.shelf.line.out() {
        return None;
    }
    let name = if count == 0 { "Snapshots".to_string() } else { format!("Snapshots, {count}") };
    let open = state.shelf.open();
    let button = row().h(36.0).min_w(60.0).px(7.0).gap(6.0).center().radius(7.0);
    let button = style::pressable(button, shelf::OPENER, name).help("Snapshots").expanded(open);
    let button = if open { button.fill(style::paint(style::PAPER)) } else { button.hover_fill(style::paint(style::HOVER)) };
    let ink = if open { style::GROUND } else { style::PAPER };
    Some(
        button
            .child(style::glyph(&style::SNAPSHOTS, 21.0, ink))
            .children((count > 0).then(|| style::label(count.to_string(), style::SMALL, ink)))
            .on_press(|state: &mut State, tx: &mut Tx| state.toggle_line(tx)),
    )
}

/// Whether tablets are connected, and the way to connect one.
fn tablets(state: &State) -> El {
    let connected = state.connected;
    let count = format!("{connected} devices connected");
    let (name, hint) = match connected {
        0 => ("Connect device", "Connect device"),
        1 => ("Connect another device", "Add device"),
        _ => (count.as_str(), count.as_str()),
    };
    let symbol = if connected == 0 { &style::TABLET_WAITING } else { &style::TABLET_CONNECTED };
    let button = row().h(36.0).min_w(36.0).px(7.0).gap(6.0).center().radius(7.0);
    style::pressable(button, "tablets", name)
        .help(hint)
        .hover_fill(style::paint(style::HOVER))
        .child(style::glyph(symbol, 21.0, style::PAPER))
        .children((connected > 1).then(|| style::label(connected.to_string(), style::SMALL, style::PAPER)))
        .on_press(|state: &mut State, tx: &mut Tx| state.connect(tx))
}
