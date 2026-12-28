//! Commit a Linux selection only once the source has been verified. A window stream owns its
//! pixels and can resize without a desktop position, including when another window covers it.

use super::{Arc, Area, Shared, Sharing, Source, Status, watch};
use crate::linux::Permit;
use crate::screen::Picture;
use crate::source::Rect;

pub(super) struct Feed {
    pub(super) layout: watch::Sender<()>,
    permit: Option<Permit>,
    pictures: watch::Sender<Option<Arc<Picture>>>,
}

impl Default for Feed {
    fn default() -> Self {
        Self { layout: watch::Sender::new(()), permit: None, pictures: watch::Sender::new(None) }
    }
}

impl Feed {
    pub(super) fn clear(&mut self) {
        if let Some(permit) = self.permit.take() { permit.revoke() }
        self.pictures.send_replace(None);
    }

    fn owns(&self, permit: &Permit) -> bool {
        self.permit.as_ref().is_some_and(|active| active.same(permit))
    }
}

impl Sharing {
    pub fn overlay_handle(&self) -> rune::OverlayHandle<crate::paint::Layers> {
        self.overlay.clone()
    }

    pub fn pictures(&self) -> watch::Receiver<Option<Arc<Picture>>> {
        self.lock().feed.pictures.subscribe()
    }

    pub fn window(&self, permit: &Permit, title: String, size: [u32; 2]) {
        let mut screens = self.lock();
        if !permit.allowed() { return }
        screens.feed.clear();
        screens.starts += 1;
        screens.feed.permit = Some(permit.clone());
        let [width, height] = size;
        let area = Area {
            display: 0, origin: (0, 0), rect: Rect { x: 0, y: 0, width, height }, scale: 1.0, whole: true,
        };
        let source = Source::Window(screens.starts as u32);
        self.overlay.hide();
        self.canvas.share(area.size());
        self.status.send_replace(Status::Sharing(Shared { source, detail: title.clone(), title, area }));
    }

    pub fn layout_changes(&self) -> watch::Receiver<()> {
        self.lock().feed.layout.subscribe()
    }

    pub fn monitor(&self, permit: &Permit, layout: &watch::Receiver<()>,
                   displays: &[rune::Display], display: &rune::Display, crop: Option<Rect>) -> bool {
        let mut screens = self.lock();
        if layout.has_changed().unwrap_or(true) || screens.displays != displays
            || !screens.displays.contains(display) || !permit.verified_monitor() { return false }
        let Some(rune::NativeDisplayId::Wayland(id)) = display.native_id() else { return false };
        let (width, height) = display.size;
        let area = Area {
            display: id, origin: display.position, scale: display.scale as f32, whole: crop.is_none(),
            rect: crop.unwrap_or(Rect { x: 0, y: 0, width, height }),
        };
        let source = crop.map_or(Source::Display(id), |rect| Source::Region(id, rect));
        let title = display.name.clone().unwrap_or_default();
        screens.feed.clear();
        screens.starts += 1;
        screens.feed.permit = Some(permit.clone());
        self.canvas.share(area.size());
        self.place(&screens, area);
        self.show_outline(&screens);
        self.overlay.show();
        self.status.send_replace(Status::Sharing(Shared { source, detail: title.clone(), title, area }));
        true
    }

    // Called synchronously on the last disconnect, even if a quick reconnect coalesces
    // both tablet-count notifications. The source and drawing remain selected.
    pub fn discard_frames(&self) {
        let screens = self.lock();
        if let Some(permit) = &screens.feed.permit { permit.discard_frames() }
        screens.feed.pictures.send_replace(None);
    }

    pub fn publish(&self, permit: &Permit, picture: Arc<Picture>) {
        let screens = self.lock();
        if !screens.feed.owns(permit) || !picture.allowed() || !picture.authorized_by(permit) { return }
        let [width, height] = picture.size();
        self.status.send_if_modified(|status| {
            let Status::Sharing(shared) = status else { return false };
            if (shared.area.rect.width, shared.area.rect.height) == (width, height) { return false }
            shared.area.rect = Rect { x: 0, y: 0, width, height };
            self.canvas.resize(shared.area.size());
            true
        });
        screens.feed.pictures.send_replace(Some(picture));
    }

    pub fn lost(&self, permit: &Permit, reason: &'static str) {
        let mut screens = self.lock();
        if !screens.feed.owns(permit) { return }
        screens.feed.clear();
        self.overlay.hide();
        self.canvas.unshare();
        self.status.send_replace(Status::Lost(reason.to_owned()));
        self.rest_bar(&screens);
    }
}
