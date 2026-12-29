# The drawing

The computer owns one drawing, and every tablet shows it. `src/ink.rs` is its model, `src/server.rs`
shares it (`Canvas`) and `src/paint.rs` paints it. On the page, `web/app.js` keeps a copy and
`web/ink.js` paints it.

## Changes

- Every change goes through `Canvas` under one `Ink` lock. Hover stays on the computer, while
  drawing and history changes go out on one broadcast channel so every tablet receives peer gestures
  and its own confirmations in the same host order. Commands for another `share` or while nothing is
  shared are ignored.
- `Ink::apply` in `src/ink.rs` and `apply` in `web/app.js` follow the same history rules for finished
  gestures. Change them together. Live strokes stay separate per `pen` until `End`, and stack in
  connection order on both sides and in exports.
- The page keeps confirmed history in `shared` and previews its own unacknowledged finished gestures
  in `drawing` (`pending`). Peer changes apply to `shared` and rebase `pending` on top. Each ordered
  `ack` or matching `edit` advances `shared` when accepted, or drops the rejected gesture and
  rebases. Disconnecting and `ready` clear `pending` and active input.
- Adding, editing, erasing and clearing are steps of one undo history. A tablet that joins gets all
  of it in `ready`, along with `share`, its own `pen` and `active` strokes, without ending strokes
  in progress.
- Visibility is part of the drawing and is echoed to every tablet. While it is off the overlay
  paints nothing, the pointer included, and tablets keep showing everything.
- Sharing something else (`Share`, which advances `share`) or stopping (`Screen` with `null`) drops
  active strokes, the drawing and its history. Resizing the same source (`Screen` with a size) keeps
  them.
- Copy and Snapshot never change the drawing. People take several while they draw, and clear it
  themselves.

## Selection and editing

- A selection belongs to one tablet. Group membership belongs to the drawing. A group is a common
  nonzero number on its strokes. Grouping a selection replaces earlier groups without changing the
  stacking order. Zero ungroups.
- An `edit` carries one change per stroke id. Apply all of them or none if a stroke is missing,
  ambiguous or of the wrong kind. Undo exchanges only those properties, never the original samples.
  The page previews `edit` in `pending` so undo, redo and clear do not wait for the round trip. The
  computer echoes an accepted `edit` to every tablet, where `ticket` confirms the author's pending
  edit in order, and answers an invalid one with a rejected `ack` to its author alone.
- A transform scales and turns the finished ink clockwise in radians about its first sample, then
  offsets it by fractions of the shared screen. This keeps rotated shapes, arrowheads, nibs, hit
  testing and captures together. A note uses its font size for scale, even in a group.

## Painting

- `src/paint.rs` and `web/ink.js` draw the same thing, with the same names in the same order, and repeat
  the sizes, which are in points of the computer's screen. Change them together.
- A see-through layer never darkens where it overlaps itself (`layer_opacity` fades the parent
  element on the computer, and the page fills one path or an offscreen scratch canvas). On the
  computer, `Layer::fit` fits every non-text sheet, opaque or see-through, to its ink with 1-point
  antialiasing margin, using 4-point steps once finished (`pixel_snap(false)`) and 128-point steps
  while any stroke is in progress. Staying inside the same 128-point box updates `LiveInk` in place
  without rebuilding elements for shapes, markers or brushes, and incremental brushes
  (`Highlighter`, `Marker`, `Fineliner`, `Neon`, and `Pen` without resting pressure replacement)
  append new samples in local coordinates (`Path::append`) until they cross that box. Each active
  `pen` keeps its own live sheets, removed in the frame its finished stroke enters finished ink.
  `Layers::ink` caches the prefix of complete groups of eight finished strokes (`BATCH = 8`) in one
  rasterized `"finished-base"` layer (`.cache()`), memoized by `(last.revision, edits)`. Adding
  strokes (`Layers::add`) keeps that raster until the eighth new stroke advances `last.revision`, and
  `Layers::show_finished` increments `edits` to invalidate it on edits, erases, undo, redo, clear,
  visibility changes or screen resizes. `Rendered::show` wraps each sheet of the remaining recent
  strokes (and of the prefix when `"finished-base"` rebuilds) in its own `memo` keyed by
  `stroke.revision`.
