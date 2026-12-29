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
- **The control window fits to the display's work area (`480 × 328` minimum) and switches to a
  single scrolling column below `820` width or `640` height (`State::compact`).** In compact mode,
  opening the snapshots line hides the underlying page until the line closes (closing on backdrop
  clicks, the bar's `Change` or connect actions, the header's device button, source loss or stop, or
  last-device disconnect on `Session`, and deferring focus to hidden targets with
  `Tx::focus_when_shown`), and below `820` width with the line out the header stacks its inline
  snapshot actions onto a second row. On compact `Session` (`session::compact`), **Stop sharing**
  stays fixed below the scrolling controls while at least one device is connected (including while
  adding another device), vertical gaps tighten below `257` room height (`333` window height) or
  below `424` room height (`500` window height) with a connected device, and `connected::view` also
  shrinks switch rows to `36` high in that connected case. The network pairing link refreshes from
  the current non-loopback IPv4 route on session and network changes. Without one, `src/control/pair.rs`
  replaces the QR code and compact **Copy link** with an offline notice, and pairing copy actions
  report clipboard failures as well as success. When online, compact `pair::code` scales the QR code
  between `152` and `208` from the available height and adds **Copy link** beside **Over USB**.
  **Over USB** swaps the panel in place for the `Computer` command and `Device` link copy rows.
  **Done** or `Escape` returns focus to whichever control opened pairing when a device is connected,
  or back from **Over USB** before first connection, and compact pointer input scrolls the active
  pairing view into sight. Cancelling a region drag restores the prior selection across displays and
  moves focus back only on `Escape`.
  When `Canvas::stalled` is active, `session::details` replaces the source privacy note with
  “Can’t capture the screen. Trying again…” in `HIDDEN_INK` until a clean frame arrives or the last
  device disconnects. In `src/bar/layout.rs`, when `open_width < 860` (`layout::stacked`), the
  unfolded bar stacks into two rows (`88` high, or `74` high when `layout::short` is true),
  reserving room for either the ink switch or the wider lost-device notice so losing a device never
  shifts the snapshots drawer. When `layout::short` finds less height than the tools plus
  `Clothesline::DEEPEST` (allowing `48` points on Linux because Wayland `work_area` covers the
  whole output, and leaving the bar draggable anywhere), `Clothesline::fit_bar` uses
  `theme::SHORT_BAR` (`240` or `254` deep, cord at `42` in `src/snapshots/theme.rs`).
- **Linux window sessions (`src/linux/control.rs`) omit the overlay and the bar, keep the control
  window open when a device connects, and omit Show bar and Hide bar from the tray menu.** Choosing
  or returning to `Screen` or `Region` queries KWin 6.6+ and the private temporary directory
  asynchronously before showing the chooser action, and cancelling or finishing a portal attempt
  returns focus to the selected mode tab. For a
  portal window choice, `choose_portal` hides the control window before opening the portal session
  so Strayink's windows stay unmapped through the first verified frame, without running
  `kwin::checking()`. Across all active Linux sessions (window, screen and region), **Show
  presentation window** opens a separate borderless `Strayink presentation` window
  (`SharedWindowSpec`, dragged by its content, resized from its edges and closed with `Escape`)
  bound to the current `Permit` (`Desktop::audience`, deferring reopen until `on_close` if a
  previous handle is still closing). It composites the permitted clean frame and
  `Layers::presentation()` (omitting the shared-area outline and controls), converts only changed
  rectangles into straight RGBA in place (`Picture::present` via `Pixels::update_rects`), keeps the
  last clean frame during a Plasma preview pause, and clears its background image while capture
  sleeps with zero connected devices, resuming when one reconnects. On Plasma monitor or region
  sessions, opening or closing `Strayink presentation` pauses capture through `permit.presentation`
  to re-verify KWin exclusion and the three-frame marker check, preserving any active pause notice
  until the next clean frame arrives. During Plasma monitor or region verification
  (`kwin::checking()`, plus `state.marker` while pending outside the local region picker), the
  movable, resizable control window, `Strayink presentation`, overlay, bar and bar photo viewer draw
  `kwin::marker()`. Desktop menus and external thumbnails outside the KWin script's popup and effect
  checks belong to other processes and are not excluded from monitor capture.
- **On Wayland, activating the tray icon when the tray supplies an activation token, or launching a
  second copy from a desktop launcher, brings the control window forward.** From a terminal without an activation token, the desktop may only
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
  on the cord. Keep its motion until rest, so that Undo can reverse it. Deletion Undo is cleared
  only when neither host has the line open, so switching between the window and the bar keeps it.
- `Clothesline::pose` repeats where `line.rs` puts a print. Change them together.
- The photo viewer (`viewer.rs`) has no snapshots of its own: its host sends it what to show and hears
  what is done in it, including `Shift+Delete` to return to the line and ask before clearing all.
  The hosts are `src/control/shelf.rs`, inside the window, and `src/bar/viewing.rs`, in another
  window over the whole display.
- From the bar, a picture passes between two windows in order, so that it is never missing or seen twice:
  the viewer draws over the print and is presented, the bar takes the paper away and drops hover, is
  presented, and only then does the picture move. Coming back is the same backwards.
