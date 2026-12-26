# Sharing, recording and connections

## What is shared

- It is part of one display (`source::Area`). The recorder crops to it, the overlay covers it and `Ink`
  has its size in points. Change it only through `Sharing`, which keeps the three together.
- Sharing something else drops the drawing. Resizing a shared window keeps it.
- A shared window's picture goes out only once the window has been in its place for a moment (`SETTLE` in
  `src/screen.rs`), or it would show what is behind.
- `source::Locator` caches display geometry. Keep Rune's display events wired to `Sharing::set_displays`
  so the follower and recorder refresh it.

## Recording

- Record only while a tablet is connected and something is shared. With no tablet the app uses no CPU,
  except to follow a shared window. The page keeps `/screen` open only while something is shared.
- A fixed region is cropped on the GPU. A shared window can move, so its whole display is recorded:
  reopening the capture at each move would take 210–350 ms on Windows.
- A recording that keeps failing sets `Canvas::stalled`, which tablets get as `recording`. The first
  picture that goes out clears it.

## Captures

- The ink must not go back to the tablet. On Windows every window of the app is excluded from every
  capture (`HIDE_OVERLAY`), and a new one has to be too. So Snipping Tool, OBS and video calls don't show
  the drawing either. On macOS the recorder leaves out this app's windows by itself.
- The control window is excluded too, as it has thumbnails of everything there is to share.
- Known limit: the save dialog, and the picture under the pointer while a print is dragged out, do show.
  They are windows of the system, and Rune offers no way to leave them out.

## Connections

- A device that drops is lost only if it didn't say that it was leaving: with a close frame, or with
  `away`, which the page sends as it goes to the background (`back` when it returns). Android cuts the
  socket of a page there without a close frame, seconds after the screen goes off. So a network that
  drops while the page is in the background is not reported, by design.
- `Canvas::lost` is set when the last device is lost. One that joins, unsharing, or pressing the bar's
  icon to pair (`Action::Connect`) clears it.

## Starting and quitting

- The app always uses port 7420, and only one copy runs.
- When it quits, `/ink` closes with code 4001 and the page stops retrying. `run` in `src/main.rs` waits
  for that before the runtime goes. A killed process can't send it.
- `run` returns what ends the app, also when the server ends by itself, and `src/failure.rs` shows it in a
  message. Release builds use `panic = "abort"`. The panic hook calls `failure::report` before a panic on
  any thread ends the process.
