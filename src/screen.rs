//! Streams what is shared to the tablets and puts their drawings on pictures of it.

use std::error::Error;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use tokio::runtime::Handle;
use tokio::sync::watch;
use xcap::image::{ImageFormat, ImageReader, RgbaImage, imageops};
use xcap::{CaptureRegion, FrameBufferPool, Monitor, VideoRecorderOptions};

use crate::sharing::Status;
use crate::snapshots::Kind;
use crate::source::{Rect, Source};

const MAX_FPS: u32 = 15;
const JPEG_QUALITY: u8 = 80;
/// JPEG compresses blocks of this many pixels per side.
const JPEG_BLOCK: usize = 8;
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// How long recording has to keep failing before anyone is told.
const STALLED_AFTER: Duration = Duration::from_secs(3);
/// How often recording checks, while the screen is still, that a tablet is still there and what
/// is shared hasn't changed.
const IDLE_CHECK: Duration = Duration::from_millis(100);
/// How long what is shared has to stay in a place before its picture goes out. A moved window is
/// reported in its new place before the screen shows it there, and a picture takes a moment to
/// arrive.
const SETTLE: Duration = Duration::from_millis(200);

/// Whether the overlay must hide from every capture so the ink isn't streamed back to the tablet
/// that drew it. macOS leaves this app's windows out of the recording instead.
pub const HIDE_OVERLAY: bool = cfg!(windows);

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// What the screen showed at one moment.
pub struct Picture {
    width: usize,
    height: usize,
    /// RGBA rows from top to bottom.
    pixels: Vec<u8>,
    pool: Option<FrameBufferPool>,
}

impl Drop for Picture {
    fn drop(&mut self) {
        if let Some(pool) = &self.pool {
            pool.recycle(std::mem::take(&mut self.pixels));
        }
    }
}

