//! What can be shared (a display, an application window or a region of a display) and where
//! each one is.

use xcap::image::{RgbaImage, imageops};
#[cfg(not(target_os = "linux"))]
use xcap::{Monitor, Window};

/// Windows smaller than this, in xcap's units, are toolbars and helpers nobody wants to share.
#[cfg(not(target_os = "linux"))]
const MIN_WINDOW: (u32, u32) = (160, 100);
/// The largest size of a thumbnail in the list of sources.
const THUMBNAIL: (u32, u32) = (640, 400);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn intersection(self, other: Rect) -> Option<Rect> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.x.saturating_add_unsigned(self.width).min(other.x.saturating_add_unsigned(other.width));
        let bottom = self.y.saturating_add_unsigned(self.height).min(other.y.saturating_add_unsigned(other.height));
        (right > left && bottom > top)
            .then(|| Rect { x: left, y: top, width: left.abs_diff(right), height: top.abs_diff(bottom) })
    }
}

/// A display where xcap places it on the desktop: in pixels on Windows, in points on macOS.
#[cfg(any(not(target_os = "linux"), test))]
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub id: u32,
    pub bounds: Rect,
    /// Pixels per unit of `bounds`.
    pub density: f32,
    /// Pixels per point.
    pub scale: f32,
}

#[cfg(any(not(target_os = "linux"), test))]
impl Display {
    /// The whole display in its own pixels.
    fn pixels(&self) -> Rect {
        let side = |units: u32| (units as f32 * self.density).round() as u32;
        Rect { x: 0, y: 0, width: side(self.bounds.width), height: side(self.bounds.height) }
    }

    fn area(&self, rect: Rect) -> Area {
        let origin = (self.bounds.x, self.bounds.y);
        Area { display: self.id, origin, rect, scale: self.scale, whole: rect == self.pixels() }
    }
}

/// The shared part of one display. The recording is cropped to it, the overlay covers it and the
/// drawing has its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub display: u32,
    /// Where that display starts on the desktop, to find it among the ones Rune knows.
    pub origin: (i32, i32),
    /// Relative to the display, in its pixels.
    pub rect: Rect,
    /// Pixels per point.
    pub scale: f32,
    /// Whether it is the whole display.
    pub whole: bool,
}

impl Area {
    /// Its position and size in points of its display.
    pub fn points(&self) -> [f32; 4] {
        [self.rect.x as f32, self.rect.y as f32, self.rect.width as f32, self.rect.height as f32]
            .map(|pixels| pixels / self.scale)
    }

    /// Its width and height in points.
    pub fn size(&self) -> [f32; 2] {
        let [_, _, width, height] = self.points();
        [width, height]
    }
}

/// The part of a window on the display that shows most of it.
#[cfg(any(not(target_os = "linux"), test))]
fn locate_window(window: Rect, displays: &[Display]) -> Option<Area> {
    displays
        .iter()
        .filter_map(|display| {
            let part = window.intersection(display.bounds)?;
            let pixels = |units: i64| (units as f32 * display.density).round() as i32;
            let left = pixels(i64::from(part.x) - i64::from(display.bounds.x));
            let top = pixels(i64::from(part.y) - i64::from(display.bounds.y));
            let width = pixels(i64::from(part.width)) as u32;
            let height = pixels(i64::from(part.height)) as u32;
            let rect = Rect { x: left, y: top, width, height }.intersection(display.pixels())?;
            Some((u64::from(part.width) * u64::from(part.height), display.area(rect)))
        })
        .max_by_key(|(shown, _)| *shown)
        .map(|(_, area)| area)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Display(u32),
    Window(u32),
    /// A rectangle of a display, relative to it and in its pixels.
    Region(u32, Rect),
}

/// What kind of source to choose, show in the bar or remember with a snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Screen,
    Window,
    Region,
}

impl Source {
    pub fn kind(self) -> Kind {
        match self {
            Self::Display(_) => Kind::Screen,
            Self::Window(_) => Kind::Window,
            Self::Region(..) => Kind::Region,
        }
    }
}

/// The recorder and the follower use the same display geometry until Rune reports a change.
#[derive(Default)]
#[cfg(not(target_os = "linux"))]
pub struct Locator {
    displays: Vec<Display>,
    #[cfg(target_os = "macos")]
    window: Option<Window>,
}

