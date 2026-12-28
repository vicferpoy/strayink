//! Says why the app is closing. Release builds have no console to print it on.

use std::error::Error;
use std::fmt;
use std::io;

use rune::MessageDialog;

use crate::server::PORT;

/// The app can't listen for tablets, which has its own advice.
#[derive(Debug)]
pub struct PortTaken(pub io::Error);

impl fmt::Display for PortTaken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "port {PORT} is not available: {}", self.0)
    }
}

impl Error for PortTaken {}

// AppKit only presents a message on the main thread. A panicking worker cannot rely on the
// event loop still running, so give the dialog a main thread of its own.
#[cfg(all(panic = "abort", target_os = "macos"))]
pub const PANIC_MESSAGE: &str = "STRAYINK_PANIC_MESSAGE";

#[cfg(panic = "abort")]
pub fn panic(info: &std::panic::PanicHookInfo<'_>) {
    let text = info.payload_as_str().unwrap_or("unexpected failure");
    #[cfg(target_os = "macos")]
    if !MessageDialog::is_supported()
        && let Ok(exe) = std::env::current_exe()
        && std::process::Command::new(exe).env(PANIC_MESSAGE, text).status().is_ok()
    {
        return;
    }
    report(&*Box::<dyn Error>::from(text));
}

/// Prints the error and, in release builds, shows it in a message of the system.
pub fn report(error: &(dyn Error + 'static)) {
    if error.is::<PortTaken>() {
        startup(error, "Another program is using the connection it needs. Restart the computer, then open Strayink again.");
    } else {
        show(error, "Strayink had to close", "Open Strayink again. If it keeps happening, restart the computer.");
    }
}

pub fn startup(error: &dyn Error, advice: &str) {
    show(error, "Strayink couldn’t start", advice);
}

fn show(error: &dyn Error, message: &str, advice: &str) {
    #[cfg(target_os = "linux")]
    crate::linux::stop_for_failure();
    eprintln!("{error}");
    // Debug builds have the console, and some run unattended, where a message would wait forever.
    if cfg!(debug_assertions) {
        return;
    }
    let detail = format!("{advice}\n\nDetails: {error}");
    MessageDialog::error(message).title("Strayink").detail(detail).show();
}
