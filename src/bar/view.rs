//! What the bar looks like. Its elements are built at their resting places once, and then moved by
//! the values of `Live`, so that no frame of a movement builds them again.

use rune::{Color, Cursor, Cx, El, Icon, PointerEvent, Shadow, Transition, Tx, el, row};

use super::layout::{self, COMPACT, FOLDED, MARK, NARROW};
use super::{Bar, Kind, Window};
use crate::NAME;
use crate::actions::Action;
use crate::control::style::{self, paint};
use crate::snapshots::Clothesline;

const RADIUS: f32 = 11.0;
/// Behind the monitor while the ink is hidden.
const HIDDEN_GROUND: u32 = 0x493929;
/// The box that centers what the folded bar says by itself, and the height of that.
const NOTICE: [f32; 2] = [240.0, 31.0];

pub fn view(bar: &Bar, cx: &mut Cx<Bar>) -> El {
    #[cfg(target_os = "linux")]
    if crate::linux::kwin::checking() { return crate::linux::kwin::marker() }
    cx.help_look(style::help_look());
    bar.reduced.set(cx.is_reduced_motion());
    let live = &bar.live;
    // Everything is placed from the bar's top left corner, which is all that a drag moves.
    let content = el()
        .key("content")
        .absolute(0.0, 0.0)
        .size(0.0, 0.0)
        .live_offset(&live.origin)
        .live_opacity(&live.presence)
        .child(body(bar))
        .children(bar.line.out().then(|| drawer(bar, cx)))
        .child(mark().live_offset(&live.mark))
        .child(eye(bar))
        .child(fold(bar).live_offset(&live.fold))
        .child(
            row()
                .key("left")
                .absolute(0.0, 0.0)
                .h(36.0)
                .live_offset(&live.left)
                .live_opacity(&live.rest)
                .child(grip())
                .child(el().w(37.0))
                .child(source(bar)),
        )
        .child(middle(bar).live_offset(&live.middle).live_opacity(&live.rest))
        .child(end(bar).live_offset(&live.end).live_opacity(&live.rest))
        .children(notice(bar));
    let root = el().w_full()
        .h_full()
        .on_window_focus(|bar: &mut Bar, focused, tx: &mut Tx| bar.focus(Window::Bar, focused, tx))
        .on_pointer_move_local(|bar: &mut Bar, pointer: PointerEvent, tx: &mut Tx| {
            tx.live_only();
            if !pointer.pressing {
                bar.hand_back();
            }
        })
        .child(content);
    #[cfg(target_os = "linux")]
    if super::dragging() { return root.inert().opacity(0.0) }
    root
}

/// What the folded bar says by itself, under it, or over it at the bottom of the screen. It looks
/// like a hint and takes no clicks.
fn notice(bar: &Bar) -> Option<El> {
    let words = match (bar.motion.open(), bar.stalled) {
        (true, _) => return None,
        (false, true) => "Can’t capture the screen",
        (false, false) if bar.lost && bar.said_until.is_some() => "Connection lost",
        (false, false) => return None,
    };
    let place = bar.place();
    let [width, height] = NOTICE;
    let below = FOLDED[1] + 7.0;
    let y = if place.y + below + height > bar.room[1] { -(height + 7.0) } else { below };
    let x = ((FOLDED[0] - width) / 2.0).min(bar.room[0] - place.x - width).max(-place.x);
    let shadow = Shadow { y: 2.0, blur: 6.0, color: Color::BLACK.alpha(0.13), ..Shadow::default() };
    let hint = row()
        .px(10.0)
        .h(height)
        .items_center()
        .radius(5.0)
        .fill(paint(style::PAPER))
        .box_shadow(shadow)
        .role("status")
        .child(style::label(words, style::SMALL, style::GROUND));
    Some(
        row()
            .key("notice")
            .absolute(x, y)
            .size(width, height)
            .justify_center()
            .transition(Transition::opacity())
            .transition_motion(style::fade(0.09), style::fade(0.09))
            .child(hint),
    )
}

/// The line of snapshots under the tools, cut where the surface ends: by one frame that stays with
/// its top left corner and another inside it that follows the other two sides.
fn drawer(bar: &Bar, cx: &mut Cx<Bar>) -> El {
    let live = &bar.live;
    let (width, depth) = (bar.line.width, Clothesline::DEEPEST);
    let held = el().absolute(0.0, 0.0).size(width, depth).live_offset(&live.drawer).child(bar.line.view("Tap Snapshot on your device.", cx));
    let follows = el().absolute(0.0, 0.0).size(width, depth).clip_rounded(0.0).live_offset(&live.reveal).child(held);
    el().key("drawer")
        .absolute(0.0, 0.0)
        .size(width, depth)
        .clip_rounded(0.0)
        .live_offset(&live.cut)
        .live_opacity(&live.shade)
        .child(follows)
}

