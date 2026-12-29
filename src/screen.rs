//! Streams what is shared to the tablets and puts their drawings on pictures of it.

use std::error::Error;
use std::io::Cursor;
use std::sync::Arc;
#[cfg(not(target_os = "linux"))]
use std::sync::mpsc::RecvTimeoutError;
#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};

use axum::body::Bytes;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
#[cfg(not(target_os = "linux"))]
use tokio::runtime::Handle;
use tokio::sync::watch;
use xcap::image::{ImageFormat, ImageReader, RgbaImage, imageops};
#[cfg(not(target_os = "linux"))]
use xcap::{CaptureRegion, Monitor, VideoRecorderOptions};
use xcap::FrameBufferPool;

use crate::sharing::Status;
use crate::snapshots::Kind;
use crate::source::Source;
#[cfg(any(not(target_os = "linux"), test))]
use crate::source::Rect;

pub(crate) const MAX_FPS: u32 = 15;
const JPEG_QUALITY: u8 = 80;
/// JPEG compresses blocks of this many pixels per side.
const JPEG_BLOCK: usize = 8;
/// Keep small buffers between updates even when only a few pixels change.
const SMALL_BUFFER: usize = 256 * 1024;
#[cfg(not(target_os = "linux"))]
const RETRY_DELAY: Duration = Duration::from_secs(1);
/// How long recording has to keep failing before anyone is told.
#[cfg(not(target_os = "linux"))]
const STALLED_AFTER: Duration = Duration::from_secs(3);
/// How often recording checks, while the screen is still, that a tablet is still there and what
/// is shared hasn't changed.
#[cfg(not(target_os = "linux"))]
const IDLE_CHECK: Duration = Duration::from_millis(100);
/// How long what is shared has to stay in a place before its picture goes out. A moved window is
/// reported in its new place before the screen shows it there, and a picture takes a moment to
/// arrive.
#[cfg(not(target_os = "linux"))]
const SETTLE: Duration = Duration::from_millis(200);

/// Windows starts with all our windows excluded. Only the ink may become visible in
/// other captures, once our own recorder has excluded it. macOS filters its own recording.
pub const HIDE_OVERLAY: bool = cfg!(any(windows, target_os = "linux"));

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// What the screen showed at one moment.
pub struct Picture {
    width: usize,
    height: usize,
    /// Keep the recorder's channel order through cropping, diffing and JPEG encoding.
    bgra: bool,
    pixels: Vec<u8>,
    pool: Option<FrameBufferPool>,
    #[cfg(target_os = "linux")]
    permit: Option<(crate::linux::Permit, u64)>,
}

impl Drop for Picture {
    fn drop(&mut self) {
        if let Some(pool) = &self.pool {
            pool.recycle(std::mem::take(&mut self.pixels));
        }
    }
}

/// A rectangle in pixels. `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn bytes(self) -> usize {
        (self.right - self.left) * (self.bottom - self.top) * 4
    }
}

/// Kept by one tablet for as long as it is watching the screen.
#[derive(Default)]
pub struct EncodeScratch {
    cropped: Vec<u8>,
    encoded: Vec<u8>,
}

impl EncodeScratch {
    pub fn is_large(&self) -> bool {
        self.cropped.capacity().max(self.encoded.capacity()) > SMALL_BUFFER
    }

    /// Keep some room for changes of different sizes, but let go of a past spike.
    fn trim(&mut self) {
        for buffer in [&mut self.cropped, &mut self.encoded] {
            if buffer.capacity() > SMALL_BUFFER.max(buffer.len().saturating_mul(4)) {
                *buffer = Vec::new();
            }
        }
    }
}

impl Picture {
    #[cfg(target_os = "linux")]
    pub fn captured(mut frame: crate::linux::Frame, permit: crate::linux::Permit, epoch: u64) -> Self {
        // An authorization granted later must never retroactively release an old frame.
        let permit = if permit.allowed() { permit } else { crate::linux::Permit::default() };
        Self { width: frame.width, height: frame.height, bgra: frame.bgra, pixels: std::mem::take(&mut frame.pixels),
            permit: Some((permit, epoch)), pool: Some(frame.pool.clone()) }
    }

