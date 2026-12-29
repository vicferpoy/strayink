//! Linux capture. A portal grant permits reading a stream, but does not exclude our surfaces.

use super::{Permit, copy, kwin::Guard, pipewire};
use crate::screen::MAX_FPS;
use crate::sharing::Sharing;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ashpd::desktop::{PersistMode, ResponseError, Session, screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType}};
use futures_lite::StreamExt;
use tokio::sync::watch;
use tokio::time::timeout;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    Portal,
    Denied,
    Revoked,
    Stream,
    Source,
    Script,
    Geometry,
    Exclusion,
    Marker,
    Unsupported,
    Unavailable,
    ExternalWindow,
    Ended,
}

impl From<ashpd::Error> for Failure {
    fn from(error: ashpd::Error) -> Self {
        match error {
            ashpd::Error::Response(ResponseError::Cancelled)
                | ashpd::Error::Portal(ashpd::PortalError::Cancelled(_)) => Self::Cancelled,
            ashpd::Error::Portal(ashpd::PortalError::NotAllowed(_)) => Self::Denied,
            _ => Self::Portal,
        }
    }
}

pub fn native(displays: &[rune::Display]) -> bool {
    std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        && wayland_outputs(displays.iter().map(rune::Display::native_id))
}

fn wayland_outputs(mut ids: impl ExactSizeIterator<Item = Option<rune::NativeDisplayId>>) -> bool {
    ids.len() != 0 && ids.all(|id| matches!(id, Some(rune::NativeDisplayId::Wayland(_))))
}

fn selected(kind: SourceType, streams: &[(Option<SourceType>, u32, Option<u64>)]) -> Result<(u32, Option<u64>), Failure> {
    match streams {
        [(Some(actual), node, serial)] if *actual == kind && !matches!(*node, 0 | u32::MAX)
            && !matches!(serial, Some(0 | u64::MAX)) => Ok((*node, *serial)),
        _ => Err(Failure::Source),
    }
}

/// A dedicated bus connection also closes an outstanding request when its owner goes away
/// during CreateSession, before we have a session handle to close.
async fn request(kind: SourceType) -> Result<(Screencast, Session<Screencast>), Failure> {
    let bus = ashpd::zbus::Connection::session().await.map_err(|_| Failure::Portal)?;
    let portal = Screencast::with_connection(bus).await?;
    if !portal.available_source_types().await?.contains(kind) { return Err(Failure::Unavailable) }
    if !portal.available_cursor_modes().await?.contains(CursorMode::HIDDEN) {
        return Err(Failure::Unsupported);
    }
    let session = portal.create_session(Default::default()).await?;
    Ok((portal, session))
}

impl Failure {
    pub fn message(self) -> &'static str {
        match self {
            Self::Cancelled => copy::CANCELED,
            Self::Portal => copy::PORTAL_FAILED,
            Self::Denied => copy::PERMISSION_DENIED,
            Self::Revoked => copy::PERMISSION_REVOKED,
            Self::Stream => copy::NO_FRAMES,
            Self::Source => copy::SOURCE_NOT_GRANTED,
            Self::Script => copy::SCRIPT_FAILED,
            Self::Geometry => copy::GEOMETRY_MISSING,
            Self::Exclusion => copy::EXCLUSION_LOST,
            Self::Marker => copy::FAILED,
            Self::Unavailable => copy::TYPE_UNAVAILABLE,
            Self::Unsupported => copy::UNSUPPORTED_CAPABILITIES,
            Self::ExternalWindow => copy::STOPPED_FOR_SYSTEM_UI,
            Self::Ended => copy::CAPTURE_STOPPED,
        }
    }
}

// KWin rounds each axis independently. Their scale intervals must overlap.
// Without a grant for this output, use the smallest compatible positive extent
// for overlap checks. A large remainder can put the floor outside the interval.
fn short_side(long: u32, short: u32, logical: i32, granted: Option<i32>) -> Result<i32, Failure> {
    if short == 0 || short > long || logical <= 0 { return Err(Failure::Geometry) }
    let (long, short) = (i128::from(long), i128::from(short));
    let scaled = short * i128::from(logical);
    let compatible = |n: i128| n > 0 && 2 * (n * long - scaled).abs() < long + short;
    let extent = match granted {
        Some(n) => i128::from(n),
        None => {
            let floor = scaled / long;
            if compatible(floor) { floor } else { floor + 1 }
        }
    };
    if !compatible(extent) { return Err(Failure::Geometry) }
    i32::try_from(extent).map_err(|_| Failure::Geometry)
}

