//! Says why the app is closing. Release builds have no console to print it on.

use std::any::Any;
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

/// What a panic was raised with, as an error.
pub fn from_panic(panic: Box<dyn Any + Send>) -> Box<dyn Error> {
    let text = panic.downcast_ref::<&str>().copied().or_else(|| panic.downcast_ref::<String>().map(String::as_str));
    text.unwrap_or("unexpected failure").into()
}

/// Prints the error and, in release builds, shows it in a message of the system.
pub fn report(error: &(dyn Error + 'static)) {
    eprintln!("{error}");
    // Debug builds have the console, and some run unattended, where a message would wait forever.
    if cfg!(debug_assertions) {
        return;
    }
    let (message, advice) = if error.is::<PortTaken>() {
        (
            "Strayink couldn’t start",
            "It may be open already: look for it on the taskbar. If it isn’t, another program is using \
             the connection it needs: restart the computer, then open Strayink again.",
        )
    } else {
        ("Strayink had to close", "Restart the computer, then open Strayink again.")
    };
    let detail = format!("{advice}\n\nDetails: {error}");
    MessageDialog::error(message).title("Strayink").detail(detail).show();
}
