//! How the clothesline looks: its header, the cord and the prints hanging by their pegs.

use std::borrow::BorrowMut;
use std::sync::Arc;

use rune::{El, SurfaceFit, Tx, col, el, icon, row, spacer, text};

use super::art::{self, Look};
use super::clothesline::{Action, Clothesline, print_key, resting_tilt};
use super::theme::{self, color};
use super::{Snapshot, layout};
use crate::control::style;

pub fn view<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline) -> El {
    let strip = line.strip();
    let width = strip.width;
    let inner = width - 2.0;
    // Under the prints: pulling the bare cord runs the row.
    let cord = el()
        .key("pull")
        .absolute(0.0, theme::HEADER)
        .size(inner, theme::PANEL_HEIGHT - 2.0 - theme::HEADER)
        .on_drag(|state: &mut S, drag, tx: &mut Tx| state.borrow_mut().pull(drag, tx));
    let content = el()
        .key("content")
        .absolute(0.0, 0.0)
        .size(inner, theme::PANEL_HEIGHT - 2.0)
        .clip_rounded(theme::PANEL_RADIUS - 1.0)
        .child_exit(if line.rearranged { theme::rise(16.0) } else { rune::Transition::none() })
        .child(cord)
        .child(header::<S>(line, inner))
        .child(art::cord(inner));
    let content = if line.shots.is_empty() {
        content.child(empty(inner))
    } else {
        content.children((0..line.shots.len()).filter_map(|index| print::<S>(line, index)))
    };
    let surface = el()
        .size(width, theme::PANEL_HEIGHT)
        .animate_layout()
        .frame_motion(theme::MOVE)
        .radius(theme::PANEL_RADIUS)
        .fill(color(theme::SURFACE))
        .border(1.0, color(theme::EDGE))
        .role("group")
        .label("Snapshots")
        .on_hover_change(|state: &mut S, over, tx: &mut Tx| {
            if !over {
                state.borrow_mut().thaw(tx);
            }
        })
        // On either axis, anywhere over the line.
        .on_wheel(|state: &mut S, event, tx: &mut Tx| {
            state.borrow_mut().wheel(event, tx);
            true
        })
        .child(content);
    art::lifted(surface, theme::LINE_SHADOW)
}

fn header<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline, width: f32) -> El {
    let mark = el().help("Kept until you quit Strayink").child(style::lockup(98.0));
    let count = text(line.count.to_string()).font(theme::COUNT).color(color(theme::MUTED));
    let undo = (line.removed > 0).then(|| {
        let name = if line.removed == 1 { "Undo delete" } else { "Undo clear all" };
        art::button("undo", name, &art::UNDO, Look::Quiet, true)
            .transition(theme::grow(0.6))
            .on_press(|state: &mut S, tx: &mut Tx| state.borrow_mut().undo(tx.focus_visible(), tx))
    });
    let clear = (!line.shots.is_empty()).then(|| {
        art::button("clear", "Clear all snapshots", &art::TRASH, Look::Quiet, true)
            .on_press(|state: &mut S, tx: &mut Tx| {
                let line: &mut Clothesline = state.borrow_mut();
                line.clear(tx);
                line.animate(tx);
            })
    });
    let close = art::button("close", "Close snapshots", &art::CLOSE, Look::Quiet, true)
        .on_press(|state: &mut S| state.borrow_mut().close());

    let buttons = row()
        .gap(3.0)
        .items_center()
        .children(undo)
        .children(clear)
        .children((!line.shots.is_empty()).then(art::separator))
        .child(close);
    row()
        .key("header")
        .absolute(0.0, 0.0)
        .size(width, theme::HEADER)
        .pl(19.0)
        .pr(12.0)
        .pt(2.0)
        .gap(9.0)
        .items_center()
        .child(mark)
        .child(count)
        .child(spacer())
        .child(buttons)
}

/// What hangs from the cord's middle while there is nothing else.
fn empty(width: f32) -> El {
    col()
        .key("empty")
        .absolute(0.0, 108.0)
        .w(width)
        .items_center()
        .gap(12.0)
        .transition(theme::fade())
        .child(icon(&art::CAMERA, 34.0).color(color(theme::MUTED)))
        .child(text("No snapshots yet").font(theme::EMPTY).color(color(theme::MUTED)))
        .child(art::peg().absolute(width / 2.0 - art::PEG.0 / 2.0, -46.0).rotate(theme::PEG_TILT[0] * theme::RADIANS))
}