    #[cfg(target_os = "linux")]
    pub fn allowed(&self) -> bool {
        self.permit.as_ref().map_or(cfg!(test), |(permit, epoch)| permit.allowed() && permit.epoch() == *epoch)
    }

    #[cfg(target_os = "linux")]
    pub fn size(&self) -> [u32; 2] {
        [self.width as u32, self.height as u32]
    }

    #[cfg(target_os = "linux")]
    pub fn authorized_by(&self, permit: &crate::linux::Permit) -> bool {
        self.permit.as_ref().is_some_and(|(p, _)| p.same(permit))
    }

    #[cfg(target_os = "linux")]
    pub fn repeats(&self, other: &Self) -> bool {
        other.allowed() && self.matches(self.whole(), other)
    }

    #[cfg(target_os = "linux")]
    pub fn present(&self, previous: Option<&Self>, image: &rune::Pixels, scratch: &mut Vec<u8>) {
        let Some(area) = self.changed_area(previous) else { return };
        let [width, height] = self.size();
        let stride = self.width * 4;
        // Rune accepts only straight RGBA. Convert just the rows and columns the
        // display needs, leaving the capture in its native order for the encoder.
        scratch.resize(self.pixels.len(), 0);
        for y in area.top..area.bottom {
            let range = y * stride + area.left * 4..y * stride + area.right * 4;
            let target = scratch[range.clone()].as_chunks_mut::<4>().0;
            let source = self.pixels[range].as_chunks::<4>().0;
            if self.bgra {
                for (out, &[b, g, r, _]) in target.iter_mut().zip(source) { *out = [r, g, b, 255] }
            } else {
                for (out, &[r, g, b, _]) in target.iter_mut().zip(source) { *out = [r, g, b, 255] }
            }
        }
        if area == self.whole() {
            *scratch = image.replace(width, height, std::mem::take(scratch));
        } else {
            image.update_rects(width, height, scratch, &[[area.left as u32, area.top as u32,
                (area.right - area.left) as u32, (area.bottom - area.top) as u32]]);
        }
    }

