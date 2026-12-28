//! An opt-in KWin script for a single portal monitor session. A granted portal stream alone
//! never permits publishing a monitor, and a previous script acknowledgment cannot authorize
//! a later frame.

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::time::timeout;
use zbus::{Connection, Proxy, fdo::DBusProxy, message::Header};

use super::{Permit, portal::Failure};

const KWIN: &str = "org.kde.KWin";
const SCRIPTING: &str = "org.kde.kwin.Scripting";
pub const DRAG_LIMIT: Duration = Duration::from_secs(120);
const CHECK: Duration = Duration::from_secs(2);

// Starting a choice, installing its script and opening external UI all pass
// through the same lock, including the interval before the portal is ready.
#[derive(Default)]
struct Capture {
    pending: Option<Permit>,
    active: Option<Permit>,
    dialogs: usize,
    control_drag: Option<Instant>,
}

impl Capture {
    fn drag_wait(&self, now: Instant) -> Option<Duration> {
        self.control_drag.and_then(|end| end.checked_duration_since(now)).filter(|wait| !wait.is_zero())
    }

    fn choose(&mut self) -> Option<Permit> {
        if self.dialogs != 0 || self.drag_wait(Instant::now()).is_some() || crate::bar::dragging() { return None }
        let permit = Permit::default();
        self.pending = Some(permit.clone());
        Some(permit)
    }

    fn interrupt(&mut self) {
        if let Some(permit) = self.pending.take() && !permit.allowed() { permit.revoke() }
        if let Some(permit) = &self.active { permit.revoke() }
    }

    fn install(&mut self, permit: Permit) -> bool {
        if self.active.is_some() || self.control_drag.is_some()
            || !self.pending.as_ref().is_some_and(|p| p.same(&permit)) { return false }
        self.pending = None;
        self.active = Some(permit);
        true
    }
}

static CAPTURE: std::sync::LazyLock<Mutex<Capture>> = std::sync::LazyLock::new(Mutex::default);
static CHECKING: AtomicBool = AtomicBool::new(false);
static QUITTING: std::sync::LazyLock<watch::Sender<bool>> = std::sync::LazyLock::new(|| watch::Sender::new(false));

// Dialogs and drag images can belong to a portal or to the compositor rather than our PID.
// Invalidate queued encodes synchronously before invoking the desktop.
pub fn before_external_window() {
    CAPTURE.lock().unwrap().interrupt();
}

pub fn choose() -> Option<Permit> { CAPTURE.lock().unwrap().choose() }

pub fn control_drag(active: bool) {
    let mut capture = CAPTURE.lock().unwrap();
    if active { capture.interrupt() }
    capture.control_drag = active.then(|| Instant::now() + DRAG_LIMIT);
}

pub fn drag_wait() -> Option<Duration> { CAPTURE.lock().unwrap().drag_wait(Instant::now()) }

// A timeout lets the UI recover. It cannot certify that the compositor's
// drag image is gone. Retire its origin before another monitor grant.
pub fn drag_expired() -> bool {
    let capture = CAPTURE.lock().unwrap();
    capture.control_drag.is_some() && capture.drag_wait(Instant::now()).is_none()
}

pub fn origin_unmapped() {
    let mut capture = CAPTURE.lock().unwrap();
    if capture.drag_wait(Instant::now()).is_none() { capture.control_drag = None }
}

// Rune owns the callback until it answers, cancels, or discards the request.
// Each callback holds its own guard, including a second request refused as busy.
pub struct Dialog<'a>(&'a Mutex<Capture>);

impl<'a> Dialog<'a> {
    fn begin(capture: &'a Mutex<Capture>) -> Self {
        let mut state = capture.lock().unwrap();
        state.interrupt();
        state.dialogs += 1;
        Self(capture)
    }
}

impl Drop for Dialog<'_> {
    fn drop(&mut self) { self.0.lock().unwrap().dialogs -= 1 }
}

pub fn dialog() -> Dialog<'static> { Dialog::begin(&CAPTURE) }

pub async fn quitting() {
    let _ = QUITTING.subscribe().wait_for(|quit| *quit).await;
}

pub async fn shutdown() {
    QUITTING.send_replace(true);
    let _ = timeout(CHECK, async {
        while CAPTURE.lock().unwrap().active.is_some() { tokio::time::sleep(Duration::from_millis(10)).await }
    }).await;
}

pub fn marker() -> rune::El {
    use crate::control::style;
    rune::row().children((0..16).map(|i| {
        let color = if i % 2 == 0 { 0xff00ed } else { 0x00edff };
        rune::el().size(8.0, 24.0).fill(style::paint(color))
    }))
}

