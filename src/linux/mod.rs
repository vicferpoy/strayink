//! Linux source selection, capture and presentation.
pub mod copy;
pub mod kwin;
pub mod lock;
mod pipewire;
pub mod portal;
pub mod temp;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use tokio::sync::watch;
pub use pipewire::Frame;

// A fatal dialog runs in another process, outside KWin's exclusion.
// The panic hook can run while holding any lock.
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn stop_for_failure() {
    FAILED.store(true, Ordering::Release);
}

pub fn failed() -> bool {
    FAILED.load(Ordering::Acquire)
}

#[repr(u8)]
enum Protection {
    Unverified,
    Window,
    Excluded,
    Revoked,
}

/// A permit belongs to one choice, never to a display number, node id or window size.
/// Revocation also invalidates pictures already being encoded for slow clients.
#[derive(Clone)]
pub struct Permit {
    state: Arc<AtomicU8>,
    epoch: Arc<AtomicU64>,
    end: watch::Sender<bool>,
    pub presentation: watch::Sender<Option<u64>>,
}

impl Default for Permit {
    fn default() -> Self {
        Self {
            epoch: Arc::default(), state: Arc::new(AtomicU8::new(Protection::Unverified as u8)),
            end: watch::Sender::new(false), presentation: watch::Sender::new(None),
        }
    }
}

impl Permit {
    pub fn epoch(&self) -> u64 { self.epoch.load(Ordering::Acquire) }

    pub fn discard_frames(&self) { self.epoch.fetch_add(1, Ordering::AcqRel); }

    pub fn excluded(&self) -> bool {
        self.state.load(Ordering::Acquire) == Protection::Excluded as u8
    }

    pub fn clean_window(&self) -> bool {
        self.authorize(Protection::Window)
    }

    pub fn verified_monitor(&self) -> bool {
        self.authorize(Protection::Excluded)
    }

    fn authorize(&self, protection: Protection) -> bool {
        self.state.compare_exchange(Protection::Unverified as u8, protection as u8,
            Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    // Hold the stop watch's read lock only for the two local KWin state
    // changes. Revocation and each change must have a definite order.
    fn while_live(&self, change: impl FnOnce()) -> bool {
        let stopped = self.end.borrow();
        if *stopped || failed() { return false }
        change();
        true
    }

    pub fn revoke(&self) {
        self.end.send_modify(|stopped| {
            self.state.store(Protection::Revoked as u8, Ordering::Release);
            *stopped = true;
        });
    }

    pub fn allowed(&self) -> bool {
        if failed() { return false }
        let state = self.state.load(Ordering::Acquire);
        state == Protection::Window as u8 || state == Protection::Excluded as u8
    }

    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state)
    }

    pub async fn stopped(&self) {
        let _ = self.end.subscribe().wait_for(|ended| *ended).await;
    }
}
