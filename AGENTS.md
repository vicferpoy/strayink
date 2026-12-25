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
| `src/main.rs` | Startup: pairing token, control window, overlay, server |
| `src/failure.rs` | The message shown when the app can't start or has to close |
| `src/ink.rs` | Drawing model (`Command`, `Stroke`, `Ink`) with its undo history |
| `src/paint.rs` | What each stroke looks like, and how it is painted on the overlay |
| `src/server.rs` | `Canvas`, the shared drawing, and the `/ink` and `/screen` WebSockets |
| `src/screen.rs` | Screen recording, changed areas as JPEG, screenshots with the drawing for the clipboard |
| `src/source.rs` | Displays, windows and regions: listing them and where each one is |
| `src/sharing.rs` | `Sharing`, what is shared now: places the overlay, follows a shared window |
| `src/outline.rs` | The frame on the computer that shows what is shared |
| `src/snapshots/` | Snapshots from tablets (`store.rs`) and the clothesline that shows them: its state and actions (`clothesline.rs`), views (`line.rs`, `viewer.rs`, `art.rs`), where the prints hang (`layout.rs`), how the row runs (`scroll.rs`), every color, size and spring (`theme.rs`), and the overlay around it (`overlay.rs`) |
| `src/control/` | Control window: choosing what to share, the shared source with its pairing code or controls, and the region selector. Its tokens and shared pieces are in `style.rs` |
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
- **The clothesline is a piece that another view embeds.** `Clothesline` holds its state and needs
  only a `Host` to post changes and to close. Keep the viewer and what can be done with a snapshot
  in it, and everything about where it shows in `overlay.rs`, which a bar on the computer will
  replace. Open and close it with `LineOverlay::set_open` or `toggle`.
- **The view is bound to where a print is** (`Print`, set in `Clothesline::load`), so that what moves
  the prints can change without touching the view, and moving them doesn't build it again. Call `load`
  after anything that changes which prints exist or where they are.
- **The clothesline must not cost a click or a frame.** Its overlay is hidden while the line is away,
  takes input only where the line is, and draws nothing once still.
- **Overlay changes made from outside its window need `Tx::animated`**, or Rune applies them without
  motion. `LineOverlay::update` does it.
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

`src/snapshots/scroll.rs` has a unit test: the row always comes to rest within its ends.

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

## Status (25 December 2026)

- **Windows:** works. The first version was tried on the real tablet over Wi-Fi, with round trips below
  100 ms. The current one adds the live screen, shapes and the shared drawing. It passed checks with
  simulated tablets and was run once by the owner, without detailed feedback yet. The toolbar and its
  look, the new brushes and shapes, the eraser and redo have only been checked headless.
- **Choosing what to share:** on a Windows desktop with two displays (125% and 100%), the overlay and
  the recorded picture matched the chosen area, and a shared window was followed as it moved, changed
  size and was minimized. The region selector covered both displays and worked with the keyboard.
  Dragging a region with a pointer and using the control window by hand have not been tried there.
  Since they got the look of DESIGN.md, the window, with its title bar and close button, and the
  region selector have only been checked headless.
  An overlay that moves to a display with another scale can be one pixel too large, because Rune
  sizes it before it moves it.
- **macOS:** type-checks, but has never run. It will ask for the Screen Recording permission.
- **Text:** compared between headless Rune and headless Chrome, and the panel tried in headless Chrome
  with a simulated pen and keyboard. Not tried on the real overlay or tablet: the keyboard coming up,
  dictation, handwriting in the field, a pen tap on the picture with nothing written, and how wrapped
  lines come out with the tablet's fonts for other scripts and emoji.
- **Snapshots:** on a Windows desktop the button opened and closed the line, clicks outside it reached
  other windows, its overlay was excluded from capture, and scrolling 30 snapshots kept pace with a
  143 Hz display. After scrolling, the app used no frames and 0.4% of one core for a minute. 40
  snapshots of 4K with little detail took about 140 MB. A print dragged into an Explorer folder
  arrived as a PNG file once; later scripted tries left the folder empty, with the build that had
  worked too, so try it by hand. A print dragged onto a page in Edge made the browser write a copy
  into `%TEMP%`, still there after Edge was stopped, and the page never got the drop. The toolbar
  button was checked with headless Chrome and a simulated computer. Not tried
  with the real tablet. Copying and saving a print have not been tried on a real desktop.
- **USB:** never tried.
- **Phones and drawing with a finger:** checked only in headless Chrome with simulated touch and pen,
  never on a real phone.

Possible next steps, none of them started:

1. Feedback from the real tablet: pen delay while the screen moves, sharpness of small text, and
   writing a text with the keyboard, dictation and handwriting.
2. A switch to show the drawing in screen sharing on Windows.
3. The first run on the Mac.
