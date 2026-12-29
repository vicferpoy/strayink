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
    retiring: Option<(String, String)>,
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
        permit.while_live(|| self.active = self.pending.take())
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

fn plasma() -> bool {
    !ashpd::is_sandboxed()
        && std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|s| s.split(':').any(|name| name == "KDE"))
}

// The chooser only reads the version. A click must check the current owner
// again on the script's own connection before making any changes.
pub async fn available() -> bool {
    plasma() && super::temp::directory().is_some()
        && matches!(timeout(CHECK, supported_owner()).await, Ok(Ok(_)))
}

async fn supported_owner() -> Result<(Connection, String), Box<dyn std::error::Error + Send + Sync>> {
    let bus = Connection::session().await?;
    let owner = DBusProxy::new(&bus).await?.get_name_owner(KWIN.try_into()?).await?.to_string();
    let info: String = Proxy::new(&bus, owner.as_str(), "/KWin", KWIN).await?
        .call("supportInformation", &()).await?;
    let version = info.lines().find_map(|line| line.strip_prefix("KWin version: ")).unwrap_or_default();
    if !version.strip_prefix("6.").and_then(|v| v.split('.').next()?.parse::<u32>().ok()).is_some_and(|v| v >= 6) {
        return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
    }
    Ok((bus, owner))
}

// A watch receiver can skip replies. Keep evidence of every absence since a
// verifier started, and never allow a later reply to clear a failed exclusion.
#[derive(Clone, Copy, Default)]
struct Pulse {
    seq: u64,
    absent: u64,
    poisoned: bool,
    generation: i32,
}

impl Pulse {
    fn record(&mut self, safe: bool, present: bool, generation: i32) {
        self.seq += 1;
        if !present { self.absent = self.seq }
        self.poisoned |= !safe;
        self.generation = generation;
    }

    fn check(self, start: u64, require_window: bool) -> Result<Option<i32>, Failure> {
        if self.poisoned || (require_window && self.absent > start) { return Err(Failure::Exclusion) }
        Ok((self.seq >= start + 2).then_some(self.generation))
    }
}