/// A rectangle in pixels. `right` and `bottom` are exclusive.
#[derive(Debug, PartialEq)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Picture {
    /// The part of the picture inside `rect`, or the picture itself if that is all of it.
    fn cropped(self: &Arc<Self>, rect: Rect) -> Arc<Picture> {
        let left = (rect.x.max(0) as usize).min(self.width - 1);
        let top = (rect.y.max(0) as usize).min(self.height - 1);
        let width = (rect.width as usize).clamp(1, self.width - left);
        let height = (rect.height as usize).clamp(1, self.height - top);
        if (width, height) == (self.width, self.height) {
            return self.clone();
        }
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in self.pixels.chunks_exact(self.width * 4).skip(top).take(height) {
            pixels.extend_from_slice(&row[left * 4..(left + width) * 4]);
        }
        Arc::new(Picture { width, height, pixels, pool: None })
    }

    /// What a tablet showing `previous` needs to show this picture, if they differ: the width and
    /// height of the screen and the left and top of the change, as little-endian `u16`s, and then
    /// the change as a JPEG.
    pub fn changes_since(&self, previous: Option<&Picture>) -> Option<Bytes> {
        let area = self.changed_area(previous)?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let stride = self.width * 4;
        let cropped;
        let pixels: &[u8] = if area.left == 0 && area.right == self.width {
            &self.pixels[area.top * stride..area.bottom * stride]
        } else {
            let mut buf = Vec::with_capacity(width * height * 4);
            for row in self.pixels.chunks_exact(stride).skip(area.top).take(height) {
                buf.extend_from_slice(&row[area.left * 4..area.right * 4]);
            }
            cropped = buf;
            &cropped
        };

        let to_u16 = |side: usize| u16::try_from(side).expect("screens are below 65536 pixels");
        let header = [self.width, self.height, area.left, area.top];
        let mut message: Vec<u8> =
            header.into_iter().flat_map(|side| to_u16(side).to_le_bytes()).collect();
        let mut encoder = Encoder::new(&mut message, JPEG_QUALITY);
        // Halving the colour resolution, the usual default, smears small coloured text.
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        encoder
            .encode(pixels, to_u16(width), to_u16(height), ColorType::Rgba)
            .expect("the pixels match the size and writing to memory can't fail");
        Some(message.into())
    }

    /// This picture with the drawing on top: a PNG of the same size, transparent where there is no
    /// ink.
    pub fn with_drawing(&self, png: &[u8]) -> Result<RgbaImage> {
        let reader = || ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
        // Checked before decoding: the screen may have changed size since the tablet painted it.
        let (width, height) = reader().into_dimensions()?;
        if (width as usize, height as usize) != (self.width, self.height) {
            let size = format!("{}x{}", self.width, self.height);
            return Err(format!("the drawing is {width}x{height} and the screen {size}").into());
        }
        let drawing = reader().decode()?.into_rgba8();
        let mut image = RgbaImage::from_raw(width, height, self.pixels.clone())
            .expect("the pixels match the size");
        // A screen is opaque, but recorders don't promise to say so, and blending rounds down.
        let opaque = |image: &mut RgbaImage| image.pixels_mut().for_each(|pixel| pixel[3] = u8::MAX);
        opaque(&mut image);
        imageops::overlay(&mut image, &drawing, 0, 0);
        opaque(&mut image);
        Ok(image)
    }

    /// The smallest area with every pixel that changed, grown to whole JPEG blocks so that its
    /// edges don't show.
    fn changed_area(&self, previous: Option<&Picture>) -> Option<Area> {
        let same_size = |other: &&Picture| (other.width, other.height) == (self.width, self.height);
        let Some(previous) = previous.filter(same_size) else {
            return Some(Area { left: 0, top: 0, right: self.width, bottom: self.height });
        };
        let mut changed: Option<Area> = None;
        let stride = self.width * 4;
        let rows = previous.pixels.chunks_exact(stride).zip(self.pixels.chunks_exact(stride));
        for (y, (old, new)) in rows.enumerate().filter(|(_, (old, new))| old != new) {
            let (old, new) = (old.as_chunks::<4>().0, new.as_chunks::<4>().0);
            let area = changed.get_or_insert(Area { left: self.width, top: y, right: 0, bottom: y });
            area.bottom = y + 1;
            let differs = |x: &usize| old[*x] != new[*x];
            area.left = (0..area.left).find(differs).unwrap_or(area.left);
            area.right = (area.right..self.width).rfind(differs).map_or(area.right, |x| x + 1);
        }
        changed.map(|area| Area {
            left: area.left / JPEG_BLOCK * JPEG_BLOCK,
            top: area.top / JPEG_BLOCK * JPEG_BLOCK,
            right: area.right.next_multiple_of(JPEG_BLOCK).min(self.width),
            bottom: area.bottom.next_multiple_of(JPEG_BLOCK).min(self.height),
        })
    }
}

impl From<RgbaImage> for Picture {
    fn from(image: RgbaImage) -> Self {
        let (width, height) = (image.width() as usize, image.height() as usize);
        Self { width, height, pixels: image.into_raw(), pool: None }
    }
}

type Publisher = watch::Sender<Option<Arc<Picture>>>;

/// Publishes the shared part of the pictures of one display.
struct Cropper<'a> {
    publisher: &'a Publisher,
    stalled: &'a watch::Sender<bool>,
    status: &'a watch::Receiver<Status>,
    display: u32,
    /// Whether the recorder already crops frames to the shared rectangle.
    fixed_region: bool,
    /// The latest picture of the whole display, or of the fixed region.
    full: Option<Arc<Picture>>,
    /// The part of it that was published, if it was.
    published: Option<Rect>,
    /// The part to show and since when.
    place: Option<(Rect, Instant)>,
}

