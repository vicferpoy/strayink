//! Capture a display without the ink, leaving the ink visible to other recorders.
//! All native handles and mapped GPU memory stay inside this Windows-only crate.

mod exclusion;
mod readback;

use std::marker::PhantomData;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, HWND};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::{
    Graphics::Capture::IGraphicsCaptureItemInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};
use windows_core::{Error, HSTRING, IInspectable, Result, factory};

// Rune's OverlayCreated exposes a window number only on macOS. Its Windows overlay
// uses the spec name as its title. Resolve it once on the thread that just made it.
static INK: Mutex<usize> = Mutex::new(0);
static CREATED: Condvar = Condvar::new();

pub fn ink_created(title: &str) {
    let title = HSTRING::from(title);
    let mut after = None;
    // SAFETY: Only a top-level window on this event thread may be the ink.
    unsafe {
        while let Ok(hwnd) = FindWindowExW(None, after, None, &title) {
            if GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId() {
                *INK.lock().unwrap() = hwnd.0 as usize;
                CREATED.notify_one();
                return;
            }
            after = Some(hwnd);
        }
    }
    *INK.lock().unwrap() = 0;
}

fn ink() -> HWND {
    HWND(*INK.lock().unwrap() as _)
}

fn wait_for_ink() -> Result<HWND> {
    // Sharing can start one event-loop turn before Rune creates the overlay.
    let (window, _) = CREATED.wait_timeout_while(
        INK.lock().unwrap(), Duration::from_millis(300), |hwnd| *hwnd == 0,
    ).unwrap();
    if *window == 0 { return Err(E_FAIL.into()) }
    Ok(HWND(*window as _))
}

/// A failed restoration must never lead to a desktop capture containing ink.
pub fn protect_ink() -> Result<()> {
    let hwnd = ink();
    // SAFETY: Only touch a live window belonging to this process. Rune creates
    // replacements with global exclusion already set.
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) != 0 && pid == std::process::id() {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)?;
        }
    }
    Ok(())
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// Packed BGRA. JPEG can consume this directly, without swapping a whole desktop.
    pub pixels: Vec<u8>,
}

// Return every surface to the pool, including superseded and rejected frames.
struct Surface(Direct3D11CaptureFrame);

impl Drop for Surface {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

// Hold just the newest GPU surface. A burst can replace it before we ever map it.
// A terminal error takes precedence over any frames still in flight.
#[derive(Default)]
struct Inbox {
    slot: Mutex<Option<Result<Surface>>>,
    changed: Condvar,
}

impl Inbox {
    fn arrived(&self, pool: &Direct3D11CaptureFramePool) {
        let mut newest = None;
        // There are two buffers. Never chase a producer indefinitely.
        for _ in 0..2 {
            match pool.TryGetNextFrame() {
                Ok(frame) => newest = Some(Surface(frame)),
                // A notification can outlive its frame. WinRT returns null.
                Err(e) if e.code() == Error::empty().code() => break,
                Err(e) => return self.put(Err(e)),
            }
        }
        if let Some(frame) = newest { self.put(Ok(frame)) }
    }

    fn put(&self, frame: Result<Surface>) {
        let failed = frame.is_err();
        let mut slot = self.slot.lock().unwrap();
        if !matches!(*slot, Some(Err(_))) {
            let replaced = slot.replace(frame);
            drop(slot);
            if failed || replaced.is_none() { self.changed.notify_one() }
        }
    }

