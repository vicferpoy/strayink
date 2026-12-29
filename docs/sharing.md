# Sharing, recording and connections

## What is shared

- On Windows and macOS, what is shared is part of one display (`source::Area`). The recorder crops
  to it, the overlay covers it and `Ink` has its size in points. Change it only through `Sharing`,
  which keeps the three together under one monotonic `share` ID. A new source advances `share` while
  moves and resizes keep it, and a recorder stop callback can only stop its own `share`.
- On Linux (`src/linux/`), only native Wayland sessions where every Rune display is a native
  Wayland output offer sources (`portal::native`). X11 and mixed sessions show
  `SESSION_UNSUPPORTED`. `xcap` is not used for listing or capture because its Wayland paths bypass
  portal consent. A selection is committed only with a single-use `linux::Permit`, either a clean
  per-window stream (`Protection::Window`) or a verified excluded monitor (`Protection::Excluded`),
  and builds its static preview thumbnail from the first verified frame (`Frame::thumbnail`).
  Linux window streams own their pixels without desktop coordinates, resize from incoming frames
  and keep the on-screen overlay and bar hidden. During a change from an active monitor or region
  share, browsing the chooser leaves the session running until the system chooser button stops it,
  and `portal::MONITOR` serializes monitor teardown before any replacement choice starts.
- Sharing something else or stopping sharing drops the drawing and its history. Resizing a shared
  window keeps them.
- On Windows and macOS, a shared window's picture goes out only once a frame has arrived at its
  current bounds and the window has stayed in place for `SETTLE` (`src/screen.rs`), or it would show
  what is behind.
- `source::Locator` caches display geometry on Windows and macOS. Keep Rune's display events wired
  to `Sharing::set_displays` so the follower and recorder refresh it, and so Linux monitor or
  region sessions (including open choices) stop immediately when displays change.

## Recording

- Stream frames only while a device is connected and something is shared. When no device is
  connected, capture stays idle or paused after any initial source verification, leaving only
  window tracking on Windows and macOS or idle KWin heartbeats on a granted Linux screen or region.
  The page keeps `/screen` open only while something is shared and binds each socket to one `share`
  in `hello`, so frames from an earlier `share` or revoked Linux `Permit` never go out even when the
  new source has the same pixel size.
- A fixed region is cropped on the GPU on Windows and at integer display scales on macOS. Fractional
  macOS scales and shared windows record the whole display, because reopening capture on each move
  would take 210–350 ms on Windows. Changing the source, display or scale closes the recorder,
  clears the published picture and starts a new recorder. If a shared window moves or resizes and
  capture stays quiet past `IDLE_CHECK` without a frame at the new bounds, the recorder reopens
  instead of cropping a stale pre-move frame.
- On Linux Wayland (`src/linux/portal.rs`, `src/linux/pipewire.rs`), Strayink opens one
  cursor-hidden `ScreenCast` stream via `ashpd` (`PersistMode::DoNot`) and reads only the granted
  PipeWire node and serial, negotiating `SPA_META_VideoCrop` and `SPA_META_VideoDamage` (falling
  back to `VideoCrop` alone), recycling frame buffers through `FrameBufferPool`, capping at
  `MAX_FPS`, and discarding the first sample of every capture epoch (`Warmup`) before checking
  geometry or publishing. `MetaVideoDamage` sets `Frame::quiet` only when valid damage regions do
  not intersect the selected crop or region. It never skips unpacking, warmup, geometry, marker or
  `Guard::verify` checks, and skips `Sharing::publish` only when no preview-pause warning is active
  and `Picture::repeats` confirms the last published picture remains allowed in the same
  `(Permit, epoch)` with identical format, size and bytes. When no device is connected after initial
  verification, Strayink pauses the PipeWire stream, drops its held picture and clears any active
  Linux stall flag, keeping the session and ink and delivering a fresh frame on reconnect
  (re-running the three-frame marker check on Plasma monitors). The portal grant, its desktop
  indicator and any active KWin script remain in place until **Stop sharing**, revocation or quit.
  For a Wayland `WINDOW` choice, the control window hides and `Choice::unmapped` requires the
  control and presentation windows to stay unmapped without remapping in between from before
  creating the portal session through the first post-warmup frame (`Permit::clean_window`). Window
  streams run no KWin marker checks, and once that first frame commits the share, the control
  window reopens and `Strayink presentation` can open without further `unmapped` checks.
- A recording that keeps failing sets `Canvas::stalled`, which tablets get as `recording`. The first
  picture that goes out clears it.

## Captures