    fn whole(&self) -> Area {
        Area { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    #[cfg(any(not(target_os = "linux"), test))]
    fn crop_area(&self, rect: Rect) -> Area {
        let left = (rect.x.max(0) as usize).min(self.width - 1);
        let top = (rect.y.max(0) as usize).min(self.height - 1);
        let width = (rect.width as usize).clamp(1, self.width - left);
        let height = (rect.height as usize).clamp(1, self.height - top);
        Area { left, top, right: left + width, bottom: top + height }
    }

    fn rows(&self, area: Area) -> impl Iterator<Item = &[u8]> {
        let stride = self.width * 4;
        self.pixels[area.top * stride..area.bottom * stride]
            .chunks_exact(stride)
            .map(move |row| &row[area.left * 4..area.right * 4])
    }

    fn matches(&self, area: Area, previous: &Picture) -> bool {
        if self.bgra != previous.bgra
            || (previous.width, previous.height) != (area.right - area.left, area.bottom - area.top) {
            return false;
        }
        if area == self.whole() {
            return self.pixels == previous.pixels;
        }
        self.rows(area).eq(previous.pixels.chunks_exact(previous.width * 4))
    }

    fn copy_rows(&self, area: Area, pixels: &mut Vec<u8>) {
        pixels.clear();
        pixels.reserve(area.bytes());
        for row in self.rows(area) {
            pixels.extend_from_slice(row);
        }
    }

    #[cfg(any(not(target_os = "linux"), test))]
    fn cropped(self: &Arc<Self>, area: Area, pool: &FrameBufferPool) -> Arc<Picture> {
        if area == self.whole() {
            return self.clone();
        }
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let mut pixels = pool.take(area.bytes());
        self.copy_rows(area, &mut pixels);
        Arc::new(Picture { width, height, bgra: self.bgra, pixels, pool: Some(pool.clone()), #[cfg(target_os = "linux")] permit: self.permit.clone() })
    }

    /// What a tablet showing `previous` needs to show this picture, if they differ: the width and
    /// height of the screen and the left and top of the change, as little-endian `u16`s, and then
    /// the change as a JPEG.
    pub fn changes_since(&self, previous: Option<&Picture>, scratch: &mut EncodeScratch) -> Option<Bytes> {
        let area = self.changed_area(previous)?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let stride = self.width * 4;
        let pixels = if area.left == 0 && area.right == self.width {
            scratch.cropped.clear();
            &self.pixels[area.top * stride..area.bottom * stride]
        } else {
            self.copy_rows(area, &mut scratch.cropped);
            &scratch.cropped[..]
        };

        let to_u16 = |side: usize| u16::try_from(side).expect("screens are below 65536 pixels");
        let message = &mut scratch.encoded;
        message.clear();
        for side in [self.width, self.height, area.left, area.top] {
            message.extend_from_slice(&to_u16(side).to_le_bytes());
        }
        let mut encoder = Encoder::new(&mut *message, JPEG_QUALITY);
        // Halving the colour resolution, the usual default, smears small coloured text.
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        let color = if self.bgra { ColorType::Bgra } else { ColorType::Rgba };
        encoder
            .encode(pixels, to_u16(width), to_u16(height), color)
            .expect("the pixels match the size and writing to memory can't fail");
        let changes = Bytes::copy_from_slice(message);
        scratch.trim();
        Some(changes)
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
        for pixel in image.pixels_mut() {
            if self.bgra { pixel.0.swap(0, 2) }
            pixel[3] = u8::MAX;
        }
        imageops::overlay(&mut image, &drawing, 0, 0);
        image.pixels_mut().for_each(|pixel| pixel[3] = u8::MAX);
        Ok(image)
    }

    /// The smallest area with every pixel that changed, grown to whole JPEG blocks so that its
    /// edges don't show.
    fn changed_area(&self, previous: Option<&Picture>) -> Option<Area> {
        let comparable = |other: &&Picture| {
            (other.width, other.height, other.bgra) == (self.width, self.height, self.bgra)
        };
        let Some(previous) = previous.filter(comparable) else {
            return Some(self.whole());
        };
        let stride = self.width * 4;
        let rows = |y: usize| {
            let range = y * stride..(y + 1) * stride;
            (&previous.pixels[range.clone()], &self.pixels[range])
        };
        let changed = |&y: &usize| {
            let (old, new) = rows(y);
            old != new
        };
        let top = (0..self.height).find(changed)?;
        let bottom = (top + 1..self.height).rfind(changed).unwrap_or(top) + 1;

        // Start at the two changed edges. Once the blocks span the screen, nothing inside
        // can grow the change, even when the last block is only a few pixels wide.
        let (mut left, mut right) = (self.width, 0);
        for y in std::iter::once(top).chain((top + 1..bottom).rev()) {
            let (old, new) = rows(y);
            if y != top && y != bottom - 1 && old == new {
                continue;
            }
            let (old, new) = (old.as_chunks::<4>().0, new.as_chunks::<4>().0);
            let differs = |&x: &usize| old[x] != new[x];
            if let Some(x) = (0..left).find(differs) {
                left = x / JPEG_BLOCK * JPEG_BLOCK;
            }
            if let Some(x) = (right..self.width).rfind(differs) {
                right = (x + 1).next_multiple_of(JPEG_BLOCK).min(self.width);
            }
            if left == 0 && right == self.width {
                break;
            }
        }
        Some(Area {
            left,
            top: top / JPEG_BLOCK * JPEG_BLOCK,
            right,
            bottom: bottom.next_multiple_of(JPEG_BLOCK).min(self.height),
        })
    }
}

impl From<RgbaImage> for Picture {
    fn from(image: RgbaImage) -> Self {
        let (width, height) = (image.width() as usize, image.height() as usize);
        Self { width, height, bgra: false, pixels: image.into_raw(), pool: None, #[cfg(target_os = "linux")] permit: None }
    }
}

#[cfg(not(target_os = "linux"))]
type Publisher = watch::Sender<Option<Arc<Picture>>>;
#[cfg(not(target_os = "linux"))]
type Target = (Source, Rect);

/// Publishes the shared part of the pictures of one display.
#[cfg(not(target_os = "linux"))]
struct Cropper<'a> {
    publisher: &'a Publisher,
    stalled: &'a watch::Sender<bool>,
    status: &'a watch::Receiver<Status>,
    display: u32,
    /// The region the recorder already crops to, if any.
    fixed_region: Option<Target>,
    crop_pool: FrameBufferPool,
    /// Largest crop in this pool, in bytes, even through a gradual resize.
    crop_peak: usize,
    /// The latest picture of the whole display, or of the fixed region.
    full: Option<Arc<Picture>>,
    /// Where the latest picture was published or rejected. Only retry it elsewhere.
    checked: Option<Target>,
    /// What has been settling since when.
    place: Option<(Target, Instant)>,
}

#[cfg(not(target_os = "linux"))]
impl Cropper<'_> {
    /// What this recording can show, until the display or the recorder's crop changes.
    fn target(&self, status: &Status) -> Option<Target> {
        let Status::Sharing(shared) = status else { return None };
        let target = (shared.source, shared.area.rect);
        (shared.area.display == self.display && self.fixed_region.is_none_or(|fixed| fixed == target))
            .then_some(target)
    }

    fn show(&mut self, picture: Picture) {
        if let Some(full) = self.full.as_mut().and_then(Arc::get_mut) {
            *full = picture;
        } else {
            self.full = Some(Arc::new(picture));
        }
        self.publish();
    }

    /// Shows what is still missing or has changed place, even if the screen is still.
    fn follow(&mut self) {
        if self.target(&self.status.borrow()) != self.checked {
            self.publish();
        }
    }

    /// Waits while what is shared has just got to its place, or a shared window has left it, as
    /// that part of the screen may show what is behind.
    fn publish(&mut self) {
        let status = self.status.borrow();
        let (Some(target), Some(full)) = (self.target(&status), &self.full) else { return };
        let since = match self.place {
            Some((place, since)) if place == target => since,
            _ => {
                self.checked = None;
                Instant::now()
            }
        };
        self.place = Some((target, since));
        // A whole Windows display has no window bounds to settle. Its protected
        // first picture can reach the tablet while the recorder is still opening.
        let desktop = cfg!(windows) && matches!(target.0, Source::Display(_));
        if !desktop && since.elapsed() < SETTLE {
            return;
        }

        let area = if self.fixed_region.is_some() { full.whole() } else { full.crop_area(target.1) };
        let previous = self.publisher.borrow().clone();
        let same = previous.as_ref().is_some_and(|prev| full.matches(area, prev));
        // Only an unchanged picture in the same place can skip the live window check.
        if (!same || self.checked != Some(target)) && !status.in_place() {
            // This frame may show what was behind the window. Even if it moves back,
            // wait for a fresh frame and let the window settle again.
            self.place = None;
            self.checked = Some(target);
            return;
        }
        if !same {
            // xcap won't reuse a buffer more than twice the requested size, but can keep it
            // indefinitely. Pictures still in flight return to their old pool when dropped.
            let needed = if area == full.whole() { 0 } else { area.bytes() };
            if self.crop_peak > needed.saturating_mul(2) {
                self.crop_pool = FrameBufferPool::new(3);
                self.crop_peak = 0;
            }
            self.crop_peak = self.crop_peak.max(needed);
            self.publisher.send_replace(Some(full.cropped(area, &self.crop_pool)));
        } else if area == full.whole() {
            // Return the duplicate capture to the pool even if no more frames arrive.
            self.full = previous;
        }
        recovered(self.stalled);
        self.checked = Some(target);
    }
}

#[cfg(not(target_os = "linux"))]
fn recovered(stalled: &watch::Sender<bool>) {
    stalled.send_if_modified(|stalled| std::mem::replace(stalled, false));
}

#[derive(Clone)]
pub struct Screen {
    #[cfg(target_os = "linux")]
    sharing: Option<crate::sharing::Sharing>,
    pictures: watch::Receiver<Option<Arc<Picture>>>,
    status: watch::Receiver<Status>,
}

impl Screen {
    #[cfg(target_os = "linux")]
    pub fn linux(sharing: &crate::sharing::Sharing) -> Self {
        Self { sharing: Some(sharing.clone()), pictures: sharing.pictures(), status: sharing.status() }
    }

    #[cfg(target_os = "linux")]
    pub fn discard_frames(&self) {
        if let Some(sharing) = &self.sharing { sharing.discard_frames() }
    }

    /// Records on its own thread while something is shared and `tablets` is above zero, and sets
    /// `stalled` while that keeps failing.
    #[cfg(not(target_os = "linux"))]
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
        Self { #[cfg(target_os = "linux")] sharing: None, pictures, status: watch::channel(Status::Idle).1 }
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
        #[cfg(target_os = "linux")]
        if !picture.allowed() { return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()) }
        let result = picture.with_drawing(drawing);
        #[cfg(target_os = "linux")]
        if !picture.allowed() { return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()) }
        result
    }
}

/// A frozen picture already has its ink. The live window may have changed size, so bound the
/// decode independently of it, up to an 8K frame in either orientation.
pub fn frozen(png: &[u8]) -> Result<RgbaImage> {
    let reader = || ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let (width, height) = reader().into_dimensions()?;
    if width.max(height) > u32::from(u16::MAX) || u64::from(width) * u64::from(height) > 8192 * 4320 {
        return Err("the frozen picture is too large".into());
    }
    Ok(reader().decode()?.into_rgba8())
}

/// Copy and Snapshot use the same fast PNG encoder, off the UI and server threads.
pub fn png(image: &RgbaImage) -> Result<Arc<[u8]>> {
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner().into())
}

