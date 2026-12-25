//! The window that chooses what to share, pairs tablets and controls the drawing.

mod choose;
mod connected;
mod pair;
mod picker;
mod session;
pub(crate) mod style;

use std::time::Duration;

use rune::{
    App, AppHandle, AppSpec, CloseResponse, Cx, El, Icon, Pixels, Titlebar, Transition, Tray, Tx, col, el, row,
    spacer,
};
use tokio::runtime::Handle;
use tokio::sync::watch;
use xcap::image::RgbaImage;

use crate::actions::{Action, Actions};
use crate::server::Canvas;
use crate::sharing::{BarMode, OnScreen, Sharing, Status};
use crate::snapshots::Snapshots;
use crate::source::{self, Choice, Source};
use crate::{NAME, tray};
use picker::Pickers;

const SIZE: (f32, f32) = (940.0, 680.0);
const MIN_SIZE: (f32, f32) = (820.0, 640.0);
/// The band with the logo, which is the window's title bar.
const HEADER: f32 = 76.0;
/// The room left and right of what the window shows.
const SIDE: f32 = 36.0;
/// How long the copy button says that it copied.
const COPIED_FOR: Duration = Duration::from_millis(1500);

pub struct Control {
    /// The address tablets on the network pair with.
    pub url: String,
    /// The one a tablet connected by USB uses.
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
            Mode::Window => "Anything on top of this window is shared too.",
            Mode::Region => "Everything inside the region is shared.",
        }
    }
}

/// A source in the list, ready to draw.
#[derive(Clone)]
struct Card {
    source: Source,
    title: String,
    detail: String,
    thumbnail: Option<Pixels>,
}

impl From<Choice> for Card {
    fn from(choice: Choice) -> Self {
        let thumbnail = choice.thumbnail.map(pixels);
        Self { source: choice.source, title: choice.title, detail: choice.detail, thumbnail }
    }
}

fn pixels(image: RgbaImage) -> Pixels {
    let (width, height) = image.dimensions();
    Pixels::from_rgba(width, height, image.into_raw())
}

/// Ties together the picture of a source in the list and in the session, so that it travels
/// from one place to the other.
fn picture_id(source: Source) -> String {
    format!("picture-{source:?}")
}

pub struct State {
    control: Control,
    handle: AppHandle<State>,
    pickers: Pickers,
    page: Page,
    mode: Mode,
    /// Which way the tabs were last switched, -1 or 1, for the contents to follow. 0 if the list
    /// was opened some other way.
    direction: f32,
    /// The displays and windows to pick from, `None` until they are listed.
    screens: Option<Vec<Card>>,
    windows: Option<Vec<Card>>,
    status: Status,
    /// What the shared source looked like when it was chosen.
    preview: Option<Pixels>,
    /// The title of a source that went away, until another one is chosen.
    lost: Option<String>,
    connected: usize,
    /// Whether the last device dropped without leaving, and none is back.
    dropped: bool,
    /// Whether recording the screen keeps failing.
    stalled: bool,
    snapshots: usize,
    /// Whether the drawing is hidden on this computer.
    hidden: bool,
    /// Whether there is anything drawn.
    inked: bool,
    /// What shows over what is shared.
    on_screen: OnScreen,
    /// Show how to connect a tablet although one is connected.
    adding: bool,
    /// Show how to connect over USB in place of the QR code.
    usb: bool,
    /// The key of the button whose text was just copied.
    copied: Option<&'static str>,
    copies: u64,
    /// The icon next to the clock, if the system took it.
    tray: Option<Tray>,
    /// What the menu of the icon was last made for: the bar, while something is shared.
    tray_menu: Option<Option<BarMode>>,
    /// Set once the window went away by itself for what is shared now, or the person brought it
    /// back: it doesn't go away again.
    retired: bool,
}

