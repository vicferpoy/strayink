//! Record a display without any of this process's windows, including ones opened mid-stream.

use std::sync::{Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetDataSize,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSObject};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamErrorCode, SCStreamErrorDomain, SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};

type Result<T> = std::result::Result<T, Failure>;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Failure {
    UserStopped,
    Recorder(String),
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Recorder(message.to_owned())
    }
}

fn failure(error: &NSError) -> Failure {
    // SAFETY: ScreenCaptureKit exports an immutable domain string for the life of the process.
    if error.code() == SCStreamErrorCode::UserStopped.0 && *error.domain() == *unsafe { SCStreamErrorDomain } {
        Failure::UserStopped
    } else {
        Failure::Recorder(error.localizedDescription().to_string())
    }
}

struct Snapshot(Retained<SCShareableContent>);

// SAFETY: The callback transfers its retain on an immutable snapshot to the recorder.
unsafe impl Send for Snapshot {}

fn content() -> Result<Retained<SCShareableContent>> {
    let (send, receive) = mpsc::sync_channel(1);
    // SAFETY: Retain the snapshot before returning from the completion handler.
    unsafe {
        let handler = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
            let result = match error.as_ref() {
                Some(error) => Err(failure(error)),
                None => Retained::retain(content).map(Snapshot).ok_or_else(|| "no shareable content".into()),
            };
            let _ = send.send(result);
        });
        SCShareableContent::getShareableContentWithCompletionHandler(&handler);
    }
    receive.recv_timeout(TIMEOUT).map_err(|_| "no response from ScreenCaptureKit")?.map(|snapshot| snapshot.0)
}

fn complete(operation: impl FnOnce(&DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    let (send, receive) = mpsc::sync_channel(1);
    let handler = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: ScreenCaptureKit supplies a live error or nil for success.
        let _ = send.send(unsafe { error.as_ref() }.map_or(Ok(()), |error| Err(failure(error))));
    });
    operation(&handler);
    drop(handler);
    receive.recv_timeout(TIMEOUT).map_err(|_| "no response from ScreenCaptureKit")?
}

struct Surface(CFRetained<CVPixelBuffer>);

// SAFETY: Only complete, retained frames cross the queue. The receiving
// thread takes sole ownership and holds the Core Video read lock during copy.
unsafe impl Send for Surface {}

impl Surface {
    fn from_sample(sample: &CMSampleBuffer) -> Option<Self> {
        // SAFETY: Each sample attachment is a dictionary keyed by frame info strings.
        // Retaining the image keeps its storage alive until the reader releases it.
        unsafe {
            let attachments = sample.sample_attachments_array(false)?;
            let info = attachments.cast_unchecked::<CFDictionary<CFString, CFType>>().get(0)?;
            let status = info.get(SCStreamFrameInfoStatus.as_ref())?.downcast::<CFNumber>().ok()?;
            if !matches!(SCFrameStatus(status.as_isize()?), SCFrameStatus::Started | SCFrameStatus::Complete) {
                return None;
            }
            sample.image_buffer().map(Self)
        }
    }

    fn copy(&self, size: [usize; 2], crop: [usize; 4], take: impl FnOnce(usize) -> Vec<u8>) -> Result<Frame> {
        let buffer = &self.0;
        let [left, top, width, height] = crop;
        // SAFETY: A complete, retained surface is immutable. Lock it for readback
        // and validate the native dimensions, format, row pitch and final byte.
        unsafe {
            if CVPixelBufferGetPixelFormatType(buffer) != kCVPixelFormatType_32BGRA
                || [CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer)] != size {
                return Err("unexpected ScreenCaptureKit frame format or size".into());
            }
            let flags = CVPixelBufferLockFlags::ReadOnly;
            if CVPixelBufferLockBaseAddress(buffer, flags) != 0 {
                return Err("could not lock the screen image".into());
            }
            scopeguard::defer! { CVPixelBufferUnlockBaseAddress(buffer, flags); }
            let base = CVPixelBufferGetBaseAddress(buffer).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRow(buffer);
            let len = CVPixelBufferGetDataSize(buffer);
            if base.is_null() || stride < size[0] * 4 || len > isize::MAX as usize
                || (size[1] - 1).checked_mul(stride).and_then(|n| n.checked_add(size[0] * 4)).is_none_or(|n| n > len) {
                return Err("invalid ScreenCaptureKit image layout".into());
            }
            let mut pixels = take(width * height * 4);
            pixels.clear();
            for y in top..top + height {
                let row = base.add(y * stride + left * 4);
                pixels.extend_from_slice(std::slice::from_raw_parts(row, width * 4));
            }
            Ok(Frame { width, height, pixels })
        }
    }
}

// Hold just the latest complete surface until the recorder can read it.
// A stream failure takes precedence over any callbacks still in flight.
struct Inbox {
    slot: Mutex<Option<Result<Surface>>>,
    changed: Condvar,
    user_stopped: Box<dyn Fn() + Send + Sync>,
}

impl Inbox {
    fn put(&self, item: Result<Surface>) {
        let mut slot = self.slot.lock().unwrap();
        if !matches!(*slot, Some(Err(_))) {
            *slot = Some(item);
            self.changed.notify_one();
        }
    }

