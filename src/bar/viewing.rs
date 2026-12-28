//! The photo viewer over the display the bar is on: opening it from a print, what is done in it, and
//! bringing the picture back. Its window covers the display and is above the bar, so that the handoff
//! between a print and its picture is two windows drawing the same thing in the same place: the
//! viewer draws over the print, the bar takes its paper away, and only then does the picture move.

use rune::{
    App, Cx, El, KeyEvent, KeyPolicy, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement,
    OverlaySpec, Tx,
};

use super::{Bar, Handle};
use crate::screen;
use crate::snapshots::Embeds;
use crate::snapshots::viewer::{self, Event, Scene, Viewer};

pub fn install<S>(app: &mut App<S>, bar: Handle, runtime: tokio::runtime::Handle) -> OverlayHandle<Viewer> {
    let options = OverlayOptions {
        placement: Some(over([1280.0, 720.0])),
        level: OverlayLevel::AboveOverlays,
        input: OverlayInput::None,
        keys: KeyPolicy::OnDemand,
        exclude_from_capture: screen::HIDE_OVERLAY,
        ..Default::default()
    };
    let mut spec = OverlaySpec::new("Strayink viewer", (1280.0, 720.0), view)
        .options(options)
        .on_key(|viewer: &mut Viewer, event: &KeyEvent, tx: &mut Tx| viewer.key::<Viewer>(event, tx));
    spec.poll = Some(Viewer::tick);
    let tell = move |event| bar.update(move |bar, tx| bar.heard(event, tx));
    let overlay = app.overlay(spec, Viewer::new(runtime, tell));
    overlay.set_suspend_during_file_dialog(true);
    overlay
}

/// The viewer over all of its window, which is over once another window has the focus.
fn view(viewer: &Viewer, cx: &mut Cx<Viewer>) -> El {
    #[cfg(target_os = "linux")]
    if crate::linux::kwin::checking() { return crate::linux::kwin::marker() }
    let (width, height) = cx.window_size();
    let root = viewer::view(viewer, [width, height], cx);
    #[cfg(target_os = "linux")]
    if super::dragging() { return root.inert().opacity(0.0) }
    root.on_window_focus(|viewer: &mut Viewer, focused, _: &mut Tx| {
        if !focused {
            viewer.left();
        }
    })
}

/// The whole of a display of `size` points.
pub fn over([width, height]: [f32; 2]) -> OverlayPlacement {
    OverlayPlacement::Rect { x: 0.0, y: 0.0, width, height }
}

impl Bar {
    /// What the viewer shows, placed on its display: the bar's window starts `inset` from the
    /// display's corner, and the line under the bar's tools.
    fn scene(&self) -> Option<Scene> {
        let mut scene = self.line.scene()?;
        let place = self.place();
        let line = [self.inset[0] + place.x, self.inset[1] + place.y + place.height];
        for point in [&mut scene.origin.center, &mut scene.origin.peg] {
            *point = [point[0] + line[0], point[1] + line[1]];
        }
        Some(scene)
    }

    /// Opens a snapshot, over its print.
    pub(super) fn open_viewer(&mut self, id: u64, keys: bool, tx: &mut Tx) {
        let Some(overlay) = self.viewer.clone() else { return };
        if !self.motion.line() || self.line.viewing().is_some() {
            return;
        }
        self.line.view_picture(id);
        let Some(scene) = self.scene() else { return };
        self.sent = self.line.stamp();
        self.openings += 1;
        let number = self.openings;
        overlay.update(move |viewer, _| viewer.show(scene, keys));
        overlay.set_input(OverlayInput::Regions);
        overlay.show();
        overlay.request_keys();
        let bar = self.handle.clone();
        overlay.after_presented(move |_, outcome, _| {
            let shown = outcome.is_presented();
            bar.update(move |bar, tx| match shown {
                true => bar.hand_over(number, tx),
                false => bar.drop_viewer(),
            });
        });
        self.moved(tx);
    }

    /// The viewer draws over the print now: its paper can go, and then the picture can.
    fn hand_over(&mut self, number: u64, tx: &mut Tx) {
        if number != self.openings || self.line.viewing().is_none() {
            return;
        }
        self.line.away = self.line.viewing();
        self.stale = true;
        self.animate(tx);
        let (Some(bar), Some(viewer)) = (self.handle.overlay.get(), self.viewer.clone()) else { return };
        bar.after_presented(move |_, _, _| viewer.update(|viewer, tx| viewer.start(tx)));
    }

    /// What was done in the viewer.
    fn heard(&mut self, event: Event, tx: &mut Tx) {
        let Some(overlay) = self.viewer.clone() else { return };
        let mut deleted = None;
        match event {
            Event::Close { keys } => {
                self.line.close_viewer(keys);
                if let Some(scene) = self.scene() {
                    overlay.update(move |viewer, tx| viewer.close(scene.origin, tx));
                }
            }
            Event::Landed => self.land(),
            // The drag is the system's from here, and there is no way back to the print to show.
            Event::Dragged => self.drop_viewer(),
            Event::Left => {
                self.drop_viewer();
                self.handle.take_back();
            }
            event => {
                deleted = self.line.heard(&event, tx);
                if matches!(event, Event::Delete) && self.line.viewing().is_none() {
                    overlay.update(|viewer, tx| viewer.dismiss(tx));
                }
            }
        }
        self.sync_viewer(deleted);
        self.stale = true;
        tx.animated();
        self.moved(tx);
    }

    /// Sends the viewer what changed. `deleted` is where the snapshot it shows was.
    pub(super) fn sync_viewer(&mut self, deleted: Option<usize>) {
        let stamp = self.line.stamp();
        if stamp == self.sent {
            return;
        }
        self.sent = stamp;
        if let (Some(overlay), Some(scene)) = (&self.viewer, self.scene()) {
            overlay.update(move |viewer, tx| viewer.update(scene, deleted, tx));
        }
    }

    /// The picture is back: the print shows its paper again, and once it is on screen the viewer
    /// goes.
    fn land(&mut self) {
        #[cfg(target_os = "linux")]
        if super::dragging() { return }
        self.line.landed();
        self.motion.wake();
        let Some(viewer) = self.viewer.clone() else { return };
        let number = self.openings;
        let done = move |bar: &mut Bar| {
            // Unless it was opened again meanwhile.
            if number == bar.openings {
                #[cfg(target_os = "linux")]
                if super::dragging() { return }
                put_away(&viewer);
                bar.line.free_full();
            }
        };
        match self.handle.overlay.get() {
            Some(bar) => bar.after_presented(move |bar, _, _| done(bar)),
            None => done(self),
        }
    }

    /// Takes the viewer away at once, with no way back to the print.
    pub(super) fn drop_viewer(&mut self) {
        #[cfg(target_os = "linux")]
        if super::dragging() { return }
        if self.line.viewing().is_none() {
            return;
        }
        self.line.landed();
        self.openings += 1;
        self.stale = true;
        if let Some(viewer) = &self.viewer {
            put_away(viewer);
        }
        self.line.free_full();
    }
}

/// Gives the keys back to what had them and takes the viewer off the screen.
pub(super) fn put_away(viewer: &OverlayHandle<Viewer>) {
    viewer.update(|viewer, _| viewer.clear());
    viewer.set_input(OverlayInput::None);
    viewer.release_keys();
    viewer.hide();
}
