# Strayink

Draw with a tablet's stylus on top of a computer screen. See [README.md](README.md) for what it does
and how to run it.

[DESIGN.md](DESIGN.md) is how the interface looks, reads and moves. A change to the interface follows
it, or updates it. It also describes parts that are not built yet.

- **Main use:** notes and feedback on user interfaces, at work.
- **Devices:** Samsung Galaxy Tab S11 with S Pen (Chrome), a Windows desktop and an M1 MacBook Pro. An
  Ubuntu machine may come later, with low priority.
- The repository is private. Open sourcing it is undecided.

## Decisions

- **Build it ourselves.** Building the tool is the point, so don't suggest replacing it with an
  existing one.
- **Rust with [Rune](https://github.com/anomalyco/rune)**, chosen over Blood and Electron. Blood has no
  screen capture ([issue 798](https://github.com/anomalyco/blood/issues/798)) and its Windows support is
  experimental.
- **The tablet only needs a browser.** There is no Android app.
- **One font, MuseoModerno,** for the whole interface, never below 13 px: smaller, its `rn` reads as
  `m`. The logo keeps its own lettering. Rune gets a TTF, as it has no WOFF2 here, and the tablet page a
  WOFF2. See [assets/fonts](assets/fonts/README.md).

## Code

| Path | What it holds |
|---|---|
| `src/main.rs` | Startup: one copy of the app, pairing token, control window, overlay, server |
| `src/actions.rs` | What the person at the computer can do, each thing once |
| `src/tray.rs` | The icon next to the clock, or in the menu bar, and its menu |
| `src/failure.rs` | The message shown when the app can't start or has to close |
| `src/ink.rs` | Drawing model (`Command`, `Stroke`, `Ink`) with its undo history |
| `src/paint.rs` | What each stroke looks like, and how it is painted on the overlay |
| `src/server.rs` | `Canvas`, the shared drawing, and the `/ink` and `/screen` WebSockets |
| `src/screen.rs` | Screen recording, changed areas as JPEG, screenshots with the drawing for the clipboard and snapshots |
| `src/source.rs` | Displays, windows and regions: listing them and where each one is |
| `src/sharing.rs` | `Sharing`, what is shared now: places the overlay, follows a shared window |
| `src/outline.rs` | The frame on the computer that shows what is shared |
| `src/bar/` | The bar over what is shared: its overlay, state and dragging (`mod.rs`), what it looks like (`view.rs`), where each part goes (`layout.rs`), its springs, with no UI in them (`motion.rs`), the window that holds the keys while the line is out (`keys.rs`) and the opening and closing of the photo viewer (`viewing.rs`) |
| `src/snapshots/` | Snapshots from tablets (`store.rs`) and the clothesline that shows them: its state and actions (`clothesline.rs`), its view (`line.rs`, `art.rs`), the photo viewer's view and motion (`viewer.rs`), the physics of the cord, the prints and the row, with no UI in it (`rope.rs`), and its colors, sizes and springs (`theme.rs`) |
| `src/control/` | Control window: choosing what to share (`choose.rs`), the shared source with its pairing code (`pair.rs`) or controls (`connected.rs`, `session.rs`), the region selector (`picker.rs`), the line of snapshots under its header (`shelf.rs`, `drawer.rs`), and its tokens and shared pieces (`style.rs`) |
| `src/spring.rs` | The fixed steps, springs and easing of what moves in the bar, the rope and the window's drawer, with no UI in them |
| `src/flows.rs` | Flow tests: the real server with simulated tablets |
| `web/` | The tablet page: plain HTML, CSS and JavaScript, embedded in the binary at build time |
| `web/ink.js` | What each stroke looks like on the tablet, and what the eraser touches |
| `web/png.js` | The worker that makes the PNG of the drawing for Copy and Snapshot |
| `web/toolbar.js` | The toolbar and its panels: the choice of tool, color and style, remembered in the browser |
| `web/text.js` | The panel where a text is written before it is placed |
| `assets/logo/` | The logo and app icons. `build.rs` puts the Windows one in the `.exe` |
| `assets/icons/` | The icons of the interface, one SVG each, for both sides. `src/icons.rs` lists them |
| `assets/fonts/` | The font of the interface, embedded in the binary too |

Rules that are easy to break:

- **The logo has two drawings.** At 24 px or less use the small one (`mark-small.svg`, and the tiles made
  from it), above that `mark.svg`. See [assets/logo](assets/logo/README.md) before changing an icon.
- **Everything the computer's controls do is an `Action`** in `src/actions.rs`. The window, the bar and
  the icon next to the clock only run them, and follow what is shared through its watches, so that a
  change made in one shows in the others.
- **The window hides only if the icon is there to bring it back** (`Tray::host_shown`), and without
  it closing the window quits. Only Quit ends the app, and it always ends the process.
- **The bar is built once and moved by `Live` values.** A movement sets them in `Bar::publish` and
  asks for the next frame; only a change of what the bar shows builds the view again. Its motion runs
  in fixed steps and stops asking once still. Only its surface takes clicks (`.hit()`), it never takes
  the keyboard, and captures leave its overlay out.
- **The page needs `/icons.js`**, which only the server has: it makes it from `assets/icons`. See
  [assets/icons](assets/icons/README.md) before serving `web/` some other way.
- **A release build has no console,** so what is printed there is lost. Show a failure that the person
  has to know about in the interface. `run` in `src/main.rs` returns what ends the app, and
  `src/failure.rs` shows it in a message.
- **The computer owns the drawing.** Every change goes through `Canvas::apply`, which relays it to the
  other tablets under the same lock.
- **`Ink::apply` in `src/ink.rs` and `apply` in `web/app.js` follow the same rules.** Change them
  together. Adding, erasing and clearing are the steps of one undo history, which every tablet gets
  whole when it joins. Sharing something else (`Share`) drops the drawing and that history.
- **`src/paint.rs` and `web/ink.js` draw the same thing**, with the same names in the same order, and
  repeat the sizes, which are in points of the computer's screen. Change them together.
- **A text is one stroke, made by one command** (`Command::Text`), placed by the left end and the middle
  of its first line. The page that places it breaks its long lines, once, so that it stays on the shared
  screen (`layOut` in `web/ink.js`), and sends the breaks as part of the text. Nobody else decides a
  break: each side draws the lines one at a time, from the same font. What the computer accepts
  (`is_text` and `TEXT_SIZES` in `src/ink.rs`) is repeated in `web/text.js` and `web/index.html`, and
  has to hold whatever `layOut` returns: the tablet draws a text before the computer has seen it.
  Characters the font lacks come from each system, so their width can differ a little.
- **A placed note is kept until the computer has been heard from after it** (`unheard` in
  `web/app.js`): a dead connection takes what is sent, and the next `ready` replaces the drawing. A note
  missing there goes back into the field.
- **A see-through layer never darkens where it overlaps itself.** The overlay fades a whole element,
  the one around the canvas and as small as the stroke; the tablet fills one path, or a canvas of its
  own.
- **The tablet repaints boxes, not whole frames.** `bounds` and `changed` in `web/ink.js` say what a
  stroke, or its new samples, can touch. A new tool or a wider part has to stay inside them, or stale
  ink stays on the canvas.
- **Visibility is part of the shared drawing.** While it is off, the overlay paints none of it, the
  pointer included, and tablets keep showing everything. The outline has its own switch.
- **Each tablet zooms its own view.** `area` in `web/app.js` is where the whole screen falls on the
  canvas: trace through it, and send positions relative to the screen.
- **A finger draws only on a device where no pen was ever seen, or where "Draw with finger" is on**
  (`fingerDraws` in `web/app.js`). The switch is in "More" once a pen has been seen, and the pen never
  turns it off. Otherwise fingers only move the view. A thumb that rests beside the picture takes no
  part. A drawing finger goes the way of the pen, but sends nothing until it has moved or lifted, so
  that the start of a pinch leaves no mark anywhere. With the text tool it places the note, or asks
  for one, on lifting after a short tap, where the pen does on contact. A finger's tap that closes a panel
  draws nothing; every contact of the pen counts.
- **The phone layout is one media query,** the same in `web/style.css` and `web/toolbar.js` (`PHONE`):
  narrow, or as short as a phone on its side. There the toolbar leaves Collapse to "More", undo, redo
  and Clear change rows, panels are sheets and the color grid is coarser. Where Clear and Full screen
  don't both fit, Full screen is in "More" too, and so is Copy while the zoom button has its place.
  Below 360 wide a second pair (`tight`) puts the actions on two lines.
- **Nothing may stay over the canvas,** or it loses its low latency. The toolbar takes its own space,
  also in portrait, where `park` in `web/app.js` moves it down to the picture. Its panels, notices and
  hints lie over the canvas only for a moment. A pen that touches the screen removes them at once and
  draws (`toolbar.contact()`): no animation may delay it, one that is leaving takes no input, and only
  `transform` and `opacity` move. The one thing over it during a stroke is
  `#loupe`, which shows what a finger hides while it drags a shape or picks a color.
- **`web/toolbar.js` never touches the canvas or the socket.** It asks `web/app.js` for things through
  the actions it is created with, and `web/app.js` reads and updates it through what `createToolbar`
  returns.
- **What is shared is part of one display** (`source::Area`): the recorder crops to it, the overlay
  covers it and `Ink` has its size in points. Change it through `Sharing`, which keeps the three
  together. Sharing something else drops the drawing; resizing a window keeps it. A shared window's
  picture goes out only while the window is where it was last seen and has been there for a moment
  (`SETTLE` in `src/screen.rs`), or it would show what is behind.
- **A new size reaches tablets on `/ink`** as `{"type":"screen","screen":[w,h]}`, with `null` while
  nothing is shared, as in `ready`, and something else to share as `share`. Only the computer sends
  them. The page keeps `/screen` open only while
  something is shared.
- **Messages on `/screen`** are four little-endian `u16`s (screen width and height, left and top of the
  change) followed by a JPEG. The tablet acknowledges each one before it gets the next.
- **Ink must not be streamed back to the tablet.** On Windows the overlay is excluded from every
  capture, so Snipping Tool, OBS and video calls don't show the drawing either. On macOS the recorder
  leaves out this app's windows. The control window is excluded from captures too, as it has
  thumbnails of everything there is to share.
- **Known limit: two snapshot pictures do show in captures.** The save dialog, and the picture under the
  pointer while a print is dragged out, are windows of the system, and Rune offers no way to leave them
  out.
- **Screenshots never capture the screen again.** The tablet paints the strokes on a transparent canvas
  of the picture's size and sends one binary message on `/ink`: byte 0 is the action (0 is copy, 1 is
  snapshot), the rest is a PNG. `Picture::with_drawing` puts it over the latest picture. The PNG is made
  in a worker: on the page's own thread the browser encodes in idle time, and a busy page waits seconds.
- **Copy and Snapshot never change the drawing.** People take several while they draw, and clear it
  themselves.
- **The clothesline is a piece that another view embeds**, in the window and in the bar.
  `Clothesline` holds its state. The view around it implements `Embeds` and gives it a `Host`.
  Delete on a print uses the same `remove` as the keyboard. A departing print takes no input and
  puts no weight on the cord. Keep its motion until rest so Undo can reverse it.
- **The line is moved like the bar is.** `bar::Motion` in the bar and `drawer::Depth` in the window
  give it the same fixed steps, `rope.rs` says where everything is, and `Clothesline::publish` sets
  `Live` values once per frame. `rope.rs` and `drawer.rs` have no clock and no UI. The step never
  grows: the cord is close to the fastest thing it can follow.
- **What is drawn is a blend of the last two steps** (`src/spring.rs`), or a display faster than the
  steps repeats frames. Read positions to draw through what shows them (`Motion::unfolded`,
  `Depth::shown`, `Rope::pose`), and set the moment (`Clothesline::show_at`) before reading.
- **The bar never takes the keyboard, not even for the line.** While the line is out a window of one
  point, in `bar/keys.rs`, has it, and losing it there is how a press elsewhere takes the line back.
  Windows activates the bar anyway on a press while that window has it, so the line goes back only
  when neither has the focus. The keys return to it on the first pointer move with no button held: a
  change of focus during a press cancels the click or drag. When the line closes, the window that
  was in front gets the keyboard back.
- **From the bar, the viewer is another window over the whole display** (`bar/viewing.rs`), with no
  snapshots of its own: the bar sends it what to show and hears what is done in it. A picture leaves
  its print in order, so that it is never missing or seen twice: the viewer draws over the print and
  is presented, the bar takes the paper away and is presented, and only then does it move. Coming back
  is the same backwards. In the control window, `control/shelf.rs` hosts the same `Viewer` inside the
  workspace below the header. `Clothesline::pose` repeats where `line.rs` puts a print; change them
  together.
- **Overlay changes made from outside its window need `Tx::animated`**, or Rune applies them without
  motion. `follow` in `bar/mod.rs` and the clothesline's `Host` do it.
- **A device that drops is lost only if it didn't say it was leaving**: with a close frame, or with
  `{"type":"away"}`, which the page sends as it goes to the background (`back` when it returns).
  Android cuts the socket of a page there, without a close frame, seconds after the screen goes off.
  `Canvas::lost` is set when the last one is lost, and cleared by one that joins, by unsharing, or by
  pressing the bar's icon to pair (`Action::Connect`).
- **When the app quits, `/ink` closes with code 4001** and the page stops retrying. `run` waits for
  that before the runtime goes. If the server ends by itself the app quits and says why.
- **A recording that keeps failing** sets `Canvas::stalled`, which reaches tablets on `/ink` as
  `{"type":"recording","failing":bool}`. The first picture that goes out clears it.
- **Record only while a tablet is connected and something is shared.** With no tablet the app should
  use no CPU, except to follow a shared window, so that the outline stays on it.
- **Over Wi-Fi the page is not a secure context**, so `pointerrawupdate` and the wake lock are missing
  there. Over USB (`localhost`) they work. Every feature needs to work without them.

Rune is a prerelease pinned to one commit in `Cargo.toml`. Read the source of that commit instead of
relying on memory or on newer documentation.

## Build and check

```sh
cargo build --release
scripts/test-changed.sh   # only the tests your change affects, see Tests
cargo clippy --all-targets -- -D warnings
cargo check --target aarch64-apple-darwin   # type-checks the Mac build from any system
```

Don't run `cargo fmt` on whole files: the code doesn't follow rustfmt's defaults, and it would rewrite
most of it.

From WSL, use the Windows toolchain with a target folder on the Windows drive:

```sh
export CARGO_TARGET_DIR="$(cmd.exe /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')\\strayink\\target"
export WSLENV=CARGO_TARGET_DIR
cargo.exe build --release
CARGO=cargo.exe scripts/test-changed.sh
```

- Close the app before building, because Windows locks the running `.exe`.
- Keep that target folder: the Windows firewall rule that lets the tablet connect is tied to the path of
  `release\strayink.exe`.
- The app always uses port 7420, so only one copy can run. Worktrees share the target folder too, so
  build again before running: the `.exe` may come from another one.

For a change in drawing, connection or streaming, also try the page in Chrome with simulated pen input,
and say what was not tried on a real tablet.

## Tests

Don't add tests by default. Most changes need none.

- **Prefer flow or end-to-end tests**, and only for important behavior that must not change. They go
  through the real entry points, such as the WebSockets or the page, and check what the user would notice.
- **Write a unit test only for critical logic** that can break unnoticed and that a flow test can't cover
  well, such as the bounds of the changed screen area.
- **Never unit test anything visual:** shapes, stroke widths, colors, layout, styles or the control window.
  Check those by looking at them.

`src/flows.rs` protects these flows by connecting WebSocket clients to the real server:

1. **Pairing** (`pairing`): a valid token connects, an invalid one is rejected with close code 4401.
2. **Shared drawing** (`shared_drawing`): a stroke, text, erase, undo, redo, clear or visibility
   change reaches the other tablets, and a tablet that joins or reconnects gets the current drawing and
   its history. A text over the limits reaches nobody. A new shared size, or that nothing is shared,
   reaches them too, and undo after sharing something else brings nothing back. A tablet that leaves
   ends only the stroke it was drawing.
3. **Live screen** (`live_screen`): the first picture arrives whole, then only changes, each one after the
   previous acknowledgment. The pictures are simulated, so recording the real screen is not covered.
4. **Snapshots** (`snapshots`): a snapshot is stored with the drawing over the picture, answered and
   counted for the tablets that join, and a drawing of another size is refused.
5. **Stop sharing** (`stop_sharing`): tablets are told that nothing is shared, and the recorder has
   nothing left to record.

`src/bar/motion.rs`, `src/control/drawer.rs` and `src/snapshots/rope.rs` have unit tests: they come to
rest exactly where they were heading, stay bounded whatever is done to them, and show something new on
every frame of a movement.

The tablet page has no automated tests. Try it in Chrome.

### Run only what the change affects

`scripts/test-changed.sh [base]` picks the tests from the files that differ from `base` (`origin/main` by
default), including uncommitted ones.

CI has two independent workflows, and each one starts only when its files change:

- **Check** (`check.yml`): any change in `src/`, `build.rs` or the dependencies. It only runs `cargo check`
  for Windows and macOS, from Linux.
- **Test** (`test.yml`): files with tests. It runs the script above on Windows.

- Don't run the whole suite "just in case", and don't repeat tests that passed if the code hasn't changed.
- When adding a source file with tests, add it to the script and to `paths` in
  `.github/workflows/test.yml`.
- Keep CI fast: no lints or release builds. Run clippy locally.

## Conventions

- Code, comments, documentation and commit messages are in English.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org): imperative, lowercase, no
  trailing period. No co-author trailers or "generated by" lines.
- Choose the simplest implementation that meets the current requirements, and prefer established
  libraries over custom code.
- Don't keep backward compatibility.

## Status (26 December 2026)

- **Windows:** works. The first version was tried on the real tablet over Wi-Fi, with round trips below
  100 ms. The current one adds the live screen, shapes and the shared drawing. It passed checks with
  simulated tablets and is being run by the owner. The toolbar and its look, the new brushes and
  shapes, the eraser and redo have only been checked headless.
- **Choosing what to share:** on a Windows desktop with two displays (125% and 100%), the overlay and
  the recorded picture matched the chosen area, and a shared window was followed as it moved, changed
  size and was minimized. The region selector covered both displays and worked with the keyboard.
  Dragging a region with a pointer and using the control window by hand have not been tried there.
  Since they got the look of DESIGN.md, the window, with its title bar, Minimize and close button, and
  the region selector have only been checked headless.
  An overlay that moves to a display with another scale can be one pixel too large, because Rune
  sizes it before it moves it.
- **In the background:** on Windows the icon was added, the window hid when a simulated tablet
  joined and on a close request, a second launch brought it back, a stopped app used no CPU and Quit
  ended the process. Minimize and the icon's menu have not been tried by hand.
- **The bar:** on a Windows desktop at 125% it came in when a simulated tablet joined, unfolded and
  folded at the display's 143 Hz, drew no frame at rest, took the pointer only where it shows, left the
  focus where it was, was left out of captures and was dragged by its grip.
- **Lost connection and capture failures:** covered by flow tests and code review, not yet tried on a
  real tablet or desktop. A network drop while the page is in the background is not reported on the
  computer (by design, as Android kills background sockets without a close frame), and an external
  kill (`SIGKILL` / Task Manager) cannot send close code 4001.
- **macOS:** type-checks, but has never run. It will ask for the Screen Recording permission.
- **Text:** compared between headless Rune and headless Chrome, and the panel tried in headless Chrome
  with a simulated pen and keyboard. Not tried on the real overlay or tablet: the keyboard coming up,
  dictation, handwriting in the field, a pen tap on the picture with nothing written, and how wrapped
  lines come out with the tablet's fonts for other scripts and emoji.
- **Snapshots:** in the bar, on a Windows desktop with 30 made-up snapshots and a simulated tablet,
  scripted clicks and keys let the line out, opened a photo, walked and closed it, and the keyboard
  went back to the app below once the line closed. Dropping and scrolling the line and opening a photo
  drew mostly at 143 Hz, about 1 ms of CPU a frame and under 2.5 ms for 95 in 100, and nothing was
  drawn at rest. Snapshots inside the control window (with its inline photo viewer), deleting one
  snapshot directly from its print, and reusing `Pixels` handles for previews and the viewer have not
  yet been tried on a real desktop. With no device connected, rest took under 1% of a core; with one
  connected, `xcap`'s DXGI backend wakes on every DWM presentation (even for windows excluded from
  capture). Fixed regions now capture on the GPU via `CaptureRegion`; moving windows keep whole-display
  capture because reopening DXGI takes ~210–350 ms. A print dragged out of the bar's overlay may be
  refused on a quick drop because Rune releases overlay pointer capture in `begin_drag_out` only on
  macOS. Copying and saving a print, and dragging a picture out of the viewer, have not been tried on
  a real desktop.
- **USB:** never tried.
- **Phones and drawing with a finger:** checked only in headless Chrome with simulated touch and pen,
  never on a real phone.

Possible next steps, none of them started:

1. Feedback from the real tablet: pen delay while the screen moves, sharpness of small text, and
   writing a text with the keyboard, dictation and handwriting.
2. A switch to show the drawing in screen sharing on Windows.
3. The first run on the Mac.
