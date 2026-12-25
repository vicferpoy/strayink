//! A window nobody sees that holds the keyboard while the line of snapshots is out. The bar itself
//! never takes it, so that a click on the bar leaves the keys with the app below. Losing them here,
//! and not to the bar, means the person went elsewhere, which takes the line back.

use rune::{App, El, KeyEvent, KeyPolicy, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Tx, el};

use super::{Handle, Window};
use crate::screen;

pub struct Keys {
    bar: Handle,
}

pub fn install<S>(app: &mut App<S>, bar: Handle) -> OverlayHandle<Keys> {
    let options = OverlayOptions {
        placement: Some(at([0.0, 0.0])),
        level: OverlayLevel::AboveOverlays,
        input: OverlayInput::None,
        keys: KeyPolicy::OnDemand,
        exclude_from_capture: screen::HIDE_OVERLAY,
        ..Default::default()
    };
    let spec = OverlaySpec::new("Strayink snapshots", (1.0, 1.0), view)
        .options(options)
        .on_key(|keys: &mut Keys, event: &KeyEvent, tx: &mut Tx| {
            let (event, repeat) = (event.clone(), tx.key_repeat());
            keys.bar.update(move |bar, tx| bar.key(&event, repeat, tx));
            true
        });
    app.overlay(spec, Keys { bar })
}

/// Where it sits: a single point in the corner of the screen the bar is on.
pub fn at([x, y]: [f32; 2]) -> OverlayPlacement {
    OverlayPlacement::Rect { x, y, width: 1.0, height: 1.0 }
}

fn view(_: &Keys, _: &mut rune::Cx<Keys>) -> El {
    el().w_full().h_full().on_window_focus(|keys: &mut Keys, focused, _: &mut Tx| {
        keys.bar.update(move |bar, tx| bar.focus(Window::Line, focused, tx));
    })
}
