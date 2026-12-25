//! The first screen: what to share.

use rune::{
    El, FocusGroupAxis, ScrollSpec, Shape, Transition, Tx, canvas, col, el, row, spacer,
};

use super::style::{self, Weight};
use super::{Card, HEADER, Mode, Page, SIDE, State, picture_id};
use crate::sharing::Status;

/// The room around the scrolling list, inside the window's margins. The corners that mark a card
/// and its focus ring reach into it, so that nothing is ever cut off or starts to scroll when
/// they show.
const MARK_ROOM: f32 = 14.0;
/// How far outside a picture its corners are.
const CORNER_REACH: f32 = 9.0;
const SCREEN_COLUMNS: usize = 2;
const WINDOW_COLUMNS: usize = 3;

pub fn view(state: &State, [width, height]: [f32; 2]) -> El {
    // The design tightens the space above when the window is at its lowest.
    let short = height + HEADER < 660.0;
    col()
        .px(SIDE - MARK_ROOM)
        .pt(if short { 0.0 } else { 12.0 })
        .pb(if short { 16.0 } else { 26.0 })
        .child(tabs(state))
        .child(panes(state, width - 2.0 * SIDE, short))
        .children(footer(state))
}

fn tabs(state: &State) -> El {
    let list = row()
        .key("tabs")
        .gap(32.0)
        .role("tablist")
        .label("What to share")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .focus_group_wrap(true)
        // The whole list is one stop for Tab, on the selected tab.
        .focus_group_active(state.mode.name())
        .on_focus_group_move(|state: &mut State, to, tx: &mut Tx| {
            if let Some(mode) = Mode::ALL.get(to.index) {
                state.choose(*mode, tx);
            }
        })
        .children(Mode::ALL.map(|mode| tab(state, mode)));
    let refresh = (state.mode != Mode::Region).then(|| {
        style::icon_button("refresh", "Refresh list", &style::REFRESH, 21.0)
            .help("Refresh")
            .on_press(|state: &mut State| state.refresh())
    });
    row()
        .key("bar")
        .h(44.0)
        .mb(8.0)
        .px(MARK_ROOM)
        .items_center()
        .child(list)
        .child(spacer())
        .children(refresh)
}

fn tab(state: &State, mode: Mode) -> El {
    let selected = state.mode == mode;
    let color = if selected { style::PAPER } else { style::SECONDARY };
    // One stroke for the whole list: it travels to the tab that gets it.
    let stroke = selected.then(|| {
        style::tab_stroke()
            .key("stroke")
            .matched("tab-stroke")
            .matched_motion(style::TAB_TRAVEL)
            .transition(Transition::none())
            .pin(Some(0.0), Some(40.0), Some(0.0), None)
            .h(6.0)
    });
    style::pressable(row().h(44.0).items_center().radius(7.0), mode.name(), mode.name())
        .role("tab")
        .a11y_selected(selected)
        .hover_group()
        .child(style::label(mode.name(), style::TAB, color).group_color(style::paint(style::PAPER)))
        .children(stroke)
        .on_press(move |state: &mut State, tx: &mut Tx| {
            if state.mode != mode {
                state.choose(mode, tx);
            }
        })
}

/// The contents of the tabs. The one arriving comes from the side away from the new tab and the
/// one leaving goes on to it.
fn panes(state: &State, width: f32, short: bool) -> El {
    let travel = 26.0 * state.direction;
    let slide = |x: f32| Transition::offset(x, 0.0).combined(Transition::opacity());
    let content = match state.mode {
        Mode::Screen => screens(state, width),
        Mode::Window => windows(state, width, short),
        Mode::Region => region(),
    };
    let pane = col()
        .key(state.mode.name())
        .role("tabpanel")
        .label(state.mode.name())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition(slide(-travel))
        .transition_motion(style::TAB_TRAVEL, style::TAB_LEAVE)
        .child(
            col()
                .key("scroll")
                .grow(1.0)
                .min_h(0.0)
                .px(MARK_ROOM)
                .pb(MARK_ROOM)
                .scroll(ScrollSpec::default())
                // A card reached with the keyboard stops with its focus ring in view.
                .scroll_margin(MARK_ROOM)
                .child(
                    style::label(state.mode.privacy(), style::PROSE, style::SECONDARY)
                        .mt(if short { 6.0 } else { 14.0 }),
                )
                .child(content),
        );
    el().key("panes")
        .grow(1.0)
        .min_h(0.0)
        .child_exit(slide(travel))
        .child_exit_motion(style::TAB_LEAVE)
        .child(pane)
}

