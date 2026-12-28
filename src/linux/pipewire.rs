//! Read a single portal-granted PipeWire node. Never connect to the default remote or retarget.

use std::cell::Cell;
use std::io::Cursor;
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::spa::{
    buffer::{DataType, meta::{MetaHeader, MetaHeaderFlags, MetaVideoCrop}},
    param::{ParamType, format::{FormatProperties as Key, MediaSubtype, MediaType}, video::{VideoFormat, VideoInfoRaw}},
    pod::{Pod, Property, Value, object, property, serialize::PodSerializer},
    utils::{Direction, Fraction, Id, Rectangle, SpaTypes},
};
use pw::stream::{StreamBox, StreamFlags, StreamState};
use tokio::sync::watch;

use super::portal::Failure;
use crate::source::Rect;
use std::sync::Mutex;
use crate::screen::MAX_FPS;

const OPEN_TIMEOUT: Duration = Duration::from_secs(8);

/// This is still untrusted. It must not be used as a tablet picture or preview.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub bgra: bool,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Format {
    width: usize,
    height: usize,
    bgra: bool,
}

impl Format {
    fn parse(pod: &Pod) -> Option<Self> {
        let mut info = VideoInfoRaw::new();
        info.parse(pod).ok()?;
        let Rectangle { width, height } = info.size();
        if width == 0 || height == 0 || width.max(height) > u16::MAX.into()
            || u64::from(width) * u64::from(height) > 8192 * 4320 {
            return None;
        }
        let bgra = match info.format() {
            VideoFormat::BGRx | VideoFormat::BGRA => true,
            VideoFormat::RGBx | VideoFormat::RGBA => false,
            _ => return None,
        };
        Some(Self { width: width as usize, height: height as usize, bgra })
    }

    fn read(self, buffer: &mut pw::buffer::Buffer<'_>) -> Option<Frame> {
        if let Some(header) = buffer.find_meta::<MetaHeader>()
            && header.flags().intersects(MetaHeaderFlags::CORRUPTED | MetaHeaderFlags::GAP) {
            return None;
        }
        // Padding outside an advertised crop can contain pixels from an earlier frame.
        let crop = buffer.find_meta::<MetaVideoCrop>().map(|meta| {
            let region = meta.meta_region();
            Rect { x: region.position().x, y: region.position().y,
                width: region.size().width, height: region.size().height }
        });
        let [plane] = buffer.datas_mut() else { return None };
        if !matches!(plane.type_(), DataType::MemFd | DataType::MemPtr) || !plane.chunk().flags().is_empty() {
            return None;
        }
        let start = plane.chunk().offset() as usize;
        let size = plane.chunk().size() as usize;
        let stride = usize::try_from(plane.chunk().stride()).ok()?;
        self.unpack(plane.data()?.get(start..start.checked_add(size)?)?, stride, crop)
    }

    fn unpack(self, bytes: &[u8], stride: usize, crop: Option<Rect>) -> Option<Frame> {
        let crop = crop.unwrap_or(Rect { x: 0, y: 0, width: self.width as u32, height: self.height as u32 });
        let (width, height) = (crop.width as usize, crop.height as usize);
        let (x, y) = (usize::try_from(crop.x).ok()?, usize::try_from(crop.y).ok()?);
        if width == 0 || height == 0 || x.checked_add(width)? > self.width
            || y.checked_add(height)? > self.height || stride < self.width * 4 {
            return None;
        }
        let row = width * 4;
        let bytes = bytes.get(stride.checked_mul(y)?.checked_add(x * 4)?..)?;
        if stride.checked_mul(height - 1)?.checked_add(row)? > bytes.len() {
            return None;
        }
        let mut pixels = Vec::with_capacity(row * height);
        for line in bytes.chunks(stride).take(height) {
            pixels.extend_from_slice(&line[..row]);
        }
        Some(Frame { width, height, bgra: self.bgra, pixels })
    }
}

fn crop_param() -> Result<Vec<u8>, Failure> {
    use pw::spa::sys;
    let params = object!(
        SpaTypes::ObjectParamMeta, ParamType::Meta,
        Property::new(sys::SPA_PARAM_META_type, Value::Id(Id(sys::SPA_META_VideoCrop))),
        Property::new(sys::SPA_PARAM_META_size, Value::Int(std::mem::size_of::<MetaVideoCrop>() as i32)),
    );
    PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(params))
        .map(|(cursor, _)| cursor.into_inner()).map_err(|_| Failure::Stream)
}

fn formats() -> Result<Vec<u8>, Failure> {
    let fps = Fraction { num: MAX_FPS, denom: 1 };
    let params = object!(
        SpaTypes::ObjectParamFormat, ParamType::EnumFormat,
        property!(Key::MediaType, Id, MediaType::Video),
        property!(Key::MediaSubtype, Id, MediaSubtype::Raw),
        property!(Key::VideoFormat, Choice, Enum, Id, VideoFormat::BGRx,
            VideoFormat::BGRx, VideoFormat::BGRA, VideoFormat::RGBx, VideoFormat::RGBA),
        property!(Key::VideoSize, Choice, Range, Rectangle,
            Rectangle { width: 1920, height: 1080 }, Rectangle { width: 1, height: 1 },
            Rectangle { width: 8192, height: 8192 }),
        property!(Key::VideoFramerate, Choice, Range, Fraction,
            Fraction { num: 0, denom: 1 }, Fraction { num: 0, denom: 1 }, fps),
        property!(Key::VideoMaxFramerate, Choice, Range, Fraction,
            fps, Fraction { num: 1, denom: 1 }, fps),
    );
    PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(params))
        .map(|(cursor, _)| cursor.into_inner()).map_err(|_| Failure::Stream)
}