impl State {
    /// Lists what can be shared in the current mode, off the UI thread.
    fn list(&self) {
        let mode = self.mode;
        if mode == Mode::Region {
            return;
        }
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let choices = if mode == Mode::Screen { source::displays() } else { source::windows() };
            handle.update(move |state, _| {
                let cards = Some(choices.into_iter().map(Card::from).collect());
                match mode {
                    Mode::Screen => state.screens = cards,
                    _ => state.windows = cards,
                }
            });
        });
    }

    /// Lists again from nothing, so that it shows.
    fn refresh(&mut self) {
        match self.mode {
            Mode::Screen => self.screens = None,
            _ => self.windows = None,
        }
        self.list();
    }

    /// Goes to a page and takes the focus there. Left alone, it lands on the close button, where
    /// Enter would quit.
    fn go(&mut self, page: Page, tx: &mut Tx) {
        if page != self.page {
            let key = match page {
                Page::Choose => self.mode.name(),
                Page::Session => "change",
            };
            tx.focus(key, tx.by_keys());
        }
        self.page = page;
    }

    fn choose(&mut self, mode: Mode, tx: &mut Tx) {
        let at = |mode| Mode::ALL.iter().position(|other| *other == mode).unwrap_or(0) as f32;
        self.direction = match self.page {
            Page::Choose => (at(mode) - at(self.mode)).clamp(-1.0, 1.0),
            Page::Session => 0.0,
        };
        self.mode = mode;
        self.go(Page::Choose, tx);
        // Nobody looks at thumbnails in a hidden window, and `show` takes new ones.
        if self.handle.is_visible() {
            self.list();
        }
    }

    /// Goes to the chooser, to share something else.
    pub fn change(&mut self, tx: &mut Tx) {
        let mode = match &self.status {
            Status::Sharing(shared) => Mode::of(shared.source),
            Status::Idle | Status::Lost(_) => self.mode,
        };
        self.choose(mode, tx);
    }

    /// Brings the window back, to stay.
    pub fn show(&mut self) {
        self.retired = true;
        if self.page == Page::Choose {
            self.list();
        }
        self.handle.open();
        // Without the icon, this window is the only way to get a hidden bar back.
        if !self.has_tray() && self.control.sharing.on_screen().borrow().bar == BarMode::Hidden {
            self.control.actions.run(Action::ShowBar);
        }
    }

    /// Whether there is a sure way to bring a hidden window back.
    fn has_tray(&self) -> bool {
        self.tray.as_ref().is_some_and(|tray| tray.host_shown() == Some(true))
    }

    /// Takes the window off the screen. Without the icon next to the clock it couldn't be reached
    /// again, so the app quits instead.
    fn close(&mut self) {
        match self.has_tray() {
            true => self.handle.hide(),
            false => self.control.actions.run(Action::Quit),
        }
    }

    /// Once a device draws on what is shared, the window has nothing left to do. It goes once for
    /// each thing that is shared.
    fn retire(&mut self) {
        if self.connected > 0 && self.status.area().is_some() && !self.retired && self.has_tray() {
            self.retired = true;
            self.handle.hide();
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
        if self.tray_menu != Some(bar) {
            tray.set_menu(tray::menu(bar));
            self.tray_menu = Some(bar);
        }
    }

    pub fn repaint_tray(&self) {
        if let Some(Err(error)) = self.tray.as_ref().map(|tray| tray.set_icon(tray::icon())) {
            eprintln!("could not repaint the icon next to the clock: {error}");
        }
    }

    fn share(&mut self, source: Source, title: String, detail: String, preview: Option<Pixels>, tx: &mut Tx) {
        if self.control.sharing.start(source, title, detail) {
            self.preview = preview;
            self.lost = None;
            self.pair(false);
            self.go(Page::Session, tx);
            self.status = self.control.sharing.status().borrow().clone();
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
        self.control.actions.run(Action::StopSharing);
        self.status = Status::Idle;
        self.stopped(tx);
    }

    /// Goes back to the chooser once nothing is shared.
    fn stopped(&mut self, tx: &mut Tx) {
        self.preview = None;
        self.lost = None;
        self.pair(false);
        self.choose(Mode::Screen, tx);
    }

    /// Shows how to connect a tablet, or goes back to the controls.
    fn pair(&mut self, adding: bool) {
        self.adding = adding;
        self.usb = false;
        self.copied = None;
    }

    /// Goes to how to connect a tablet.
    pub fn connect(&mut self, tx: &mut Tx) {
        self.pair(true);
        self.go(Page::Session, tx);
    }

    /// Back from adding a tablet, or from the USB side of pairing, to the button that led there.
    fn back(&mut self, tx: &mut Tx) {
        let from = if self.adding { Some("add") } else { self.usb.then_some("usb") };
        self.pair(false);
        if let Some(key) = from {
            tx.focus(key, tx.by_keys());
        }
    }

    fn escape(&mut self, tx: &mut Tx) {
        match self.page {
            Page::Choose if self.status.area().is_some() => self.go(Page::Session, tx),
            Page::Choose => {}
            Page::Session => self.back(tx),
        }
    }

    /// Which side a session shows: the controls or the way to connect, over USB or not, with a way
    /// back or not.
    fn panel(&self) -> (bool, bool, bool) {
        (self.connected > 0 && !self.adding, self.usb, self.connected > 0)
    }

    fn is_shared(&self, source: Source) -> bool {
        matches!(&self.status, Status::Sharing(shared) if shared.source == source)
    }

    fn copy(&mut self, key: &'static str, content: String, tx: &mut Tx) {
        tx.copy(content);
        self.copied = Some(key);
        self.copies += 1;
        let (handle, copies) = (self.handle.clone(), self.copies);
        std::thread::spawn(move || {
            std::thread::sleep(COPIED_FOR);
            handle.update(move |state, _| {
                if state.copies == copies {
                    state.copied = None;
                }
            });
        });
    }

    /// Lets the person drag a rectangle on any display.
    fn select_region(&mut self, tx: &mut Tx) {
        let current = match &self.status {
            Status::Sharing(shared) if matches!(shared.source, Source::Region(..)) => Some(shared.area),
            _ => None,
        };
        // Out of the way, so that what is under this window can be selected.
        tx.minimize();
        self.pickers.open(&self.control.sharing.displays(), current);
    }

    /// Takes in what changed elsewhere. Returns whether there is anything new to show.
    fn update(&mut self, tx: &mut Tx) -> bool {
        let connected = *self.control.tablets.borrow();
        let dropped = connected == 0 && *self.control.canvas.lost().borrow();
        let stalled = *self.control.canvas.stalled().borrow();
        let hidden = !*self.control.canvas.visibility().borrow();
        let inked = *self.control.canvas.inked().borrow();
        let snapshots = self.control.snapshots.kept().len();
        let on_screen = *self.control.sharing.on_screen().borrow();
        let touched = on_screen != self.on_screen
            || connected != self.connected
            || dropped != self.dropped
            || stalled != self.stalled
            || hidden != self.hidden
            || inked != self.inked
            || snapshots != self.snapshots;
        if touched {
            // A tablet did it, not an input here, and it moves all the same.
            tx.animated();
        }
        let panel = self.panel();
        if connected > self.connected {
            self.pair(false);
        }
        let joined = connected > 0 && self.connected == 0;
        (self.connected, self.hidden, self.inked, self.snapshots) = (connected, hidden, inked, snapshots);
        self.on_screen = on_screen;
        (self.dropped, self.stalled) = (dropped, stalled);

        let status = self.control.sharing.status().borrow().clone();
        let area = |status: &Status| status.area().map(|area| area.size());
        let lost = matches!(status, Status::Lost(_)) && !matches!(self.status, Status::Lost(_));
        // Something else than this window stopped it.
        let stopped = matches!(status, Status::Idle) && !matches!(self.status, Status::Idle);
        let shared = status.area().is_some() && self.status.area().is_none();
        let changed = touched || lost || stopped || area(&status) != area(&self.status);
        if let (true, Status::Lost(title)) = (lost, &status) {
            self.lost = Some(title.clone());
            self.preview = None;
        }
        self.status = status;
        if stopped {
            self.stopped(tx);
        }
        if lost {
            self.choose(self.mode, tx);
            // Also when the list was open already: the card that had the focus may be gone.
            tx.focus(self.mode.name(), tx.by_keys());
            // Say why, without taking the keyboard from whoever is working.
            self.handle.show();
            self.list();
        } else if self.page == Page::Session && self.panel() != panel && tx.focus_within("actions") {
            // The button that had the focus leaves with its side.
            tx.focus("change", tx.by_keys());
        }
        self.sync_tray();
        if joined || shared {
            self.retire();
        }
        changed
    }
}

/// The control window, with its region pickers.
pub fn install(app: App<State>, control: Control) -> App<State> {
    let handle = app.handle();
    let pickers = Pickers::new(handle.clone());
    let sharing = control.sharing.clone();
    let follow = move |_: &rune::DisplayEvent, displays: &[rune::Display]| {
        sharing.set_displays(displays.to_vec());
    };
    let app = app
        .on_close_request(|state, _| {
            state.close();
            CloseResponse::Defer
        })
        .on_reopen(|state, _, _| {
            state.show();
            true
        });
    app.on_displays(follow).init(move || State {
        control,
        handle,
        pickers,
        page: Page::Choose,
        mode: Mode::Screen,
        direction: 0.0,
        screens: None,
        windows: None,
        status: Status::Idle,
        preview: None,
        lost: None,
        connected: 0,
        dropped: false,
        stalled: false,
        snapshots: 0,
        hidden: false,
        inked: false,
        on_screen: OnScreen { outline: true, bar: BarMode::Waiting },
        adding: false,
        usb: false,
        copied: None,
        copies: 0,
        tray: None,
        tray_menu: None,
        retired: false,
    })
}

pub fn app() -> App<State> {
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
                    };
                    if changed.is_err() {
                        break;
                    }
                    // Unlike a waker and a poll, this also runs while the window is hidden.
                    window.update_if(|state, tx| state.update(tx));
                }
            });
            state.list();
        }),
        min_size: Some(MIN_SIZE),
        ..AppSpec::without_init(NAME, SIZE, view)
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
    cx.help_look(style::help_look());
    let room = [width, height - HEADER];
    let (name, page) = match state.page {
        Page::Choose => ("choose", choose::view(state, room)),
        Page::Session => ("session", session::view(state, room)),
    };
    // Pages lie on each other, so that the one leaving doesn't push the one arriving.
    let page = page
        .key(name)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .transition_motion(style::DETAILS_ARRIVE, style::fade(0.125));
    let root = col();
    // With Reduce Motion, Rune drops movement but still fades what arrives. The design wants it there
    // at once.
    let root = if cx.is_reduced_motion() { root.instant_changes() } else { root };
    root.w_full()
        .h_full()
        .fill(style::paint(style::GROUND))
        .on_escape(|state: &mut State, tx: &mut Tx| state.escape(tx))
        .child(header(state))
        .child(el().grow(1.0).min_h(0.0).child(page))
}