/// What takes the place of a list: in the middle of the room it would have.
fn centered(key: &str) -> El {
    col().key(key.to_owned()).grow(1.0).center().gap(18.0).py(24.0)
}

fn loading() -> El {
    centered("loading").child(el().size(205.0, 115.0).radius(4.0).fill(style::paint(style::SURFACE)).label("Loading"))
}

fn empty(content: &str) -> El {
    centered("empty").child(style::label(content, style::PROSE, style::PAPER))
}

fn screens(state: &State, width: f32) -> El {
    let Some(cards) = state.screens.as_deref() else { return loading() };
    if cards.is_empty() {
        return empty("No screens. Connect one, then refresh.");
    }
    let gap = 26.0;
    let card_width = ((width - gap) / SCREEN_COLUMNS as f32).floor();
    let size = [card_width, (card_width * 9.0 / 16.0).round()];
    let rows = cards.chunks(SCREEN_COLUMNS).map(|chunk| {
        let cards = chunk.iter().map(|card| source_card(state, card, size, 16.0));
        // A single screen sits in the middle.
        row().key(format!("{:?}", chunk[0].source)).gap(gap).justify_center().children(cards)
    });
    col().key("sources").grow(1.0).justify_center().py(24.0).gap(gap).children(rows)
}

fn windows(state: &State, width: f32, short: bool) -> El {
    let Some(cards) = state.windows.as_deref() else { return loading() };
    if cards.is_empty() {
        return empty("No open windows. Open one, then refresh.");
    }
    // While something is shared the footer takes some of the height, so the cards are lower.
    let (gap, row_gap, aspect) = match footer_note(state) {
        Some(_) => (34.0, 18.0, 1.0 / 2.0),
        None => (23.0, 19.0, 9.0 / 16.0),
    };
    let card_width = ((width - gap * (WINDOW_COLUMNS - 1) as f32) / WINDOW_COLUMNS as f32).floor();
    let size = [card_width, (card_width * aspect).round()];
    let rows = cards.chunks(WINDOW_COLUMNS).map(|chunk| {
        let cards = chunk.iter().map(|card| source_card(state, card, size, 11.0));
        row().key(format!("{:?}", chunk[0].source)).gap(gap).items_start().children(cards)
    });
    col()
        .key("sources")
        .mt(if short { 5.0 } else { 8.0 })
        .pt(12.0)
        .gap(row_gap)
        .children(rows)
}