pub fn checking() -> bool { CHECKING.load(Ordering::Acquire) }

pub fn available() -> bool {
    !ashpd::is_sandboxed()
        && std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|s| s.split(':').any(|name| name == "KDE"))
}

struct Witness {
    owner: String,
    pulse: watch::Sender<Option<(bool, i32)>>,
    stopping: watch::Receiver<bool>,
    released: watch::Sender<bool>,
    tablets: watch::Receiver<usize>,
}

#[zbus::interface(name = "app.strayink.Capture")]
impl Witness {
    async fn confirm(&self, safe: bool, present: bool, generation: i32, #[zbus(header)] header: Header<'_>) -> bool {
        if header.sender().map(|name| name.as_str()) != Some(self.owner.as_str()) { return false }
        self.pulse.send_replace(safe.then_some((present, generation)));
        // At most one confirmation is in flight. KWin checks its windows again only after
        // hearing back from us. Throttle replies off the compositor and server threads.
        let interval = if *self.tablets.borrow() == 0 { 100 } else { 25 };
        async_io::Timer::after(Duration::from_millis(interval)).await;
        !*self.stopping.borrow() && !self.pulse.is_closed()
    }

    fn released(&self, #[zbus(header)] header: Header<'_>) {
        if header.sender().map(|name| name.as_str()) == Some(self.owner.as_str()) {
            self.released.send_replace(true);
        }
    }
}

pub struct Guard {
    bus: Connection,
    owner: String,
    name: String,
    pulse: watch::Receiver<Option<(bool, i32)>>,
    stop: watch::Sender<bool>,
    restored: watch::Receiver<bool>,
    control: rune::AppHandle<crate::control::State>,
}

impl Guard {
    pub async fn install(
        control: rune::AppHandle<crate::control::State>, permit: Permit, tablets: watch::Receiver<usize>,
    ) -> Result<Self, Failure> {
        if !available() { return Err(Failure::Script) }
        timeout(Duration::from_secs(6), Self::load(control, permit, tablets)).await.map_err(|_| Failure::Script)?
            .map_err(|_| Failure::Script)
    }

    pub fn mark(&self, visible: bool) {
        if CHECKING.swap(visible, Ordering::AcqRel) != visible {
            self.control.update(|state, _| state.redraw_surfaces());
        }
    }

    async fn load(
        control: rune::AppHandle<crate::control::State>, permit: Permit, tablets: watch::Receiver<usize>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let bus = Connection::session().await?;
        let owner = DBusProxy::new(&bus).await?.get_name_owner(KWIN.try_into()?).await?.to_string();
        let info: String = Proxy::new(&bus, owner.as_str(), "/KWin", KWIN).await?
            .call("supportInformation", &()).await?;
        let version = info.lines().find_map(|line| line.strip_prefix("KWin version: ")).unwrap_or_default();
        if !version.strip_prefix("6.").and_then(|v| v.split('.').next()?.parse::<u32>().ok()).is_some_and(|v| v >= 6) {
            return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
        }
        let (pulse, rx) = watch::channel(None);
        let (stop, stopping) = watch::channel(false);
        let (released, restored) = watch::channel(false);
        bus.object_server().at("/app/strayink", Witness { owner: owner.clone(), pulse, stopping, released, tablets }).await?;
        let pid = std::process::id();
        let address = bus.unique_name().ok_or(std::io::ErrorKind::NotConnected).map_err(std::io::Error::from)?.as_str();
        let name = format!("strayink-{pid}-{}", address.replace([':', '.'], "_"));
        let script = include_str!("kwin.js").replace("__PID__", &pid.to_string())
            .replace("__BUS__", address).replace("__SCRIPT__", &name);
        let dir = super::temp::directory().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::PermissionDenied))?;
        let mut file = tempfile::Builder::new().suffix(".js").tempfile_in(dir)?;
        file.write_all(script.as_bytes())?;
        {
            let mut capture = CAPTURE.lock().unwrap();
            if *QUITTING.borrow() || !capture.install(permit) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
            }
        }
        let guard = Self { bus, owner, name, pulse: rx, control, stop, restored };
        let proxy = guard.scripting().await?;
        let id: i32 = proxy.call("loadScript", &(file.path().to_str().unwrap_or_default(), &guard.name)).await?;
        if id < 0 { return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into()) }
        let path = format!("/Scripting/Script{id}");
        Proxy::new(&guard.bus, guard.owner.as_str(), path.as_str(), "org.kde.kwin.Script").await?
            .call::<_, _, ()>("run", &()).await?;
        drop(proxy);
        Ok(guard)
    }

    async fn scripting(&self) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.bus, self.owner.as_str(), "/Scripting", SCRIPTING).await
    }

    pub async fn verify(&self, require_window: bool) -> Result<i32, Failure> {
        let mut pulse = self.pulse.clone();
        pulse.borrow_and_update();
        let check = async {
            // The first reply can already be in transit at frame arrival. The next one must
            // have been produced after this check began.
            let mut generation = 0;
            for _ in 0..2 {
                pulse.changed().await.ok()?;
                let (present, current) = (*pulse.borrow_and_update())?;
                if !present && require_window { return None }
                generation = current;
            }
            let owner = DBusProxy::new(&self.bus).await.ok()?.get_name_owner(KWIN.try_into().ok()?).await.ok()?;
            if owner.as_str() != self.owner { return None }
            let loaded: bool = self.scripting().await.ok()?.call("isScriptLoaded", &(&self.name,)).await.ok()?;
            loaded.then_some(generation)
        };
        timeout(CHECK, check).await.ok().flatten().ok_or(Failure::Exclusion)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.mark(false);
        // zbus uses its own executor. This also runs when a picker or the server is dropped.
        self.stop.send_replace(true);
        let unload = async {
            let mut restored = self.restored.clone();
            futures_lite::future::race(async {
                let _ = restored.wait_for(|done| *done).await;
            }, async {
                async_io::Timer::after(Duration::from_millis(150)).await;
            }).await;
            if let Ok(proxy) = self.scripting().await {
                let _: zbus::Result<bool> = proxy.call("unloadScript", &(&self.name,)).await;
            }
        };
        futures_lite::future::block_on(futures_lite::future::race(unload, async {
            async_io::Timer::after(Duration::from_secs(1)).await;
        }));
        CAPTURE.lock().unwrap().active.take();
    }
}