/// Publishes what is shared every time it changes, until the last tablet leaves or sharing moves
/// to another display.
#[cfg(not(target_os = "linux"))]
fn record(
    publisher: &Publisher,
    stalled: &watch::Sender<bool>,
    tablets: &watch::Receiver<usize>,
    status: &watch::Receiver<Status>,
) -> Result<()> {
    let (source, area) = match &*status.borrow() {
        Status::Sharing(shared) => (shared.source, shared.area),
        _ => return Ok(()),
    };
    let display = area.display;
    // A fixed region never moves, so the recorder can crop on the GPU without ever reopening.
    // Reopening DXGI on Windows takes ~210–350 ms, so moving windows keep full-display capture.
    let fixed = match source {
        Source::Region(..) if !area.whole => {
            let rect = area.rect;
            // CaptureRegion uses monitor units: points on macOS, pixels on Windows.
            let divisor = if cfg!(target_os = "macos") { area.scale } else { 1.0 };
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
        fixed_region: fixed.map(|_| (source, area.rect)),
        crop_pool: FrameBufferPool::new(3),
        crop_peak: 0,
        full: None,
        checked: None,
        place: None,
    };
    let pool = FrameBufferPool::new(3);
    let preview = if cfg!(windows) && matches!(source, Source::Display(_)) {
        monitor(display).ok()
    } else {
        None
    };
    #[cfg(windows)]
    {
        // Keep the quick first picture on Windows. GDI is safe only while the
        // ink is still excluded globally. A failed preview can wait for WGC.
        if let Some(monitor) = &preview
            && strayink_capture::protect_ink().is_ok()
            && let Ok(initial) = monitor.capture_image() {
            cropper.show(initial.into());
        }
        if fixed.is_some() {
            cropper.place = Some(((source, area.rect), Instant::now()));
        }
        let crop = fixed.map(|r| [r.x, r.y, r.width, r.height]);
        if let Ok(mut capture) = strayink_capture::Capture::start(display, crop, MAX_FPS) {
            while *tablets.borrow() > 0 && cropper.target(&status.borrow()).is_some() {
                match capture.receive(IDLE_CHECK, |bytes| pool.take(bytes)) {
                    Ok(Some(frame)) => cropper.show(Picture {
                        width: frame.width, height: frame.height, bgra: true,
                        pixels: frame.pixels, pool: Some(pool.clone()),
                    }),
                    Ok(None) => cropper.follow(),
                    // Retry a working session after a display change or device reset.
                    // Only fall back when a new session can't produce a filtered frame.
                    Err(error) if capture.active() => return Err(error.into()),
                    Err(_) => break,
                }
            }
            if *tablets.borrow() == 0 || cropper.target(&status.borrow()).is_none() {
                return Ok(());
            }
        }
        // DXGI and its initial GDI image both need the global exclusion. If we can't
        // restore it, report the recording failure rather than send a doubled drawing.
        strayink_capture::protect_ink()?;
    }
    let monitor = match preview {
        Some(monitor) => monitor,
        None => monitor(display)?,
    };
    if HIDE_OVERLAY && cropper.full.is_none() {
        // Windows only records changes, so a still screen needs a first picture of its own. On
        // macOS it would show the ink, and the recording starts with a picture anyway.
        let initial = match fixed {
            Some(region) => monitor.capture_region(region.x, region.y, region.width, region.height)?,
            None => monitor.capture_image()?,
        };
        cropper.show(initial.into());
    }
    let mut options = VideoRecorderOptions::default().fps(MAX_FPS).buffer_pool(pool.clone());
    options.captures_cursor = false;
    if let Some(region) = fixed {
        options = options.region(region);
    }
    let (recorder, frames) = monitor.video_recorder_with_options(options)?;
    recorder.start()?;
    while *tablets.borrow() > 0 && cropper.target(&status.borrow()).is_some() {
        match frames.recv_timeout(IDLE_CHECK) {
            Ok(frame) => cropper.show(Picture {
                width: frame.width as usize,
                height: frame.height as usize,
                bgra: false,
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

#[cfg(not(target_os = "linux"))]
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
        Picture { width, height, bgra: false, pixels, pool: None, #[cfg(target_os = "linux")] permit: None }
    }

    #[test]
    fn switching_capture_formats_refreshes_the_tablet_and_preserves_snapshot_colors() {
        let rgba = Picture::from(RgbaImage::from_pixel(8, 8, xcap::image::Rgba([190, 60, 10, 255])));
        let mut native = picture(12, 8, &[]);
        native.bgra = true;
        for pixel in native.pixels.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[10, 60, 190, 255]);
        }
        let crop = Area { left: 2, top: 0, right: 10, bottom: 8 };
        let bgra = Arc::new(native).cropped(crop, &FrameBufferPool::new(1));
        let mut scratch = EncodeScratch::default();
        assert_eq!(bgra.changes_since(None, &mut scratch), rgba.changes_since(None, &mut scratch));
        let empty = png(&RgbaImage::new(8, 8)).unwrap();
        assert_eq!(bgra.with_drawing(&empty).unwrap(), rgba.with_drawing(&empty).unwrap());

        // Identical bytes have a different meaning after falling back to DXGI.
        let mut switched = picture(8, 8, &[]);
        switched.pixels.clone_from(&bgra.pixels);
        assert!(!switched.matches(switched.whole(), &bgra));
        assert_eq!(switched.changed_area(Some(&bgra)), Some(switched.whole()));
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
    fn an_interior_row_can_reach_the_last_partial_block() {
        let before = picture(100, 60, &[]);
        let after = picture(100, 60, &[(0, 10), (99, 20), (95, 30)]);
        assert_eq!(after.changed_area(Some(&before)), Some(Area { left: 0, top: 8, right: 100, bottom: 32 }));
    }

    #[test]
    fn only_pixels_in_the_shared_rows_count_towards_a_change() {
        let full = Arc::new(picture(100, 60, &[(9, 20), (30, 20), (10, 30)]));
        let area = full.crop_area(Rect { x: 10, y: 20, width: 20, height: 10 });
        assert!(full.matches(area, &picture(20, 10, &[])));
        let changed = Arc::new(picture(100, 60, &[(29, 29)]));
        assert!(!changed.matches(area, &picture(20, 10, &[])));
        let cropped = changed.cropped(area, &FrameBufferPool::new(3));
        assert!(changed.matches(area, &cropped));
        assert_eq!(cropped.pixels, picture(20, 10, &[(19, 9)]).pixels);
    }
}