// Rune derives its Wayland scale from the longer physical side. Only that
// logical dimension can be recovered exactly without the portal's grant.
fn logical_size(display: &rune::Display, grant: Option<(i32, i32)>) -> Result<(i32, i32), Failure> {
    let (w, h) = display.size;
    let orient = |(x, y)| if w >= h { (x, y) } else { (y, x) };
    let logical = (f64::from(w.max(h)) / display.scale).round();
    if !(1.0..=f64::from(i32::MAX)).contains(&logical) { return Err(Failure::Geometry) }
    let logical = logical as i32;
    let grant = grant.map(orient);
    if grant.is_some_and(|(long, _)| long != logical) { return Err(Failure::Geometry) }
    let short = short_side(w.max(h), w.min(h), logical, grant.map(|(_, short)| short))?;
    Ok(orient((logical, short)))
}

// KDE also labels a workspace or region MONITOR, but omits its position. Resolve
// the exact origin and require any supplied connector name to agree independently.
fn output<'a>(displays: &'a [rune::Display], id: Option<&str>, position: Option<(i32, i32)>,
              size: Option<(i32, i32)>) -> Result<&'a rune::Display, Failure> {
    let origin = position.ok_or(Failure::Geometry)?;
    let (index, target) = displays.iter().enumerate().find(|(_, d)| d.position == origin).ok_or(Failure::Geometry)?;
    let size = size.ok_or(Failure::Geometry)?;
    let (w, h) = logical_size(target, Some(size))?;
    if id.is_some_and(|name| name.is_empty() || target.name.as_deref() != Some(name)) {
        return Err(Failure::Geometry);
    }
    let (x, y) = (i64::from(origin.0), i64::from(origin.1));
    for (i, other) in displays.iter().enumerate() {
        if i == index { continue }
        if id.is_some() && other.name.as_deref() == id { return Err(Failure::Geometry) }
        let (ow, oh) = logical_size(other, None)?;
        let (ox, oy) = (i64::from(other.position.0), i64::from(other.position.1));
        if x < ox + i64::from(ow) && ox < x + i64::from(w)
            && y < oy + i64::from(oh) && oy < y + i64::from(h) {
            return Err(Failure::Geometry);
        }
    }
    Ok(target)
}

// KWin counts both edges of a preview pause. Both counters only advance,
// so even a coalesced open/close forces a new PipeWire token and a flush
// without revoking the last clean picture held under the permit epoch.
#[derive(Clone, Copy)]
struct PreviewRevision(i32);

impl PreviewRevision {
    fn blocked(self) -> bool { self.0 % 2 != 0 }

    fn request(self, wanted: bool, epoch: u64) -> (bool, u64) {
        (wanted && !self.blocked(), epoch + self.0 as u64)
    }
}

// KWin negotiates a changed source size only after enqueueing a frame in the previous
// format. Even a new timestamp cannot prove the first sample after a pause is usable.
// Keep the epoch here too: a rapid reconnect can coalesce the two tablet-count updates.
#[derive(Default)]
enum Warmup {
    #[default]
    Initial,
    Flushing(u64),
    Primed(u64),
    Ready(u64),
}

impl Warmup {
    // A preview cycle changes the reader token without revoking the last clean
    // picture. Keep a completed marker check only for the same permit epoch.
    fn flush(&mut self, epoch: u64) -> bool {
        let verified = matches!(*self, Self::Ready(previous) if previous == epoch);
        *self = Self::Flushing(epoch);
        verified
    }

    fn accept(&mut self, epoch: u64) -> bool {
        if matches!(*self, Self::Primed(previous) | Self::Ready(previous) if previous == epoch) {
            *self = Self::Ready(epoch);
            true
        } else {
            *self = Self::Primed(epoch);
            false
        }
    }
}

pub struct Monitor {
    pub control: rune::AppHandle<crate::control::State>,
    pub region: bool,
}

pub struct Choice {
    pub monitor: Option<Monitor>,
    pub permit: Permit,
    pub tablets: watch::Receiver<usize>,
    pub sharing: Sharing,
    pub windows: watch::Receiver<Option<rune::WindowHandle>>,
    pub presentation: Option<rune::WindowHandle>,
}

// Keep ownership through Guard::drop and portal teardown. A replacement must
// not open even a window chooser while a monitor session is still unwinding.
static MONITOR: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

