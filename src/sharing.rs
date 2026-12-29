//! What is being shared now. The overlay covers it, the drawing has its size and the recorder
//! follows it.

use std::sync::{Arc, Mutex, MutexGuard};
#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};

use rune::OverlayHandle;
use rune::{DisplayTarget, OverlayPlacement};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::paint::Layers;
use crate::server::Canvas;
use crate::source::{Area, Source};
#[cfg(not(target_os = "linux"))]
use crate::source::Locator;
#[cfg(target_os = "linux")]
#[path = "linux/desktop.rs"]
mod desktop;

/// How often a shared window is checked for having moved, changed size or gone away.
#[cfg(not(target_os = "linux"))]
const FOLLOW_INTERVAL: Duration = Duration::from_millis(150);

#[cfg(not(target_os = "linux"))]
#[derive(Default)]
struct Tracking {
    locator: Locator,
    /// The follower can skip a check the recorder just made. Never the other way around.
    confirmed: Option<Instant>,
}

#[derive(Clone)]
pub struct Shared {
    /// The drawing and its pictures keep this ID through moves and resizes.
    pub share: u32,
    pub source: Source,
    /// The display's or the application's name.
    pub title: String,
    pub detail: String,
    pub area: Area,
    #[cfg(not(target_os = "linux"))]
    tracking: Arc<Mutex<Tracking>>,
}

#[cfg(not(target_os = "linux"))]
impl Shared {
    fn tracking(&self) -> MutexGuard<'_, Tracking> {
        self.tracking.lock().expect("no code panics while locating a source")
    }
}

#[derive(Clone)]
pub enum Status {
    /// Nothing was chosen yet, or sharing was stopped.
    Idle,
    Sharing(Shared),
    /// What was being shared, with this title, was closed or minimized.
    Lost(String),
}

impl Status {
    pub fn area(&self) -> Option<Area> {
        match self {
            Status::Sharing(shared) => Some(shared.area),
            Status::Idle | Status::Lost(_) => None,
        }
    }

    /// Whether a shared window is still where it was last seen.
    #[cfg(not(target_os = "linux"))]
    pub fn in_place(&self) -> bool {
        match self {
            Status::Sharing(shared) if matches!(shared.source, Source::Window(_)) => {
                let mut tracking = shared.tracking();
                let here = tracking.locator.locate(shared.source) == Some(shared.area);
                tracking.confirmed = here.then(Instant::now);
                here
            }
            _ => true,
        }
    }
}

/// Whether the bar on the computer is up over what is shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarMode {
    /// No device has connected since sharing started.
    Waiting,
    Shown,
    /// Hidden by the person, and the outline with it.
    Hidden,
}

/// What the computer shows over what is shared, besides the ink, as the person left it.
#[derive(Clone, Copy, PartialEq)]
pub struct OnScreen {
    /// Whether the outline is wanted. It doesn't show while the bar is hidden.
    pub outline: bool,
    pub bar: BarMode,
}

/// The display Rune knows that `area` is on.
pub fn display_of(displays: &[rune::Display], area: Area) -> Option<&rune::Display> {
    displays.iter().find(|display| {
        let [x, y, ..] = display.native_bounds();
        (x as i32, y as i32) == area.origin
    })
}

struct Screens {
    /// The displays as Rune knows them.
    displays: Vec<rune::Display>,
    /// Counts the times sharing started, so that the outline makes its entrance each time.
    starts: u64,
    #[cfg(target_os = "linux")]
    feed: desktop::Feed,
}

#[derive(Clone)]
pub struct Sharing {
    status: watch::Sender<Status>,
    on_screen: watch::Sender<OnScreen>,
    screens: Arc<Mutex<Screens>>,
    canvas: Canvas,
    overlay: OverlayHandle<Layers>,
}

