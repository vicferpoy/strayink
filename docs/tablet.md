# The tablet page

Plain HTML, CSS and JavaScript in `web/`, embedded in the binary at build time. A new file needs a route
in `src/tablet.rs`. Keep the WebSocket routes in `src/server.rs`, where changes run the flow tests.
For strokes and messages, see [drawing.md](drawing.md).

- **`/icons.js` is not in `web/`.** The server makes it from `assets/icons`. To serve the page without
  the app, see [assets/icons](../assets/icons/README.md).
- **Over Wi-Fi the page is not a secure context**, so `pointerrawupdate` and the wake lock are missing.
  They work over USB (`localhost`). Every feature has to work without them.
- **`web/toolbar.js` never touches the canvas or the socket.** It asks `web/app.js` through the actions it
  is created with, and `web/app.js` reads and updates it through what `createToolbar` returns.
- **Each tablet zooms its own view.** `area` in `web/app.js` is where the whole screen falls on the
  canvas. Trace through it, and send positions relative to the screen.
- **Freeze frame is local.** Close only `/screen` and keep the clean background and its size. Ink stays
  shared. Defer window resizes until resuming, when a new `/screen` socket for the current `share`
  gets a whole picture. A change of source, a stop or a lost connection ends the freeze.
- **Commit finished ink through `live` and rebuild the ink layers once on return or first input.**
  In Chrome, `visible` is desynchronized, and updating only a dirty box after returning to the tab
  or on first contact, or painting a shape directly onto `finished`, can leave pixels outside the
  box black or clip earlier ink. Active pens stack in connection order. The top active stroke owns
  `live`, and any earlier active strokes paint onto `composed` in `present`. `restorePicture`
  re-presents the full canvas on foreground return and first contact, and `recoverStroke` runs one
  full `redraw()` on the first added stroke, switching from `"any"` to `"local"` when a peer sent
  that stroke so the tab still recovers on its own first local stroke or note (`contextrestored` on
  `canvas`, `finished` or `live` re-arms `recoverStroke` and repaints those ink layers, without
  recovering `background` or providing general GPU recovery). Outside that recovery pass, `add`
  traces any missing final samples (always re-tracing shapes and markers) into the stroke's `bounds`
  on `live` and copies that box onto `finished`, presenting the full canvas after shapes and markers
  in case the preview shrank, and paints directly onto `finished` only when another active stroke
  still owns `live` or when `live` has lost its context.

## Nothing may stay over the canvas

It would lose its low latency.

- The toolbar takes its own space, also in portrait, where `park` in `web/app.js` moves it down to the
  picture. Folding puts the kept controls in one fixed order for both hands and every width, and
  expanding restores the arranged layout.
- Panels, notices and hints lie over the canvas only for a moment. A pen that touches the screen removes
  them at once and draws (`toolbar.contact()`). No animation may delay it, one that is leaving takes no
  input, and only `transform` and `opacity` move.
- Only `#loupe` may be there during a stroke. It shows what a finger hides while it drags a shape or
  picks a color.

## Selection

- `web/selection.js` measures the finished ink in screen points and the handles in CSS pixels. A
  marquee takes marks whose centers lie inside it. Picking a member includes the whole group.
- Paint the frame only in `present`, after the ink. A drag previews locally from the original strokes,
  commits once on lift and rolls back on cancellation, including when a second finger starts a
  pinch or a peer change updates the drawing.
- Picking or scrubbing in the color panel stages one recolor for the selection and commits it when
  the panel closes, including on canvas contact. Losing the connection or share, or a peer change
  to which strokes are selected, discards the staged color.
- Editing borrows the text field. Apply updates that note and Cancel or dismissal leaves it alone.
  Restore the previous draft and size either way. Open the keyboard on click or touchend, after the
  browser has dismissed popovers for the lift.

## Fingers

- A finger draws only where no pen was ever seen, or where "Draw with finger" is on (`fingerDraws` in
  `web/app.js`). Otherwise fingers only move the view. The switch is in "More" once a pen has been seen,
  and the pen never turns it off.
- A drawing finger goes the way of the pen, but sends nothing until it has moved or lifted, so that the
  start of a pinch leaves no mark anywhere.
- With the text tool a finger places the note, or asks for one, on lifting after a short tap. The pen
  places it on contact.
- A finger's tap that closes a panel draws nothing. Every contact of the pen counts.
- A thumb that rests beside the picture takes no part.

## Phones

- The phone layout is one media query, the same in `web/style.css` and `web/toolbar.js` (`PHONE`):
  narrow, or as short as a phone on its side. Below 360 wide a second pair (`tight`) puts the actions on
  two lines. Change each pair together.
- Which control moves to "More", and when, is under Tablet in [DESIGN.md](../DESIGN.md).