/// The surface itself. It takes the clicks on the bar's blank parts, and a drag on them moves it.
fn body(bar: &Bar) -> El {
    let corners = if bar.pinned { [0.0, 0.0, RADIUS, RADIUS] } else { [RADIUS; 4] };
    let shadow = Shadow { y: 8.0, blur: 24.0, color: Color::BLACK.alpha(0.2), ..Shadow::default() };
    el().key("body")
        .absolute(0.0, 0.0)
        .size(FOLDED[0], FOLDED[1])
        .live_rect(&bar.live.body)
        .corners(corners)
        .fill(paint(style::SURFACE))
        .border(1.0, Color::WHITE.alpha(0.12))
        .box_shadow(shadow)
        .hit()
        .cursor(Cursor::Grab)
        .on_drag(Bar::drag)
}

/// One of the bar's buttons, `width` by 32 points, with its name as its hint.
fn button(key: &str, name: &str, width: f32) -> El {
    let base = row().size(width, COMPACT).center().radius(7.0).hover_fill(paint(style::HOVER));
    style::pressable(base, key, name).help(name.to_owned())
}

fn glyph(symbol: &'static Icon, size: f32) -> El {
    style::glyph(symbol, size, style::PAPER)
}

/// The small drawing of the mark. A press opens the app, a drag moves the bar.
fn mark() -> El {
    let drawing = style::drawing(include_str!("../../assets/logo/mark-small-on-dark.svg"), MARK);
    let name = format!("Open {NAME}");
    button("mark", &name, NARROW)
        .absolute(0.0, 0.0)
        .child(drawing.a11y_hidden())
        .on_press(|bar: &mut Bar| bar.run(Action::Open))
        .on_drag(Bar::drag)
}

/// The switch of the ink on this computer, which stays while the bar is folded: a monitor with a
/// stroke in it, and unfolded its name and track beside it. With no device connected it is the way to
/// connect one, and says so if the last one was lost.
fn eye(bar: &Bar) -> El {
    let live = &bar.live;
    if bar.tablets == 0 {
        let color = if bar.lost { style::HIDDEN_INK } else { style::PAPER };
        let name = if bar.lost { "Connection lost, connect a device" } else { "Connect device" };
        let words = bar.lost.then(|| {
            row()
                .key("lost")
                .pl(6.0)
                .live_opacity(&live.rest)
                .child(style::label("Connection lost", style::CONTROL, color).a11y_hidden())
        });
        let base = row()
            .absolute(0.0, 0.0)
            // Built at its unfolded width, as the switch is, or its words have no room.
            .size(if bar.lost { layout::LOST } else { NARROW }, COMPACT)
            .items_center()
            .radius(7.0)
            .hover_fill(paint(style::HOVER));
        return style::pressable(base, "connect", name)
            .help("Connect device")
            .live_rect(&live.eye)
            .child(row().w(NARROW).center().child(style::glyph(&style::TABLET_WAITING, 21.0, color)))
            .children(words)
            .on_press(|bar: &mut Bar| {
                // Pressed to pair: nothing left to say under the bar.
                bar.said_until = None;
                bar.run(Action::Connect);
            });
    }
    let on = !bar.hidden_ink;
    let (symbol, color) = if on { (&style::INK_SHOWN, style::PAPER) } else { (&style::INK_HIDDEN, style::HIDDEN_INK) };
    let base = row()
        .absolute(0.0, 0.0)
        .size(layout::EYE, COMPACT)
        .items_center()
        .radius(7.0)
        .hover_fill(paint(style::HOVER));
    let base = if on { base } else { base.fill(paint(HIDDEN_GROUND)) };
    style::pressable(base, "ink", "Ink on computer")
        .help(if on { "Hide the ink here" } else { "Show the ink here" })
        .role("switch")
        .checked(on)
        .press_scale(1.0)
        .press_group()
        .live_rect(&live.eye)
        .child(row().w(NARROW).center().child(style::glyph(symbol, 21.0, color)))
        .child(
            row()
                .key("words")
                .pl(6.0)
                .gap(10.0)
                .items_center()
                .live_opacity(&live.rest)
                .child(style::label("Ink", style::CONTROL, color).a11y_hidden())
                .child(style::switch_track(on)),
        )
        .on_press(|bar: &mut Bar| {
            // Set here too, so that the switch moves with this press and not when the canvas answers.
            bar.hidden_ink = !bar.hidden_ink;
            bar.run(Action::ToggleInk);
        })
}

fn fold(bar: &Bar) -> El {
    let name = if bar.motion.open() { "Fold bar" } else { "Expand bar" };
    button("fold", name, NARROW)
        .absolute(0.0, 0.0)
        .expanded(bar.motion.open())
        .child(glyph(&style::DOWN, 18.0).live_rotation(&bar.live.turn))
        .on_press(Bar::toggle)
}