impl Choice {
    // Rune destroys a Wayland toplevel on hide. Wait for actual teardown, not a visibility
    // request. Any recreation during selection invalidates the entire request, even if hidden
    // again before Start replies. There are no ink, picker, bar or viewer surfaces in this mode.
    fn unmapped(&self) -> bool {
        !self.windows.has_changed().unwrap_or(true)
            && self.windows.borrow().as_ref().is_some_and(|w| w.native_window().is_none())
            && self.presentation.as_ref().is_none_or(|w| w.is_closed() && w.native_window().is_none())
    }

    async fn hide_control(&self, monitor: &Monitor) -> Result<(), Failure> {
        let permit = self.permit.clone();
        monitor.control.update(move |state, _| state.region_control(permit, false));
        timeout(Duration::from_secs(8), async {
            while !self.unmapped() { tokio::time::sleep(Duration::from_millis(10)).await }
        }).await.map_err(|_| Failure::Exclusion)?;
        Ok(())
    }

    async fn show_control(&self, monitor: &Monitor) -> Result<(), Failure> {
        use tokio::sync::oneshot;
        let permit = self.permit.clone();
        monitor.control.update(move |state, _| state.region_control(permit, true));
        let permit = self.permit.clone();
        let (done, presented) = oneshot::channel();
        let remap = async {
            while !self.windows.borrow().as_ref().is_some_and(|w| w.native_window().is_some()) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            monitor.control.update(move |state, tx| state.present_marker(permit, done, tx));
            presented.await
        };
        if !matches!(timeout(Duration::from_secs(8), remap).await, Ok(Ok(true))) {
            return Err(Failure::Exclusion);
        }
        Ok(())
    }

    async fn pick_region(&self, monitor: &Monitor, guard: &Guard, target: rune::Display,
                         logical: (i32, i32), layout: watch::Receiver<()>) -> Result<crate::source::Rect, Failure> {
        use tokio::sync::oneshot;
        let wait = Duration::from_secs(8);
        // Keep the portal and the exclusion script alive, but no PipeWire reader.
        // On failure or cancellation the pending request restores the control window.
        self.hide_control(monitor).await?;
        let (shown, presented) = oneshot::channel();
        let (reply, rect) = oneshot::channel();
        let permit = self.permit.clone();
        monitor.control.update(move |state, _| {
            if !layout.has_changed().unwrap_or(true) {
                state.pick_monitor_region(target, permit, logical, shown, reply);
            }
        });
        if !matches!(timeout(wait, presented).await, Ok(Ok(true))) { return Err(Failure::Source) }
        let rect = rect.await.map_err(|_| Failure::Cancelled)?;

        // A new Wayland toplevel must actually present the marker and be protected
        // by KWin before the normal clean-frame checks can begin.
        let previous = guard.verify(false).await?;
        self.show_control(monitor).await?;
        if guard.verify(true).await? <= previous { return Err(Failure::Exclusion) }
        Ok(rect)
    }

    async fn present(&self, guard: &Guard, request: u64) -> Result<i32, Failure> {
        let monitor = self.monitor.as_ref().ok_or(Failure::Exclusion)?;
        let previous = guard.verify(false).await?;
        let (shown, presented) = tokio::sync::oneshot::channel();
        let permit = self.permit.clone();
        monitor.control.update(move |state, _| state.open_presentation(permit, request, shown));
        if !matches!(timeout(Duration::from_secs(8), presented).await, Ok(Ok(true))) {
            return Err(Failure::Exclusion);
        }
        let current = guard.verify(true).await?;
        if current <= previous { return Err(Failure::Exclusion) }
        Ok(current)
    }

    pub async fn record(mut self) -> Result<(), Failure> {
        let permit = self.permit.clone();
        let slot = tokio::select! {
            biased;
            _ = permit.stopped() => return Ok(()),
            slot = MONITOR.lock() => slot,
        };
        let _monitor = self.monitor.is_some().then_some(slot);
        if !native(&self.sharing.displays()) { return Err(Failure::Source) }
        let mut lock = tokio::select! {
            biased;
            _ = permit.stopped() => return Ok(()),
            result = timeout(Duration::from_secs(5), super::lock::Lock::subscribe()) =>
                result.ok().flatten().ok_or(Failure::Revoked)?,
        };
        tokio::select! {
            biased;
            _ = super::kwin::quitting() => {
                self.permit.revoke();
                Ok(())
            }
            _ = lock.locked() => {
                self.sharing.lost(&permit, copy::PERMISSION_REVOKED);
                Err(Failure::Revoked)
            }
            result = self.open() => result,
        }
    }

