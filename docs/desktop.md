# The computer's interface

The control window is in `src/control/`, the bar in `src/bar/`, the snapshots in `src/snapshots/` and the
icon next to the clock in `src/tray.rs`. For what they show and how they move, see
[DESIGN.md](../DESIGN.md).

- **Everything the controls do is an `Action`** in `src/actions.rs`. The window, the bar and the tray icon
  only run them, and follow what is shared through its watches, so that a change made in one shows in the
  others.
- **The window hides only if the tray icon is there to bring it back** (`Tray::host_shown`). Without it,
  closing the window quits. Otherwise only Quit ends the app, and it always ends the process.
- **An overlay that is changed from outside its window needs `Tx::animated`**, or Rune applies the change
  without motion.
- **Linux sessions (`src/linux/control.rs`) use a `760 × 520` minimum control size and omit the
  overlay and the bar in window mode.** Below `640` height, opening the snapshots line hides the
  underlying page until the line closes, and the header's device button closes the line. In window
  sessions the control window stays open when a device connects, the tray menu omits **Show bar**
  and **Hide bar**, and **Show presentation window** opens a separate borderless
  `Strayink presentation` window (`SharedWindowSpec`, dragged by its content, resized from its
  edges and closed with `Escape`) that composites the permitted clean frame and `Layers` with no
  controls, showing no background image while capture is paused with zero connected devices and
  resuming when one reconnects. While `kwin::checking()` is active for a Plasma monitor or region
  check, the movable, resizable control window, overlay, bar and bar photo viewer all draw
  `kwin::marker()`. On Plasma monitor or region sessions, the tray icon's menu is drawn by the
  desktop shell outside Strayink's PID and is not excluded from monitor capture.
- **On Wayland, a second launch brings the control window forward when started from a desktop
  launcher or the tray icon.** From a terminal without an activation token, the desktop may only
  mark it in the taskbar. Linux release builds require `zenity` or `kdialog` on `PATH` for fatal
  startup `MessageDialog` alerts in `src/failure.rs`.

## Motion

- What moves is built once and moved by `Live` values. A movement sets them once per frame
  (`Bar::publish`, `Clothesline::publish`) and asks for the next frame. Only a change of what is shown
  builds the view again. Once still, it stops asking for frames.
- `src/spring.rs` has the fixed steps. `bar::Motion`, `drawer::Depth` and `rope.rs` take them, and have no
  clock and no UI. The step never grows: the cord is close to the fastest thing it can follow.
- What is drawn is a blend of the last two steps, or a display faster than the steps repeats frames. Read
  positions through what shows them (`Motion::unfolded`, `Depth::shown`, `Rope::pose`), and set the moment
  (`Clothesline::show_at`) before reading.

## The bar

- Only its surface takes clicks (`.hit()`).
- It never takes the keyboard, not even for the line of snapshots. While the line is out, a window of one
  point (`src/bar/keys.rs`) has it, and losing it there is how a press elsewhere takes the line back. When
  the line closes, the window that was in front gets the keyboard back.
- Windows activates the bar anyway on a press while that window has the keyboard, so the line goes back
  only when neither has the focus. Never change the focus during a press: it cancels the click or drag.

## Snapshots

- `Clothesline` is a piece that another view embeds, in the window and in the bar. The view implements
  `Embeds` and gives it a `Host`.
- Every way to delete a print uses the same `remove`. A departing print takes no input and puts no weight
  on the cord. Keep its motion until rest, so that Undo can reverse it.
- `Clothesline::pose` repeats where `line.rs` puts a print. Change them together.
- The photo viewer (`viewer.rs`) has no snapshots of its own: its host sends it what to show and hears
  what is done in it. The hosts are `src/control/shelf.rs`, inside the window, and `src/bar/viewing.rs`,
  in another window over the whole display.
- From the bar, a picture passes between two windows in order, so that it is never missing or seen twice:
  the viewer draws over the print and is presented, the bar takes the paper away and is presented, and only
  then does the picture move. Coming back is the same backwards.
