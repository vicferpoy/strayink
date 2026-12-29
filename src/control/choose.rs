//! The first screen: what to share.

#[cfg(not(target_os = "linux"))]
use std::sync::OnceLock;

use rune::{
    El, FocusGroupAxis, ScrollSpec, Transition, Tx, col, el, row, spacer,
};

#[cfg(not(target_os = "linux"))]
use rune::{Shape, canvas};
use super::style::{self, Weight};
#[cfg(not(target_os = "linux"))]
use super::{Card, picture_id};
use super::{HEADER, Mode, Page, SIDE, State, drawer};
use crate::sharing::Status;
#[cfg(not(target_os = "linux"))]
use crate::source::Source;
use crate::spring::mix;

/// The room around the scrolling list, inside the window's margins. The corners that mark a card
/// and its focus ring reach into it, so that nothing is ever cut off or starts to scroll when
/// they show.
const MARK_ROOM: f32 = 14.0;
/// Leave room for the choices above even a very long window title.
const NOTE_LIMIT: f32 = 5.0 * 19.0;
/// How far outside a picture its corners are.
#[cfg(not(target_os = "linux"))]
const CORNER_REACH: f32 = 9.0;
#[cfg(not(target_os = "linux"))]
const SCREEN_COLUMNS: usize = 2;
#[cfg(not(target_os = "linux"))]
const WINDOW_COLUMNS: usize = 3;
/// How far from the middle each of two screens is.
#[cfg(not(target_os = "linux"))]
const SCREEN_HALF_GAP: f32 = 13.0;
/// The room under a screen's picture for its names.
#[cfg(not(target_os = "linux"))]
const NAMES: f32 = 44.0;
/// The drawing of the region tab, and how high its button is with the gap to it.
#[cfg(not(target_os = "linux"))]
const DRAWING: [f32; 2] = [206.0, 132.0];
#[cfg(not(target_os = "linux"))]
const UNDER_DRAWING: f32 = 54.0;

/// Where things are at each depth of the line of snapshots, from the top of the room under the
/// header.
#[derive(Clone, Copy)]
struct Frame {
    /// The design tightens the space above when the window is at its lowest.
    short: bool,
    height: f32,
    footer: f32,
    #[cfg(target_os = "linux")]
    alert: bool,
}

impl Frame {
    fn tabs(self, depth: f32) -> f32 {
        mix(if self.short { 0.0 } else { 12.0 }, 8.0, drawer::portion(depth))
    }

    /// Where the line about privacy is.
    fn privacy(self, depth: f32) -> f32 {
        self.tabs(depth) + 52.0 + mix(if self.short { 6.0 } else { 14.0 }, 4.0, drawer::portion(depth))
    }

    /// Where the contents of a tab start, under it.
    fn top(self, depth: f32) -> f32 {
        #[cfg(target_os = "linux")]
        if self.alert { return self.privacy(depth) + 65.0 }
        self.privacy(depth) + 21.0
    }

    /// Where they end.
    fn bottom(self, depth: f32) -> f32 {
        self.height - depth - self.footer
    }

    /// What is in the middle of the closed page sits a little above the middle of its room.
    fn lift(self, depth: f32) -> f32 {
        (1.0 - drawer::portion(depth)) * if self.short { 15.0 } else { 20.0 }
    }
}

pub fn view(state: &State, [width, height]: [f32; 2]) -> El {
    #[cfg(target_os = "linux")]
    if !crate::linux::portal::native(&state.control.sharing.displays()) {
        return col().size(width, height).center()
            .child(style::label(crate::linux::copy::SESSION_UNSUPPORTED, style::PROSE, style::PAPER)
                .w(width - 2.0 * SIDE).wrap().role("alert"));
    }
    let footer = footer_note(state).map_or(0.0, |_| (state.footer + 12.0).max(54.0));
    if state.compact() {
        return compact(state, width, height, footer.min(NOTE_LIMIT + 12.0));
    }
    let frame = Frame {
        short: height + HEADER < 660.0, height, footer,
        #[cfg(target_os = "linux")]
        alert: state.linux.error.is_some() || state.lost.is_some(),
    };
    let (at, offset) = state.shelf.moves.place(move |depth| [SIDE - MARK_ROOM, depth + frame.tabs(depth)]);
    el().child(tabs(state).absolute(at[0], at[1]).w(width - 2.0 * (SIDE - MARK_ROOM)).live_offset(&offset))
        .child(panes(state, [width, height], frame))
        .children(self::footer(state))
}

