//! The first screen: what to share.

use rune::{Color, El, Shape, ScrollSpec, Tx, canvas, col, el, icon, row, spacer, text};
use rune_kit_core::SegmentedControl;

use super::style::{self, FAINT, MUTED, ON_STRONG, STRONG, TEXT, WARNING, Weight};
use super::{Card, Mode, Page, State};
use crate::sharing::Status;

const MODES: [Mode; 3] = [Mode::Display, Mode::Window, Mode::Region];
/// Cards are at least this wide.
const CARD_WIDTH: f32 = 270.0;

pub fn view(state: &State, width: f32) -> El {
    let selected = MODES.iter().position(|mode| *mode == state.mode);
    let control = SegmentedControl::new(&["Display", "Window", "Region"], selected)
        .key("mode")
        .label("What to share")
        .icon(0, &style::DISPLAY)
        .icon(1, &style::WINDOW)
        .icon(2, &style::REGION)
        .icon_size(16.0)
        .segment_size(112.0, 34.0)
        .on_pick(|state: &mut State, index, _: &mut Tx| state.choose(MODES[index]));
    let strong = (0..MODES.len()).fold(control, |control, index| {
        control
            .segment_active_fill(index, Color::srgb(STRONG))
            .segment_active_ink(index, Color::srgb(ON_STRONG))
    });
    let modes = strong.build(&state.kit);

    let refresh = (state.mode != Mode::Region).then(|| {
        style::button("refresh", "Refresh", Some(&style::REFRESH), Weight::Quiet)
            .on_press(|state: &mut State| state.list())
    });
    let columns = ((width - 64.0) / CARD_WIDTH).floor().clamp(2.0, 4.0);
    let content = match state.mode {
        Mode::Display => {
            // Two or three large cards, whatever the width.
            let count = state.displays.as_ref().map_or(2, Vec::len).clamp(2, 3);
            grid(state, state.displays.as_deref(), count as f32, 660.0 / count as f32 - 60.0, &style::DISPLAY)
        }
        Mode::Window => grid(state, state.windows.as_deref(), columns, 140.0, &style::WINDOW),
        Mode::Region => col().key("region").grow(1.0).padding(4.0).child(region()),
    };

    col()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(
            col()
                .key("intro")
                .px(4.0)
                .gap(18.0)
                .child(style::heading(
                    "What do you want to share?",
                    "Your tablet sees only this, and what you draw on it shows up in the same place.",
                ))
                .children(state.lost.as_deref().map(lost))
                // As tall with the button as without it, so that nothing moves between modes.
                .child(row().h(38.0).gap(12.0).items_center().child(modes).child(spacer()).children(refresh)),
        )
        .child(content)
        .children(footer(state).map(|footer| footer.key("footer").px(4.0)))
}

/// Says that what was shared is gone.
fn lost(title: &str) -> El {
    row()
        .key("lost")
        .gap(10.0)
        .px(14.0)
        .py(10.0)
        .items_center()
        .radius(10.0)
        .fill(Color::srgb(WARNING).alpha(0.10))
        .border(1.0, Color::srgb(WARNING).alpha(0.28))
        .role("alert")
        .child(icon(&style::ALERT, 16.0).color(Color::srgb(WARNING)))
        .child(
            text(format!("{title} is gone or minimized, so sharing stopped. Choose what to share."))
                .font(style::BODY)
                .color(Color::srgb(TEXT))
                .grow(1.0)
                .w(0.0)
                // A long title must not cut off what happened.
                .wrap(),
        )
}

fn grid(state: &State, cards: Option<&[Card]>, columns: f32, height: f32, symbol: &'static rune::Icon) -> El {
    let columns = columns as usize;
    let rows: Vec<El> = match cards {
        // Empty cards hold the place while the thumbnails are captured.
        None => vec![row_of(columns, (0..columns).map(|index| placeholder(index, height)))],
        Some([]) => {
            let empty = match state.mode {
                Mode::Display => empty("No displays to share", "Connect one, then refresh the list."),
                _ => empty("No windows to share", "Open one, then refresh the list."),
            };
            return col().key("empty").grow(1.0).padding(4.0).child(empty);
        }
        Some(cards) => cards
            .chunks(columns)
            .enumerate()
            .map(|(index, chunk)| {
                let first = index * columns;
                let chunk = chunk.iter().enumerate();
                let cards = chunk.map(|(at, card)| source_card(state, first + at, card, height, symbol));
                row_of(columns, cards).key(format!("row-{index}"))
            })
            .collect(),
    };
    col()
        .key("sources")
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("scroll")
                .grow(1.0)
                .min_h(0.0)
                // Room for the focus ring and the border of the selected card.
                .padding(4.0)
                .gap(14.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(20.0)
                .children(rows),
        )
}

/// Cards of the same width, leaving the rest of a short row empty.
fn row_of(columns: usize, cards: impl ExactSizeIterator<Item = El>) -> El {
    let missing = columns - cards.len();
    let empty = (0..missing).map(|_| el().grow(1.0).w(0.0));
    row().gap(14.0).items_stretch().children(cards).children(empty)
}

