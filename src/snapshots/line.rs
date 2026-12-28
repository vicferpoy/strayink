//! How the clothesline looks: its header, the cord, the prints hanging by their pegs and the
//! scrollbar. Each thing is built where it is at rest and moved by the values of `Live`.

use std::sync::Arc;

use rune::{Anim, Cursor, El, Icon, SurfaceFit, Tx, col, el, row, spacer, text};

use super::art;
use super::clothesline::{Action, Clothesline, Embeds, drag_item, peg_tilt, print_size, resting_tilt};
use super::theme::{self, color};
use super::{Kind, Snapshot};
use crate::control::style::{self, paint};

pub fn view<S: Embeds>(line: &Clothesline, empty: &'static str) -> El {
    let setting = line.setting;
    let (width, depth) = (line.width, setting.depth[1]);
    // Under the prints: pulling the bare cord runs the row.
    let pull = line.scrolls().then(|| {
        el().key("pull")
            .absolute(0.0, setting.header)
            .size(width, setting.scrub[0] - setting.header)
            .cursor(Cursor::Grab)
            .on_drag(|state: &mut S, drag, tx: &mut Tx| scrolled(state, tx, |line| line.pull(drag)))
    });
    let slot = setting.cord + theme::SLOT;
    let wire = rune::canvas_live(&line.wire).key("wire").absolute(0.0, 0.0).size(width, slot).a11y_hidden();
    // The cord and the prints come down from behind what is above together.
    let rail = el()
        .key("rail")
        .absolute(0.0, 0.0)
        .size(width, depth)
        .live_offset(&line.rail)
        .children(pull)
        .child(wire)
        .children(line.shots.iter().filter_map(|shot| print::<S>(line, shot)))
        .children(line.leaving().filter_map(|shot| print::<S>(line, shot)).map(El::inert));
    let empty = line.shots.is_empty().then(|| {
        row()
            .key("empty")
            .transition(theme::fade())
            .absolute(0.0, setting.cord + theme::EMPTY_Y)
            .w(width)
            .justify_center()
            .live_opacity(&line.readout)
            .child(style::label(empty, style::PROSE, style::SECONDARY))
    });
    el().key("line")
        .size(width, depth)
        .role("group")
        .label("Snapshots")
        .on_wheel(|state: &mut S, event, tx: &mut Tx| {
            scrolled(state, tx, |line| line.wheel(event));
            true
        })
        .children((setting.header > 0.0).then(|| {
            el().key("edge").absolute(18.0, 0.0).size(width - 36.0, 1.0).fill(paint(style::RULE))
        }))
        .child(rail)
        .children((setting.header > 0.0).then(|| header::<S>(line)))
        .children(empty)
        .children(line.scrolls().then(|| scrollbar::<S>(line)))
}

/// A change that only moves the row, which builds nothing again unless the header changes.
fn scrolled<S: Embeds>(state: &mut S, tx: &mut Tx, change: impl FnOnce(&mut Clothesline)) {
    let line = state.line_mut();
    let arrived = line.arrived;
    change(line);
    if line.arrived == arrived && !line.reduced() {
        tx.live_only();
    }
    state.moved(tx);
}

/// A handler that changes the line and lets it move.
fn act<S: Embeds>(change: impl Fn(&mut Clothesline) + 'static) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |state: &mut S, tx: &mut Tx| {
        change(state.line_mut());
        state.moved(tx);
    }
}

/// A square button with only its symbol. Add its handler.
fn button(key: &str, name: &str, symbol: &'static Icon) -> El {
    let base = row().size(32.0, 32.0).center().radius(7.0).hover_fill(paint(style::HOVER));
    style::pressable(base, key, name.to_owned()).help(name.to_owned()).child(style::glyph(symbol, 18.0, style::PAPER))
}

/// A button with words, `light` for the one that keeps things as they are.
fn word(key: &str, words: String, light: bool) -> El {
    let (ground, ink) = if light { (style::PAPER, style::GROUND) } else { (style::SURFACE, style::PAPER) };
    let base = row().h(32.0).px(12.0).center().radius(7.0).fill(paint(ground));
    let base = if light { base } else { base.hover_fill(paint(style::HOVER)) };
    style::pressable(base, key, words.clone()).child(style::label(words, style::CONTROL, ink).a11y_hidden())
}

