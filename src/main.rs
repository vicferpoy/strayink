//! Draw on top of this computer's screen from a tablet with a stylus.

#![forbid(unsafe_code)]

mod actions;
mod bar;
mod control;
#[cfg(test)]
mod flows;
mod ink;
mod outline;
mod paint;
mod screen;
mod server;
mod sharing;
mod snapshots;
mod source;
mod tray;

use std::error::Error;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;

use rune::{Cx, El, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, WindowSpec};
use tokio::sync::watch;

use actions::Actions;
use control::Control;
use ink::Ink;
use paint::Layers;
use screen::Screen;
use server::{Canvas, PORT, Session};
use sharing::Sharing;
use snapshots::{LineOverlay, Snapshots};

/// The app's name, which is about to change.
pub const NAME: &str = "Inkpane";
/// Names the one running copy to the system.
pub const INSTANCE: &str = "app.inkpane";

fn overlay_view(layers: &Layers, _: &mut Cx<Layers>) -> El {
    layers.view()
}

fn new_token() -> Result<Arc<str>, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>().into())
}

fn main() -> Result<(), Box<dyn Error>> {
    // A second launch brings the window of the first one back.
    if !rune::single_instance(INSTANCE) {
        return Ok(());
    }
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
        // The overlay stays hidden until something is shared, and takes its size then.
        let size = (1920.0, 1080.0);
        let layers = Layers::default();
        let canvas = Canvas::new(Ink::new(layers.clone()));
        let tablets = watch::Sender::new(0);
        let snapshots = Snapshots::default();

        let mut app = control::app();
        let options = OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            // Under the snapshots, which have the level above.
            level: OverlayLevel::AboveStatus,
            exclude_from_capture: screen::HIDE_OVERLAY,
            ..Default::default()
        };
        let spec = OverlaySpec::new("Inkpane overlay", size, overlay_view).options(options);
        let overlay = app.overlay(spec, layers.clone());
        layers.on_rebuild({
            let overlay = overlay.clone();
            move || overlay.update(|_, _| {})
        });

        let sharing = Sharing::new(runtime.clone(), canvas.clone(), overlay.clone(), displays.to_vec());
        let screen = Screen::spawn(runtime.clone(), tablets.subscribe(), sharing.status());
        let line = LineOverlay::new(&mut app, displays, runtime.clone(), snapshots.clone());
        let window = app.handle();
        let actions = Actions { canvas: canvas.clone(), sharing: sharing.clone(), window, line: line.clone() };
        bar::install(&mut app, &runtime, actions.clone(), tablets.subscribe(), snapshots.clone());
        let control = Control {
            url,
            usb_url,
            usb_command,
            canvas: canvas.clone(),
            tablets: tablets.subscribe(),
            runtime: runtime.clone(),
            sharing,
            line,
            actions,
        };
        let app = control::install(app, control);
        runtime.spawn(server::serve(listener, Session { token, canvas, screen, snapshots, tablets }));
        [WindowSpec::from_app("control", app)]
    });
    // Threads may still be waiting on the runtime, and quitting doesn't wait for them.
    server.shutdown_background();
    Ok(())
}