- The page repaints dirty boxes. `bounds` and `changed` in `web/ink.js` and `brush_reach` in
  `src/paint.rs` (`brushReach` in `web/ink.js`) bound what a stroke or its new samples can touch. A
  new tool or a wider part must stay inside them on both sides so live ink does not clip on the
  computer and stale ink does not stay on the page's canvas.

## Text

- A text is one stroke made by one command (`Command::Text`), placed by the left end and the middle
  of its first line, and can arrive while strokes are in progress without ending them.
- The page that places or edits it breaks its long lines (`layOut` in `web/ink.js`), and the breaks are
  part of the text from then on. Each side draws the lines one at a time, from the same font. Characters
  the font lacks come from each system, so their width can differ a little.
- What the computer accepts (`is_text` and `TEXT_SIZES` in `src/ink.rs`) is repeated in `web/text.js`,
  `web/ink.js` and `web/index.html`, including the total line limit after wrapping. It has to hold
  whatever `layOut` returns, as the tablet draws a text before the computer has seen it.
- The page keeps a placed note in `unheard` (`web/app.js`) until its `ack` arrives. A rejected `ack`
  removes the note on rebase and puts its text back into the field. If the connection drops first,
  the next `ready` puts any `unheard` note missing from `strokes` back into the field, while `share`
  or stopping clears `unheard`.

## Messages

`/ink` carries JSON, tagged by `type`: the `Command`s of `src/ink.rs`, and `Request` and `Reply` in
`src/server.rs`.

- Only the computer sends `share` and `screen`. `ready` and `share` carry the `u32` `share` ID, and
  `screen` has the size in points, or `null` while nothing is shared, as in `ready`. Outgoing tablet
  commands carry `share`.
- `ready` also carries the connection's `pen` (`u64`) and `active` (`[pen, stroke]` pairs). Stroke
  gestures (`begin`, `points`, `end`, `cancel`) relayed to other tablets carry `pen`. `Undo` and
  `Redo` finish only that connection's stroke, and disconnecting ends only that `pen` and clears its
  hover.
- To the sender, `begin`, `points` and `cancel` send no reply. `end`, `text`, `erase`, `undo`,
  `redo` and `clear` return `ack` with `accepted: true`, an accepted `edit` is echoed with its
  `ticket`, and `visibility` is echoed to every tablet. An invalid `text` or `edit`, or an `end`
  with no stroke in progress, returns `ack` with `accepted: false` in host order.
- The server watches the snapshot store and sends `snapshots` with the new `count` to other
  connected tablets when one is saved. Outgoing sends time out with inactive connections, and
  relaying peer traffic does not extend a silent tablet's read timeout.
- A binary message is a screenshot to make. A 5-byte prefix holds the action in byte 0 (0 copy, 1
  snapshot, bit 1 set when frozen) and the little-endian `u32` `share` ID in bytes 1..5, followed by
  a PNG of the optimistic `drawing` strokes and live pens in connection order. `Picture::with_drawing`
  puts a live PNG over the latest permitted picture for that `share`, while a frozen PNG already
  includes its background and may differ in size. Both live and frozen exports must still match the
  active `share` and any Linux capture permit through compositing, snapshot storage and clipboard
  delivery. The page encodes the PNG in a worker (`web/png.js`) with a timeout, replacing the worker
  if it errors or stalls and dropping the export if the connection or `share` changed.
- Close code 4401 means that the pairing code is not valid, and 4001 that the app quit. The page retries
  after neither.

`/screen` requires `share` in `hello` and streams only that share. Each frame is four little-endian
`u16`s (screen width and height, left and top of the change) followed by a JPEG. The server checks
that `share` and any capture permit remain valid before and after diff encoding. Every new `share`
starts with a full frame, even when the new source has the same size, and an invalidated frame
resets the diff baseline. The tablet replies `"shown"` before it gets the next frame, and a missing
reply times out and closes `/screen`. If decoding a JPEG fails, the page closes and reopens
`/screen` to recover with a full frame while keeping `/ink`.