/// What can be done with all of the line: answering whether to clear it, or else going to what is
/// new, Undo and Clear all.
pub fn actions<S: Embeds>(line: &Clothesline) -> Vec<El> {
    if line.confirming {
        let count = line.shots.len();
        let question = format!("Clear {count} snapshot{}?", if count == 1 { "" } else { "s" });
        return vec![
            style::label(question, style::CONTROL, style::PAPER).mx(4.0),
            word("keep", "Cancel".into(), true).on_press(act::<S>(|line| line.ask(false))),
            word("confirm", "Clear".into(), false).ml(4.0).on_press(act::<S>(Clothesline::clear)),
        ];
    }
    let newest = (line.arrived > 0)
        .then(|| word("latest", format!("{} new", line.arrived), false).on_press(act::<S>(Clothesline::latest)));
    let undo = (line.removed > 0).then(|| {
        let name = if line.removed == 1 { "Undo delete" } else { "Undo clear all" };
        button("undo", name, &style::UNDO).on_press(act::<S>(Clothesline::undo))
    });
    let clear = (!line.shots.is_empty())
        .then(|| button("clear-all", "Clear all snapshots", &style::TRASH).on_press(act::<S>(|line| line.ask(true))));
    [newest, undo, clear].into_iter().flatten().collect()
}

/// How long snapshots last, while nothing else is said about them.
pub fn kept(line: &Clothesline) -> Option<El> {
    (!line.confirming && line.removed == 0 && line.arrived == 0)
        .then(|| style::label("Kept until you quit", style::SMALL, style::SECONDARY))
}

fn header<S: Embeds>(line: &Clothesline) -> El {
    let title = style::label("Snapshots", theme::TITLE, style::PAPER);
    let close = (!line.confirming)
        .then(|| button("close-line", "Close snapshots", &style::CLOSE).on_press(|state: &mut S| state.line().close()));
    let actions = row().gap(4.0).items_center().children(actions::<S>(line)).children(close);
    row()
        .key("header")
        .absolute(0.0, 1.0)
        .size(line.width, line.setting.header - 1.0)
        .pl(18.0)
        .pr(12.0)
        .gap(12.0)
        .items_center()
        .live_opacity(&line.titles)
        .child(title)
        .children(kept(line).filter(|_| line.width >= 528.0))
        .child(spacer())
        .child(actions)
}

fn scrollbar<S: Embeds>(line: &Clothesline) -> El {
    let (track, handle) = (line.track_width(), line.handle_width());
    let [top, height, middle] = line.setting.scrub;
    el().key("scrub")
        .absolute(theme::TRACK_SIDE, top)
        .size(track, height)
        .cursor(Cursor::ResizeEw)
        .role("scrollbar")
        .label("Browse snapshots")
        .live_opacity(&line.scroller)
        .on_drag(|state: &mut S, drag, tx: &mut Tx| scrolled(state, tx, |line| line.scrub(drag)))
        .child(el().absolute(0.0, middle - 1.5).size(track, 3.0).fill(paint(theme::TRACK)))
        .child(el().absolute(0.0, middle - 3.5).size(handle, 7.0).radius(2.0).fill(paint(theme::HANDLE)).live_offset(&line.handle))
}

/// A print with its peg and, level under it, when it was taken or what can be done with it. `None`
/// for one that doesn't exist now.
fn print<S: Embeds>(line: &Clothesline, shot: &Arc<Snapshot>) -> Option<El> {
    let id = shot.id;
    let [width, height] = print_size(shot.width, shot.height);
    let at = line.prints.get(&id)?;
    let hot = line.is_hot(id);
    let pivot = -theme::PIVOT / height;
    let straight = if hot { -resting_tilt(id) } else { 0.0 };
    let scale = if hot { theme::LIFT } else { 1.0 };

    let ring = (line.cursor == Some(id)).then(|| {
        el().absolute(-5.0, -5.0).size(width + 10.0, height + 10.0).radius(11.0).border(2.0, paint(style::PAPER))
    });
    let paper = el()
        .key(format!("paper-{id}"))
        .size(width, height)
        .live_offset(&at.fall)
        .origin(0.5, pivot)
        .rotate(straight)
        .rotate_motion(theme::SETTLE)
        .scale(scale)
        .scale_motion(theme::SETTLE)
        .child(paper::<S>(line, shot, width, height))
        .children(ring)
        // Its paper is in the viewer. It goes and comes back between two frames, never fading.
        .opacity(if line.away == Some(id) { 0.0 } else { 1.0 })
        .opacity_motion(Anim::INSTANT);
    let swing = el()
        .key("swing")
        .size(width, height)
        .origin(0.5, pivot)
        .live_rotation(&at.angle)
        .child(paper)
        .child(art::peg().absolute(width / 2.0 - art::PEG.0 / 2.0, -art::PEG_ABOVE).rotate(peg_tilt(id)));
    let hanging = el()
        .key("hanging")
        .absolute(theme::SLOT_SIDE, theme::PRINT_Y - theme::SLOT)
        .live_offset(&at.drop)
        .size(width, height)
        .child(swing);

    // The caption and the buttons fade into each other.
    let below = if hot { quick::<S>(line, id) } else { caption(shot) };
    let below = below.transition(theme::fade());
    let below = col()
        .absolute(0.0, theme::CAPTION - theme::SLOT)
        .size(width + 2.0 * theme::SLOT_SIDE, 32.0)
        .items_center()
        .live_opacity(&line.readout)
        .child(below);
    let slot = el()
        .key(format!("slot-{id}"))
        // Scrolling into sight never fades a print in.
        .mount_whole()
        .absolute(0.0, line.setting.cord + theme::SLOT)
        .size(width + 2.0 * theme::SLOT_SIDE, theme::SLOT_END - theme::SLOT)
        .live_offset(&at.slot)
        .live_opacity(&at.opacity)
        .on_hover_change(move |state: &mut S, over, tx: &mut Tx| {
            // Prints passing under the pointer don't change.
            if !state.line().calm() {
                tx.live_only();
            }
            if state.line_mut().hover(id, over) {
                state.moved(tx);
            }
        })
        .child(hanging)
        .child(below);
    Some(slot)
}