    fn take(&self, timeout: Duration, next: Instant) -> Result<Option<Surface>> {
        let deadline = Instant::now() + timeout;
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

// Initialize and release WinRT on the recorder thread, after all capture objects are gone.
struct Apartment(PhantomData<*mut ()>);
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

// Also close unstarted sessions, e.g. when Windows rejects the exclusion list.
struct Recording {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

pub struct Capture {
    item: GraphicsCaptureItem,
    closed: i64,
    arrived: i64,
    inbox: Arc<Inbox>,
    readback: readback::Readback,
    window: HWND,
    iteration: u64,
    interval: Duration,
    next: Instant,
    started: Instant,
    exposed: bool,
    recording: Recording,
    _apartment: Apartment,
}

impl Capture {
    /// The caller keeps its original recorder on systems without per-session filtering.
    pub fn start(display: u32, crop: Option<[u32; 4]>, fps: u32) -> Result<Self> {
        if fps == 0 { return Err(E_INVALIDARG.into()) }
        let interval = Duration::from_secs(1) / fps;
        // SAFETY: Apartment is thread-bound and balances each successful initialization.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let apartment = Apartment(PhantomData);
        exclusion::check_support()?;
        let (monitor, device, direct) = readback::device(display)?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: DXGI supplied the monitor for the chosen display.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size,
        )?;
        let session = pool.CreateCaptureSession(&item).inspect_err(|_| { let _ = pool.Close(); })?;
        let recording = Recording { session, pool };
        let session = &recording.session;
        let filter = exclusion::display(session)?;
        let window = wait_for_ink()?;
        session.SetIsCursorCaptureEnabled(false)?;
        let _ = session.SetIsBorderRequired(false);
        // Give the compositor some headroom. The consumer caps GPU copies independently.
        let hint = interval - interval / 4;
        let _ = session.SetMinUpdateInterval(TimeSpan { duration: (hint.as_nanos() / 100) as i64 });
        let iteration = exclusion::exclude(&filter, window)?;
        let readback = readback::Readback::new(&device, size, crop)?;
        let inbox = Arc::new(Inbox::default());
        let lost = inbox.clone();
        let closed = item.Closed(&TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            lost.put(Err(E_FAIL.into()));
            Ok(())
        }))?;
        let ready = inbox.clone();
        let arrived = recording.pool.FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                if let Some(pool) = pool.as_ref() { ready.arrived(pool) }
                Ok(())
            }),
        )?;
        let started = Instant::now();
        let capture = Self {
            recording, item, closed, arrived, inbox, readback, window, iteration,
            interval, next: started, started, exposed: false, _apartment: apartment,
        };
        capture.recording.session.StartCapture()?;
        Ok(capture)
    }

    pub fn active(&self) -> bool { self.exposed }

    /// Wait for a change, bounding GPU readbacks even if the driver exceeds MinUpdateInterval.
    pub fn receive(&mut self, timeout: Duration, take: impl FnOnce(usize) -> Vec<u8>) -> Result<Option<Frame>> {
        if self.window != ink() { return Err(E_FAIL.into()) }
        if !self.exposed && self.started.elapsed() > Duration::from_secs(2) {
            return Err(E_FAIL.into());
        }
        let Some(frame) = self.inbox.take(timeout, self.next)? else { return Ok(None) };
        if exclusion::iteration(&frame.0)? < self.iteration { return Ok(None) }
        // A Windows timer tick can cost nearly 16 ms. Keep the original cadence
        // through a late wake, but start a new one after a pause instead of bursting.
        let now = Instant::now();
        if now.duration_since(self.next) > self.interval / 4 { self.next = now }
        self.next += self.interval;
        let pixels = self.readback.copy(&frame.0, take)?;
        if !self.exposed {
            if self.window != ink() { return Err(E_FAIL.into()) }
            // Only clear global exclusion once a filtered frame has actually arrived.
            // SAFETY: This is the ink HWND registered on our own event thread.
            unsafe { SetWindowDisplayAffinity(self.window, WDA_NONE)? };
            self.exposed = true;
        }
        Ok(Some(pixels))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.exposed { let _ = protect_ink(); }
        let _ = self.item.RemoveClosed(self.closed);
        let _ = self.recording.pool.RemoveFrameArrived(self.arrived);
        self.inbox.put(Err(E_FAIL.into()));
    }
}