- Strayink's ink and controls must not go back to the tablet. On Windows create every window with
  global capture exclusion (`HIDE_OVERLAY`). Only the ink window may become visible to other
  recorders. On macOS, `crates/strayink-macos-capture` excludes the whole Strayink process in
  `ScreenCaptureKit` by PID with no excepted windows, covering overlays, pickers and viewers opened
  mid-stream. It never falls back to an unfiltered capture, and stopping from the system menu stops
  only that `share`.
- Windows Graphics Capture can exclude the ink from one display session. Check support on the
  session itself. Send a quick initial desktop picture while the ink is still globally excluded.
  Keep that exclusion until the first frame with the requested configuration, and restore it
  before DXGI or another initial screenshot can run.
- On unsandboxed KDE Plasma 6.6+ Wayland with a validated private temporary directory, Screen and
  Region run only after explicit user opt-in loads a temporary per-session KWin script
  (`src/linux/kwin.rs` and `src/linux/kwin.js`). The chooser checks the temporary directory and
  queries the live KWin D-Bus owner for version 6.6+ asynchronously before offering Screen or
  Region, rechecks after portal attempts, and verifies the owner again on the script's own
  connection before loading. The script starts its 2 s D-Bus watchdog first
  and calls `Arm` (`Witness::arm`) before connecting `workspace` signals or changing flags, so the
  watchdog is already active and cancelling before `Arm` changes no flags. Once armed, it records
  which Strayink windows had `excludeFromCapture` false and sets it by PID and resource class. That
  omits them from monitor captures while leaving `Strayink presentation` selectable as a window in
  a second `ScreenCast` session.
- `Guard::load` checks `isScriptLoaded` for `CAPTURE.retiring` on the same KWin owner to prevent
  overlapping scripts, and sets `load_requested` before `loadScript` (cleared only on an explicit
  negative ID). When `Guard` drops with `load_requested`, it records `(owner, name)` in
  `CAPTURE.retiring` and bounds teardown to 1 s. Revoking a `Permit` prevents an in-flight choice
  from installing or arming under the same lock. Before `Arm`, `Guard` rejects any late `Arm` and
  calls `unloadScript` directly. After `Arm`, it waits for `kwin.js` to restore only the exclusions it
  changed and send `Released` before unloading. If `Released` times out, the script stays loaded so
  its watchdog restores those flags and unloads itself once the capture's unique D-Bus connection
  closes.