impl Cropper<'_> {
    /// The part to show, while what is shared stays on this display.
    fn rect(&self) -> Option<Rect> {
        let area = self.status.borrow().area()?;
        (area.display == self.display).then_some(area.rect)
    }

    fn show(&mut self, picture: Picture) {
        self.full = Some(Arc::new(picture));
        self.published = None;
        self.publish();
    }

    /// Shows what is still missing or has changed place, even if the screen is still.
    fn follow(&mut self) {
        if self.rect() != self.published {
            self.publish();
        }
    }

    /// Waits while what is shared has just got to its place, or a shared window has left it, as
    /// that part of the screen may show what is behind.
    fn publish(&mut self) {
        let (Some(rect), Some(full)) = (self.rect(), &self.full) else { return };
        let since = match self.place {
            Some((place, since)) if place == rect => since,
            _ => Instant::now(),
        };
        self.place = Some((rect, since));
        let status = self.status.borrow().clone();
        if since.elapsed() < SETTLE || !status.in_place() {
            return;
        }
        let next = if self.fixed_region { full.clone() } else { full.cropped(rect) };
        let same = self.publisher.borrow().as_ref().is_some_and(|prev| {
            (prev.width, prev.height) == (next.width, next.height) && prev.pixels == next.pixels
        });
        if !same {
            self.publisher.send_replace(Some(next));
        }
        recovered(self.stalled);
        self.published = Some(rect);
    }
}

fn recovered(stalled: &watch::Sender<bool>) {
    stalled.send_if_modified(|stalled| std::mem::replace(stalled, false));
}

#[derive(Clone)]
pub struct Screen {
    pictures: watch::Receiver<Option<Arc<Picture>>>,
    status: watch::Receiver<Status>,
}

impl Screen {
    /// Records on its own thread while something is shared and `tablets` is above zero, and sets
    /// `stalled` while that keeps failing.
    pub fn spawn(
        runtime: Handle,
        tablets: watch::Receiver<usize>,
        mut status: watch::Receiver<Status>,
        stalled: watch::Sender<bool>,
    ) -> Self {
        let (publisher, pictures) = watch::channel(None);
        let screen = Self { pictures, status: status.clone() };
        std::thread::spawn(move || {
            let mut waiting = tablets.clone();
            // Since when every attempt has failed without a picture.
            let mut failing = None;
            loop {
                if *tablets.borrow() == 0 || status.borrow().area().is_none() {
                    failing = None;
                    recovered(&stalled);
                }
                if runtime.block_on(waiting.wait_for(|count| *count > 0)).is_err()
                    || runtime.block_on(status.wait_for(|status| status.area().is_some())).is_err()
                {
                    break;
                }
                let recorded = record(&publisher, &stalled, &tablets, &status);
                // An old picture must not outlast the recording.
                let showed = publisher.send_replace(None).is_some();
                if showed || recorded.is_ok() {
                    failing = None;
                }
                if let Err(error) = recorded {
                    eprintln!("screen recording stopped, retrying: {error}");
                    if failing.get_or_insert_with(Instant::now).elapsed() >= STALLED_AFTER {
                        stalled.send_if_modified(|stalled| !std::mem::replace(stalled, true));
                    }
                    std::thread::sleep(RETRY_DELAY);
                }
            }
        });
        screen
    }

    /// A screen that shows `pictures` instead of recording.
    #[cfg(test)]
    pub fn showing(pictures: watch::Receiver<Option<Arc<Picture>>>) -> Self {
        Self { pictures, status: watch::channel(Status::Idle).1 }
    }

    /// The latest picture of the screen.
    pub fn pictures(&self) -> watch::Receiver<Option<Arc<Picture>>> {
        self.pictures.clone()
    }

    /// What the pictures are of.
    pub fn kind(&self) -> Kind {
        match &*self.status.borrow() {
            Status::Sharing(shared) => match shared.source {
                Source::Display(_) => Kind::Screen,
                Source::Window(_) => Kind::Window,
                Source::Region(..) => Kind::Region,
            },
            Status::Idle | Status::Lost(_) => Kind::Screen,
        }
    }

    /// The latest picture with `drawing`, a PNG painted by a tablet, on top.
    pub fn annotated(&self, drawing: &[u8]) -> Result<RgbaImage> {
        let picture = self.pictures.borrow().clone().ok_or("there is no picture of the screen yet")?;
        picture.with_drawing(drawing)
    }
}

/// Puts a picture on the computer's clipboard.
pub fn copy_image(image: RgbaImage) -> Result<()> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let image = arboard::ImageData { width, height, bytes: image.into_raw().into() };
    Ok(arboard::Clipboard::new()?.set_image(image)?)
}

