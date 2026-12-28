# Sharing, recording and connections

## What is shared

- On Windows and macOS, what is shared is part of one display (`source::Area`). The recorder crops
  to it, the overlay covers it and `Ink` has its size in points. Change it only through `Sharing`,
  which keeps the three together.
- On Linux (`src/linux/`), only native Wayland sessions where every Rune display is a native
  Wayland output offer sources (`portal::native`), while X11 or mixed sessions show
  `SESSION_UNSUPPORTED`. `xcap` is not used for listing or capture because its Wayland paths bypass
  portal consent. A selection is committed only with a single-use `linux::Permit`, either a clean
  per-window stream (`Protection::Window`) or a verified excluded monitor (`Protection::Excluded`).
  Linux window streams own their pixels without desktop coordinates, resize from incoming frames
  and keep the on-screen overlay and bar hidden.
- Sharing something else drops the drawing. Resizing a shared window keeps it.
- On Windows and macOS, a shared window's picture goes out only once the window has been in its
  place for a moment (`SETTLE` in `src/screen.rs`), or it would show what is behind.
- `source::Locator` caches display geometry on Windows and macOS. Keep Rune's display events wired
  to `Sharing::set_displays` so the follower and recorder refresh it, and so Linux monitor or
  region sessions (including open choices) stop immediately when displays change.

## Recording

- Record only while a tablet is connected and something is shared. With no tablet the app uses no CPU,
  except to follow a shared window. The page keeps `/screen` open only while something is shared.
- On Windows and macOS, a fixed region is cropped on the GPU, and a shared window records its whole
  display because reopening capture on each move would take 210–350 ms on Windows.
- On Linux Wayland (`src/linux/portal.rs`, `src/linux/pipewire.rs`), Strayink opens one
  cursor-hidden `ScreenCast` stream via `ashpd` (`PersistMode::DoNot`) and reads only the granted
  PipeWire node and serial, honoring `SPA_META_VideoCrop`, capping at `MAX_FPS`, and discarding the
  first sample of every capture epoch (`Warmup`) before checking geometry or publishing. When no
  device is connected after initial verification, it pauses the PipeWire stream and drops its held
  picture while keeping the session and ink, delivering a fresh frame on reconnect (re-running the
  three-frame marker check on Plasma monitors) — the portal grant, its desktop indicator and any
  active KWin script remain in place until **Stop sharing**, revocation or quit. Before requesting
  a Wayland `WINDOW` stream, Strayink waits until its own control and presentation windows are
  unmapped so its own UI cannot be chosen.
- A recording that keeps failing sets `Canvas::stalled`, which tablets get as `recording`. The first
  picture that goes out clears it.

## Captures

- Strayink's ink and controls must not go back to the tablet. On Windows create every window with
  global capture exclusion (`HIDE_OVERLAY`). Only the ink window may become visible to other
  recorders. macOS leaves out the app's windows in its own recorder.
- Windows Graphics Capture can exclude the ink from one display session. Check support on the
  session itself. Send a quick initial desktop picture while the ink is still globally excluded.
  Keep that exclusion until the first frame with the requested configuration, and restore it
  before DXGI or another initial screenshot can run.
- On unsandboxed KDE Plasma 6.6+ Wayland with a validated private temporary directory, Screen and
  Region run only after explicit user opt-in loads a temporary per-session KWin script
  (`src/linux/kwin.rs`, `src/linux/kwin.js`). The script sets `excludeFromCapture` on Strayink's
  windows by PID and resource class, which omits them from monitor captures without hiding a
  Strayink window chosen directly in a window picker or hiding desktop menus drawn outside
  Strayink's process (such as the tray menu in `plasmashell`). It reports safety and generation
  over `app.strayink.Capture` without reading other windows' titles or geometry. Every Strayink
  surface paints a verification band until three consecutive PipeWire frames arrive unmarked under
  the current generation, and re-verifies whenever a new Strayink surface opens. `portal::output`
  matches multiple non-overlapping Wayland outputs with or without `mapping_id` by requiring exact
  position, exact rounded long logical axis, compatible per-axis short logical side, verified
  physical frame dimensions, no overlap with sibling outputs, and a matching unique connector name
  whenever `mapping_id` is present. Region opens the local picker on that matched display outside
  the 120 s portal dialog timeout (restoring the control window on any exit) and crops each frame
  before publishing.
- On Linux, `Permit::revoke` invalidates live and queued frames immediately, including in-flight
  WebSocket diffs and `Copy` or `Snapshot`. Portal closure and desktop lock or sleep
  (`src/linux/lock.rs`) end any capture session, and display changes, KWin owner change or lost
  script protection end monitor or region sessions (including open choices). Opening **Save as…**
  or starting a snapshot drag (`src/snapshots/clothesline.rs`, `src/linux/kwin.rs`) revokes any
  active or pending permit synchronously and blocks new portal choices until the save dialog closes
  or the drag ends (or a stalled drag from the window or bar expires after 120 s and unmaps its
  origin), because external portal dialogs and compositor drag surfaces do not belong to Strayink's
  PID.
- A fixed region is cropped during the GPU copy on Windows and macOS, or from validated frame rows
  on Linux. Keep the newest surface only, cap readback at `MAX_FPS` and keep its BGRA order through
  JPEG encoding. A switch between BGRA and RGBA needs a full refresh, even if the bytes match.
- The control window is excluded too, as it has thumbnails of everything there is to share.
- Known limit on Windows and macOS, where capture stays running across system UI, is that the save
  dialog and the picture under the pointer while a print is dragged out do show because they are
  system windows outside Rune's exclusion.

## Connections

- A device that drops is lost only if it didn't say that it was leaving: with a close frame, or with
  `away`, which the page sends as it goes to the background (`back` when it returns). Android cuts the
  socket of a page there without a close frame, seconds after the screen goes off. So a network that
  drops while the page is in the background is not reported, by design.
- `Canvas::lost` is set when the last device is lost. One that joins, unsharing, or pressing the bar's
  icon to pair (`Action::Connect`) clears it.

## Starting and quitting

- The app always uses port 7420, and only one copy runs. On Linux startup (`src/linux/temp.rs`),
  `temp::prepare` runs first to set the main thread name to `strayink` and check for an absolute
  real temporary directory owned by the user with no group or other permissions, using `temp_dir()`
  directly when it already qualifies, re-executing once with `TMPDIR` set to `XDG_RUNTIME_DIR` if
  needed, or showing a startup message via `failure::startup` (`src/failure.rs`) if `exec` fails.
  When no such directory is available, file-backed drag promises and KWin scripts stay disabled. On
  each snapshot drag, `temp::can_promise` rechecks that directory and sweeps stale
  `rune-drag-promises` subdirectories older than 24 h (a staged PNG can remain in that private
  directory after quitting until a drag more than 24 h later sweeps it).
- When it quits, `/ink` closes with code 4001 and the page stops retrying, while a killed process
  cannot send that close frame. On Linux, `linux::kwin::shutdown` unloads any active KWin script
  and restores flags it changed before `run` in `src/main.rs` drops the runtime, and if Strayink
  exits abruptly and loses its unique D-Bus connection, the script's watchdog restores those flags
  and unloads itself from KWin.
- `run` returns what ends the app, also when the server ends by itself, and `src/failure.rs` shows it in a
  message. Release builds use `panic = "abort"`. The panic hook calls `failure::report` before a panic on
  any thread ends the process.