- Because desktop pickers, shell popups and compositor switcher or overview effects can still paint
  live thumbnails of excluded Strayink windows into monitor frames, `kwin.js` tracks a
  `previewRevision` gate (`PreviewRevision` in `portal.rs`). On `windowAdded` and initial scan,
  `showsPreviews` marks `previewRevision` odd for `org.freedesktop.impl.portal.desktop.kde`
  windows, `plasmashell` (`org.kde.plasmashell` or `plasmashell`) tooltip, popup or applet-popup
  windows, and anonymous KWin popup windows (`pid == -1`, empty `resourceClass`, `popupWindow`),
  keeping each wrapper in `previews` until KWin destroys it after any closing animation
  (`typeof w.deleted !== "boolean"`). On each confirmation cycle, `kwin.js` also reads
  `org.kde.kwin.Effects.activeEffects` over D-Bus (invalidating the session if malformed) and keeps
  `previewRevision` odd while `previews` is non-empty or any effect in `previewEffects`
  (`overview`, `tileseditor`, `cube`, `windowview`, `thumbnailaside`, `highlightwindow`,
  `desktopgrid`, `presentwindows`, `coverswitch`, `flipswitch`) is active, advancing
  `previewRevision` to even once all of them end. `Witness::confirm` updates the `preview` watch
  channel before recording `Pulse` (monotonic sequence numbers, window absence, sticky safety
  failures and generation over `app.strayink.Capture`, without reading other windows' titles or
  geometry), parking up to 500 ms when idle or 250 ms while `previewRevision` is odd and waking
  early on `Guard::verify` demand. `Choice::open` runs `Guard::watch` alongside capture to fail on
  poisoned pulses, verify the KWin owner and `isScriptLoaded` on idle heartbeats beyond `demand`,
  and enforce the 2 s `CHECK` timeout (matching the 2 s D-Bus watchdog in `kwin.js`).
  `Guard::verify(require_window)` requests two new confirmations (`seq >= start + 2`), checks
  `loaded()`, and enforces the same 2 s timeout, requiring a protected Strayink window on install,
  after remapping the control window from the region picker, on the initial monitor frame (`first`)
  and whenever `Strayink presentation` is open, and passing `false` on later frames when
  `Strayink presentation` is closed so hiding the control window does not fail verification. While
  `previewRevision` is odd, `portal.rs` pauses PipeWire reads and drops incoming frames and
  `Sharing` retains the last clean `Picture` in the current `Permit` epoch. If a preview blocks
  initial verification for 3 s, the pending marker panel switches from `copy::CHECKING` to
  `copy::CHECKING_BLOCKED` until previews close. Once active with a connected device, a 3 s preview
  pause calls `Sharing::stalled` for that `(Permit, epoch)` until the first clean post-pause frame
  is published (publishing even on a quiet static desktop) or the last device disconnects. Each
  `previewRevision` step shifts the reader token (`epoch + revision`), flushes the first post-pause
  sample (`Warmup::Flushing`), preserves a completed three-frame marker check within the same
  `Permit` epoch, and rechecks after `guard.verify` that `guard.preview` has not moved. Very brief
  effects that start and end between confirmations, other extensions or effects, external desktop
  menus (such as the tray menu) and direct window selection of a Strayink window remain outside this
  gate. During monitor and region setup, the control window presents the pending marker view
  (`state.marker`, unmapping while the local region picker is open and verifying an incremented
  generation on remap), and `Guard::mark(true)` sets `kwin::checking()` so every Strayink surface
  paints `kwin::marker()` (checked across the full uncropped monitor rows in `pipewire.rs`) until
  three consecutive post-warmup frames arrive unmarked under the current generation. Opening or
  closing `Strayink presentation` pauses capture via `permit.presentation` (keeping any active stall
  notice in `Sharing::prepare_presentation`), verifies KWin exclusion across an incremented
  generation when opening, advances `Permit::discard_frames`, and re-runs the three-frame check.
  `portal::output` matches multiple non-overlapping Wayland outputs with or without `mapping_id` by
  requiring exact position, exact rounded long logical axis, compatible per-axis short logical side,
  verified physical frame dimensions, no overlap with sibling outputs, and a matching unique
  connector name whenever `mapping_id` is present. Region opens the local picker on that matched
  display outside the 120 s portal dialog timeout (restoring the control window on any exit) and
  crops each frame after the full-monitor marker check.
- On Linux, `Permit::revoke` invalidates live and queued frames immediately, including in-flight
  WebSocket diffs and both live and frozen `Copy` or `Snapshot` exports. Portal closure and desktop
  lock or sleep
  (`src/linux/lock.rs`) end any capture session, and display changes, KWin owner change or lost
  script protection end monitor or region sessions (including open choices). External portal
  dialogs and compositor drag surfaces do not belong to Strayink's PID. Opening **Save as…** or
  starting a snapshot drag (`src/snapshots/clothesline.rs`, `src/linux/kwin.rs`) calls
  `Capture::interrupt` synchronously, revoking any unconfirmed pending choice or active monitor or
  region capture while leaving an authorized `Window` session running. New portal choices stay
  blocked until the save dialog closes or the drag ends, or until a stalled drag from the window or
  bar expires after 120 s and unmaps its origin.
- A fixed region is cropped in physical pixels on the GPU on Windows, and from validated frame rows
  on Linux. On macOS, `ScreenCaptureKit` crops in whole points, so integer display scales capture
  the enclosing point box on the GPU and trim sub-point edge pixels during row readback, while
  fractional scales capture the full display and crop in pixels. Keep the newest surface only, cap
  readback at `MAX_FPS` and keep its BGRA order through JPEG encoding. A switch between BGRA and
  RGBA needs a full refresh, even if the bytes match.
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
- When it quits, `/ink` closes with code 4001 and the page stops retrying. `Action::Quit` notifies
  `/ink` before requesting window teardown, while a killed process cannot send that close frame. On
  Linux, `src/main.rs` calls `rune::orderly_exit()` so Rune returns from the event loop instead of
  exiting immediately. That lets `run` notify `/ink` and await `linux::kwin::shutdown`, which
  signals `QUITTING` and waits up to the 2 s `CHECK` timeout for `Guard::drop` to clear
  `CAPTURE.active` before dropping the runtime. If teardown times out or Strayink exits abruptly,
  losing the capture's unique D-Bus connection leaves cleanup to the script's watchdog once KWin
  responds.
- `run` returns what ends the app, also when the server ends by itself, and `src/failure.rs` shows it in a
  message. Release builds use `panic = "abort"`. The panic hook calls `failure::report` before a panic on
  any thread ends the process.
