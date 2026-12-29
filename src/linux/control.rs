//! Linux window selection and the independent audience window. Only the control window can
//! present pairing data. There is no overlay, bar or desktop crop in window mode.

use std::sync::Arc;
use rune::{App, Cx, El, Pixels, ResizeEdge, SharedWindowSpec, SurfaceFit, Tx, WindowHandle, WindowOptions, col, el};
use tokio::sync::watch;
use crate::linux::{Permit, copy, kwin, portal};
use crate::screen::Picture;
use super::{Control, Mode, Page, Source, State, Status, style};

pub(super) fn resize_edges(root: El) -> El {
    let edge = Some(0.0);
    let corner = Some(12.0);
    root.child(el().pin(corner, edge, corner, None).h(6.0).window_resize(ResizeEdge::North))
        .child(el().pin(corner, None, corner, edge).h(6.0).window_resize(ResizeEdge::South))
        .child(el().pin(edge, corner, None, corner).w(6.0).window_resize(ResizeEdge::West))
        .child(el().pin(None, corner, edge, corner).w(6.0).window_resize(ResizeEdge::East))
        .child(el().pin(edge, edge, None, None).size(12.0, 12.0).window_resize(ResizeEdge::NorthWest))
        .child(el().pin(None, edge, edge, None).size(12.0, 12.0).window_resize(ResizeEdge::NorthEast))
        .child(el().pin(edge, None, None, edge).size(12.0, 12.0).window_resize(ResizeEdge::SouthWest))
        .child(el().pin(None, None, edge, edge).size(12.0, 12.0).window_resize(ResizeEdge::SouthEast))
}

pub(super) struct Desktop {
    pub pending: Option<Permit>,
    kwin_available: Option<bool>,
    previews_open: bool,
    pub error: Option<&'static str>,
    pub(super) compact: std::cell::Cell<bool>,
    pub(super) native: watch::Receiver<Option<WindowHandle>>,
    presentation: Option<WindowHandle>,
    audience: Option<Permit>,
    reopen: Option<Permit>,
    shown: Option<tokio::sync::oneshot::Sender<bool>>,
    background: Option<Background>,
}

struct Background {
    picture: Arc<Picture>,
    image: Pixels,
    scratch: Vec<u8>,
}

impl Desktop {
    pub fn install(app: App<State>, control: &Control) -> (App<State>, Self) {
        let (created, native) = watch::channel(None);
        let app = app.window_options(WindowOptions::default().borderless(true)).on_window(move |handle| { created.send_replace(Some(handle.clone())); });
        let handle = app.handle();
        let overlay = control.sharing.overlay_handle();
        control.layers.on_rebuild(move || {
            overlay.update(|_, _| {});
            handle.update_if(|state, _| state.linux.presenting());
        });
        let mut frames = control.sharing.pictures();
        let handle = app.handle();
        control.runtime.spawn(async move {
            while frames.changed().await.is_ok() {
                let latest = frames.clone();
                let (done, received) = tokio::sync::oneshot::channel();
                handle.update_if(move |state, _| {
                    let _ = done.send(());
                    if !state.linux.presenting() { return false }
                    let picture = latest.borrow().clone();
                    state.linux.update_background(picture)
                });
                if received.await.is_err() { break }
            }
        });
        (app, Self { native, pending: None, kwin_available: Some(false), previews_open: false, error: None, compact: Default::default(),
            presentation: None, audience: None, reopen: None, shown: None, background: None })
    }

    fn presenting(&self) -> bool {
        self.audience.is_some() || self.reopen.is_some()
    }

    // A Pixels handle wakes its own surface. Rebuild the window only when the
    // frame appears, disappears, or changes the presentation's geometry.
    fn update_background(&mut self, next: Option<Arc<Picture>>) -> bool {
        let Some(picture) = next.filter(|p| p.allowed() && self.audience.as_ref().is_some_and(|a| p.authorized_by(a))) else {
            return self.background.take().is_some();
        };
        if let Some(old) = &mut self.background
            && old.picture.allowed() && old.picture.size() == picture.size() {
            picture.present(Some(&old.picture), &old.image, &mut old.scratch);
            old.picture = picture;
            return false;
        }
        let image = Pixels::new();
        let mut scratch = Vec::new();
        picture.present(None, &image, &mut scratch);
        self.background = Some(Background { picture, image, scratch });
        true
    }