async fn wait_for_demand(mut wanted: watch::Receiver<u64>, seq: u64) {
    let _ = wanted.wait_for(|target| *target > seq).await;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase { Loading, Armed, Stopping, Released }

struct Witness {
    owner: String,
    permit: Permit,
    pulse: watch::Sender<Pulse>,
    preview: watch::Sender<i32>,
    phase: watch::Sender<Phase>,
    wanted: watch::Receiver<u64>,
}

#[zbus::interface(name = "app.strayink.Capture")]
impl Witness {
    // Serialize the first possible flag change with cancellation, even when
    // run() has not returned yet. A late Arm must never reopen a stopped guard.
    fn arm(&self, #[zbus(header)] header: Header<'_>) -> bool {
        if header.sender().map(|name| name.as_str()) != Some(self.owner.as_str()) { return false }
        self.phase.send_if_modified(|phase| {
            if *phase != Phase::Loading { return false }
            self.permit.while_live(|| *phase = Phase::Armed)
        })
    }

    async fn confirm(&self, safe: bool, present: bool, generation: i32, preview: i32,
                     #[zbus(header)] header: Header<'_>) -> bool {
        if header.sender().map(|name| name.as_str()) != Some(self.owner.as_str())
            || *self.phase.borrow() != Phase::Armed { return false }
        // Publish the gate before waking a verifier for this same sample.
        self.preview.send_if_modified(|previous| {
            if *previous == preview { return false }
            *previous = preview;
            true
        });
        self.pulse.send_modify(|p| p.record(safe, present, generation));
        if !safe || *self.phase.borrow() != Phase::Armed || self.pulse.is_closed() { return false }
        // KWin sends only one Confirm at a time. A level-triggered request wakes
        // a parked reply and also lets the next reply pass without another wake.
        let seq = self.pulse.borrow().seq;
        // A preview stops the stream, so look for its end more often. Otherwise
        // each frame requests its own checks. Leave 1.5 s of the two-second
        // watchdog for compositor stalls even on a quiet desktop.
        let interval = if preview % 2 != 0 { 250 } else { 500 };
        futures_lite::future::race(wait_for_demand(self.wanted.clone(), seq), async {
            async_io::Timer::after(Duration::from_millis(interval)).await;
        }).await;
        *self.phase.borrow() == Phase::Armed && !self.pulse.is_closed()
    }

    fn released(&self, #[zbus(header)] header: Header<'_>) {
        if header.sender().map(|name| name.as_str()) == Some(self.owner.as_str()) {
            self.phase.send_replace(Phase::Released);
        }
    }
}

pub struct Guard {
    bus: Connection,
    owner: String,
    name: String,
    load_requested: bool,
    pulse: watch::Receiver<Pulse>,
    pub(super) preview: watch::Receiver<i32>,
    demand: watch::Sender<u64>,
    phase: watch::Sender<Phase>,
    control: rune::AppHandle<crate::control::State>,
}

impl Guard {
    pub async fn install(
        control: rune::AppHandle<crate::control::State>, permit: Permit,
    ) -> Result<Self, Failure> {
        if !plasma() { return Err(Failure::Script) }
        timeout(Duration::from_secs(6), Self::load(control, permit)).await.map_err(|_| Failure::Script)?
            .map_err(|_| Failure::Script)
    }

    pub fn mark(&self, visible: bool) {
        if CHECKING.swap(visible, Ordering::AcqRel) != visible {
            self.control.update(|state, _| state.redraw_surfaces());
        }
    }

    async fn load(
        control: rune::AppHandle<crate::control::State>, permit: Permit,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (bus, owner) = supported_owner().await?;
        // A timed-out unload is not proof of teardown. Never overlap two
        // scripts on the same compositor, even on a rapid cancel and retry.
        let retiring = CAPTURE.lock().unwrap().retiring.clone();
        if let Some((previous, name)) = retiring && owner == previous {
            let loaded: bool = Proxy::new(&bus, owner.as_str(), "/Scripting", SCRIPTING).await?
                .call("isScriptLoaded", &(&name,)).await?;
            if loaded { return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into()) }
        }
        let (pulse, rx) = watch::channel(Pulse::default());
        let (preview, revision) = watch::channel(0);
        let (demand, wanted) = watch::channel(0);
        let phase = watch::Sender::new(Phase::Loading);
        bus.object_server().at("/app/strayink", Witness {
            owner: owner.clone(), permit: permit.clone(), pulse, preview, phase: phase.clone(), wanted,
        }).await?;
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
        let mut guard = Self { bus, owner, name, load_requested: false, pulse: rx, preview: revision, demand, control, phase };
        let proxy = Proxy::new(&guard.bus, guard.owner.as_str(), "/Scripting", SCRIPTING).await?;
        // A cancelled call can still load our script. An explicit refusal
        // (including a name collision) gives us nothing to unload.
        guard.load_requested = true;
        let id: i32 = proxy.call("loadScript", &(file.path().to_str().unwrap_or_default(), &guard.name)).await?;
        if id < 0 {
            guard.load_requested = false;
            return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
        }
        let path = format!("/Scripting/Script{id}");
        Proxy::new(&guard.bus, guard.owner.as_str(), path.as_str(), "org.kde.kwin.Script").await?
            .call::<_, _, ()>("run", &()).await?;
        drop(proxy);
        Ok(guard)
    }

    async fn scripting(&self) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.bus, self.owner.as_str(), "/Scripting", SCRIPTING).await
    }

    async fn loaded(&self) -> Option<()> {
        let owner = DBusProxy::new(&self.bus).await.ok()?.get_name_owner(KWIN.try_into().ok()?).await.ok()?;
        if owner.as_str() != self.owner { return None }
        let loaded: bool = self.scripting().await.ok()?.call("isScriptLoaded", &(&self.name,)).await.ok()?;
        loaded.then_some(())
    }

    /// Also detect a missing script or a lost exclusion while the stream is
    /// idle. A pulse beyond the requested sequence is a heartbeat. All other
    /// pulses already have a verifier checking the owner and script.
    pub async fn watch(&self) -> Result<(), Failure> {
        let mut pulse = self.pulse.clone();
        loop {
            let current = *pulse.borrow_and_update();
            if current.poisoned { return Err(Failure::Exclusion) }
            if current.seq > *self.demand.borrow() {
                timeout(CHECK, self.loaded()).await.ok().flatten().ok_or(Failure::Exclusion)?;
            }
            timeout(CHECK, pulse.changed()).await.ok().and_then(Result::ok).ok_or(Failure::Exclusion)?;
        }
    }

    pub async fn verify(&self, require_window: bool) -> Result<i32, Failure> {
        let mut pulse = self.pulse.clone();
        let start = pulse.borrow_and_update().seq;
        // The first reply can already be in transit at frame arrival.
        self.demand.send_modify(|target| *target = (*target).max(start + 2));
        let check = async {
            while pulse.borrow_and_update().check(start, require_window).ok()?.is_none() {
                pulse.changed().await.ok()?;
            }
            self.loaded().await?;
            pulse.borrow().check(start, require_window).ok()?
        };
        timeout(CHECK, check).await.ok().flatten().ok_or(Failure::Exclusion)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.mark(false);
        // zbus uses its own executor. This also runs when a picker or the server is dropped.
        let previous = self.phase.send_replace(Phase::Stopping);
        self.demand.send_replace(u64::MAX);
        let unload = async {
            if !self.load_requested { return }
            // Before Arm, even a partially loaded script cannot have changed
            // flags. After Arm, leave the watchdog alive if Released never
            // arrives. It restores and unloads once our unique bus name dies.
            if previous == Phase::Armed {
                let mut phase = self.phase.subscribe();
                if phase.wait_for(|p| *p == Phase::Released).await.is_err() { return }
            }
            if let Ok(proxy) = self.scripting().await {
                let _: zbus::Result<bool> = proxy.call("unloadScript", &(&self.name,)).await;
            }
        };
        futures_lite::future::block_on(futures_lite::future::race(unload, async {
            async_io::Timer::after(Duration::from_secs(1)).await;
        }));
        let mut capture = CAPTURE.lock().unwrap();
        if self.load_requested { capture.retiring = Some((self.owner.clone(), self.name.clone())) }
        capture.active = None;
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

    // Cancel revokes directly, without removing the choice from Capture.
    let canceled = capture.lock().unwrap().choose().unwrap();
    canceled.revoke();
    assert!(!capture.lock().unwrap().install(canceled));

    let call = zbus::Message::method_call("/app/strayink", "Arm").sender(":1.23").build(&()).unwrap();
    let witness = |permit: &Permit| Witness {
        owner: ":1.23".to_owned(), permit: permit.clone(),
        pulse: watch::Sender::new(Pulse::default()), preview: watch::Sender::new(0),
        phase: watch::Sender::new(Phase::Loading), wanted: watch::channel(0).1,
    };
    let loading = capture.lock().unwrap().choose().unwrap();
    let late = witness(&loading);
    assert!(capture.lock().unwrap().install(loading.clone()));
    loading.revoke();
    assert!(!late.arm(call.header()));
    assert!(*late.phase.borrow() == Phase::Loading);
    capture.lock().unwrap().active.take();

    let permit = capture.lock().unwrap().choose().unwrap();
    assert!(capture.lock().unwrap().install(permit.clone()));
    assert!(witness(&permit).arm(call.header()));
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

#[cfg(test)]
#[test]
fn coalesced_confirmations_preserve_absence_and_poison() {
    let (tx, mut rx) = watch::channel(Pulse::default());
    tx.send_modify(|p| p.record(true, true, 1));
    let start = rx.borrow_and_update().seq;
    assert_eq!(rx.borrow().check(start, true), Ok(None));
    tx.send_modify(|p| p.record(true, false, 1));
    assert_eq!(rx.borrow().check(start, false), Ok(None));
    tx.send_modify(|p| p.record(true, true, 2));
    assert_eq!(rx.borrow().check(start, true), Err(Failure::Exclusion));
    assert_eq!(rx.borrow().check(start, false), Ok(Some(2)));
    let next = rx.borrow_and_update().seq;
    tx.send_modify(|p| p.record(false, true, 2));
    assert_eq!(rx.borrow().check(next, false), Err(Failure::Exclusion));
    tx.send_modify(|p| p.record(true, true, 3));
    assert_eq!(rx.borrow().check(next, true), Err(Failure::Exclusion));
}

#[cfg(test)]
#[test]
fn one_request_releases_a_parked_reply_and_its_successor() {
    use futures_lite::future::{block_on, poll_once};
    block_on(async {
        let (demand, wanted) = watch::channel(0);
        let mut parked = std::pin::pin!(wait_for_demand(wanted.clone(), 7));
        assert_eq!(poll_once(&mut parked).await, None);
        demand.send_replace(9);
        assert_eq!(poll_once(parked).await, Some(()));
        assert_eq!(poll_once(wait_for_demand(wanted.clone(), 8)).await, Some(()));
        assert_eq!(poll_once(wait_for_demand(wanted, 9)).await, None);
    });
}
