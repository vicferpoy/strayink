//! Draw on top of this computer's screen from a tablet with a stylus.

#![forbid(unsafe_code)]

mod control;
#[cfg(test)]
mod flows;
mod ink;
mod outline;
mod screen;
mod server;
mod sharing;
mod source;

use std::error::Error;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;

use rune::{Cx, El, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, WindowSpec, canvas_live, el};
use tokio::sync::watch;

use control::Control;
use ink::{Ink, Layers};
use screen::Screen;
use server::{Canvas, PORT, Session};
use sharing::Sharing;

fn overlay_view(layers: &Layers, _: &mut Cx<Layers>) -> El {
    let layer = |key, shape| canvas_live(shape).key(key).absolute(0.0, 0.0).w_full().h_full();
    el().w_full().h_full()
        // Under the ink, so that the pen can draw over it.
        .children(layers.outline.map(outline::outline))
        .child(layer("finished", &layers.finished))
        .child(layer("current", &layers.current))
        .child(layer("cursor", &layers.cursor))
}

fn new_token() -> Result<Arc<str>, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>().into())
}

fn main() -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
        .map_err(|error| format!("port {PORT} is not available: {error}"))?;
    let token = new_token()?;
    let host = server::lan_address().unwrap_or(Ipv4Addr::LOCALHOST);
    let url = format!("http://{host}:{PORT}/#{token}");
    println!("Wi-Fi: {url}");
    let usb_url = format!("http://localhost:{PORT}/#{token}");
    let usb_command = format!("adb reverse tcp:{PORT} tcp:{PORT}");
    println!("USB:   {usb_url} (after `{usb_command}`)");

    let server = tokio::runtime::Runtime::new()?;
    let runtime = server.handle().clone();
    // The icon `build.rs` puts in the executable. On macOS there is no bundle to carry one.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(target_os = "macos")]
    rune::set_app_icon(include_bytes!("../assets/logo/icon-dock.png").as_slice())?;
    rune::run_windows(move |displays| {
        // The overlay stays hidden, and the drawing has no size, until something is shared.
        let size = (1920.0, 1080.0);
        let layers = Layers::default();
        let canvas = Canvas::new(Ink::new(size.into(), layers.clone()));
        let tablets = watch::Sender::new(0);

        let mut app = control::app();
        let options = OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            level: OverlayLevel::AboveOverlays,
            exclude_from_capture: screen::HIDE_OVERLAY,
            ..Default::default()
        };
        let spec = OverlaySpec::new("Inkpane overlay", size, overlay_view).options(options);
        let overlay = app.overlay(spec, layers);

        let sharing = Sharing::new(runtime.clone(), canvas.clone(), overlay.clone(), displays.to_vec());
        let screen = Screen::spawn(runtime.clone(), tablets.subscribe(), sharing.status());
        let control = Control {
            url,
            usb_url,
            usb_command,
            canvas: canvas.clone(),
            tablets: tablets.subscribe(),
            runtime: runtime.clone(),
            sharing,
        };
        let app = control::install(app, displays, control);
        runtime.spawn(server::serve(listener, Session { token, canvas, screen, tablets }));
        [WindowSpec::from_app("control", app)]
    });
    Ok(())
}
