//! One snapshot at a time over the whole area it is given, with what can be done with it.

use std::borrow::BorrowMut;

use rune::{El, SurfaceFit, Tx, el, row, text};

use super::art::{self, Look};
use super::clothesline::{Action, Clothesline};
use super::theme::{self, color};

pub fn view<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline, [width, height]: [f32; 2]) -> El {
    let room = height - theme::ABOVE - theme::BELOW;
    let picture = line.current().map(|shot| {
        // Never enlarged: a small picture stays sharp.
        let fit = ((width - 2.0 * theme::SIDES) / shot.width as f32).min(room / shot.height as f32).min(1.0);
        let size = (shot.width as f32 * fit, shot.height as f32 * fit);
        let id = shot.id;
        // Its preview stands in until the picture is decoded.
        let pixels = line.full.as_ref().filter(|(full, _)| *full == id).map(|(_, full)| full).or(line.prints.get(&id).map(|print| &print.picture));
        let picture = el()
            .key(format!("large-{id}"))
            .size(size.0, size.1)
            .transition(theme::grow(0.94))
            .label(format!("Snapshot, {} by {} pixels", shot.width, shot.height))
            .on_press(|_: &mut S| {})
            .drag_out(move |state: &S| state.borrow().drag_item(id))
            .drag_threshold(4.0);
        match pixels {
            Some(pixels) => picture.pixels_fit(pixels, SurfaceFit::Fill),
            None => picture,
        }
    });
    el().key("viewer")
        .absolute(0.0, 0.0)
        .size(width, height)
        .fill(color(theme::BACKDROP))
        .transition(theme::fade())
        .hit()
        .role("dialog")
        .label("Snapshot viewer")
        // Escape is the modal's: the line's keys never get it here.
        .modal_tx(false, |state: &mut S, tx: &mut Tx| state.borrow_mut().escape_viewer(tx))
        .on_press(|state: &mut S, tx: &mut Tx| state.borrow_mut().close_viewer(tx.focus_visible(), tx))
        .child(
            el().absolute(theme::SIDES, theme::ABOVE)
                .size(width - 2.0 * theme::SIDES, room)
                .center()
                .children(picture),
        )
        .child(row().absolute(0.0, height - 69.0).w(width).justify_center().child(menu::<S>(line)))
}

fn menu<S: BorrowMut<Clothesline> + 'static>(line: &Clothesline) -> El {
    let index = line.shots.iter().position(|shot| shot.id == line.selected).unwrap_or(0);
    let id = line.selected;
    let item = |key: &str, name: &str, symbol, look: Look, enabled: bool| {
        art::button(key, name, symbol, look, enabled).size(40.0, 36.0).radius(10.0)
    };
    let step = |key, name, symbol, enabled, delta| {
        let button = item(key, name, symbol, Look::Quiet, enabled);
        match enabled {
            true => button.on_press(move |state: &mut S, tx: &mut Tx| state.borrow_mut().step(delta, tx.focus_visible(), tx)),
            false => button,
        }
    };
    let (number, total) = (index + 1, line.shots.len());
    let position = row()
        .min_w(48.0)
        .center()
        .label(format!("{number} of {total}"))
        .child(text(format!("{number}/{total}")).font(theme::COUNT).color(color(theme::TEXT)).a11y_hidden());
    let action = |action: Action, look| {
        let key = match action {
            Action::Copy => "viewer-copy",
            Action::Save => "viewer-save",
        };
        let (symbol, name) = line.face(id, action);
        item(key, name, symbol, look, true)
            .on_press(move |state: &mut S, tx: &mut Tx| state.borrow_mut().run::<S>(action, id, tx))
    };
    let undo = (line.removed > 0).then(|| {
        item("viewer-undo", "Undo delete", &art::UNDO, Look::Quiet, true)
            .transition(theme::grow(0.6))
            .on_press(|state: &mut S, tx: &mut Tx| state.borrow_mut().undo(tx.focus_visible(), tx))
    });

    let surface = row()
        .key("menu")
        .padding(6.0)
        .gap(4.0)
        .items_center()
        .radius(16.0)
        .fill(color(theme::RAISED))
        .border(1.0, color(theme::EDGE))
        .animate_layout()
        .frame_motion(theme::MOVE)
        .transition(theme::rise(14.0))
        .on_press(|_: &mut S| {})
        .child(step("viewer-previous", "Previous snapshot", &art::LEFT, index > 0, -1))
        .child(position)
        .child(step("viewer-next", "Next snapshot", &art::RIGHT, number < total, 1))
        .child(art::separator())
        .child(action(Action::Copy, Look::Primary))
        .child(action(Action::Save, Look::Quiet))
        .child(
            item("viewer-delete", "Delete", &art::TRASH, Look::Quiet, true)
                .on_press(move |state: &mut S, tx: &mut Tx| state.borrow_mut().remove(id, tx.focus_visible(), tx)),
        )
        .children(undo)
        .child(art::separator())
        .child(
            item("viewer-close", "Close viewer", &art::CLOSE, Look::Quiet, true)
                .on_press(|state: &mut S, tx: &mut Tx| state.borrow_mut().close_viewer(tx.focus_visible(), tx)),
        );
    art::lifted(surface, theme::MENU_SHADOW)
}
