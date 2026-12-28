//! Linux window selection and the independent audience window. Only the control window can
//! present pairing data. There is no overlay, bar or desktop crop in window mode.

use std::sync::Arc;
use rune::{App, Cx, El, Pixels, ResizeEdge, SharedWindowSpec, SurfaceFit, Tx, WindowHandle, WindowOptions, col, el};
use tokio::sync::watch;
use crate::linux::{Permit, copy, kwin, portal};
use crate::screen::Picture;
use super::{Control, Mode, Page, Source, State, Status, pixels, style};

pub(super) const MIN_SIZE: (f32, f32) = (760.0, 520.0);

// Wayland doesn't expose the work area. Leave room for the desktop panel.
pub(super) fn fit(size: (f32, f32), displays: &[rune::Display]) -> (f32, f32) {
    let Some(display) = displays.iter().find(|d| d.primary).or(displays.first()) else { return size };
    let (w, h) = display.work_area().1;
    let width = (f64::from(w) / display.scale).floor() as f32;
    let height = (f64::from(h) / display.scale).floor() as f32;
    (size.0.min(width - 24.0).max(MIN_SIZE.0), size.1.min(height - 72.0).max(MIN_SIZE.1))
}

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
    pub error: Option<&'static str>,
    pub(super) compact: std::cell::Cell<bool>,
    pub(super) native: watch::Receiver<Option<WindowHandle>>,
    presentation: Option<WindowHandle>,
    background: Option<(Arc<Picture>, Pixels)>,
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
                    state.linux.background = background(latest.borrow().clone());
                    true
                });
                if received.await.is_err() { break }
            }
        });
        (app, Self { native, pending: None, error: None, compact: Default::default(),
            presentation: None, background: None })
    }

    fn presenting(&self) -> bool {
        self.presentation.as_ref().is_some_and(|window| !window.is_closed())
    }

    pub(super) fn close(&mut self) {
        if let Some(window) = &self.presentation { window.close() }
        self.background = None;
    }
}

fn background(picture: Option<Arc<Picture>>) -> Option<(Arc<Picture>, Pixels)> {
    let picture = picture.filter(|p| p.allowed())?;
    let image = pixels(picture.rgba());
    Some((picture, image))
}

fn presentation(state: &State, cx: &mut Cx<State>) -> El {
    let (width, height) = cx.window_size();
    let picture = presentation_image(state, width, height)
        .child(el().absolute(0.0, 0.0).size(width, height).window_drag());
    resize_edges(picture).on_escape(|state: &mut State, _: &mut Tx| state.linux.close())
}

fn presentation_image(state: &State, width: f32, height: f32) -> El {
    let ground = el().size(width, height).fill(style::paint(style::GROUND));
    let Some((picture, image)) = &state.linux.background else { return ground };
    if !picture.allowed() { return ground }
    let [w, h] = picture.size().map(|n| n as f32);
    let scale = (width / w).min(height / h);
    let content = el().absolute((width - scale * w) / 2.0, (height - scale * h) / 2.0)
        .size(w, h).origin(0.0, 0.0).scale(scale).clip_x().clip_y()
        .child(el().absolute(0.0, 0.0).size(w, h).pixels_fit(image, SurfaceFit::Fit))
        .child(state.control.layers.view().absolute(0.0, 0.0).size(w, h));
    ground.child(content)
}

impl State {
    pub(super) fn marker(&self, width: f32, height: f32) -> El {
        let panel = col().size(width, height).fill(style::paint(style::GROUND)).center().gap(16.0).window_drag()
            .child(kwin::marker())
            .child(style::label(copy::CHECKING, style::PROSE, style::PAPER))
            .child(style::button("cancel", copy::CANCEL_A11Y, copy::CANCEL, None, style::Weight::Plain)
                .no_window_drag().on_press(|state: &mut State| state.cancel_portal()));
        resize_edges(panel)
    }

    pub(crate) fn redraw_surfaces(&self) {
        self.control.sharing.overlay_handle().update(|_, _| {});
        self.control.actions.bar.redraw_surfaces();
    }

    pub(super) fn cancel_portal(&mut self) {
        if let Some(permit) = self.linux.pending.take() {
            permit.revoke();
            self.pickers.dismiss();
            self.linux.error = Some(copy::CANCELED);
            self.handle.open();
        }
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

    pub(super) fn presentation_button(&self) -> El {
        let label = if self.linux.presenting() { copy::CLOSE } else { copy::OPEN };
        col().gap(8.0)
            .child(style::button("presentation", label, label, None, style::Weight::Raised)
                .on_press(|state: &mut State| {
                    if state.linux.presenting() { return state.linux.close() }
                    if !state.window_session() || state.linux.pending.is_some() { return }
                    state.linux.background = background(state.control.sharing.pictures().borrow().clone());
                    let size = fit((960.0, 540.0), &state.control.sharing.displays());
                    let spec = SharedWindowSpec::new("presentation", copy::WINDOW_TITLE, size, presentation)
                        .options(WindowOptions::default().borderless(true).min_size((160.0, 90.0)))
                        .on_close(|state, _| { state.linux.background = None; });
                    state.linux.presentation = Some(state.handle.open_shared_window(spec));
                }))
            .child(style::label(copy::CALL_SHORT, style::SMALL, style::SECONDARY).wrap())
    }

    pub(super) fn linux_privacy(&self) -> &'static str {
        match self.mode {
            Mode::Screen if kwin::available() => self.mode.privacy(),
            Mode::Region if kwin::available() => copy::REGION_PRIVACY,
            Mode::Screen => copy::SCREEN_UNAVAILABLE,
            Mode::Region => copy::REGION_UNAVAILABLE,
            Mode::Window => copy::PORTAL_PRIVACY,
        }
    }

    pub(super) fn linux_choice(&self) -> El {
        if self.status.area().is_some() && !self.window_session() {
            return col().items_center().gap(12.0)
                .child(style::label(copy::STOP_FIRST, style::PROSE, style::PAPER))
                .child(style::button("stop", copy::STOP_SHARING, copy::STOP_SHARING, None, style::Weight::Control)
                    .on_press(|state: &mut State, tx: &mut Tx| state.stop(tx)));
        }
        if self.mode != Mode::Window {
            if !kwin::available() { return el() }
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
        let Some(permit) = kwin::choose() else {
            self.linux.error = Some(copy::FINISH_SYSTEM_UI);
            return;
        };
        self.linux.close();
        self.retire_line();
        self.linux.error = None;
        self.linux.pending = Some(permit);
        tx.after_presented(|state: &mut State, outcome, _| {
            let Some(permit) = state.linux.pending.clone() else { return };
            if !outcome.is_presented() {
                state.linux.error = Some(copy::LOST);
                state.linux.pending = None;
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
                handle.update(move |state, _| {
                    if state.linux.pending.as_ref().is_some_and(|p| p.same(&permit)) {
                        state.pickers.dismiss();
                        state.linux.pending = None;
                        state.linux.error = result.err().map(portal::Failure::message);
                        state.handle.open();
                    }
                });
            });
        });
    }

    pub(super) fn sync_linux(&mut self, status: &Status, tx: &mut Tx) {
        match status {
            Status::Sharing(shared) if !self.is_shared(shared.source) => {
                self.linux.pending = None;
                self.linux.error = None;
                self.lost = None;
                self.pair(false);
                self.go(Page::Session, tx);
                self.handle.open();
            }
            Status::Idle | Status::Lost(_) if self.status.area().is_some() => {
                self.linux.close();
                self.cancel_portal();
            }
            _ => {}
        }
    }
}