fn header(state: &State) -> El {
    let shared = state.status.area().is_some();
    // Adding one needs something to share.
    let tablets = shared.then(|| tablets(state));
    row()
        .key("header")
        .h(HEADER)
        .pl(36.0)
        .pr(23.0)
        .gap(6.0)
        .items_center()
        .window_drag()
        .child(style::lockup(28.0))
        .child(spacer())
        .child(snapshots(state))
        .children(tablets)
        .child(el().key("divider").w(1.0).h(18.0).mx(6.0).fill(style::paint(style::RULE)))
        .child(
            style::icon_button("close", "Close window", &style::CLOSE, 21.0)
                .help("Close window")
                .on_press(|state: &mut State| state.close()),
        )
}

/// Opens and closes the snapshots taken from tablets, and says how many there are.
fn snapshots(state: &State) -> El {
    let count = state.snapshots;
    let name = if count == 0 { "Snapshots".to_string() } else { format!("Snapshots, {count}") };
    let button = row().h(36.0).min_w(36.0).px(7.0).gap(6.0).center().radius(7.0);
    style::pressable(button, "snapshots", name)
        .help("Snapshots")
        .hover_fill(style::paint(style::HOVER))
        .child(style::glyph(&style::SNAPSHOTS, 21.0, style::PAPER))
        .children((count > 0).then(|| style::label(count.to_string(), style::SMALL, style::PAPER)))
        .on_press(|state: &mut State| state.control.actions.run(Action::Snapshots))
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
