//! Streams the primary display to the tablets and copies annotated screenshots.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use axum::body::Bytes;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use rune::OverlayHandle;
use tokio::runtime::Handle;
use tokio::sync::watch;
use xcap::image::RgbaImage;
use xcap::{Monitor, VideoRecorderOptions};

use crate::ink::Layers;

const MAX_FPS: u32 = 15;
const JPEG_QUALITY: u8 = 80;
/// JPEG compresses blocks of this many pixels per side.
const JPEG_BLOCK: usize = 8;
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// How often recording checks that a tablet is still there while the screen is still.
const IDLE_CHECK: Duration = Duration::from_millis(500);
/// How long the desktop takes to recompose after the overlay's visibility to captures changes.
const RECOMPOSE_DELAY: Duration = Duration::from_millis(120);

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
    /// What a tablet showing `previous` needs to show this picture, if they differ: the width and
    /// height of the screen and the left and top of the change, as little-endian `u16`s, and then
    /// the change as a JPEG.
    pub fn changes_since(&self, previous: Option<&Picture>) -> Option<Bytes> {
        let area = self.changed_area(previous)?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let rows = self.pixels.chunks_exact(self.width * 4).skip(area.top).take(height);
        let pixels: Vec<u8> =
            rows.flat_map(|row| &row[area.left * 4..area.right * 4]).copied().collect();

        let to_u16 = |side: usize| u16::try_from(side).expect("screens are below 65536 pixels");
        let header = [self.width, self.height, area.left, area.top];
        let mut message: Vec<u8> =
            header.into_iter().flat_map(|side| to_u16(side).to_le_bytes()).collect();
        let mut encoder = Encoder::new(&mut message, JPEG_QUALITY);
        // Halving the colour resolution, the usual default, smears small coloured text.
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        encoder
            .encode(&pixels, to_u16(width), to_u16(height), ColorType::Rgba)
            .expect("the pixels match the size and writing to memory can't fail");
        Some(message.into())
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
        Self { width, height, pixels: image.into_raw() }
    }
}

type Publisher = watch::Sender<Option<Arc<Picture>>>;

#[derive(Clone)]
pub struct Screen {
    pictures: watch::Receiver<Option<Arc<Picture>>>,
    overlay: OverlayHandle<Layers>,
    /// Set while a screenshot makes the overlay visible to captures.
    paused: Arc<AtomicBool>,
}

impl Screen {
    /// Records on its own thread while `tablets` is above zero.
    pub fn spawn(
        runtime: Handle,
        tablets: watch::Receiver<usize>,
        overlay: OverlayHandle<Layers>,
    ) -> Self {
        let (publisher, pictures) = watch::channel(None);
        let paused = Arc::new(AtomicBool::new(false));
        let screen = Self { pictures, overlay, paused: paused.clone() };
        std::thread::spawn(move || {
            let mut waiting = tablets.clone();
            while runtime.block_on(waiting.wait_for(|count| *count > 0)).is_ok() {
                if let Err(error) = record(&publisher, &tablets, &paused) {
                    eprintln!("screen recording stopped, retrying: {error}");
                    std::thread::sleep(RETRY_DELAY);
                }
                // The next tablet shouldn't start with an old picture of the screen.
                publisher.send_replace(None);
            }
        });
        screen
    }

    /// The latest picture of the screen.
    pub fn pictures(&self) -> watch::Receiver<Option<Arc<Picture>>> {
        self.pictures.clone()
    }

    /// Puts a screenshot with the drawing on the computer's clipboard.
    pub fn copy(&self) -> Result<()> {
        let capture = || primary_monitor().and_then(|monitor| Ok(monitor.capture_image()?));
        let image = if HIDE_OVERLAY { self.with_visible_overlay(capture) } else { capture() }?;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let image = arboard::ImageData { width, height, bytes: image.into_raw().into() };
        Ok(arboard::Clipboard::new()?.set_image(image)?)
    }

    fn with_visible_overlay<T>(&self, capture: impl FnOnce() -> T) -> T {
        let set_visible = |visible: bool| {
            self.overlay.set_exclude_from_capture(!visible);
            std::thread::sleep(RECOMPOSE_DELAY);
        };
        self.paused.store(true, Ordering::Release);
        set_visible(true);
        let captured = capture();
        set_visible(false);
        self.paused.store(false, Ordering::Release);
        captured
    }
}

/// Publishes the screen every time it changes, until the last tablet leaves.
fn record(
    publisher: &Publisher,
    tablets: &watch::Receiver<usize>,
    paused: &AtomicBool,
) -> Result<()> {
    let monitor = primary_monitor()?;
    let publish = |picture: Picture| {
        publisher.send_replace(Some(Arc::new(picture)));
    };
    if HIDE_OVERLAY {
        // Windows only records changes, so a still screen needs a first picture of its own. On
        // macOS it would show the ink, and the recording starts with a picture anyway.
        publish(monitor.capture_image()?.into());
    }
    let mut options = VideoRecorderOptions::default().fps(MAX_FPS);
    options.captures_cursor = false;
    let (recorder, frames) = monitor.video_recorder_with_options(options)?;
    recorder.start()?;
    let mut missed_changes = false;
    while *tablets.borrow() > 0 {
        let received = frames.recv_timeout(IDLE_CHECK);
        if paused.load(Ordering::Acquire) {
            missed_changes = true;
        } else if missed_changes {
            // A frame still queued from the pause may show the ink.
            while frames.try_recv().is_ok() {}
            publish(monitor.capture_image()?.into());
            missed_changes = false;
        } else {
            match received {
                Ok(frame) => publish(Picture {
                    width: frame.width as usize,
                    height: frame.height as usize,
                    pixels: frame.raw,
                }),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("the recorder closed".into()),
            }
        }
    }
    recorder.stop()?;
    Ok(())
}

fn primary_monitor() -> Result<Monitor> {
    Monitor::all()?
        .into_iter()
        .find(|monitor| monitor.is_primary().unwrap_or(false))
        .ok_or_else(|| "no primary display".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, white: &[(usize, usize)]) -> Picture {
        let mut pixels = vec![0; width * height * 4];
        for (x, y) in white {
            pixels[(y * width + x) * 4..][..4].fill(255);
        }
        Picture { width, height, pixels }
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

    #[test]
    fn a_first_picture_or_a_new_size_is_sent_whole() {
        let whole = || Some(Area { left: 0, top: 0, right: 100, bottom: 60 });
        assert_eq!(picture(100, 60, &[]).changed_area(None), whole());
        assert_eq!(picture(100, 60, &[]).changed_area(Some(&picture(60, 100, &[]))), whole());
    }

    #[test]
    fn a_still_screen_sends_nothing() {
        let still = picture(100, 60, &[(5, 5)]);
        assert!(still.changes_since(Some(&picture(100, 60, &[(5, 5)]))).is_none());
    }

    #[test]
    fn a_change_says_where_it_goes() {
        let message = picture(100, 60, &[(30, 20)]).changes_since(Some(&picture(100, 60, &[])));
        let message = message.unwrap();
        assert_eq!(message[..8], [100, 0, 60, 0, 24, 0, 16, 0]);
        assert_eq!(message[8..10], [0xff, 0xd8], "a JPEG follows");
    }
}