/// A print with its peg, its caption and the zone around them, bound to where the line has it.
/// `None` for one that doesn't exist now.
fn print<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline, index: usize) -> Option<El> {
    let shot = &line.shots[index];
    let id = shot.id;
    let [width, height] = layout::print_size(shot.width, shot.height);
    let at = line.prints.get(&id)?;
    let hot = line.is_hot(id);
    let pivot = -theme::PIVOT / height;
    let straight = if hot { -resting_tilt(id) } else { 0.0 };
    let scale = if hot { theme::LIFT } else { 1.0 };

    let paper = paper::<S>(line, shot, width, height)
        .origin(0.5, pivot)
        .rotate(straight)
        .rotate_motion(theme::SETTLE)
        .scale(scale)
        .scale_motion(theme::SETTLE);
    let peg_tilt = theme::PEG_TILT[id as usize % theme::PEG_TILT.len()] * theme::RADIANS;
    let swing = el()
        .key("swing")
        .size(width, height)
        .origin(0.5, pivot)
        .live_rotation(&at.angle)
        .child(paper)
        .child(art::peg().absolute(width / 2.0 - art::PEG.0 / 2.0, -23.0).rotate(peg_tilt));
    let hanging = el()
        .key("hanging")
        .absolute(theme::SLOT_SIDE, 0.0)
        .live_offset(&at.hang)
        .size(width, height)
        .child(swing);

    // The caption and the buttons fade into each other.
    let below = if hot { quick::<S>(line, id) } else { caption(shot) };
    let below = below.absolute(0.0, theme::CAPTION - theme::ZONE.0).w(width + 2.0 * theme::SLOT_SIDE).transition(theme::fade());
    let slot = el().key(format!("slot-{id}"));
    let slot = if line.appeared.contains(&id) { slot } else { slot.mount_whole() };
    let slot = slot
        .absolute(0.0, theme::ZONE.0)
        .live_offset(&at.slot)
        .size(width + 2.0 * theme::SLOT_SIDE, theme::ZONE.1 - theme::ZONE.0)
        .live_opacity(&at.presence)
        .transition(theme::rise(16.0))
        .on_hover_change(move |state: &mut S, over, tx: &mut Tx| state.borrow_mut().hover(id, over, tx))
        .child(hanging)
        .child(below);
    Some(slot)
}

/// The framed picture, which is also the button that opens it.
fn paper<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline, shot: &Arc<Snapshot>, width: f32, height: f32) -> El {
    let id = shot.id;
    let index = line.shots.iter().position(|other| other.id == id).unwrap_or(0);
    let kind = match shot.kind {
        super::Kind::Screen => "screen",
        super::Kind::Window => "window",
        super::Kind::Region => "region",
    };
    let name = format!(
        "Snapshot {} of {}, {kind}, {}, {} by {} pixels",
        index + 1,
        line.shots.len(),
        shot.time,
        shot.width,
        shot.height,
    );
    let mut picture = el()
        .size(width - 6.0, height - 6.0)
        .radius(4.0)
        .clip_rounded(4.0)
        .fill(color(theme::MATTE));
    if let Some(print) = line.prints.get(&id) {
        picture = picture.child(el().w_full().h_full().pixels_fit(&print.picture, SurfaceFit::Fit));
    }
    let paper = el()
        .key(print_key(id))
        .size(width, height)
        .padding(3.0)
        .radius(7.0)
        .fill(color(theme::WHITE))
        .role("button")
        .label(name)
        // One tab stop among the prints: the arrows move it.
        .focusable(line.selected == id)
        .press_on_return()
        .focus_ring(2.0, 6.0, color(theme::WHITE))
        .on_focus_change(move |state: &mut S, focused, tx: &mut Tx| {
            let line: &mut Clothesline = state.borrow_mut();
            // A click focuses it too, but then the pointer says whether it is in use.
            line.focus(id, 0, focused && tx.focus_visible());
            if focused {
                line.selected = id;
            } else {
                line.leave(tx);
            }
        })
        .on_press(move |state: &mut S, tx: &mut Tx| state.borrow_mut().open_viewer(id, tx))
        .drag_out(move |state: &S| state.borrow().drag_item(id))
        .drag_threshold(4.0)
        .child(picture);
    art::lifted(paper, theme::PRINT_SHADOW)
}

/// What was shared and when.
fn caption(shot: &Snapshot) -> El {
    row()
        .key("caption")
        .h(32.0)
        .gap(6.0)
        .center()
        .child(icon(art::kind_icon(shot.kind), 15.0).color(color(theme::MUTED)))
        .child(text(shot.time.clone()).font(theme::SMALL).color(color(theme::MUTED)))
}

/// The buttons that take the place of the caption.
fn quick<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline, id: u64) -> El {
    let action = |action: Action| {
        let (part, key) = match action {
            Action::Copy => (1, "copy"),
            Action::Save => (2, "save"),
        };
        let (symbol, name) = line.face(id, action);
        art::button(&format!("{key}-{id}"), name, symbol, Look::Raised, true)
            .on_focus_change(move |state: &mut S, focused, tx: &mut Tx| {
                let line: &mut Clothesline = state.borrow_mut();
                line.focus(id, part, focused && tx.focus_visible());
                if !focused {
                    line.leave(tx);
                }
            })
            .on_press(move |state: &mut S, tx: &mut Tx| state.borrow_mut().run::<S>(action, id, tx))
    };
    row().key("quick").h(32.0).gap(3.0).center().child(action(Action::Copy)).child(action(Action::Save))
}
