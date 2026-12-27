//! Draw on top of this computer's screen from a tablet with a stylus.

// No console next to the app's window. Debug builds and tests keep theirs.
#![cfg_attr(not(any(debug_assertions, test)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod actions;
mod bar;
mod control;
mod failure;
#[cfg(test)]
mod flows;
mod icons;
mod ink;
mod outline;
mod paint;
mod screen;
mod server;
mod sharing;
mod snapshots;
mod source;
mod spring;
mod tray;

use std::error::Error;
use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rune::{ClipboardContent, Cx, El, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, WindowSpec};
use tokio::sync::{oneshot, watch};

use actions::Actions;
use control::Control;
use failure::PortTaken;
use ink::Ink;
use paint::Layers;
use screen::Screen;
use server::{Canvas, PORT, Session};
use sharing::Sharing;
use snapshots::Snapshots;

/// The app's name.
pub const NAME: &str = "Strayink";
/// Names the one running copy to the system.
pub const INSTANCE: &str = "app.strayink";

fn overlay_view(layers: &Layers, _: &mut Cx<Layers>) -> El {
    layers.view()
}

fn new_token() -> Result<Arc<str>, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>().into())
}

fn main() -> ExitCode {
    // In release builds even a panic on a worker ends the process.
    #[cfg(panic = "abort")]
    {
        #[cfg(target_os = "macos")]
        if let Ok(message) = std::env::var(failure::PANIC_MESSAGE) {
            failure::report(&*Box::<dyn Error>::from(message));
            return ExitCode::FAILURE;
        }
        std::panic::set_hook(Box::new(failure::panic));
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            failure::report(&*error);
            ExitCode::FAILURE
        }
    }
}

/// One thread drives the sockets and timers even while Rune or a simulated tablet is blocking.
struct Background {
    handle: tokio::runtime::Handle,
    stop: oneshot::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Background {
    fn start() -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread().max_blocking_threads(4).enable_all().build()?;
        let handle = runtime.handle().clone();
        let (stop, stopped) = oneshot::channel();
        let thread = std::thread::Builder::new().name("server".into()).spawn(move || {
            // Dropping the sender also stops the server, including at the end of a test.
            runtime.block_on(stopped).ok();
            runtime.shutdown_background();
        })?;
        Ok(Self { handle, stop, thread })
    }

    fn shutdown(self) {
        self.stop.send(()).ok();
        self.thread.join().ok();
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    // A second launch brings the window of the first one back.
    if !rune::single_instance(INSTANCE) {
        return Ok(());
    }
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT)).map_err(PortTaken)?;
    let token = new_token()?;
    let host = server::lan_address().unwrap_or(Ipv4Addr::LOCALHOST);
    let url = format!("http://{host}:{PORT}/#{token}");
    let usb_url = format!("http://localhost:{PORT}/#{token}");
    let usb_command = format!("adb reverse tcp:{PORT} tcp:{PORT}");

    let server = Background::start()?;
    let runtime = server.handle.clone();
    // The icon `build.rs` puts in the executable. On macOS there is no bundle to carry one.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(target_os = "macos")]
    rune::set_app_icon(include_bytes!("../assets/logo/icon-dock.png").as_slice())?;
    let layers = Layers::default();
    let canvas = Canvas::new(Ink::new(layers.clone()));
    let tablets = watch::Sender::new(0);
    let (quitting, mut connected) = (canvas.clone(), tablets.subscribe());
    let stopped = Arc::new(OnceLock::new());
    let failed = stopped.clone();
    // `run_windows` would print why it can't start and exit.
    let ended = rune::try_run_windows_with(Default::default(), move |displays| {
        // The overlay stays hidden until something is shared, and takes its size then.
        let size = (1920.0, 1080.0);
        let snapshots = Snapshots::default();

        let mut app = control::app();
        let options = OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            // Under the snapshots, which have the level above.
            level: OverlayLevel::AboveStatus,
            exclude_from_capture: screen::HIDE_OVERLAY,
            ..Default::default()
        };
        let spec = OverlaySpec::new("Strayink overlay", size, overlay_view).options(options);
        let overlay = app.overlay(spec, layers.clone());
        layers.on_rebuild({
            let overlay = overlay.clone();
            move || overlay.update(|_, _| {})
        });

        let sharing = Sharing::new(runtime.clone(), canvas.clone(), overlay.clone(), displays.to_vec());
        let stalled = canvas.stalled().clone();
        let screen = Screen::spawn(runtime.clone(), tablets.subscribe(), sharing.status(), stalled);
        let window = app.handle();
        let actions = Actions { canvas: canvas.clone(), sharing: sharing.clone(), window, bar: bar::Handle::default() };
        bar::install(&mut app, &runtime, actions.clone(), tablets.subscribe(), snapshots.clone());
        let control = Control {
            url,
            usb_url,
            usb_command,
            canvas: canvas.clone(),
            tablets: tablets.subscribe(),
            runtime: runtime.clone(),
            sharing,
            snapshots: snapshots.clone(),
            actions,
        };
        let app = control::install(app, control);
        let window = app.handle();
        let copy: server::CopyImage = Arc::new(move |image, done| {
            window.update(move |_, tx| {
                // A stalled window may wake after the tablet's request has timed out.
                if done.is_closed() {
                    return;
                }
                let content = ClipboardContent::new("").with_image(image);
                tx.copy_rich_then(content, move |_: &mut control::State, result, _| {
                    done.send(result.is_ok()).ok();
                });
            });
        });
        let session = Session { token, canvas, screen, snapshots, tablets, copy };
        let serving = runtime.spawn(server::serve(listener, session));
        // Without the server, the window offers a code that leads nowhere: better to close and say so.
        let window = app.handle();
        runtime.spawn(async move {
            let why = match serving.await {
                Ok(Ok(())) => "it just ended".to_owned(),
                Ok(Err(error)) => error.to_string(),
                Err(error) => error.to_string(),
            };
            stopped.set(format!("the server stopped: {why}")).ok();
            window.quit();
        });
        [WindowSpec::from_app("control", app)]
    });
    // Read before the runtime goes, which ends the server too.
    let failure = failed.get().cloned();
    // Tablets are told that the app was closed, or they would wait for it to come back.
    quitting.quit();
    server.handle.block_on(async {
        tokio::time::timeout(Duration::from_secs(1), connected.wait_for(|count| *count == 0)).await.is_ok()
    });
    server.shutdown();
    ended?;
    match failure {
        Some(why) => Err(why.into()),
        None => Ok(()),
    }
}
