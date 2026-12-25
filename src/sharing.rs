//! What is being shared now. The overlay covers it, the drawing has its size and the recorder
//! follows it.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rune::{DisplayTarget, OverlayHandle, OverlayPlacement};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::paint::Layers;
use crate::server::Canvas;
use crate::source::{Area, Source};

/// How often a shared window is checked for having moved, changed size or gone away.
const FOLLOW_INTERVAL: Duration = Duration::from_millis(150);

#[derive(Clone)]
pub struct Shared {
    pub source: Source,
    /// The display's or the application's name.
    pub title: String,
    pub detail: String,
    pub area: Area,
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
    pub fn in_place(&self) -> bool {
        match self {
            Status::Sharing(Shared { source: source @ Source::Window(_), area, .. }) => source.locate() == Some(*area),
            _ => true,
        }
    }
}

struct Screens {
    /// The displays as Rune knows them.
    displays: Vec<rune::Display>,
    outline: bool,
    /// Counts the times sharing started, so that the outline makes its entrance each time.
    starts: u64,
}

#[derive(Clone)]
pub struct Sharing {
    status: watch::Sender<Status>,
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
        let screens = Arc::new(Mutex::new(Screens { displays, outline: true, starts: 0 }));
        let sharing = Self { status, screens, canvas, overlay };
        let follower = sharing.clone();
        std::thread::spawn(move || {
            let mut status = follower.status.subscribe();
            loop {
                let window = matches!(
                    &*status.borrow_and_update(),
                    Status::Sharing(Shared { source: Source::Window(_), .. })
                );
                if window {
                    std::thread::sleep(FOLLOW_INTERVAL);
                    follower.refresh();
                } else if runtime.block_on(status.changed()).is_err() {
                    break;
                }
            }
        });
        sharing
    }

    /// Shares `area` of nothing real, with no overlay to place.
    #[cfg(test)]
    pub fn showing(canvas: Canvas, area: Area) -> Self {
        let source = Source::Display(area.display);
        let shared = Shared { source, title: String::new(), detail: String::new(), area };
        let status = watch::Sender::new(Status::Sharing(shared));
        let screens = Arc::new(Mutex::new(Screens { displays: Vec::new(), outline: true, starts: 1 }));
        Self { status, screens, canvas, overlay: OverlayHandle::disconnected() }
    }

    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }

    /// Starts sharing `source`, clearing the drawing if it is something else. Returns whether it
    /// is still there to be shared.
    pub fn start(&self, source: Source, title: String, detail: String) -> bool {
        let mut screens = self.lock();
        let Some(area) = source.locate() else { return false };
        let same = matches!(&*self.status.borrow(), Status::Sharing(shared) if shared.source == source);
        if same {
            self.canvas.resize(area.size());
        } else {
            self.canvas.share(area.size());
            screens.starts += 1;
        }
        self.place(&screens, area);
        self.show_outline(&screens);
        self.overlay.show();
        self.status.send_replace(Status::Sharing(Shared { source, title, detail, area }));
        true
    }

    /// Catches up with the shared source if it moved, changed size or is gone.
    pub fn refresh(&self) {
        let screens = self.lock();
        let Status::Sharing(shared) = self.status.borrow().clone() else { return };
        match shared.source.locate() {
            Some(area) if area == shared.area => {}
            Some(area) => {
                self.canvas.resize(area.size());
                self.place(&screens, area);
                self.status.send_replace(Status::Sharing(Shared { area, ..shared }));
            }
            None => {
                self.overlay.hide();
                self.canvas.unshare();
                self.status.send_replace(Status::Lost(shared.title));
            }
        }
    }

    /// Stops sharing: the tablets are told that there is nothing to see.
    pub fn stop(&self) {
        let _screens = self.lock();
        if self.status.borrow().area().is_none() {
            return;
        }
        self.overlay.hide();
        self.canvas.unshare();
        self.status.send_replace(Status::Idle);
    }

    /// The displays connected now.
    pub fn displays(&self) -> Vec<rune::Display> {
        self.lock().displays.clone()
    }

    /// Follows displays being added, removed or changed.
    pub fn set_displays(&self, displays: Vec<rune::Display>) {
        let mut screens = self.lock();
        screens.displays = displays;
        if let Some(area) = self.status.borrow().area() {
            self.place(&screens, area);
        }
        drop(screens);
        self.refresh();
    }

    pub fn outline(&self) -> bool {
        self.lock().outline
    }

    pub fn set_outline(&self, outline: bool) {
        let mut screens = self.lock();
        screens.outline = outline;
        self.show_outline(&screens);
    }

    fn show_outline(&self, screens: &Screens) {
        let outline = screens.outline.then_some(screens.starts);
        self.overlay.update(move |layers, _| layers.outline = outline);
    }

    /// Puts the overlay over `area`.
    fn place(&self, screens: &Screens, area: Area) {
        let origin = |display: &rune::Display| {
            let [x, y, ..] = display.native_bounds();
            (x as i32, y as i32)
        };
        let display = screens.displays.iter().find(|display| origin(display) == area.origin);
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