fn source_card(state: &State, index: usize, card: &Card, height: f32, symbol: &'static rune::Icon) -> El {
    let shared = state.is_shared(card.source);
    let border = if shared { Color::srgb(STRONG) } else { style::wash(0.07) };
    let (source, title, detail) = (card.source, card.title.clone(), card.detail.clone());
    let preview = card.thumbnail.clone();
    let badge = shared.then(|| {
        row()
            .gap(4.0)
            .px(7.0)
            .h(20.0)
            .items_center()
            .radius(10.0)
            .fill(Color::srgb(STRONG).alpha(0.18))
            .child(icon(&style::CHECK, 12.0).color(Color::srgb(STRONG)))
            .child(text("Sharing").font(style::SMALL).color(Color::srgb(STRONG)))
    });
    let base = style::panel()
        .grow(1.0)
        .w(0.0)
        .padding(8.0)
        .gap(10.0)
        .border(if shared { 2.0 } else { 1.0 }, border);
    style::pressable(base, format!("source-{index}"), format!("{}, {}", card.title, card.detail))
        .child(style::thumbnail(card.thumbnail.as_ref(), symbol, height))
        .child(
            row()
                .px(6.0)
                .pb(4.0)
                .gap(10.0)
                .items_center()
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(2.0)
                        .child(text(card.title.as_str()).font(style::LABEL).color(Color::srgb(TEXT)).truncate())
                        .child(text(card.detail.as_str()).font(style::SMALL).color(Color::srgb(MUTED)).truncate()),
                )
                .children(badge),
        )
        .on_press(move |state: &mut State| {
            state.share(source, title.clone(), detail.clone(), preview.clone());
        })
}

fn placeholder(index: usize, height: f32) -> El {
    let bar = |width: f32| el().w(width).h(9.0).radius(4.5).fill(style::wash(0.07));
    style::panel()
        .key(format!("loading-{index}"))
        .grow(1.0)
        .w(0.0)
        .padding(8.0)
        .gap(10.0)
        .label("Loading")
        .child(style::thumbnail(None, &style::REFRESH, height))
        .child(col().px(6.0).pb(4.0).h(42.0).gap(9.0).justify_center().child(bar(110.0)).child(bar(70.0)))
}

fn empty(title: &str, detail: &str) -> El {
    style::panel()
        .grow(1.0)
        .center()
        .gap(6.0)
        .child(text(title).font(style::HEADING).color(Color::srgb(TEXT)))
        .child(text(detail).font(style::BODY).color(Color::srgb(MUTED)))
}

fn region() -> El {
    style::panel()
        .grow(1.0)
        .center()
        .gap(16.0)
        .child(canvas(illustration()).size(220.0, 128.0).label("A selection on a screen"))
        .child(
            col()
                .gap(4.0)
                .items_center()
                .child(text("Share part of a screen").font(style::HEADING).color(Color::srgb(TEXT)))
                .child(
                    text("Drag a rectangle on any display, adjust it and confirm. Esc cancels.")
                        .font(style::BODY)
                        .color(Color::srgb(MUTED)),
                ),
        )
        .child(
            style::button("select", "Select a region", Some(&style::REGION), Weight::Primary)
                .on_press(|state: &mut State, tx: &mut Tx| state.select_region(tx)),
        )
}

/// A selection with its handles, over a screen with a few windows.
fn illustration() -> Shape {
    let gray = style::wash(0.07);
    let accent = Color::srgb(STRONG);
    let shape = Shape::new()
        .rounded_rect([0.0, 0.0, 220.0, 128.0], 10.0, Color::srgb(style::WELL))
        .rounded_rect([14.0, 14.0, 96.0, 62.0], 5.0, gray)
        .rounded_rect([124.0, 14.0, 82.0, 100.0], 5.0, gray)
        .rounded_rect([14.0, 86.0, 96.0, 28.0], 5.0, gray)
        .rounded_rect([52.0, 34.0, 118.0, 66.0], 3.0, accent.alpha(0.16));
    let [left, top, right, bottom] = [52.0, 34.0, 170.0, 100.0];
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let shape = shape.stroke_with(corners.to_vec(), true, 1.5, rune::LineCap::Round, accent);
    corners.into_iter().fold(shape, |shape, [x, y]| {
        shape
            .rounded_rect([x - 4.5, y - 4.5, 9.0, 9.0], 2.5, accent)
            .rounded_rect([x - 3.0, y - 3.0, 6.0, 6.0], 1.5, Color::WHITE)
    })
}

/// While something is shared, says what and offers to keep it.
fn footer(state: &State) -> Option<El> {
    let Status::Sharing(shared) = &state.status else { return None };
    let note = format!("Still sharing {} until you choose something else.", shared.title);
    Some(
        row()
            .gap(12.0)
            .items_center()
            .child(text(note).font(style::SMALL).color(Color::srgb(FAINT)).grow(1.0).w(0.0).truncate())
            .child(
                style::button("keep", "Keep sharing it", None, Weight::Secondary)
                    .on_press(|state: &mut State| state.page = Page::Session),
            ),
    )
}