    async fn protect(&mut self) -> Result<Option<Guard>, Failure> {
        if let Some(monitor) = &self.monitor {
            // Rune cancels Wayland drag sources when their origin is destroyed.
            // A late or missing on_drag_end must not grant access to the drag icon.
            if super::kwin::drag_expired() {
                self.hide_control(monitor).await?;
                super::kwin::origin_unmapped();
                self.show_control(monitor).await?;
                self.windows.borrow_and_update();
            }
            let guard = Guard::install(monitor.control.clone(), self.permit.clone()).await?;
            guard.verify(true).await?;
            Ok(Some(guard))
        } else { Ok(None) }
    }

    async fn open(&mut self) -> Result<(), Failure> {
        let permit = self.permit.clone();
        // Observe Rune before installing the script. Returning to the original
        // geometry after a change must not revive the pending grant.
        let layout = self.sharing.layout_changes();
        let guard = tokio::select! {
            biased;
            _ = permit.stopped() => return Ok(()),
            result = self.protect() => result?,
        };
        let open = async {
            if guard.is_some() { return request(SourceType::MONITOR).await }
            while !self.unmapped() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            request(SourceType::WINDOW).await
        };
        let (portal, session) = tokio::select! {
            biased;
            _ = permit.stopped() => return Ok(()),
            result = timeout(Duration::from_secs(8), open) => result.map_err(|_| Failure::Source)??,
        };
        let result = tokio::select! {
            biased;
            // A display change revokes a committed monitor before the UI
            // necessarily sees it. Keep the same loss reason as set_displays.
            _ = permit.stopped() => Err(if guard.is_some() && layout.has_changed().unwrap_or(true) {
                Failure::Geometry
            } else { Failure::ExternalWindow }),
            result = async {
                let Some(guard) = &guard else { return std::future::pending().await };
                guard.watch().await
            } => result,
            result = self.capture(&portal, &session, guard.as_ref(), &layout) => result,
        };
        if let Err(failure) = result { self.sharing.lost(&permit, failure.message()) }
        drop(guard);
        let _ = timeout(Duration::from_secs(2), session.close()).await;
        result
    }