/// The framed picture, which is also the button that opens it.
fn paper<S: Embeds>(line: &Clothesline, shot: &Arc<Snapshot>, width: f32, height: f32) -> El {
    let id = shot.id;
    let index = line.index(id).unwrap_or(0);
    let kind = match shot.kind {
        Kind::Screen => "screen",
        Kind::Window => "window",
        Kind::Region => "region",
    };
    let name = format!(
        "Snapshot {} of {}, {kind}, {}, {} by {} pixels",
        index + 1,
        line.shots.len(),
        shot.time,
        shot.width,
        shot.height,
    );
    let mut picture =
        el().size(width - 6.0, height - 6.0).radius(4.0).clip_rounded(4.0).fill(color(theme::MATTE));
    if let Some(print) = line.prints.get(&id) {
        picture = picture.child(el().w_full().h_full().pixels_fit(&print.picture, SurfaceFit::Fit));
    }
    let paper = el()
        .key("picture")
        .size(width, height)
        .padding(3.0)
        .radius(7.0)
        .fill(color(theme::WHITE))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name)
        .on_press(move |state: &mut S, tx: &mut Tx| state.open(id, false, tx))
        .drag_threshold(4.0)
        .child(picture);
    #[cfg(target_os = "linux")]
    if S::OVERLAY {
        return art::lifted(crate::bar::snapshot_drag::<S>(paper, shot.clone()), theme::PRINT_SHADOW);
    }
    let dragged = shot.clone();
    let paper = paper.drag_out(move |_: &S| {
        #[cfg(target_os = "linux")]
        crate::linux::kwin::control_drag(true);
        Some(drag_item(&dragged))
    });
    #[cfg(target_os = "linux")]
    let paper = paper.on_drag_end(|_: &mut S, _, _| crate::linux::kwin::control_drag(false));
    art::lifted(paper, theme::PRINT_SHADOW)
}

/// What was shared and when.
fn caption(shot: &Snapshot) -> El {
    row()
        .key("caption")
        .h(32.0)
        .gap(6.0)
        .center()
        .child(style::glyph(art::kind_icon(shot.kind), 16.0, style::SECONDARY))
        .child(text(shot.time.clone()).font(theme::SMALL).color(paint(style::SECONDARY)))
}

/// The buttons that take the place of the caption.
fn quick<S: Embeds>(line: &Clothesline, id: u64) -> El {
    let action = |action: Action| {
        let key = match action {
            Action::Copy => "copy",
            Action::Save => "save",
        };
        let (symbol, name) = line.face(id, action);
        button(&format!("{key}-{id}"), name, symbol)
            .w(34.0)
            .fill(color(theme::MATTE))
            .on_press(move |state: &mut S, tx: &mut Tx| {
                state.line_mut().run::<S>(action, id, tx);
                state.moved(tx);
            })
    };
    let delete = button(&format!("delete-{id}"), "Delete snapshot", &style::TRASH)
        .w(34.0)
        .fill(color(theme::MATTE))
        .on_press(act::<S>(move |line| line.remove(id)));
    row().key("quick").h(32.0).gap(3.0).center()
        .child(action(Action::Copy))
        .child(action(Action::Save))
        .child(delete)
}