#[cfg(not(target_os = "linux"))]
impl Locator {
    /// Where the source is now, or `None` if it is gone or minimized.
    pub fn locate(&mut self, source: Source) -> Option<Area> {
        if self.displays.is_empty() {
            self.displays = all_displays();
        }
        let find = |id| self.displays.iter().find(|display| display.id == id);
        match source {
            Source::Display(id) => find(id).map(|display| display.area(display.pixels())),
            Source::Region(id, rect) => {
                let display = find(id)?;
                Some(display.area(rect.intersection(display.pixels())?))
            }
            Source::Window(id) => {
                let rect = self.window_bounds(id)?;
                locate_window(rect, &self.displays).or_else(|| {
                    // The window can reach a new display before Rune tells us about it.
                    self.displays = all_displays();
                    locate_window(rect, &self.displays)
                })
            }
        }
    }

    // On macOS each xcap 0.11 bounds getter looks up the ID in the on-screen list. It fails
    // for closed, hidden or minimized windows and other Spaces. is_minimized would also list
    // the displays via is_maximized, without telling us anything more.
    #[cfg(target_os = "macos")]
    fn window_bounds(&mut self, id: u32) -> Option<Rect> {
        if self.window.as_ref().and_then(|window| window.id().ok()) != Some(id) {
            self.window = find_window(id);
        }
        bounds(self.window.as_ref()?)
    }

    // On Windows a closed HWND can fail the bounds query, but a hidden or cloaked window
    // (including another desktop's) can still have bounds. Only Window::all checks visibility
    // and DWMWA_CLOAKED. Other backends can have snapshot properties, so refresh there too.
    #[cfg(not(target_os = "macos"))]
    fn window_bounds(&mut self, id: u32) -> Option<Rect> {
        let window = find_window(id)?;
        if window.is_minimized().ok()? {
            return None;
        }
        bounds(&window)
    }
}

#[cfg(not(target_os = "linux"))]
fn find_window(id: u32) -> Option<Window> {
    Window::all().ok()?.into_iter().find(|window| window.id().ok() == Some(id))
}

/// A source to pick from, with what it looks like.
#[cfg(not(target_os = "linux"))]
pub struct Choice {
    pub source: Source,
    pub title: String,
    pub detail: String,
    pub thumbnail: Option<RgbaImage>,
}

#[cfg(not(target_os = "linux"))]
fn monitors() -> Vec<(Monitor, Display)> {
    let describe = |monitor: &Monitor| -> xcap::XCapResult<Display> {
        let scale = monitor.scale_factor()?;
        let bounds = Rect { x: monitor.x()?, y: monitor.y()?, width: monitor.width()?, height: monitor.height()? };
        // macOS places displays and windows in points but records pixels.
        let density = if cfg!(target_os = "macos") { scale } else { 1.0 };
        Ok(Display { id: monitor.id()?, bounds, density, scale })
    };
    let monitors = Monitor::all().unwrap_or_default();
    monitors.into_iter().filter_map(|monitor| describe(&monitor).ok().map(|display| (monitor, display))).collect()
}

#[cfg(not(target_os = "linux"))]
fn all_displays() -> Vec<Display> {
    monitors().into_iter().map(|(_, display)| display).collect()
}

#[cfg(not(target_os = "linux"))]
fn bounds(window: &Window) -> Option<Rect> {
    let x = window.x().ok()?;
    let y = window.y().ok()?;
    Some(Rect { x, y, width: window.width().ok()?, height: window.height().ok()? })
}

pub fn thumbnail(image: &impl xcap::image::GenericImageView<Pixel = xcap::image::Rgba<u8>>) -> RgbaImage {
    let (width, height) = image.dimensions();
    let shrink = (width as f32 / THUMBNAIL.0 as f32).max(height as f32 / THUMBNAIL.1 as f32).max(1.0);
    let side = |pixels: u32| ((pixels as f32 / shrink) as u32).max(1);
    imageops::thumbnail(image, side(width), side(height))
}