fn source_card(state: &State, card: &Card, [width, height]: [f32; 2], title_gap: f32) -> El {
    let shared = state.is_shared(card.source);
    let id = picture_id(card.source);
    // A window's title can be all there is to know about it.
    let detail = (card.detail != card.title).then_some(card.detail.as_str());
    let name = [Some(card.title.as_str()), detail, shared.then_some("currently shared")];
    let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");

    let corners = style::corners([width, height], CORNER_REACH)
        .key("corners")
        .group_opacity(if shared { 1.0 } else { 0.0 }, 1.0)
        .scale(if shared { 1.0 } else { 0.965 })
        .group_scale(if shared { 1.0 } else { 1.0 / 0.965 })
        .group_motion(style::fade(0.16), style::fade(0.16));
    let picture = style::picture(card.thumbnail.as_ref(), Mode::of(card.source).symbol(), [width, height])
        .key(id.clone())
        .matched(id)
        .matched_motion(style::SOURCE_TRAVEL);

    let (source, title, full_detail) = (card.source, card.title.clone(), card.detail.clone());
    let preview = card.thumbnail.clone();
    let base = col().w(width).radius(7.0).hover_group();
    let base = style::pressable(base, format!("{:?}", card.source), name)
        // A card is large: it doesn't shrink under the press.
        .press_scale(1.0)
        .child(el().size(width, height).child(picture).child(corners))
        .child(
            row()
                .mt(title_gap)
                .gap(12.0)
                .items_center()
                .child(
                    style::label(card.title.as_str(), style::SOURCE_NAME, style::PAPER)
                        .grow(1.0)
                        .w(0.0)
                        .truncate()
                        .help_when_truncated(card.title.as_str()),
                )
                .children(shared.then(|| style::glyph(&style::CHECK, 18.0, style::PAPER))),
        )
        .children(detail.map(|detail| {
            style::label(detail, style::SMALL, style::SECONDARY)
                .mt(4.0)
                .truncate()
                .help_when_truncated(detail)
        }))
        .on_press(move |state: &mut State, tx: &mut Tx| {
            state.share(source, title.clone(), full_detail.clone(), preview.clone(), tx);
        });
    if shared { base.help("Currently shared") } else { base }
}

fn region() -> El {
    centered("region")
        .child(canvas(illustration()).size(206.0, 206.0 * 135.0 / 210.0).a11y_hidden())
        .child(
            style::button("select", "Select region", "Select region", None, Weight::Light)
                .on_press(|state: &mut State, tx: &mut Tx| state.select_region(tx)),
        )
}

/// A selection with its handles, over the drawing of a screen.
fn illustration() -> Shape {
    let line = style::paint(0x96999d);
    let chosen = style::paint(style::PAPER);
    let stroke = |shape: Shape, path: &str, color| shape.stroke_svg(path, 1.7, rune::LineCap::Butt, color);
    let screen = "M19 12H185Q190 12 190 17V113Q190 118 185 118H19Q14 118 14 113V17Q14 12 19 12Z";
    let shape = stroke(Shape::new(), screen, line);
    let shape = stroke(shape, "M88 128H116M102 118V128M15 39H189M44 39V117", line);
    let shape = shape.rect([75.0, 28.0, 126.0, 67.0], style::paint(0x35373a));
    let shape = stroke(shape, "M75 28H201V95H75Z", chosen);
    let handles = [[75.0, 28.0], [201.0, 28.0], [75.0, 95.0], [201.0, 95.0]];
    let shape = handles
        .into_iter()
        .fold(shape, |shape, [x, y]| shape.rounded_rect([x - 3.0, y - 3.0, 6.0, 6.0], 1.0, chosen));
    shape.view_box(210.0, 135.0)
}

/// What the footer has to say: that the shared source went away, or that one is still shared.
fn footer_note(state: &State) -> Option<String> {
    match &state.status {
        Status::Sharing(shared) => Some(format!("Sharing {}. Changing the source clears the ink.", shared.title)),
        _ => state.lost.as_ref().map(|title| format!("{title} closed or minimized. Sharing stopped.")),
    }
}

fn footer(state: &State) -> Option<El> {
    let note = footer_note(state)?;
    let shared = state.status.area().is_some();
    let cancel = shared.then(|| {
        style::button("cancel", "Cancel changing what is shared", "Cancel", None, Weight::Raised)
            .on_press(|state: &mut State, tx: &mut Tx| state.go(Page::Session, tx))
    });
    let note = style::label(note, style::SMALL, style::SECONDARY)
        .grow(1.0)
        .w(0.0)
        // A long title must not cut off what happened.
        .wrap();
    Some(
        row()
            .key("footer")
            .min_h(42.0)
            .px(MARK_ROOM)
            .gap(15.0)
            .items_center()
            .child(if shared { note } else { note.role("alert") })
            .children(cancel),
    )
}