/// Keep the tabs and Cancel in reach while long instructions or source lists scroll.
fn compact(state: &State, width: f32, height: f32, footer: f32) -> El {
    let column = width - 2.0 * SIDE;
    #[cfg(target_os = "linux")]
    let (privacy, choices) = {
        let alert = state.linux.error.or(state.lost.as_deref()).map(|message| {
            style::label(message, style::SMALL, style::PAPER).role("alert").wrap().w(column)
        });
        let choices = col().w(column).gap(16.0).items_center()
            .children(alert)
            .child(state.linux_choice().max_w(column));
        (state.linux_privacy(), choices)
    };
    #[cfg(not(target_os = "linux"))]
    let (privacy, choices) = (state.mode.privacy(), compact_choices(state, column));

    let travel = 26.0 * state.direction;
    let slide = |x: f32| Transition::offset(x, 0.0).combined(Transition::opacity());
    let pane = col()
        .key(state.mode.name())
        .role("tabpanel")
        .label(state.mode.name())
        .size(column + 2.0 * MARK_ROOM, height - 52.0 - footer)
        .scroll(ScrollSpec::default())
        .scroll_margin(MARK_ROOM)
        .px(MARK_ROOM)
        .pt(8.0)
        .pb(20.0)
        .gap(24.0)
        .transition(slide(-travel))
        .transition_motion(style::TAB_TRAVEL, style::TAB_LEAVE)
        .child(style::label(privacy, style::PROSE, style::SECONDARY).w(column).wrap())
        .child(choices);
    el().child(tabs(state).absolute(SIDE - MARK_ROOM, 0.0).w(column + 2.0 * MARK_ROOM))
        .child(el().key("panes").absolute(SIDE - MARK_ROOM, 52.0)
            .size(column + 2.0 * MARK_ROOM, height - 52.0 - footer)
            .child_exit(slide(travel)).child_exit_motion(style::TAB_LEAVE).child(pane))
        .children(self::footer(state))
}