/// Keep the selected rectangle for `Sharing::start` to recheck even if its preview fails.
#[cfg(not(target_os = "linux"))]
pub fn region(origin: (i32, i32), rect: Rect) -> Option<(Source, Option<RgbaImage>)> {
    let (monitor, display) = monitors().into_iter()
        .find(|(_, display)| (display.bounds.x, display.bounds.y) == origin)?;
    let preview = rect.intersection(display.pixels()).and_then(|part| {
        let image = monitor.capture_image().ok()?;
        let crop = imageops::crop_imm(&image, part.x as u32, part.y as u32, part.width, part.height);
        Some(thumbnail(&*crop))
    });
    Some((Source::Region(display.id, rect), preview))
}

/// Every display, the main one first and the rest from left to right.
#[cfg(not(target_os = "linux"))]
pub fn displays() -> Vec<Choice> {
    let mut monitors = monitors();
    monitors.sort_by_key(|(monitor, display)| {
        (!monitor.is_primary().unwrap_or(false), display.bounds.x, display.bounds.y)
    });
    monitors
        .into_iter()
        .enumerate()
        .map(|(index, (monitor, display))| {
            let pixels = display.pixels();
            let title = match monitor.is_primary().unwrap_or(false) {
                true => "Main screen".to_owned(),
                false => format!("Screen {}", index + 1),
            };
            Choice {
                source: Source::Display(display.id),
                title,
                detail: format!("{} × {}", pixels.width, pixels.height),
                thumbnail: monitor.capture_image().ok().map(|image| thumbnail(&image)),
            }
        })
        .collect()
}

/// The application windows on the screen, front to back. Leaves out this app's own, minimized
/// ones and those without a title.
#[cfg(not(target_os = "linux"))]
pub fn windows() -> Vec<Choice> {
    let displays = all_displays();
    let describe = |window: &Window| {
        // Checked first: asking this app's own windows for their title waits on its UI thread.
        if window.pid().ok()? == std::process::id() || window.is_minimized().unwrap_or(false) {
            return None;
        }
        let bounds = bounds(window)?;
        if bounds.width < MIN_WINDOW.0 || bounds.height < MIN_WINDOW.1 {
            return None;
        }
        locate_window(bounds, &displays)?;
        let title = window.title().ok().filter(|title| !title.trim().is_empty())?;
        let app = window.app_name().ok().filter(|app| !app.trim().is_empty());
        // The dock and the menu bar of macOS.
        if matches!(app.as_deref(), Some("Dock" | "Window Server")) {
            return None;
        }
        Some(Choice {
            source: Source::Window(window.id().ok()?),
            title: app.unwrap_or_else(|| title.clone()),
            detail: title,
            thumbnail: window.capture_image().ok().map(|image| thumbnail(&image)),
        })
    };
    Window::all().unwrap_or_default().iter().filter_map(describe).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    /// A 1920 × 1080 display at 100%, and to its left a 3840 × 2160 one at 150%.
    fn desktop() -> [Display; 2] {
        [
            Display { id: 1, bounds: rect(0, 0, 1920, 1080), density: 1.0, scale: 1.0 },
            Display { id: 2, bounds: rect(-3840, -200, 3840, 2160), density: 1.0, scale: 1.5 },
        ]
    }

    #[test]
    fn a_window_is_cropped_to_the_display_that_shows_most_of_it() {
        let area = locate_window(rect(-600, 100, 900, 600), &desktop()).unwrap();
        assert_eq!((area.display, area.rect), (2, rect(3240, 300, 600, 600)));
        assert_eq!(area.points(), [2160.0, 200.0, 400.0, 400.0]);
        assert!(!area.whole);

        let area = locate_window(rect(1800, 1000, 900, 600), &desktop()).unwrap();
        assert_eq!((area.display, area.rect), (1, rect(1800, 1000, 120, 80)));
        assert_eq!(locate_window(rect(-32000, -32000, 160, 28), &desktop()), None);
    }

    #[test]
    fn a_window_placed_in_points_is_cropped_in_pixels() {
        let retina = Display { id: 1, bounds: rect(0, 0, 1512, 982), density: 2.0, scale: 2.0 };
        let area = locate_window(rect(100, 50, 600, 400), &[retina]).unwrap();
        assert_eq!(area.rect, rect(200, 100, 1200, 800));
        assert_eq!(area.points(), [100.0, 50.0, 600.0, 400.0]);
        assert!(locate_window(rect(0, 0, 1512, 982), &[retina]).unwrap().whole);
    }
}
