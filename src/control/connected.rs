//! The third screen: what is shared and how, while tablets draw on it.

use rune::{Color, El, col, el, icon, row, spacer, text};
use rune_kit_core::{ControlSize, Switch};

use super::style::{self, FAINT, MUTED, TEXT, WARNING, Weight};
use super::{Mode, State};
use crate::sharing::{Shared, Status};
use crate::source::Source;

const SIDE_WIDTH: f32 = 300.0;

pub fn view(state: &State) -> El {
    let title = match state.connected {
        1 => "Your tablet is connected".to_owned(),
        count => format!("{count} tablets are connected"),
    };
    col()
        .grow(1.0)
        .min_h(0.0)
        .px(4.0)
        .gap(20.0)
        .child(match state.hidden {
            true => style::titled(&title, hidden_notice()),
            false => style::heading(&title, "Draw with the pen: it shows up on this screen right away."),
        })
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .gap(20.0)
                .items_stretch()
                .children(shared_panel(state))
                .child(side(state)),
        )
}

/// Says that nobody at this computer sees the drawing. The tablet decides, so there is no button.
pub fn hidden_notice() -> El {
    row()
        .key("hidden")
        .gap(8.0)
        .items_center()
        .role("status")
        .child(style::dot(WARNING))
        .child(text("The drawing is hidden on this computer.").font(style::BODY).color(Color::srgb(WARNING)))
}

/// What kind of source it is and its size in pixels.
pub fn summary(shared: &Shared) -> String {
    let rect = shared.area.rect;
    let size = format!("{} × {}", rect.width, rect.height);
    match shared.source {
        Source::Display(_) => format!("Whole display · {size}"),
        // The size first: a long title is cut at its end.
        Source::Window(_) => format!("{size} · {}", shared.detail),
        Source::Region(..) => format!("Region · {size}"),
    }
}

/// The button that goes back to choosing, on the mode of what is shared.
pub fn change() -> El {
    style::button("change", "Change", None, Weight::Secondary).on_press(|state: &mut State| {
        let mode = match &state.status {
            Status::Sharing(shared) => match shared.source {
                Source::Display(_) => Mode::Display,
                Source::Window(_) => Mode::Window,
                Source::Region(..) => Mode::Region,
            },
            _ => state.mode,
        };
        state.choose(mode);
    })
}

fn shared_panel(state: &State) -> Option<El> {
    let Status::Sharing(shared) = &state.status else { return None };
    let symbol = match shared.source {
        Source::Display(_) => &style::DISPLAY,
        Source::Window(_) => &style::WINDOW,
        Source::Region(..) => &style::REGION,
    };
    // The window is cut out of its display, so whatever covers it is shared too.
    let caveat = matches!(shared.source, Source::Window(_)).then(|| {
        text("Anything on top of this window is shared too.")
            .font(style::SMALL)
            .color(Color::srgb(FAINT))
            .px(6.0)
    });
    Some(
        style::panel()
            .key("shared")
            .grow(1.0)
            .w(0.0)
            .padding(10.0)
            .gap(12.0)
            .child(
                el().grow(1.0)
                    .min_h(0.0)
                    .child(style::thumbnail(state.preview.as_ref(), symbol, 0.0).grow(1.0).h_full()),
            )
            .child(
                row()
                    .px(6.0)
                    .gap(12.0)
                    .items_center()
                    .child(icon(symbol, 20.0).color(Color::srgb(MUTED)))
                    .child(
                        col()
                            .grow(1.0)
                            .w(0.0)
                            .gap(2.0)
                            .child(text(shared.title.as_str()).font(style::HEADING).color(Color::srgb(TEXT)).truncate())
                            .child(text(summary(shared)).font(style::SMALL).color(Color::srgb(MUTED)).truncate()),
                    )
                    .child(change()),
            )
            .children(caveat),
    )
}

/// Switches and actions. New ones go in the list of switches or under it.
fn side(state: &State) -> El {
    let switches = style::panel().px(16.0).py(4.0).child(option(
        state,
        "outline",
        "Outline on screen",
        "Frames what is being shared.",
        state.control.sharing.outline(),
        |state| {
            let sharing = &state.control.sharing;
            sharing.set_outline(!sharing.outline());
        },
    ));
    col()
        .w(SIDE_WIDTH)
        .gap(12.0)
        .child(switches)
        .child(spacer())
        .child(
            style::button("clear", "Clear drawing", Some(&style::ERASER), Weight::Secondary)
                .on_press(|state: &mut State| state.control.canvas.clear()),
        )
        .child(
            style::button("another", "Connect another tablet", Some(&style::TABLET), Weight::Quiet)
                .on_press(|state: &mut State| state.show_code = true),
        )
}

/// A setting that is on or off.
fn option(
    state: &State,
    key: &'static str,
    title: &str,
    detail: &str,
    on: bool,
    toggle: fn(&mut State),
) -> El {
    let switch = Switch::new(on)
        .key(key)
        .label(title)
        .hide_label()
        .control_size(ControlSize::Large)
        .flat()
        .on_toggle(toggle)
        .build(&state.kit);
    row()
        .py(12.0)
        .gap(12.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(2.0)
                .child(text(title).font(style::LABEL).color(Color::srgb(TEXT)).a11y_hidden())
                .child(text(detail).font(style::SMALL).color(Color::srgb(MUTED)).wrap()),
        )
        .child(switch)
}
