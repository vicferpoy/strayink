//! The window that chooses what to share, pairs tablets and controls the drawing.

mod choose;
mod connected;
mod pair;
mod picker;
mod style;

use rune::{App, AppHandle, AppSpec, Color, Cx, El, Pixels, Transition, Tx, col, el, row, spacer, text};
use rune_kit_core::Kit;
use tokio::runtime::Handle;
use tokio::sync::watch;
use xcap::image::RgbaImage;

use crate::server::Canvas;
use crate::sharing::{Sharing, Status};
use crate::source::{self, Choice, Source};
use picker::Pickers;
use style::{FAINT, MUTED, SUCCESS, WARNING};

const SIZE: (f32, f32) = (940.0, 680.0);
const MIN_SIZE: (f32, f32) = (820.0, 640.0);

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
    Display,
    Window,
    Region,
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

pub struct State {
    control: Control,
    handle: AppHandle<State>,
    pickers: Pickers,
    kit: Kit,
    page: Page,
    mode: Mode,
    /// The displays and windows to pick from, `None` until they are listed.
    displays: Option<Vec<Card>>,
    windows: Option<Vec<Card>>,
    status: Status,
    /// What the shared source looked like when it was chosen.
    preview: Option<Pixels>,
    /// The title of a source that went away, until another one is chosen.
    lost: Option<String>,
    connected: usize,
    /// Whether the drawing is hidden on this computer.
    hidden: bool,
    /// Show the pairing code although a tablet is connected.
    show_code: bool,
    /// The key of the button whose text was just copied.
    copied: Option<&'static str>,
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
            let choices = if mode == Mode::Display { source::displays() } else { source::windows() };
            handle.update(move |state, _| {
                let cards = Some(choices.into_iter().map(Card::from).collect());
                match mode {
                    Mode::Display => state.displays = cards,
                    _ => state.windows = cards,
                }
            });
        });
    }

    fn choose(&mut self, mode: Mode) {
        self.page = Page::Choose;
        self.mode = mode;
        self.copied = None;
        self.list();
    }

    fn share(&mut self, source: Source, title: String, detail: String, preview: Option<Pixels>) {
        if self.control.sharing.start(source, title, detail) {
            self.preview = preview;
            self.lost = None;
            self.show_code = false;
            self.page = Page::Session;
            self.status = self.control.sharing.status().borrow().clone();
        } else {
            // It went away since it was listed.
            self.list();
        }
    }

    fn is_shared(&self, source: Source) -> bool {
        matches!(&self.status, Status::Sharing(shared) if shared.source == source)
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
    fn update(&mut self) -> bool {
        let connected = *self.control.tablets.borrow();
        if connected > self.connected {
            self.show_code = false;
        }
        let mut changed = std::mem::replace(&mut self.connected, connected) != connected;
        let hidden = !*self.control.canvas.visibility().borrow();
        changed |= std::mem::replace(&mut self.hidden, hidden) != hidden;

        let status = self.control.sharing.status().borrow().clone();
        let area = |status: &Status| status.area().map(|area| area.size());
        let lost = matches!(status, Status::Lost(_)) && !matches!(self.status, Status::Lost(_));
        changed |= lost || area(&status) != area(&self.status);
        if let (true, Status::Lost(title)) = (lost, &status) {
            self.lost = Some(title.clone());
            self.preview = None;
        }
        self.status = status;
        if lost {
            self.choose(self.mode);
        }
        changed
    }
}

/// The control window, with its region pickers.
pub fn install(app: App<State>, control: Control) -> App<State> {
    let handle = app.handle();
    let pickers = Pickers::new(handle.clone());
    let sharing = control.sharing.clone();
    let follow = move |_: &rune::DisplayEvent, displays: &[rune::Display]| sharing.set_displays(displays.to_vec());
    app.on_displays(follow).init(move || State {
        control,
        handle,
        pickers,
        kit: style::kit(),
        page: Page::Choose,
        mode: Mode::Display,
        displays: None,
        windows: None,
        status: Status::Idle,
        preview: None,
        lost: None,
        connected: 0,
        hidden: false,
        show_code: false,
        copied: None,
    })
}

pub fn app() -> App<State> {
    let spec = AppSpec {
        fonts: &[style::FONT],
        // The overlays inherit these. The mono slot too, so that nothing brings a second family.
        families: (style::FAMILY, style::FAMILY),
        setup: Some(|state: &mut State, waker| {
            let mut tablets = state.control.tablets.clone();
            let mut status = state.control.sharing.status();
            let mut visibility = state.control.canvas.visibility();
            state.control.runtime.spawn(async move {
                loop {
                    let changed = tokio::select! {
                        changed = tablets.changed() => changed,
                        changed = status.changed() => changed,
                        changed = visibility.changed() => changed,
                    };
                    if changed.is_err() {
                        break;
                    }
                    waker();
                }
            });
            state.list();
        }),
        poll: Some(|state: &mut State, _, _: &mut Tx| state.update()),
        min_size: Some(MIN_SIZE),
        ..AppSpec::without_init("Inkpane", SIZE, view)
    };
    App::new(spec)
        // It has thumbnails of everything there is to share, which a shared display would show.
        .exclude_from_capture(crate::screen::HIDE_OVERLAY)
        // Figures of one width, so that sizes and counts don't move as they change.
        .family_features(style::FAMILY, "'tnum' 1, 'lnum' 1")
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let (width, _) = cx.window_size();
    cx.help_look(rune::HelpLook::system(true).font(style::SMALL));
    let (name, page) = match state.page {
        Page::Choose => ("choose", choose::view(state, width)),
        Page::Session if state.connected == 0 || state.show_code => ("pair", pair::view(state)),
        Page::Session => ("connected", connected::view(state)),
    };
    // The list to choose from draws its own margin, so that nothing of its cards is clipped.
    let body = col()
        .key(name)
        .grow(1.0)
        .min_h(0.0)
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
        .transition_motion(style::arrival(), rune::Spring::NONE)
        .child(page);
    col()
        .w_full()
        .h_full()
        .fill(Color::srgb(style::BACKGROUND))
        .px(28.0)
        .pb(28.0)
        .on_escape(|state: &mut State, _: &mut Tx| match state.page {
            Page::Choose if state.status.area().is_some() => state.page = Page::Session,
            Page::Choose => {}
            Page::Session => state.show_code = false,
        })
        .child(header(state))
        .child(body)
}

fn header(state: &State) -> El {
    let (light, label) = match (&state.status, state.connected) {
        (Status::Sharing(_), 0) => (WARNING, "Waiting for a tablet".to_owned()),
        (Status::Sharing(_), 1) => (SUCCESS, "1 tablet connected".to_owned()),
        (Status::Sharing(_), count) => (SUCCESS, format!("{count} tablets connected")),
        _ => (FAINT, "Not sharing".to_owned()),
    };
    row()
        .h(76.0)
        .px(4.0)
        .items_center()
        .gap(10.0)
        .child(style::lockup(28.0))
        .child(spacer())
        .child(
            row()
                .h(28.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(14.0)
                .border(1.0, style::wash(0.09))
                .role("status")
                .child(style::dot(light))
                .child(el().child(text(label).font(style::SMALL).color(Color::srgb(MUTED)))),
        )
}