/// Six dots to take the bar by.
fn grip() -> El {
    row()
        .key("grip")
        .size(NARROW, 36.0)
        .center()
        .radius(7.0)
        .hover_fill(paint(style::HOVER))
        .cursor(Cursor::Grab)
        .role("button")
        .label("Move bar")
        .help("Move bar")
        .child(style::glyph(&style::GRIP, 16.0, style::SECONDARY))
        .on_drag(Bar::drag)
}

/// What is shared. A press chooses something else.
fn source(bar: &Bar) -> El {
    let symbol = match bar.kind {
        Kind::Screen => &style::DISPLAY,
        Kind::Window => &style::WINDOW,
        Kind::Region => &style::REGION,
    };
    // A recording that keeps failing takes the place of the name.
    let (symbol, words, color) = match bar.stalled {
        true => (&style::ALERT, "Can’t capture the screen".to_owned(), style::HIDDEN_INK),
        false => (symbol, bar.title.clone(), style::PAPER),
    };
    let name = format!("Sharing {}, change what you share", bar.title);
    let name = if bar.stalled { format!("{words}. {name}") } else { name };
    let base = row().h(36.0).px(8.0).gap(8.0).items_center().radius(7.0).hover_fill(paint(style::HOVER));
    style::pressable(base, "source", name)
        .help(words.clone())
        .child(style::glyph(symbol, 18.0, color))
        .child(style::label(words, style::CONTROL, color).max_w(layout::source_room(bar.room, bar.eye_width())).truncate())
        .child(style::glyph(&style::FLIP, 15.0, style::SECONDARY))
        .on_press(|bar: &mut Bar| bar.run(Action::ChangeSource))
}

/// The thin line between groups of buttons.
fn divider() -> El {
    el().size(1.0, 18.0).fill(paint(style::RULE))
}

fn middle(bar: &Bar) -> El {
    let on = bar.outline;
    let base = row().h(36.0).px(8.0).gap(10.0).items_center().radius(7.0).hover_fill(paint(style::HOVER));
    let outline = style::pressable(base, "outline", "Outline on screen")
        .role("switch")
        .checked(on)
        .press_scale(1.0)
        .press_group()
        .child(glyph(if on { &style::OUTLINE } else { &style::OUTLINE_OFF }, 18.0))
        .child(style::label("Outline", style::CONTROL, style::PAPER).a11y_hidden())
        .child(style::switch_track(on))
        .on_press(|bar: &mut Bar| {
            bar.outline = !bar.outline;
            bar.run(Action::ToggleOutline);
        });

    let clear = button("clear", "Clear ink", 36.0).child(glyph(&style::ERASE, 20.0));
    let clear = match bar.inked {
        true => clear.on_press(|bar: &mut Bar| bar.run(Action::ClearInk)),
        false => clear.disabled(true).opacity(0.36),
    };

    let count = bar.snapshots;
    let name = if count == 0 { "Snapshots".to_string() } else { format!("Snapshots, {count}") };
    let base = row().h(COMPACT).min_w(36.0).px(8.0).gap(6.0).center().radius(7.0).hover_fill(paint(style::HOVER));
    let snapshots = style::pressable(base, "snapshots", name)
        .help("Snapshots")
        .expanded(bar.motion.line())
        .child(glyph(&style::SNAPSHOTS, 20.0))
        .children((count > 0).then(|| {
            style::label(count.to_string(), style::CONTROL.features("tnum"), style::PAPER).a11y_hidden()
        }))
        .on_press(|bar: &mut Bar| bar.run(Action::Snapshots));
    let snapshots = if bar.motion.line() { snapshots.fill(paint(style::HOVER)) } else { snapshots };

    row()
        .key("middle")
        .absolute(0.0, 0.0)
        .size(layout::middle_width(bar.room), 36.0)
        .gap(if layout::stacked(bar.room) { 6.0 } else { 16.0 })
        .items_center()
        .child(outline)
        .child(clear)
        .child(divider())
        .child(snapshots)
}

fn end(bar: &Bar) -> El {
    let labelled = layout::labelled(bar.room);
    let base = row().h(36.0).px(if labelled { 10.0 } else { 9.0 }).gap(9.0).center().radius(7.0);
    let stop = style::pressable(base.hover_fill(paint(style::HOVER)), "stop", "Stop sharing")
        .help("Stop sharing")
        .child(glyph(&style::STOP, 16.0))
        .children(labelled.then(|| style::label("Stop sharing", style::CONTROL, style::PAPER).a11y_hidden()))
        .on_press(|bar: &mut Bar| bar.run(Action::StopSharing));
    let hide = button("hide", "Hide bar", 36.0)
        .child(glyph(&style::AWAY, 20.0))
        .on_press(|bar: &mut Bar| bar.run(Action::HideBar));
    row()
        .key("end")
        .absolute(0.0, 0.0)
        .size(layout::end(bar.room), 36.0)
        .gap(6.0)
        .items_center()
        .justify_end()
        .child(stop)
        .child(divider())
        .child(hide)
}