    fn closed(&mut self) {
        self.background = None;
        if let Some(permit) = self.audience.take() {
            permit.presentation.send_if_modified(|request| request.take().is_some());
        }
        self.shown = None;
    }

    pub(super) fn close(&mut self) {
        self.reopen = None;
        self.closed();
        if let Some(window) = &self.presentation { window.close() }
    }
}

fn presentation(state: &State, cx: &mut Cx<State>) -> El {
    let (width, height) = cx.window_size();
    let picture = if kwin::checking() {
        col().size(width, height).center().fill(style::paint(style::GROUND)).child(kwin::marker())
    } else {
        presentation_image(state, width, height)
    };
    let picture = picture
        .child(el().absolute(0.0, 0.0).size(width, height).window_drag());
    resize_edges(picture).on_escape(|state: &mut State, _: &mut Tx| state.linux.close())
}

fn presentation_image(state: &State, width: f32, height: f32) -> El {
    let ground = el().size(width, height).fill(style::paint(style::GROUND));
    let Some(Background { picture, image, .. }) = &state.linux.background else { return ground };
    let Some(permit) = &state.linux.audience else { return ground };
    if !picture.allowed() || !picture.authorized_by(permit) { return ground }
    let Some(area) = state.status.area() else { return ground };
    let [w, h] = picture.size().map(|n| n as f32 / area.scale);
    let scale = (width / w).min(height / h);
    let content = el().absolute((width - scale * w) / 2.0, (height - scale * h) / 2.0)
        .size(w, h).origin(0.0, 0.0).scale(scale).clip_x().clip_y()
        .child(el().absolute(0.0, 0.0).size(w, h).pixels_fit(image, SurfaceFit::Fit))
        .child(state.control.layers.presentation().absolute(0.0, 0.0).size(w, h));
    ground.child(content)
}

impl State {
    pub(crate) fn preview_notice(&mut self, permit: &Permit, open: bool) {
        if self.linux.pending.as_ref().is_some_and(|p| p.same(permit)) {
            self.linux.previews_open = open;
        }
    }

    pub(super) fn marker(&self, width: f32, height: f32) -> El {
        let message = if self.linux.previews_open { copy::CHECKING_BLOCKED } else { copy::CHECKING };
        let panel = col().size(width, height).fill(style::paint(style::GROUND)).center().gap(16.0).window_drag()
            .child(kwin::marker())
            .child(style::label(message, style::PROSE, style::PAPER))
            .child(style::button("cancel", copy::CANCEL_A11Y, copy::CANCEL, None, style::Weight::Plain)
                .no_window_drag().on_press(|state: &mut State, tx: &mut Tx| state.cancel_portal(Some(tx))));
        resize_edges(panel)
    }

    pub(crate) fn redraw_surfaces(&self) {
        self.control.sharing.overlay_handle().update(|_, _| {});
        self.control.actions.bar.redraw_surfaces();
    }

    pub(super) fn cancel_portal(&mut self, tx: Option<&mut Tx>) {
        if let Some(permit) = &self.linux.pending {
            permit.revoke();
            self.finish_portal(Some(copy::CANCELED), tx);
        }
    }

    fn finish_portal(&mut self, error: Option<&'static str>, tx: Option<&mut Tx>) {
        self.linux.pending = None;
        self.pickers.dismiss();
        self.linux.error = error;
        // The script may have failed because the compositor changed. The
        // selected tab stays available even if its chooser button disappears.
        if self.page == Page::Choose { self.check_kwin(self.mode) }
        let focus = |state: &mut State, tx: &mut Tx| {
            if state.page == Page::Choose && state.linux.pending.is_none() {
                tx.focus_when_shown(state.mode.name(), tx.by_keys());
            }
        };
        if let Some(tx) = tx { focus(self, tx) } else { self.handle.update(focus) }
        self.handle.open();
    }