#[cfg(not(target_os = "linux"))]
fn compact_choices(state: &State, width: f32) -> El {
    let choices = col().w(width).items_center().gap(20.0);
    let (cards, empty) = match state.mode {
        Mode::Screen => (&state.screens, "No screens. Connect one, then refresh."),
        Mode::Window => (&state.windows, "No open windows. Open one, then refresh."),
        Mode::Region => return choices
            .child(canvas(illustration()).size(DRAWING[0], DRAWING[1]).a11y_hidden())
            .child(select_region()),
    };
    let Some(cards) = cards else { return choices.child(placeholder()) };
    if cards.is_empty() {
        return choices.child(style::label(empty, style::PROSE, style::PAPER).w(width).wrap());
    }
    let size = [144.0, 81.0];
    choices.children(cards.iter().map(|card| {
        let base = row().w(width).gap(20.0).items_center().radius(7.0).hover_group();
        pressable(state, card, base)
            .child(picture_box(state, card, size))
            .child(names(state, card).grow(1.0).w(0.0))
    }))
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
    #[cfg(not(target_os = "linux"))]
    let refresh = (state.mode != Mode::Region).then(|| {
        style::icon_button("refresh", "Refresh list", &style::REFRESH, 21.0)
            .help("Refresh")
            .on_press(|state: &mut State| state.refresh())
    });
    let bar = row()
        .key("bar")
        .h(44.0)
        .px(MARK_ROOM)
        .items_center()
        .child(list)
        .child(spacer());
    #[cfg(not(target_os = "linux"))]
    let bar = bar.children(refresh);
    bar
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
fn panes(state: &State, room: [f32; 2], frame: Frame) -> El {
    let travel = 26.0 * state.direction;
    let slide = |x: f32| Transition::offset(x, 0.0).combined(Transition::opacity());
    let (at, offset) = state.shelf.moves.place(move |depth| [SIDE, depth + frame.privacy(depth)]);
    #[cfg(not(target_os = "linux"))]
    let privacy = state.mode.privacy();
    #[cfg(target_os = "linux")]
    let privacy = state.linux_privacy();
    let privacy = style::label(privacy, style::PROSE, style::SECONDARY)
        .absolute(at[0], at[1])
        .live_offset(&offset);
    #[cfg(target_os = "linux")]
    let contents = Some(centered(state, "portal", room[0], frame, [room[0] - 2.0 * SIDE, 132.0])
        .child(state.linux_choice()));
    #[cfg(not(target_os = "linux"))]
    let contents = match state.mode {
        Mode::Screen => screens(state, room, frame),
        Mode::Window => windows(state, room, frame),
        Mode::Region => region(state, room, frame),
    };
    let pane = el();
    #[cfg(target_os = "linux")]
    let pane = pane.children(state.linux.error.or(state.lost.as_deref()).map(|message| {
        let (at, offset) = state.shelf.moves.place(move |depth| [SIDE, depth + frame.privacy(depth) + 25.0]);
        style::label(message, style::SMALL, style::PAPER).role("alert")
            .absolute(at[0], at[1]).w(room[0] - 2.0 * SIDE).wrap().live_offset(&offset)
    }));
    let pane = pane
        .key(state.mode.name())
        .role("tabpanel")
        .label(state.mode.name())
        .absolute(0.0, 0.0)
        .size(room[0], room[1])
        .transition(slide(-travel))
        .transition_motion(style::TAB_TRAVEL, style::TAB_LEAVE)
        .child(privacy)
        .children(contents);
    el().key("panes")
        .absolute(0.0, 0.0)
        .size(room[0], room[1])
        .child_exit(slide(travel))
        .child_exit_motion(style::TAB_LEAVE)
        .child(pane)
}

/// What takes the place of a list, `[width, height]` in the middle of the room it would have.
fn centered(state: &State, key: &str, width: f32, frame: Frame, [w, h]: [f32; 2]) -> El {
    let (at, offset) = state.shelf.moves.place(move |depth| {
        let middle = (frame.top(depth) + frame.bottom(depth)) / 2.0 - frame.lift(depth);
        [(width - w) / 2.0, depth + middle - h / 2.0]
    });
    col().key(key.to_owned()).absolute(at[0], at[1]).size(w, h).center().live_offset(&offset)
}

#[cfg(not(target_os = "linux"))]
fn placeholder() -> El {
    el().size(205.0, 115.0).radius(4.0).fill(style::paint(style::SURFACE)).label("Loading")
}

#[cfg(not(target_os = "linux"))]
fn loading(state: &State, width: f32, frame: Frame) -> El {
    centered(state, "loading", width, frame, [205.0, 115.0])
        .child(placeholder())
}

#[cfg(not(target_os = "linux"))]
fn empty(state: &State, width: f32, frame: Frame, content: &str) -> El {
    centered(state, "empty", width, frame, [width - 2.0 * SIDE, 21.0])
        .child(style::label(content, style::PROSE, style::PAPER))
}

/// A list that scrolls, from under the tabs to the bottom of the room.
#[cfg(not(target_os = "linux"))]
fn list(state: &State, width: f32, frame: Frame, rows: El) -> El {
    let start = if frame.short { 5.0 } else { 8.0 };
    let (at, offset) = state.shelf.moves.place(move |depth| [SIDE - MARK_ROOM, depth + frame.top(depth) + start]);
    // It gets lower once the line is at rest, and until then ends under the window's edge.
    let laid = state.shelf.moves.laid();
    col()
        .key("scroll")
        .absolute(at[0], at[1])
        .size(width - 2.0 * (SIDE - MARK_ROOM), frame.bottom(laid) - frame.top(laid) - start)
        .px(MARK_ROOM)
        .pb(MARK_ROOM)
        .scroll(ScrollSpec::default())
        // A card reached with the keyboard stops with its focus ring in view.
        .scroll_margin(MARK_ROOM)
        .live_offset(&offset)
        .child(rows.pt(12.0))
}

#[cfg(not(target_os = "linux"))]
fn screens(state: &State, [width, height]: [f32; 2], frame: Frame) -> Option<El> {
    let Some(cards) = state.screens.as_deref() else { return Some(loading(state, width, frame)) };
    if cards.is_empty() {
        return Some(empty(state, width, frame, "No screens. Connect one, then refresh."));
    }
    let gap = 2.0 * SCREEN_HALF_GAP;
    let full = ((width - 2.0 * SIDE - gap) / SCREEN_COLUMNS as f32).floor();
    let big = (full * 9.0 / 16.0).round();
    // More than a row of them scrolls, at their own size.
    if cards.len() > SCREEN_COLUMNS {
        let rows = cards.chunks(SCREEN_COLUMNS).map(|chunk| {
            let cards = chunk.iter().map(|card| source_card(state, card, [full, big], 16.0));
            row().key(format!("{:?}", chunk[0].source)).gap(gap).justify_center().children(cards)
        });
        return Some(list(state, width, frame, col().key("sources").gap(gap).children(rows)));
    }
    // Lower with the line out, so that they keep clear of the tabs.
    let low = big.min(height - drawer::OPEN - frame.footer - 85.0 - UNDER_DRAWING - 36.0);
    let picture = move |depth: f32| mix(big, low, drawer::portion(depth)) - drawer::past(depth);
    let names = move |depth: f32| mix(16.0, 10.0, drawer::portion(depth));
    let top = move |depth: f32| {
        let free = frame.bottom(depth) - frame.top(depth) - picture(depth) - names(depth) - NAMES;
        frame.top(depth) + free / 2.0 - frame.lift(depth)
    };
    let count = cards.len();
    let cards = cards.iter().enumerate().map(|(index, card)| {
        let moves = &state.shelf.moves;
        let (at, offset) = moves.place(move |depth| {
            let wide = full * picture(depth) / big;
            let x = match (count, index) {
                (1, _) => width / 2.0 - wide / 2.0,
                (_, 0) => width / 2.0 - SCREEN_HALF_GAP - wide,
                _ => width / 2.0 + SCREEN_HALF_GAP,
            };
            [x, depth + top(depth)]
        });
        let (high, scale) = moves.size(picture);
        let wide = (full * high / big).round();
        let (below, under) = moves.place(move |depth| [0.0, picture(depth) + names(depth)]);
        let laid = moves.laid();
        let picture = picture_box(state, card, [wide, high]).origin(0.0, 0.0).live_scale(&scale);
        let base = el().w(wide).h(high + names(laid) + NAMES).absolute(at[0], at[1]).radius(7.0).live_offset(&offset);
        pressable(state, card, base.hover_group())
            .child(picture.absolute(0.0, 0.0))
            .child(self::names(state, card).absolute(below[0], below[1]).w(wide).live_offset(&under))
    });
    Some(el().key("sources").absolute(0.0, 0.0).size(width, height).children(cards.collect::<Vec<_>>()))
}

#[cfg(not(target_os = "linux"))]
fn windows(state: &State, [width, _]: [f32; 2], frame: Frame) -> Option<El> {
    let Some(cards) = state.windows.as_deref() else { return Some(loading(state, width, frame)) };
    if cards.is_empty() {
        return Some(empty(state, width, frame, "No open windows. Open one, then refresh."));
    }
    // While something is shared the footer takes some of the height, so the cards are lower.
    let (gap, row_gap, aspect) = match footer_note(state) {
        Some(_) => (34.0, 18.0, 1.0 / 2.0),
        None => (23.0, 19.0, 9.0 / 16.0),
    };
    let card_width = ((width - 2.0 * SIDE - gap * (WINDOW_COLUMNS - 1) as f32) / WINDOW_COLUMNS as f32).floor();
    let size = [card_width, (card_width * aspect).round()];
    let rows = cards.chunks(WINDOW_COLUMNS).map(|chunk| {
        let cards = chunk.iter().map(|card| source_card(state, card, size, 11.0));
        row().key(format!("{:?}", chunk[0].source)).gap(gap).items_start().children(cards)
    });
    Some(list(state, width, frame, col().key("sources").gap(row_gap).children(rows)))
}

/// A source's picture, with the corners that mark it.
#[cfg(not(target_os = "linux"))]
fn picture_box(state: &State, card: &Card, [width, height]: [f32; 2]) -> El {
    let shared = state.is_shared(card.source);
    let id = picture_id(card.source);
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
    el().size(width, height).child(picture).child(corners)
}

/// A window's title can be all there is to know about it.
#[cfg(not(target_os = "linux"))]
fn detail(card: &Card) -> Option<&str> {
    (card.detail != card.title).then_some(card.detail.as_str())
}

/// A source's title and what else is known about it.
#[cfg(not(target_os = "linux"))]
fn names(state: &State, card: &Card) -> El {
    let shared = state.is_shared(card.source);
    let detail = detail(card);
    col()
        .child(
            row()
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
}

/// Makes `base` the button that shares a source.
#[cfg(not(target_os = "linux"))]
fn pressable(state: &State, card: &Card, base: El) -> El {
    let shared = state.is_shared(card.source);
    let name = [Some(card.title.as_str()), detail(card), shared.then_some("currently shared")];
    let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let (source, title, full_detail): (Source, _, _) = (card.source, card.title.clone(), card.detail.clone());
    let preview = card.thumbnail.clone();
    let base = style::pressable(base, format!("{:?}", card.source), name)
        // A card is large: it doesn't shrink under the press.
        .press_scale(1.0)
        .on_press(move |state: &mut State, tx: &mut Tx| {
            state.share(source, title.clone(), full_detail.clone(), preview.clone(), tx);
        });
    if shared { base.help("Currently shared") } else { base }
}

#[cfg(not(target_os = "linux"))]
fn source_card(state: &State, card: &Card, size: [f32; 2], title_gap: f32) -> El {
    pressable(state, card, col().w(size[0]).radius(7.0).hover_group())
        .child(picture_box(state, card, size))
        .child(names(state, card).mt(title_gap))
}

#[cfg(not(target_os = "linux"))]
fn select_region() -> El {
    style::button("select", "Select region", "Select region", None, Weight::Light)
        .on_press(|state: &mut State, tx: &mut Tx| state.select_region(tx))
}

#[cfg(not(target_os = "linux"))]
fn region(state: &State, [width, height]: [f32; 2], frame: Frame) -> Option<El> {
    // The drawing gets smaller once the room is short of it and its button.
    let high = move |depth: f32| {
        DRAWING[1] * ((frame.bottom(depth) - frame.top(depth) - 78.0) / DRAWING[1]).min(1.0)
    };
    let top = move |depth: f32| {
        frame.top(depth) + (frame.bottom(depth) - frame.top(depth) - high(depth) - UNDER_DRAWING) / 2.0
    };
    let moves = &state.shelf.moves;
    let (at, offset) = moves.place(move |depth| [(width - DRAWING[0]) / 2.0, depth + top(depth)]);
    let (laid, scale) = moves.size(high);
    let shape = canvas(illustration()).size(DRAWING[0] * laid / DRAWING[1], laid).a11y_hidden();
    let drawing = row()
        .absolute(at[0], at[1])
        .w(DRAWING[0])
        .justify_center()
        .origin(0.5, 0.0)
        .live_offset(&offset)
        .live_scale(&scale)
        .child(shape);
    let (below, under) =
        moves.place(move |depth| [(width - DRAWING[0]) / 2.0, depth + top(depth) + high(depth) + 14.0]);
    let select = row().absolute(below[0], below[1]).w(DRAWING[0]).justify_center().live_offset(&under).child(select_region());
    Some(el().key("region").absolute(0.0, 0.0).size(width, height).child(drawing).child(select))
}

/// A selection with its handles, over the drawing of a screen.
#[cfg(not(target_os = "linux"))]
fn illustration() -> Shape {
    static SHAPE: OnceLock<Shape> = OnceLock::new();
    SHAPE
        .get_or_init(|| {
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
        })
        .clone()
}

/// What the footer has to say: that the shared source went away, or that one is still shared.
fn footer_note(state: &State) -> Option<String> {
    match &state.status {
        #[cfg(target_os = "linux")]
        Status::Sharing(shared) if !state.window_session() => Some(if shared.title.is_empty() {
            crate::linux::copy::CHOOSER_STOPS_SHARING.to_owned()
        } else {
            format!("Sharing {}. {}", shared.title, crate::linux::copy::CHOOSER_STOPS_SHARING)
        }),
        Status::Sharing(shared) => Some(format!("Sharing {}. Changing the source clears the ink.", shared.title)),
        #[cfg(target_os = "linux")]
        _ => None,
        #[cfg(not(target_os = "linux"))]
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
    let note = style::label(note, style::SMALL, style::SECONDARY).wrap();
    let note = if state.compact() {
        col().max_h(NOTE_LIMIT).scroll(ScrollSpec::default()).child(note.w_full())
    } else { note };
    let note = note.grow(1.0).w(0.0);
    let row = row()
        .min_h(42.0)
        .px(MARK_ROOM)
        .gap(15.0)
        .items_center()
        .child(if shared { note } else { note.role("alert") })
        .children(cancel)
        .on_layout_tx(|state: &mut State, [_, _, _, height], tx: &mut Tx| {
            if state.footer == height {
                tx.live_only();
            } else {
                state.footer = height;
            }
        });
    // It stays at the foot of the window, over a list that goes on under it while the line moves.
    Some(
        col()
            .key("footer")
            .pin(Some(SIDE - MARK_ROOM), None, Some(SIDE - MARK_ROOM), Some(0.0))
            .pt(2.0)
            .pb(10.0)
            .fill(style::paint(style::GROUND))
            .hit()
            .child(row),
    )
}
