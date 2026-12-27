# The drawing

The computer owns one drawing, and every tablet shows it. `src/ink.rs` is its model, `src/server.rs`
shares it (`Canvas`) and `src/paint.rs` paints it. On the page, `web/app.js` keeps a copy and
`web/ink.js` paints it.

## Changes

- Every change goes through `Canvas::apply`, which relays it to the other tablets under the same lock,
  so that all of them get the changes in one order.
- `Ink::apply` in `src/ink.rs` and `apply` in `web/app.js` follow the same rules. Change them together.
- Adding, editing, erasing and clearing are steps of one undo history. A tablet that joins gets all of it.
- Visibility is part of the drawing. While it is off the overlay paints nothing, the pointer included,
  and tablets keep showing everything.
- Sharing something else (`Share`) drops the drawing and its history. A new size (`Screen`) keeps them.
- Copy and Snapshot never change the drawing. People take several while they draw, and clear it
  themselves.

## Selection and editing

- A selection belongs to one tablet. Group membership belongs to the drawing. A group is a common
  nonzero number on its strokes. Grouping a selection replaces earlier groups without changing the
  stacking order. Zero ungroups.
- An `edit` carries one change per stroke id. Apply all of them or none if a stroke is missing,
  ambiguous or of the wrong kind. Undo exchanges only those properties, never the original samples.
  The computer echoes the edit to its author too. The ticket lets the page wait for its own edit
  before undoing it.
- A transform scales and turns the finished ink clockwise in radians about its first sample, then
  offsets it by fractions of the shared screen. This keeps rotated shapes, arrowheads, nibs, hit
  testing and captures together. A note uses its font size for scale, even in a group.

## Painting

- `src/paint.rs` and `web/ink.js` draw the same thing, with the same names in the same order, and repeat
  the sizes, which are in points of the computer's screen. Change them together.
- A see-through layer never darkens where it overlaps itself. The overlay fades a whole element, the one
  around the canvas and as small as the stroke. The page fills one path, or a canvas of its own.
- The page repaints boxes, not whole frames. `bounds` and `changed` in `web/ink.js` say what a stroke, or
  its new samples, can touch. A new tool or a wider part has to stay inside them, or stale ink stays on
  the canvas.

## Text

- A text is one stroke made by one command (`Command::Text`), placed by the left end and the middle of
  its first line.
- The page that places or edits it breaks its long lines (`layOut` in `web/ink.js`), and the breaks are
  part of the text from then on. Each side draws the lines one at a time, from the same font. Characters
  the font lacks come from each system, so their width can differ a little.
- What the computer accepts (`is_text` and `TEXT_SIZES` in `src/ink.rs`) is repeated in `web/text.js` and
  `web/index.html`. It has to hold whatever `layOut` returns, as the tablet draws a text before the
  computer has seen it.
- The page keeps a placed note until it hears from the computer after it (`unheard` in `web/app.js`). A
  dead connection takes what is sent, and the next `ready` replaces the drawing: a note missing there
  goes back into the field.

## Messages

`/ink` carries JSON, tagged by `type`: the `Command`s of `src/ink.rs`, and `Request` and `Reply` in
`src/server.rs`.

- Only the computer sends `share` and `screen`. `screen` has the size in points, or `null` while nothing
  is shared, as in `ready`.
- A binary message is a screenshot to make: byte 0 is the action (0 copy, 1 snapshot) and the rest a PNG
  of the strokes, transparent and of the picture's size. `Picture::with_drawing` puts it over the latest
  picture. With the frozen flag (bit 1) set, the PNG already includes the frozen background and may
  have a different size from the live picture. The page makes the PNG in a worker (`web/png.js`):
  on its own thread the browser encodes in idle time, and a busy page waits seconds.
- Close code 4401 means that the pairing code is not valid, and 4001 that the app quit. The page retries
  after neither.

`/screen` carries the picture: four little-endian `u16`s (screen width and height, left and top of the
change) followed by a JPEG. The tablet acknowledges each one before it gets the next.