/// Extra tripwire during setup. Exclusion is always required independently. Scan every row
/// for the alternating bands, allowing for channel conversion and fractional scaling.
pub fn marked(pixels: &[u8], width: usize, bgra: bool) -> bool {
    pixels.chunks_exact(width * 4).any(|line| {
        let mut previous = 0;
        let mut runs = 0;
        for pixel in line.as_chunks::<4>().0 {
            let (r, g, b) = if bgra { (pixel[2], pixel[1], pixel[0]) } else { (pixel[0], pixel[1], pixel[2]) };
            let band = match (r, g, b) {
                (210.., ..=75, 190..) => 1,
                (..=75, 190.., 190..) => 2,
                _ => 0,
            };
            if band != previous {
                runs = if band == 0 { 0 } else { runs + 1 };
                previous = band;
                if runs >= 8 { return true }
            }
        }
        false
    })
}

#[cfg(test)]
#[test]
fn external_dialog_invalidates_pending_and_active_monitors_until_the_last_callback_drops() {
    let capture = Mutex::new(Capture::default());
    let pending = capture.lock().unwrap().choose().unwrap();
    let first = Dialog::begin(&capture);
    let second = Dialog::begin(&capture);
    drop(second);
    assert!(capture.lock().unwrap().choose().is_none());
    drop(first);
    assert!(!capture.lock().unwrap().install(pending.clone()));
    assert!(!pending.verified_monitor());

    let permit = capture.lock().unwrap().choose().unwrap();
    assert!(capture.lock().unwrap().install(permit.clone()));
    assert!(permit.verified_monitor());
    let dialog = Dialog::begin(&capture);
    assert!(!permit.allowed());
    capture.lock().unwrap().active.take();
    assert!(capture.lock().unwrap().choose().is_none());
    drop(dialog);
    assert!(capture.lock().unwrap().choose().is_some());
}

#[cfg(test)]
#[test]
fn a_missing_drag_end_releases_only_the_ui_and_never_revives_a_permit() {
    let mut capture = Capture::default();
    let old = capture.choose().unwrap();
    capture.interrupt();
    let now = Instant::now();
    capture.control_drag = Some(now + DRAG_LIMIT);
    assert_eq!(capture.drag_wait(now), Some(DRAG_LIMIT));
    assert!(capture.choose().is_none());
    assert_eq!(capture.drag_wait(now + DRAG_LIMIT), None);
    capture.control_drag = Some(now);
    let next = capture.choose().unwrap();
    assert!(!old.verified_monitor());
    assert!(!next.allowed());
    assert!(!capture.install(old));
    assert!(!capture.install(next.clone()));
    capture.control_drag = None;
    assert!(capture.install(next));
}