    async fn capture(&mut self, portal: &Screencast, session: &Session<Screencast>, guard: Option<&Guard>,
                     layout: &watch::Receiver<()>) -> Result<(), Failure> {
        let mut closed = session.receive_closed().await?;
        let granted = std::sync::atomic::AtomicBool::new(false);
        let kind = if guard.is_some() { SourceType::MONITOR } else { SourceType::WINDOW };
        let mut changes = layout.clone();
        let run = async {
            let displays = self.sharing.displays();
            let choose = async {
                let options = SelectSourcesOptions::default()
                    .set_sources(kind).set_multiple(false).set_cursor_mode(CursorMode::HIDDEN)
                    .set_persist_mode(PersistMode::DoNot);
                portal.select_sources(session, options).await?.response()?;
                let grant = portal.start(session, None, Default::default()).await?.response()?;
                let streams: Vec<_> = grant.streams().iter().map(|stream| {
                    (stream.source_type(), stream.pipe_wire_node_id(), stream.pipewire_serial())
                }).collect();
                let (node, serial) = selected(kind, &streams)?;
                granted.store(true, std::sync::atomic::Ordering::Release);
                Ok::<_, Failure>((grant, node, serial))
            };
            let (grant, node, serial) = timeout(Duration::from_secs(120), choose).await.map_err(|_| Failure::Portal)??;
            let mut display = None;
            let mut crop = None;
            if let Some(monitor) = &self.monitor {
                let stream = &grant.streams()[0];
                let target = output(&displays, stream.mapping_id(), stream.position(), stream.size())?;
                if !matches!(target.native_id(), Some(rune::NativeDisplayId::Wayland(_))) {
                    return Err(Failure::Geometry);
                }
                display = Some(target.clone());
                if monitor.region {
                    let guard = guard.ok_or(Failure::Exclusion)?;
                    let logical = stream.size().ok_or(Failure::Geometry)?;
                    crop = Some(self.pick_region(monitor, guard, target.clone(), logical, layout.clone()).await?);
                }
            }
            let fd = timeout(Duration::from_secs(8), portal.open_pipe_wire_remote(session, Default::default()))
                .await.map_err(|_| Failure::Portal)??;
            if guard.is_none() && !self.unmapped() { return Err(Failure::Source) }
            // PipeWire owns a single replaceable raw buffer. Only after a fresh exclusion
            // check do we turn those bytes into a Picture usable by Copy or a socket.
            if let Some(guard) = guard { guard.mark(true) }
            let (output, mut frames) = watch::channel(Mutex::new(None));
            let mut previews = guard.map(|g| g.preview.clone());
            let mut revision = PreviewRevision(previews.as_mut().map_or(0, |rx| *rx.borrow_and_update()));
            let (active, recording) = watch::channel(revision.request(true, self.permit.epoch()));
            let published = self.sharing.pictures();
            let monitor = guard.is_some();
            let mut reader = tokio::task::spawn_blocking(move || {
                pipewire::read(fd, node, serial, output, recording, crop, monitor)
            });
            let mut presentation = self.permit.presentation.subscribe();
            let mut first = true;
            let mut warmup = Warmup::default();
            let mut clean = 0;
            let mut generation = None;
            let mut deadline = Instant::now() + Duration::from_secs(12);
            let mut refresh = Instant::now() + Duration::from_millis(350);
            let mut joined = *self.tablets.borrow_and_update() > 0;
            let mut pause = None;
            let mut warned = None;
            let preview_notice = |open| {
                if let Some(monitor) = &self.monitor {
                    let permit = self.permit.clone();
                    monitor.control.update(move |state, _| state.preview_notice(&permit, open));
                }
            };
            let mut due = Instant::now();
            let period = Duration::from_secs_f64(1.0 / f64::from(MAX_FPS));
            loop {
                // Warn the desktop during setup and connected devices once sharing.
                // A last disconnect can coalesce with a reconnect, advancing the epoch.
                let blocked = revision.blocked() && (first || joined);
                let epoch = self.permit.epoch();
                if !blocked {
                    pause = None;
                    if first && warned.take().is_some() { preview_notice(false) }
                } else if pause.is_none_or(|(e, _)| e != epoch) {
                    pause = Some((epoch, Instant::now() + Duration::from_secs(3)));
                }
                let checking = (first || joined) && (matches!(warmup, Warmup::Flushing(_) | Warmup::Primed(_))
                    || (guard.is_some() && clean < 3));
                tokio::select! {
                    biased;
                    changed = async {
                        let Some(rx) = &mut previews else { return std::future::pending().await };
                        rx.changed().await?;
                        Ok::<_, watch::error::RecvError>(*rx.borrow_and_update())
                    } => {
                        revision = PreviewRevision(changed.map_err(|_| Failure::Exclusion)?);
                        let epoch = self.permit.epoch();
                        if !revision.blocked() {
                            if !warmup.flush(epoch) || clean < 3 { clean = 0 }
                            deadline = Instant::now() + Duration::from_secs(12);
                            refresh = Instant::now() + Duration::from_millis(350);
                        }
                        active.send_replace(revision.request(first || joined, epoch));
                    }
                    changed = presentation.changed(), if guard.is_some() => {
                        changed.map_err(|_| Failure::Ended)?;
                        let request = *presentation.borrow_and_update();
                        let guard = guard.ok_or(Failure::Exclusion)?;
                        clean = 0;
                        warmup = Warmup::Initial;
                        guard.mark(true);
                        active.send_replace(revision.request(false, self.permit.epoch()));
                        if let Some(request) = request {
                            tokio::select! {
                                biased;
                                _ = presentation.changed() => {
                                    presentation.mark_changed();
                                    continue;
                                }
                                result = self.present(guard, request) => {
                                    if presentation.has_changed().unwrap_or(true) { continue }
                                    generation = Some(result?);
                                }
                            }
                        }
                        // Discard everything sampled while mapping or closing. Only
                        // frames from after the generation barrier can count.
                        self.permit.discard_frames();
                        deadline = Instant::now() + Duration::from_secs(12);
                        refresh = Instant::now() + Duration::from_millis(350);
                        joined = *self.tablets.borrow_and_update() > 0;
                        guard.mark(joined);
                        active.send_replace(revision.request(joined, self.permit.epoch()));
                    }
                    _ = tokio::time::sleep_until(deadline.into()), if !revision.blocked() && (first || checking) => {
                        return Err(Failure::Stream)
                    }
                    _ = tokio::time::sleep_until(refresh.into()), if !revision.blocked() && checking => {
                        // Both KWin and Mutter repaint on activation, even without damage.
                        // Request another sample on this node, without starting a new epoch.
                        let epoch = self.permit.epoch();
                        active.send_replace(revision.request(false, epoch));
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        if first || (*self.tablets.borrow() > 0 && epoch == self.permit.epoch()) {
                            active.send_replace(revision.request(true, epoch));
                        }
                        refresh = Instant::now() + Duration::from_millis(350);
                    }
                    result = &mut reader => return if first {
                        result.unwrap_or(Err(Failure::Stream))
                    } else { Err(Failure::Ended) },
                    changed = self.tablets.changed() => {
                        if changed.is_err() { return Ok(()) }
                        let connected = *self.tablets.borrow_and_update() > 0;
                        if !connected && !first {
                            warmup = Warmup::Initial;
                            if let Some(guard) = guard { guard.mark(false) }
                        }
                        if connected && !first && (!joined || !matches!(warmup, Warmup::Ready(e) if e == self.permit.epoch())) {
                            clean = 0;
                            if let Some(guard) = guard { guard.mark(true) }
                            deadline = Instant::now() + Duration::from_secs(12);
                            refresh = Instant::now() + Duration::from_millis(350);
                        }
                        joined = connected;
                        active.send_replace(revision.request(first || joined, self.permit.epoch()));
                    }
                    _ = async {
                        if let Some((_, at)) = pause { tokio::time::sleep_until(at.into()).await }
                    }, if blocked && warned != Some(epoch) => {
                        let connected = self.tablets.borrow();
                        if first { preview_notice(true) }
                        else if *connected > 0 { self.sharing.stalled(&self.permit, epoch) }
                        else { continue }
                        warned = Some(epoch);
                    }
                    changed = async {
                        tokio::time::sleep_until(due.into()).await;
                        frames.changed().await?;
                        Ok::<_, watch::error::RecvError>(())
                    } => {
                        changed.map_err(|_| if first { Failure::Stream } else { Failure::Ended })?;
                        let (token, frame) = frames.borrow_and_update().lock().map_err(|_| Failure::Stream)?
                            .take().ok_or(Failure::Stream)?;
                        let epoch = self.permit.epoch();
                        if revision.request(first || joined, epoch) != (true, token) { continue }
                        // Drop the sample before inspecting its geometry or committing a
                        // source. Neither the presentation nor Copy can see this buffer.
                        let verified = matches!(warmup, Warmup::Flushing(e) if e == epoch) && clean == 3;
                        if !warmup.accept(epoch) {
                            if verified { continue }
                            if !first {
                                deadline = Instant::now() + Duration::from_secs(12);
                                if let Some(guard) = guard { guard.mark(true) }
                            }
                            clean = 0;
                            refresh = Instant::now() + Duration::from_millis(350);
                            continue;
                        }
                        let size = frame.source_size;
                        due = Instant::now() + period;
                        if let (Some(guard), Some(display)) = (guard, &display) {
                            if size != [display.size.0, display.size.1] { return Err(Failure::Geometry) }
                            let require_window = first || presentation.borrow().is_some();
                            let verified = guard.verify(require_window).await;
                            if epoch != self.permit.epoch() || presentation.has_changed().unwrap_or(true) { continue }
                            let current = verified?;
                            if *guard.preview.borrow() != revision.0 { continue }
                            if generation.replace(current) != Some(current) {
                                clean = 0;
                                if !first {
                                    guard.mark(true);
                                    deadline = Instant::now() + Duration::from_secs(12);
                                    refresh = Instant::now() + Duration::from_millis(350);
                                    active.send_replace(revision.request(true, self.permit.epoch()));
                                    continue;
                                }
                            }
                            if clean < 3 {
                                match frame.marked {
                                    Some(true) => return Err(Failure::Marker),
                                    Some(false) => {}
                                    None => continue,
                                }
                                clean += 1;
                                refresh = Instant::now() + Duration::from_millis(350);
                                if clean < 3 { continue }
                                guard.mark(false);
                            }
                            if first && !self.sharing.monitor(&self.permit, layout, &displays, display, crop, &frame) {
                                return Err(Failure::Geometry);
                            }
                        } else if first {
                            if !self.unmapped() || !self.permit.clean_window() { return Err(Failure::Source) }
                            self.sharing.window(&self.permit, copy::WINDOW_SOURCE.to_owned(), &frame);
                        }
                        let connected = self.tablets.borrow();
                        // The setup frame proves a source exists, but predates the first
                        // tablet. Invalidate queued setup buffers before sleeping.
                        if first && *connected == 0 { self.permit.discard_frames() }
                        first = false;
                        active.send_replace(revision.request(*connected > 0, self.permit.epoch()));
                        if *connected == 0 || epoch != self.permit.epoch() { continue }
                        let quiet = frame.quiet;
                        let picture = crate::screen::Picture::captured(frame, self.permit.clone(), epoch);
                        // Verify the hint against the last published bytes. Missing a
                        // change in a dropped frame must never freeze a region.
                        // Publish the first clean frame after a warning even on a static desktop.
                        if quiet && warned.is_none() && published.borrow().as_ref().is_some_and(|last|
                            last.authorized_by(&self.permit) && picture.repeats(last)) { continue }
                        self.sharing.publish(&self.permit, Arc::new(picture));
                        warned = None;
                    }
                }
            }
        };
        tokio::select! {
            biased;
            _ = changes.changed(), if guard.is_some() => Err(Failure::Geometry),
            _ = closed.next() => Err(if granted.load(std::sync::atomic::Ordering::Acquire) {
                Failure::Revoked
            } else { Failure::Cancelled }),
            result = run => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_nonempty_native_wayland_desktop_can_request_capture() {
        use rune::NativeDisplayId::{Wayland, X11Crtc, X11Output};
        let native = Some(Wayland(10));
        assert!(wayland_outputs([native, Some(Wayland(11))].into_iter()));
        assert!(!wayland_outputs([].into_iter()));
        for other in [None, Some(X11Crtc(10)), Some(X11Output(10))] {
            assert!(!wayland_outputs([other].into_iter()));
            assert!(!wayland_outputs([native, other].into_iter()));
        }
    }

    #[test]
    fn independently_rounded_axes_must_share_a_scale() {
        for (long, short, logical, granted) in [
            (1366, 768, 1093, 614), (1366, 768, 1093, 615), (1024, 768, 819, 614),
            (1024, 768, 819, 615), (2256, 1504, 1003, 668), (1920, 1080, 1536, 864),
            (u32::MAX, u32::MAX, i32::MAX, i32::MAX),
        ] {
            assert_eq!(short_side(long, short, logical, Some(granted)), Ok(granted));
        }
        for bad in [i32::MIN, 0, 613, 616, i32::MAX] {
            assert_eq!(short_side(1366, 768, 1093, Some(bad)), Err(Failure::Geometry));
        }
        assert_eq!(short_side(0, 0, 1, None), Err(Failure::Geometry));
        assert_eq!(short_side(1366, 0, 1093, None), Err(Failure::Geometry));
        assert_eq!(short_side(1366, 768, 0, None), Err(Failure::Geometry));
        assert_eq!(short_side(1366, 768, 1093, None), Ok(614));
        // 1534 * 1080 / 1920 = 862.875. Only 863 is compatible.
        assert_eq!(short_side(1920, 1080, 1534, None), Ok(863));
        assert_eq!(short_side(1920, 1080, 1534, Some(862)), Err(Failure::Geometry));
        assert_eq!(short_side(1920, 1080, 1536, Some(865)), Err(Failure::Geometry));
    }

    #[test]
    fn fractional_neighbors_can_touch_on_either_short_axis() {
        for (physical, grant, step) in [
            ((1366, 768), (1093, 614), (0, 1)), ((768, 1366), (614, 1093), (1, 0)),
        ] {
            let mut first = rune::Display {
                id: None, name: Some("DP-1".into()), position: (0, 0), size: physical,
                scale: 1366.0 / 1093.0, primary: true,
            };
            let second = rune::Display {
                id: None, name: Some("DP-2".into()), position: (0, 0), size: (800, 600),
                scale: 1.0, primary: false,
            };
            let mut pair = [first.clone(), second];
            for offset in [614, 613] {
                pair[1].position = (step.0 * offset, step.1 * offset);
                for (target, size) in [(&pair[0], grant), (&pair[1], (800, 600))] {
                    for id in [None, target.name.as_deref()] {
                        let found = output(&pair, id, Some(target.position), Some(size));
                        assert_eq!(found, if offset == 614 { Ok(target) } else { Err(Failure::Geometry) });
                    }
                }
            }
            let wrong = if step.0 == 0 { (1092, 614) } else { (614, 1092) };
            assert_eq!(logical_size(&first, Some(wrong)), Err(Failure::Geometry));
            for scale in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
                first.scale = scale;
                assert_eq!(logical_size(&first, None), Err(Failure::Geometry));
            }
        }
    }

    #[test]
    fn monitor_grant_requires_unambiguous_full_geometry() {
        let screen = rune::Display {
            id: None, name: Some("DP-1".into()), position: (-1024, 0), size: (1024, 768),
            scale: 1.0, primary: true,
        };
        let single = std::slice::from_ref(&screen);
        let pos = Some(screen.position);
        let size = Some((1024, 768));
        let id = Some("DP-1");
        assert_eq!(output(single, None, pos, size), Ok(&screen));
        for (mapping, origin, extent) in [
            (Some(""), pos, size), (Some("DP-2"), pos, size), (None, None, size),
            (None, Some((0, 0)), size), (None, pos, None), (None, pos, Some((800, 600))),
            (id, None, size), (id, pos, Some((1024, 767))),
        ] {
            assert_eq!(output(single, mapping, origin, extent), Err(Failure::Geometry));
        }
        let mut pair = [screen.clone(), screen.clone()];
        pair[1].position = (0, 0);
        assert_eq!(output(&pair, id, pos, size), Err(Failure::Geometry));
        pair[1].name = Some("DP-2".into());
        let right = Some(pair[1].position);
        assert_eq!(output(&pair, None, pos, size), Ok(&pair[0]));
        assert_eq!(output(&pair, None, right, size), Ok(&pair[1]));
        assert_eq!(output(&pair, id, pos, size), Ok(&pair[0]));
        assert_eq!(output(&pair, id, right, size), Err(Failure::Geometry));
        assert_eq!(output(&pair, None, Some((1, 0)), size), Err(Failure::Geometry));
        assert_eq!(output(&pair, None, right, Some((1023, 768))), Err(Failure::Geometry));
        assert_eq!(output(&pair, None, None, size), Err(Failure::Geometry));
        assert_eq!(output(&pair, None, right, None), Err(Failure::Geometry));

        pair[1].size = (800, 600);
        for point in [screen.position, (-1, 767), (-1100, -200)] {
            pair[1].position = point;
            for mapping in [None, id] {
                assert_eq!(output(&pair, mapping, pos, size), Err(Failure::Geometry));
            }
        }
        pair[1].position = (-1024, -600);
        assert_eq!(output(&pair, None, pos, size), Ok(&pair[0]));
        pair[0].position = (i32::MAX - 1, i32::MIN);
        pair[1].position = (i32::MAX, i32::MIN + 1);
        assert_eq!(output(&pair, id, Some(pair[0].position), size), Err(Failure::Geometry));
    }

    #[test]
    fn a_coalesced_preview_cycle_flushes_without_invalidating_the_clean_picture() {
        let permit = Permit::default();
        let epoch = permit.epoch();
        let pending = PreviewRevision(0).request(true, epoch);
        assert!(!PreviewRevision(1).request(true, epoch).0);
        let resumed = PreviewRevision(2);
        assert!(resumed.request(true, epoch).0);
        assert_ne!(resumed.request(true, epoch).1, pending.1);
        assert!(!resumed.request(false, epoch).0);
        let mut warmup = Warmup::Ready(epoch);
        assert!(warmup.flush(epoch));
        assert!(!warmup.accept(epoch));
        assert!(warmup.accept(epoch));
        permit.discard_frames();
        assert!(!warmup.flush(permit.epoch()));
    }

    #[test]
    fn each_capture_epoch_discards_its_first_sample() {
        let mut warmup = Warmup::default();
        assert!(!warmup.accept(0));
        assert!(warmup.accept(0));
        assert!(warmup.accept(0));
        // No idle notification between two active epochs, then another disconnect
        // before the new format produced a usable frame.
        assert!(!warmup.accept(1));
        assert!(!warmup.accept(2));
        assert!(warmup.accept(2));
    }

    #[test]
    fn only_the_requested_single_source_is_accepted() {
        let window = SourceType::WINDOW;
        let granted = (Some(window), 11, Some(42));
        assert_eq!(selected(window, &[granted]), Ok((11, Some(42))));
        for invalid in [&[][..], &[granted, granted], &[(None, 11, None)], &[(Some(window), u32::MAX, None)],
                        &[(Some(SourceType::MONITOR), 11, None)], &[(Some(window), 11, Some(0))]] {
            assert_eq!(selected(window, invalid), Err(Failure::Source));
        }
    }

}
