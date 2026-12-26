//! The snapshots taken since the app started. They live in memory and nowhere else.

use std::error::Error;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Bytes;
use rune::Pixels;
use tokio::sync::watch;
use xcap::image::codecs::png::{CompressionType, FilterType, PngEncoder};
use xcap::image::{ExtendedColorType, ImageEncoder, RgbaImage, imageops};

/// The largest preview, in pixels: a hanging print at its largest on a screen with two pixels per
/// point.
const PREVIEW: (u32, u32) = (440, 270);

/// What was shared when a snapshot was taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Screen,
    Window,
    Region,
}

pub struct Snapshot {
    /// Grows with every snapshot, so the oldest has the smallest one. The first is 0.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub kind: Kind,
    /// The local time it was taken, as `HH:MM:SS`.
    pub time: String,
    /// The picture with the drawing. A 4K one is 33 MB as pixels, so it is only decoded to be shown
    /// or copied.
    pub png: Bytes,
    pub preview: Pixels,
}

#[derive(Default)]
struct Inner {
    /// Oldest first.
    kept: Vec<Arc<Snapshot>>,
    /// What the last removal took away, for Undo.
    removed: Vec<Arc<Snapshot>>,
    /// How many were ever taken.
    taken: u64,
}

#[derive(Clone, Default)]
pub struct Snapshots {
    inner: Arc<Mutex<Inner>>,
    changed: watch::Sender<()>,
}

impl Snapshots {
    /// Keeps a picture with its drawing and returns how many were taken so far. Encoding takes a
    /// while, so don't call it on a thread that has to stay responsive.
    pub fn add(&self, image: RgbaImage, kind: Kind) -> Result<u64, Box<dyn Error>> {
        // To the second: several are often taken in one minute, one after another.
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        let (width, height) = image.dimensions();
        let mut png = Vec::new();
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Sub)
            .write_image(&image, width, height, ExtendedColorType::Rgba8)?;
        let shrink = (width as f32 / PREVIEW.0 as f32).max(height as f32 / PREVIEW.1 as f32).max(1.0);
        let side = |pixels: u32| ((pixels as f32 / shrink).round() as u32).max(1);
        let preview = imageops::thumbnail(&image, side(width), side(height));
        let (preview_width, preview_height) = preview.dimensions();
        let preview = Pixels::from_rgba(preview_width, preview_height, preview.into_raw());

        // The encoder leaves room to spare, which would be kept as long as the snapshot.
        png.shrink_to_fit();
        let png = png.into();

        let mut inner = self.lock();
        let id = inner.taken;
        inner.taken += 1;
        inner.kept.push(Arc::new(Snapshot { id, width, height, kind, time, png, preview }));
        let taken = inner.taken;
        drop(inner);
        self.changed.send_replace(());
        Ok(taken)
    }

    /// The snapshots there are now, oldest first.
    pub fn kept(&self) -> Vec<Arc<Snapshot>> {
        self.lock().kept.clone()
    }

    pub fn taken(&self) -> u64 {
        self.lock().taken
    }

    /// How many snapshots Undo would bring back.
    pub fn removed(&self) -> usize {
        self.lock().removed.len()
    }

    pub fn remove(&self, id: u64) {
        let mut inner = self.lock();
        let Some(index) = inner.kept.iter().position(|snapshot| snapshot.id == id) else { return };
        inner.removed = vec![inner.kept.remove(index)];
        drop(inner);
        self.changed.send_replace(());
    }

    pub fn clear(&self) {
        let mut inner = self.lock();
        if inner.kept.is_empty() {
            return;
        }
        inner.removed = std::mem::take(&mut inner.kept);
        drop(inner);
        self.changed.send_replace(());
    }

    /// Drops what the last removal took away, for good.
    pub fn forget_removed(&self) {
        let forgotten = std::mem::take(&mut self.lock().removed);
        if !forgotten.is_empty() {
            self.changed.send_replace(());
        }
    }

    /// Brings back what the last removal took, among the ones taken since. Returns their ids.
    pub fn undo(&self) -> Vec<u64> {
        let mut inner = self.lock();
        let removed = std::mem::take(&mut inner.removed);
        let ids: Vec<u64> = removed.iter().map(|snapshot| snapshot.id).collect();
        inner.kept.extend(removed);
        inner.kept.sort_by_key(|snapshot| snapshot.id);
        drop(inner);
        self.changed.send_replace(());
        ids
    }

    /// Resolves every time a snapshot is added, removed or brought back.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("no code panics while holding the snapshots")
    }
}