    fn take(&self, next: Instant, deadline: Instant) -> Result<Option<Surface>> {
        let mut slot = self.slot.lock().unwrap();
        loop {
            let now = Instant::now();
            let wake = match &*slot {
                None => deadline,
                Some(Ok(_)) if now < next => next.min(deadline),
                Some(_) => return slot.take().transpose(),
            };
            if now >= wake { return Ok(None) }
            slot = self.changed.wait_timeout(slot, wake - now).unwrap().0;
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "StrayinkStreamOutput"]
    #[ivars = Inbox]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn frame(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Screen && let Some(surface) = Surface::from_sample(sample) {
                self.ivars().put(Ok(surface));
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stopped(&self, _: &SCStream, error: &NSError) {
            let reason = failure(error);
            // The recorder may already be winding down with no tablet left to request a frame.
            if matches!(reason, Failure::UserStopped) { (self.ivars().user_stopped)() }
            self.ivars().put(Err(reason));
        }
    }
);

/// The enclosing GPU crop in whole display points and the exact pixel rectangle
/// within the resulting image. Both are [left, top, width, height].
pub struct Region {
    pub points: [u32; 4],
    pub pixels: [u32; 4],
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

pub struct Capture {
    stream: Retained<SCStream>,
    output: Retained<Output>,
    _queue: Retained<DispatchQueue>,
    size: [usize; 2],
    crop: [usize; 4],
    interval: Duration,
    next: Instant,
    first: Option<Instant>,
}

impl Capture {
    pub fn start(
        display_id: u32,
        scale: f32,
        region: Option<Region>,
        fps: u32,
        needed: impl FnOnce() -> bool,
        user_stopped: impl Fn() + Send + Sync + 'static,
    ) -> Result<Option<Self>> {
        if !(1..=360).contains(&fps) || !scale.is_finite() || scale <= 0.0 {
            return Err("invalid capture rate or scale".into());
        }
        let content = autoreleasepool(|_| content())?;
        if !needed() { return Ok(None) }
        // SAFETY: The filter uses the display and application from one retained
        // snapshot. Keep the delegate and serial sample queue alive for the stream.
        autoreleasepool(|_| unsafe {
            let display = content.displays().iter().find(|d| d.displayID() == display_id)
                .ok_or("the shared display is gone")?;
            let app = content.applications().iter().find(|a| a.processID() == std::process::id() as i32)
                .ok_or("cannot exclude Strayink from screen capture")?;
            let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(), &display, &NSArray::from_retained_slice(&[app]), &NSArray::new(),
            );
            let whole = [0, 0, display.width() as u32, display.height() as u32];
            let [x, y, w, h] = region.as_ref().map_or(whole, |r| r.points);
            let size = [w, h].map(|n| (n as f32 * scale).round() as usize);
            let crop = region.map_or([0, 0, size[0], size[1]], |r| r.pixels.map(|n| n as usize));
            let [left, top, width, height] = crop;
            if x.checked_add(w).is_none_or(|r| r > whole[2]) || y.checked_add(h).is_none_or(|b| b > whole[3])
                || width == 0 || height == 0 || left + width > size[0] || top + height > size[1]
                || size.iter().any(|&n| n > u16::MAX as usize) {
                return Err("invalid screen capture bounds".into());
            }
            let config = SCStreamConfiguration::new();
            config.setWidth(size[0]);
            config.setHeight(size[1]);
            config.setSourceRect(CGRect::new(CGPoint::new(x.into(), y.into()), CGSize::new(w.into(), h.into())));
            config.setPixelFormat(kCVPixelFormatType_32BGRA);
            config.setScalesToFit(false);
            config.setShowsCursor(false);
            config.setQueueDepth(3);
            config.setMinimumFrameInterval(CMTime::new(1, fps as i32));
            let output = Output::alloc().set_ivars(Inbox {
                slot: Mutex::new(None), changed: Condvar::new(), user_stopped: Box::new(user_stopped),
            });
            let output: Retained<Output> = msg_send![super(output), init];
            let queue = DispatchQueue::new("app.strayink.capture", DispatchQueueAttr::SERIAL);
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(), &filter, &config, Some(ProtocolObject::from_ref(&*output)),
            );
            stream.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*output), SCStreamOutputType::Screen, Some(&queue),
            ).map_err(|e| failure(&e))?;
            let mut capture = Self {
                stream, output, _queue: queue.into(), size, crop,
                interval: Duration::from_secs(1) / fps, next: Instant::now(), first: None,
            };
            complete(|done| capture.stream.startCaptureWithCompletionHandler(Some(done)))?;
            capture.first = Some(Instant::now() + TIMEOUT);
            Ok(Some(capture))
        })
    }

    pub fn receive(&mut self, timeout: Duration, take: impl FnOnce(usize) -> Vec<u8>) -> Result<Option<Frame>> {
        let Some(surface) = self.output.ivars().take(self.next, Instant::now() + timeout)? else {
            if self.first.is_some_and(|deadline| Instant::now() >= deadline) {
                return Err("ScreenCaptureKit returned no picture".into());
            }
            return Ok(None);
        };
        self.first = None;
        self.next = Instant::now() + self.interval;
        surface.copy(self.size, self.crop, take).map(Some)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: The same output is still retained here, including on startup failure.
        autoreleasepool(|_| unsafe {
            let _ = self.stream.removeStreamOutput_type_error(
                ProtocolObject::from_ref(&*self.output), SCStreamOutputType::Screen,
            );
            let _ = complete(|done| self.stream.stopCaptureWithCompletionHandler(Some(done)));
        });
    }
}