impl Sharing {
    pub fn new(
        runtime: Handle,
        canvas: Canvas,
        overlay: OverlayHandle<Layers>,
        displays: Vec<rune::Display>,
    ) -> Self {
        let status = watch::Sender::new(Status::Idle);
        let on_screen = watch::Sender::new(OnScreen { outline: true, bar: BarMode::Waiting });
        let screens = Arc::new(Mutex::new(Screens { displays, starts: 0, #[cfg(target_os = "linux")] feed: Default::default() }));
        let sharing = Self { status, on_screen, screens, canvas, overlay };
        #[cfg(target_os = "linux")]
        let _ = runtime;
        #[cfg(not(target_os = "linux"))]
        {
        let follower = sharing.clone();
        std::thread::spawn(move || {
            let mut status = follower.status.subscribe();
            let mut wait = FOLLOW_INTERVAL;
            loop {
                let window = matches!(
                    &*status.borrow_and_update(),
                    Status::Sharing(Shared { source: Source::Window(_), .. })
                );
                if window {
                    std::thread::sleep(wait);
                    wait = follower.refresh(false);
                } else if runtime.block_on(status.changed()).is_err() {
                    break;
                }
            }
        });
        }
        sharing
    }

    /// Shares `area` of nothing real, with no overlay to place.
    #[cfg(test)]
    pub fn showing(canvas: Canvas, area: Area) -> Self {
        let source = Source::Display(area.display);
        let shared = Shared { share: canvas.share_id(), source, title: String::new(), detail: String::new(),
            area, #[cfg(not(target_os = "linux"))] tracking: Arc::default() };
        let status = watch::Sender::new(Status::Sharing(shared));
        let on_screen = watch::Sender::new(OnScreen { outline: true, bar: BarMode::Waiting });
        let screens = Arc::new(Mutex::new(Screens { displays: Vec::new(), starts: 1, #[cfg(target_os = "linux")] feed: Default::default() }));
        Self { status, on_screen, screens, canvas, overlay: OverlayHandle::disconnected() }
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }

    /// Starts sharing `source`, clearing the drawing if it is something else. Returns whether it
    /// is still there to be shared.
    #[cfg(not(target_os = "linux"))]
    pub fn start(&self, source: Source, title: String, detail: String) -> bool {
        let mut screens = self.lock();
        let mut tracking = Tracking::default();
        let Some(area) = tracking.locator.locate(source) else { return false };
        let tracking = Arc::new(Mutex::new(tracking));
        let previous = match &*self.status.borrow() {
            Status::Sharing(shared) if shared.source == source => Some(shared.share),
            _ => None,
        };
        let share = if let Some(share) = previous {
            self.canvas.resize(area.size());
            share
        } else {
            screens.starts += 1;
            self.canvas.share(area.size())
        };
        self.place(&screens, area);
        self.show_outline(&screens);
        self.overlay.show();
        self.status.send_replace(Status::Sharing(Shared { share, source, title, detail, area, tracking }));
        true
    }

    /// Catches up with the shared source and returns how long until the next check is due.
    #[cfg(not(target_os = "linux"))]
    fn refresh(&self, displays_changed: bool) -> Duration {
        let screens = self.lock();
        let status = self.status.borrow();
        let Status::Sharing(shared) = &*status else { return FOLLOW_INTERVAL };
        let mut tracking = shared.tracking();
        if displays_changed {
            *tracking = Tracking::default();
        } else if let Some(remaining) = tracking.confirmed.and_then(|when| FOLLOW_INTERVAL.checked_sub(when.elapsed())) {
            return remaining;
        }
        let area = tracking.locator.locate(shared.source);
        if area == Some(shared.area) {
            return FOLLOW_INTERVAL;
        }
        drop(tracking);
        let shared = shared.clone();
        drop(status);
        match area {
            Some(area) => {
                self.canvas.resize(area.size());
                self.place(&screens, area);
                self.status.send_replace(Status::Sharing(Shared { area, ..shared }));
            }
            None => {
                self.overlay.hide();
                self.canvas.unshare();
                self.status.send_replace(Status::Lost(shared.title));
                self.rest_bar(&screens);
            }
        }
        FOLLOW_INTERVAL
    }

    /// Stops sharing: the tablets are told that there is nothing to see.
    pub fn stop(&self) {
        self.stop_if_current(None);
    }

    /// A recorder can report the system's Stop action after another share has started.
    pub fn stop_if_current(&self, share: Option<u32>) {
        #[cfg(not(target_os = "linux"))]
        let screens = self.lock();
        #[cfg(target_os = "linux")]
        let mut screens = self.lock();
        if let Some(share) = share
            && !matches!(&*self.status.borrow(), Status::Sharing(s) if s.share == share) { return }
        #[cfg(target_os = "linux")]
        screens.feed.clear();
        if self.status.borrow().area().is_none() {
            return;
        }
        self.overlay.hide();
        self.canvas.unshare();
        self.status.send_replace(Status::Idle);
        self.rest_bar(&screens);
    }

    /// The displays connected now.
    pub fn displays(&self) -> Vec<rune::Display> {
        self.lock().displays.clone()
    }

    /// Follows displays being added, removed or changed.
    pub fn set_displays(&self, displays: Vec<rune::Display>) {
        let mut screens = self.lock();
        #[cfg(target_os = "linux")]
        if screens.displays != displays {
            screens.feed.layout.send_replace(());
            if matches!(&*self.status.borrow(), Status::Sharing(s) if !matches!(s.source, Source::Window(_))) {
                screens.feed.clear();
                self.overlay.hide();
                self.canvas.unshare();
                self.status.send_replace(Status::Lost(crate::linux::copy::GEOMETRY_MISSING.to_owned()));
                self.rest_bar(&screens);
            }
        }
        screens.displays = displays;
        #[cfg(not(target_os = "linux"))]
        if let Some(area) = self.status.borrow().area() {
            self.place(&screens, area);
        }
        drop(screens);
        #[cfg(not(target_os = "linux"))]
        self.refresh(true);
        // The usable part of a display can change while what is shared stays where it was.
        self.status.send_modify(|_| {});
    }

    pub fn on_screen(&self) -> watch::Receiver<OnScreen> {
        self.on_screen.subscribe()
    }

    pub fn outline(&self) -> bool {
        self.on_screen.borrow().outline
    }

    pub fn set_outline(&self, outline: bool) {
        let screens = self.lock();
        self.on_screen.send_modify(|on_screen| on_screen.outline = outline);
        self.show_outline(&screens);
    }

    pub fn set_bar(&self, bar: BarMode) {
        let screens = self.lock();
        self.on_screen.send_modify(|on_screen| on_screen.bar = bar);
        self.show_outline(&screens);
    }

    /// What is shared next gets its bar when a device connects to it.
    fn rest_bar(&self, _screens: &Screens) {
        self.on_screen.send_if_modified(|on_screen| {
            std::mem::replace(&mut on_screen.bar, BarMode::Waiting) != BarMode::Waiting
        });
    }

    fn show_outline(&self, screens: &Screens) {
        let OnScreen { outline, bar } = *self.on_screen.borrow();
        let outline = (outline && bar != BarMode::Hidden).then_some(screens.starts);
        self.overlay.update(move |layers, _| layers.outline = outline);
    }

    /// Puts the overlay over `area`.
    fn place(&self, screens: &Screens, area: Area) {
        let display = display_of(&screens.displays, area);
        let target = display.and_then(|display| display.id.clone()).map_or(DisplayTarget::Primary, DisplayTarget::Id);
        let [x, y, width, height] = area.points();
        let placement = match area.whole {
            true => OverlayPlacement::FullScreen,
            false => OverlayPlacement::Rect { x, y, width, height },
        };
        self.overlay.set_display(target);
        self.overlay.set_placement(Some(placement));
    }

    fn lock(&self) -> MutexGuard<'_, Screens> {
        self.screens.lock().expect("no code panics while holding the screens")
    }
}
