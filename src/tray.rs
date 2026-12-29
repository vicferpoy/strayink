//! The icon next to the clock (the menu bar on macOS) and its menu, which is how the app is
//! reached while it has no window.

use rune::tray::taskbar_dark;
use rune::{Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};
use rune_svg::{SvgOptions, render_svg_rgba};

use crate::actions::{Action, Actions};
use crate::sharing::BarMode;
use crate::{INSTANCE, NAME};

/// The sizes Windows asks for at the usual scales, and the two of the macOS menu bar. Up to 24 px
/// the logo has a compact drawing.
const SIZES: &[u32] = if cfg!(target_os = "macos") { &[22, 44] } else { &[16, 20, 24, 32, 40, 48] };
const COMPACT: &[u8] = include_bytes!("../assets/logo/mark-small.svg");
const COMPACT_ON_DARK: &[u8] = include_bytes!("../assets/logo/mark-small-on-dark.svg");
const MARK: &[u8] = include_bytes!("../assets/logo/mark.svg");
const MARK_ON_DARK: &[u8] = include_bytes!("../assets/logo/mark-on-dark.svg");

/// Adds the icon. Its menu starts empty: set it with [`menu`].
pub fn new(actions: Actions) -> Result<Tray, TrayError> {
    let spec = TraySpec::new(INSTANCE, NAME, icon())
        .tooltip(NAME)
        // Elsewhere a click brings back what was hidden, and the menu is on the other button.
        .menu_on_primary_click(cfg!(target_os = "macos"));
    Tray::new(spec, move |event| match event {
        TrayEvent::Menu(id) => {
            if let Some((action, _)) = ITEMS.iter().find(|(_, key)| *key == id) {
                actions.run(action.clone());
            }
        }
        TrayEvent::Activate { token } => actions.run(Action::Open(token)),
        // The taskbar changed between light and dark.
        TrayEvent::ThemeChanged(_) => actions.window.update(|state, _| state.repaint_tray()),
        _ => {}
    })
}

static ITEMS: [(Action, &str); 6] = [
    (Action::Open(None), "open"),
    (Action::ShowBar, "show-bar"),
    (Action::HideBar, "hide-bar"),
    (Action::ChangeSource, "change"),
    (Action::StopSharing, "stop"),
    (Action::Quit, "quit"),
];

/// The menu, which has more to offer while something is shared: `bar` says how its bar is then.
pub fn menu(bar: Option<BarMode>, controls: bool) -> Vec<TrayItem> {
    let item = |action: Action, label: String| {
        let (_, id) = ITEMS.iter().find(|(other, _)| *other == action).expect("every entry is listed");
        TrayItem::Action { id: (*id).to_owned(), label, enabled: true }
    };
    let mut menu = vec![item(Action::Open(None), format!("Open {NAME}"))];
    if let Some(bar) = bar {
        if controls {
            menu.push(match bar {
                BarMode::Shown => item(Action::HideBar, "Hide bar".to_owned()),
                BarMode::Waiting | BarMode::Hidden => item(Action::ShowBar, "Show bar".to_owned()),
            });
        }
        menu.extend([
            item(Action::ChangeSource, "Change what you share".to_owned()),
            item(Action::StopSharing, "Stop sharing".to_owned()),
        ]);
    }
    menu.extend([TrayItem::Separator, item(Action::Quit, format!("Quit {NAME}"))]);
    menu
}

/// The mark in the colors that read on this taskbar. The menu bar of macOS colors it itself.
pub fn icon() -> TrayIcon {
    let light = taskbar_dark() == Some(false);
    let render = |size: u32| {
        let drawing = match (size <= 24, light) {
            (true, true) => COMPACT,
            (true, false) => COMPACT_ON_DARK,
            (false, true) => MARK,
            (false, false) => MARK_ON_DARK,
        };
        let (width, height, _, pixels) =
            render_svg_rgba(drawing, size, &SvgOptions::default()).expect("the logo's drawings are valid");
        // The drawings aren't square and a tray icon is: center it.
        let mut square = vec![0; (size * size * 4) as usize];
        for (row, line) in pixels.chunks_exact((width * 4) as usize).enumerate() {
            let at = (((size - height) / 2 + row as u32) * size + (size - width) / 2) as usize * 4;
            square[at..at + line.len()].copy_from_slice(line);
        }
        (size, size, square)
    };
    let (width, height, pixels) = render(SIZES[0]);
    let icon = SIZES[1..].iter().fold(TrayIcon::rgba(width, height, pixels), |icon, &size| {
        let (width, height, pixels) = render(size);
        icon.with_rgba(width, height, pixels)
    });
    icon.template(cfg!(target_os = "macos"))
}