pub(super) fn read(
    fd: OwnedFd, node: u32, serial: Option<u64>, frames: watch::Sender<Mutex<Option<(u64, Frame)>>>,
    active: watch::Receiver<(bool, u64)>,
) -> Result<(), Failure> {
    pw::init();
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_fd_rc(fd, None)?;
    let ended = Rc::new(Cell::new(false));
    let lost = ended.clone();
    let _core = core.add_listener_local().error(move |_, _, _, _| lost.set(true)).register();
    let registry = core.get_registry()?;
    let lost = ended.clone();
    let _nodes = registry.add_listener_local().global_remove(move |id| {
        if id == node { lost.set(true) }
    }).register();

    let mut props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
        "node.dont-fallback" => "true",
    };
    if let Some(serial) = serial {
        props.insert(*pw::keys::TARGET_OBJECT, serial.to_string());
    }
    let stream = StreamBox::new(&core, crate::NAME, props)?;
    let lost = ended.clone();
    let output = frames.clone();
    let paused = Rc::new(Cell::new(false));
    let stalled = Rc::new(Cell::new(None));
    let waiting = stalled.clone();
    let renegotiating = stalled.clone();
    let invalid = stalled.clone();
    let paused_reader = paused.clone();
    let epoch = Rc::new(Cell::new(active.borrow().1));
    let current = epoch.clone();
    let seen = Rc::new(Cell::new(false));
    let captured = seen.clone();
    let crop = crop_param()?;
    let _stream = stream.add_local_listener_with_user_data(None::<Format>)
        .state_changed(move |_, _, old, new| {
            // Renegotiating the format on resize briefly pauses an otherwise live node.
            if matches!((old, &new), (StreamState::Streaming, StreamState::Paused)) {
                waiting.set(Some(Instant::now()));
            } else if matches!(new, StreamState::Error(_) | StreamState::Unconnected) {
                lost.set(true);
            }
        })
        .param_changed(move |stream, format, id, pod| {
            if id == ParamType::Format.as_raw() {
                if renegotiating.get().is_none() { renegotiating.set(Some(Instant::now())) }
                *format = pod.and_then(Format::parse).filter(|_| {
                    Pod::from_bytes(&crop).is_some_and(|meta| stream.update_params(&mut [meta]).is_ok())
                });
            }
        })
        .process(move |stream, format| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            while let Some(newer) = stream.dequeue_buffer() { buffer = newer }
            if paused_reader.get() || output.is_closed() { return }
            if let Some(frame) = format.and_then(|f| f.read(&mut buffer)) {
                captured.set(true);
                invalid.set(None);
                output.send_replace(Mutex::new(Some((current.get(), frame))));
            } else if invalid.get().is_none() {
                invalid.set(Some(Instant::now()));
            }
        })
        .register()?;
    let params = formats()?;
    let flags = StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS | StreamFlags::DONT_RECONNECT;
    stream.connect(Direction::Input, serial.is_none().then_some(node), flags,
        &mut [Pod::from_bytes(&params).ok_or(Failure::Stream)?])?;
    let start = Instant::now();
    while !frames.is_closed() {
        let (wanted, requested) = *active.borrow();
        // Force a real pause even if a disconnect and a reconnect arrived in one tick.
        // Never relabel a buffer already queued by the previous run.
        let pause = seen.get() && (!wanted || epoch.get() != requested);
        if paused.replace(pause) != pause {
            if pause {
                stream.set_active(false)?;
                stream.flush(false)?;
            } else {
                stalled.set(Some(Instant::now()));
                stream.set_active(true)?;
            }
        }
        epoch.set(requested);
        if ended.get() || (!pause && stalled.get().is_some_and(|t| t.elapsed() > OPEN_TIMEOUT)) || (start.elapsed() >= OPEN_TIMEOUT && !seen.get()) {
            return Err(Failure::Stream);
        }
        if main.loop_().iterate(pw::loop_::Timeout::Finite(Duration::from_millis(100))) < 0 {
            return Err(Failure::Stream);
        }
    }
    Ok(())
}

impl From<pw::Error> for Failure {
    fn from(_: pw::Error) -> Self {
        Self::Stream
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_is_relative_to_the_chunk_and_skips_padding() {
        let format = Format { width: 3, height: 3, bgra: true };
        let bytes = (0..48).collect::<Vec<_>>();
        let crop = Rect { x: 1, y: 1, width: 2, height: 2 };
        let frame = format.unpack(&bytes, 16, Some(crop)).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(frame.pixels, [&bytes[20..28], &bytes[36..44]].concat());
        for rect in [Rect { x: -1, ..crop }, Rect { y: 2, ..crop }, Rect { width: 0, ..crop }] {
            assert!(format.unpack(&bytes, 16, Some(rect)).is_none());
        }
    }

    #[test]
    fn padding_and_short_or_overlapping_rows_never_reach_a_picture() {
        let format = Format { width: 1, height: 2, bgra: true };
        let bytes = [1, 2, 3, 4, 99, 99, 5, 6, 7, 8];
        assert_eq!(format.unpack(&bytes, 6, None).unwrap().pixels, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(format.unpack(&bytes[..9], 6, None).is_none());
        assert!(format.unpack(&bytes, 3, None).is_none());
        assert!(format.unpack(&bytes, usize::MAX, None).is_none());
    }
}