    pub(crate) fn region_control(&self, permit: Permit, visible: bool) {
        if !self.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) { return }
        if visible { self.handle.open() } else { self.handle.hide() }
    }

    pub(crate) fn pick_monitor_region(&mut self, display: rune::Display, permit: Permit,
        logical: (i32, i32), shown: tokio::sync::oneshot::Sender<bool>, reply: tokio::sync::oneshot::Sender<crate::source::Rect>) {
        if !self.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) { return }
        let request = super::picker::RegionRequest { logical, shown, reply };
        self.pickers.open(&[display], None, &self.control.runtime, request);
    }

    pub(crate) fn present_marker(&self, permit: Permit, done: tokio::sync::oneshot::Sender<bool>, tx: &mut Tx) {
        if !self.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) { return }
        tx.after_presented(move |_: &mut State, outcome, _| { let _ = done.send(outcome.is_presented()); });
    }

    pub(super) fn window_session(&self) -> bool {
        matches!(&self.status, Status::Sharing(s) if matches!(s.source, Source::Window(_)))
    }

    pub(crate) fn open_presentation(&mut self, permit: Permit, request: u64,
                                    shown: tokio::sync::oneshot::Sender<bool>) {
        if !permit.allowed() || !self.linux.audience.as_ref().is_some_and(|p| p.same(&permit))
            || *permit.presentation.borrow() != Some(request) { return }
        self.linux.shown = Some(shown);
        self.open_audience();
    }

    fn open_audience(&mut self) {
        let size = super::fit((960.0, 540.0), &self.control.sharing.displays(), true);
        let spec = SharedWindowSpec::new("presentation", copy::WINDOW_TITLE, size, presentation)
            .options(WindowOptions::default().borderless(true).min_size((160.0, 90.0)))
            .poll(|state, _, tx| {
                let Some(shown) = state.linux.shown.take() else { return false };
                tx.after_presented(move |_: &mut State, outcome, _| { let _ = shown.send(outcome.is_presented()); });
                true
            })
            .on_close_request(|state, _| {
                state.linux.closed();
                rune::CloseResponse::Close
            })
            .on_close(|state, _| {
                state.linux.closed();
                // Rune marks the old handle closed after this callback. Reuse
                // the key only on the next turn and only for the same share.
                if let Some(permit) = state.linux.reopen.take() {
                    state.handle.update(move |state, _| state.request_presentation(permit));
                }
            });
        self.linux.presentation = Some(self.handle.open_shared_window(spec));
    }

    fn request_presentation(&mut self, permit: Permit) {
        if !permit.allowed() || self.linux.pending.is_some() || self.linux.presenting() { return }
        if self.linux.presentation.as_ref().is_some_and(|w| !w.is_closed()) {
            self.linux.reopen = Some(permit);
            return;
        }
        if permit.excluded() {
            if self.control.sharing.prepare_presentation(&permit) {
                self.linux.audience = Some(permit);
            }
        } else if permit.allowed() {
            self.linux.audience = Some(permit);
            self.linux.update_background(self.control.sharing.pictures().borrow().clone());
            self.open_audience();
        }
    }

    pub(super) fn presentation_button(&self) -> El {
        let label = if self.linux.presenting() { copy::CLOSE } else { copy::OPEN };
        col().gap(8.0)
            .child(style::button("presentation", label, label, None, style::Weight::Raised)
                .on_press(|state: &mut State| {
                    if state.linux.presenting() { return state.linux.close() }
                    if let Some(permit) = state.control.sharing.presentation_permit() {
                        state.request_presentation(permit);
                    }
                }))
            .child(style::label(copy::CALL_SHORT, style::SMALL, style::SECONDARY).wrap())
    }

    pub(super) fn check_kwin(&mut self, mode: Mode) {
        if mode == Mode::Window || self.linux.pending.is_some() || self.linux.kwin_available.is_none() { return }
        self.linux.kwin_available = None;
        let handle = self.handle.clone();
        self.control.runtime.spawn(async move {
            let available = kwin::available().await;
            handle.update_if(move |state, _| {
                state.linux.kwin_available = Some(available);
                state.mode != Mode::Window
            });
        });
    }

    pub(super) fn linux_privacy(&self) -> &'static str {
        match (self.mode, self.linux.kwin_available) {
            (Mode::Window, _) => copy::PORTAL_PRIVACY,
            (_, None) => copy::CHECKING,
            (Mode::Screen, Some(true)) => self.mode.privacy(),
            (Mode::Region, Some(true)) => copy::REGION_PRIVACY,
            (Mode::Screen, Some(false)) => copy::SCREEN_UNAVAILABLE,
            (Mode::Region, Some(false)) => copy::REGION_UNAVAILABLE,
        }
    }

    pub(super) fn linux_choice(&self) -> El {
        if self.mode != Mode::Window {
            if self.linux.kwin_available != Some(true) { return el() }
            let (label, a11y) = if self.mode == Mode::Screen {
                (copy::BUTTON_CHOOSE_SCREEN, copy::BUTTON_CHOOSE_SCREEN_A11Y)
            } else {
                (copy::BUTTON_CHOOSE_REGION, copy::BUTTON_CHOOSE_REGION_A11Y)
            };
            return col().items_center().gap(12.0)
                .child(style::label(copy::OPT_IN_SUMMARY, style::PROSE, style::PAPER).wrap())
                .child(style::label(copy::OPT_IN_MONITOR_LIMITS, style::SMALL, style::SECONDARY).wrap())
                .child(style::label(copy::SCREEN_REGION_CALL_SHORT, style::SMALL, style::SECONDARY).wrap())
                .child(style::button("enable", a11y, label, None, style::Weight::Light)
                    .on_press(|state: &mut State, tx: &mut Tx| state.choose_portal(tx)));
        }
        style::button("portal-window", copy::CHOOSE_WINDOW_A11Y, copy::CHOOSE_WINDOW, None, style::Weight::Light)
            .on_press(|state: &mut State, tx: &mut Tx| state.choose_portal(tx))
    }

    fn choose_portal(&mut self, tx: &mut Tx) {
        if self.linux.pending.is_some() { return }
        if self.mode != Mode::Window && self.linux.kwin_available != Some(true) { return }
        let Some(permit) = kwin::choose() else {
            self.linux.error = Some(copy::FINISH_SYSTEM_UI);
            return;
        };
        // Only the explicit chooser button ends a monitor share. Merely opening
        // Change or browsing tabs must leave the current drawing intact.
        if self.control.sharing.presentation_permit().is_some_and(|p| p.excluded()) {
            self.control.actions.run(crate::actions::Action::StopSharing);
            self.status = Status::Idle;
            self.pair(None);
        }
        self.linux.close();
        self.retire_line();
        self.linux.error = None;
        self.linux.previews_open = false;
        self.linux.pending = Some(permit.clone());
        tx.after_presented(move |state: &mut State, outcome, tx| {
            if !state.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) { return }
            if !outcome.is_presented() {
                state.linux.error = Some(copy::LOST);
                state.linux.pending = None;
                tx.focus_when_shown(state.mode.name(), tx.by_keys());
                return;
            }
            state.linux.native.borrow_and_update();
            let request = portal::Choice {
                permit: permit.clone(),
                monitor: (state.mode != Mode::Window).then_some(portal::Monitor {
                    control: state.handle.clone(), region: state.mode == Mode::Region,
                }),
                windows: state.linux.native.clone(),
                presentation: state.linux.presentation.clone(),
                sharing: state.control.sharing.clone(),
                tablets: state.control.tablets.clone(),
            };
            let handle = state.handle.clone();
            if request.monitor.is_none() { state.hide() }
            state.control.runtime.spawn(async move {
                let result = request.record().await;
                handle.update(move |state, tx| {
                    if state.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) {
                        state.finish_portal(result.err().map(portal::Failure::message), Some(tx));
                    }
                });
            });
        });
    }

    pub(super) fn sync_linux(&mut self, status: &Status, tx: &mut Tx) -> bool {
        match status {
            Status::Sharing(shared) if !matches!(&self.status, Status::Sharing(old) if old.share == shared.share) => {
                self.linux.pending = None;
                self.linux.error = None;
                self.lost = None;
                self.retired = false;
                self.pair(None);
                self.go(Page::Session, tx);
                self.handle.open();
                return true;
            }
            Status::Idle | Status::Lost(_) if self.status.area().is_some() => {
                self.linux.close();
                self.cancel_portal(Some(tx));
            }
            _ => {}
        }
        false
    }
}
