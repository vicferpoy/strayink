//! Everything the person at the computer can do, each thing once. The control window, the bar and
//! the icon next to the clock only call these.

use std::time::Duration;

use rune::AppHandle;

use crate::control::State;
use crate::server::Canvas;
use crate::sharing::{BarMode, Sharing};
use crate::bar;

/// How long the app has to quit by itself before the process is ended.
const QUIT_GRACE: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Shows or hides the drawing on this computer.
    ToggleInk,
    ToggleOutline,
    ClearInk,
    StopSharing,
    /// Opens the window to share something else.
    ChangeSource,
    /// Opens or closes the snapshots.
    Snapshots,
    /// Shows the code to connect a device with.
    Connect,
    ShowBar,
    HideBar,
    /// Leaves nothing in sight but the icon next to the clock.
    Minimize,
    /// Brings the window back with the tray's activation token, if it supplied one.
    Open(Option<String>),
    Quit,
}

#[derive(Clone)]
pub struct Actions {
    pub canvas: Canvas,
    pub sharing: Sharing,
    pub window: AppHandle<State>,
    pub bar: bar::Handle,
}

impl Actions {
    pub fn run(&self, action: Action) {
        match action {
            Action::ToggleInk => {
                let visible = *self.canvas.visibility().borrow();
                self.canvas.set_visible(!visible);
            }
            Action::ToggleOutline => self.sharing.set_outline(!self.sharing.outline()),
            Action::ClearInk => self.canvas.clear(),
            Action::StopSharing => self.sharing.stop(),
            Action::ChangeSource => self.window.update(|state, tx| {
                state.change(tx);
                state.show(None);
            }),
            Action::Snapshots => self.bar.toggle_snapshots(),
            Action::Connect => {
                self.canvas.clear_lost();
                self.window.update(|state, tx| {
                    state.connect(tx);
                    state.show(None);
                });
            }
            Action::ShowBar => self.sharing.set_bar(BarMode::Shown),
            Action::HideBar => self.sharing.set_bar(BarMode::Hidden),
            Action::Minimize => self.window.update(|state, tx| state.minimize(tx)),
            Action::Open(token) => self.window.update(move |state, _| state.show(token)),
            Action::Quit => {
                // Tell tablets before quitting, so even a forced exit leaves them knowing why.
                self.canvas.quit();
                // Quitting always ends the process, whatever a window or a thread is doing.
                std::thread::spawn(|| {
                    std::thread::sleep(QUIT_GRACE);
                    std::process::exit(0);
                });
                self.window.quit();
            }
        }
    }
}