/// Publishes what is shared every time it changes, until the last tablet leaves or sharing moves
/// to another display.
fn record(
    publisher: &Publisher,
    stalled: &watch::Sender<bool>,
    tablets: &watch::Receiver<usize>,
    status: &watch::Receiver<Status>,
) -> Result<()> {
    let Some(area) = status.borrow().area() else { return Ok(()) };
    let monitor = monitor(area.display)?;
    let display = area.display;
    // A fixed region never moves, so the recorder can crop on the GPU without ever reopening.
    // Reopening DXGI on Windows takes ~210–350 ms, so moving windows keep full-display capture.
    let fixed = match &*status.borrow() {
        Status::Sharing(shared) if matches!(shared.source, Source::Region(..)) && !shared.area.whole => {
            let rect = shared.area.rect;
            // CaptureRegion uses monitor units: points on macOS, pixels on Windows.
            let divisor = if cfg!(target_os = "macos") { shared.area.scale } else { 1.0 };
            let units = |value: f32| (value / divisor).round().max(0.0) as u32;
            Some(CaptureRegion {
                x: units(rect.x.max(0) as f32),
                y: units(rect.y.max(0) as f32),
                width: units(rect.width as f32).max(1),
                height: units(rect.height as f32).max(1),
            })
        }
        _ => None,
    };
    let mut cropper = Cropper {
        publisher,
        stalled,
        status,
        display,
        fixed_region: fixed.is_some(),
        full: None,
        published: None,
        place: None,
    };
    if HIDE_OVERLAY {
        // Windows only records changes, so a still screen needs a first picture of its own. On
        // macOS it would show the ink, and the recording starts with a picture anyway.
        let initial = match fixed {
            Some(region) => monitor.capture_region(region.x, region.y, region.width, region.height)?,
            None => monitor.capture_image()?,
        };
        cropper.show(initial.into());
    }
    let pool = FrameBufferPool::new(4);
    let mut options = VideoRecorderOptions::default().fps(MAX_FPS).buffer_pool(pool.clone());
    options.captures_cursor = false;
    if let Some(region) = fixed {
        options = options.region(region);
    }
    let (recorder, frames) = monitor.video_recorder_with_options(options)?;
    recorder.start()?;
    while *tablets.borrow() > 0 && cropper.rect().is_some_and(|rect| fixed.is_none() || rect == area.rect) {
        match frames.recv_timeout(IDLE_CHECK) {
            Ok(frame) => cropper.show(Picture {
                width: frame.width as usize,
                height: frame.height as usize,
                pixels: frame.raw,
                pool: Some(pool.clone()),
            }),
            Err(RecvTimeoutError::Timeout) => cropper.follow(),
            Err(RecvTimeoutError::Disconnected) => return Err("the recorder closed".into()),
        }
    }
    recorder.stop()?;
    Ok(())
}

fn monitor(id: u32) -> Result<Monitor> {
    Monitor::all()?
        .into_iter()
        .find(|monitor| monitor.id().ok() == Some(id))
        .ok_or_else(|| "the shared display is gone".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, white: &[(usize, usize)]) -> Picture {
        let mut pixels = vec![0; width * height * 4];
        for (x, y) in white {
            pixels[(y * width + x) * 4..][..4].fill(255);
        }
        Picture { width, height, pixels, pool: None }
    }

    #[test]
    fn the_changed_area_covers_every_change_in_whole_blocks() {
        let (before, after) = (picture(100, 60, &[]), picture(100, 60, &[(30, 20), (17, 41)]));
        let area = after.changed_area(Some(&before));
        assert_eq!(area, Some(Area { left: 16, top: 16, right: 32, bottom: 48 }));
    }

    #[test]
    fn the_changed_area_stays_inside_the_screen() {
        let (before, after) = (picture(100, 60, &[]), picture(100, 60, &[(99, 59)]));
        let area = after.changed_area(Some(&before));
        assert_eq!(area, Some(Area { left: 96, top: 56, right: 100, bottom: 60 }));
    }
}
