# Changelog

## Unreleased

## 0.3.0

### Added

- On Linux Wayland (experimental, from source or a `.deb` build, with unverified GPU capture),
  share an application **Window** through the desktop portal and PipeWire, or enable a temporary
  KWin script on unsandboxed KDE Plasma 6.6+ Wayland to share a **Screen** or **Region** with
  on-screen ink and automatic pauses during known desktop previews. Show live ink in calls across
  all three modes with **Strayink presentation**.
- Fit narrow or short displays across Windows, macOS and Linux, with a `480 × 328` logical-point
  minimum window, a single-column session layout, a two-row unfolded bar and a compact snapshots
  drawer.

### Changed

- Lower capture latency on KDE Plasma and speed up drawing by caching finished strokes and
  repainting only changed stroke bounds.

### Fixed

- Restore the shared picture and ink in Chrome on Android after returning from another app, and
  keep earlier ink intact when finishing a shape.
- Keep simultaneous pens separate in connection order and keep undo, redo and edits consistent
  when several devices draw together.
- Drop frames, ink and pending copies or snapshots from an earlier share when switching sources,
  even when the new source has the same size.
- Keep Strayink's overlays, region picker and snapshot viewer out of shared pictures on macOS,
  including windows opened during a session.
- Return from the snapshot viewer to ask before clearing all snapshots with `Shift+Delete`, and
  preserve deletion **Undo** while closing the viewer or switching between the window and the bar.

## 0.2.0

### Added

- On supported Windows 11 systems, share your entire display in a call or recording to show
  live annotations. Each stroke still appears just once on your phone or tablet. If Windows
  can't filter a single recording, use **Copy** or **Snapshot** to share the drawing.

## 0.1.0

### Added

- Share a screen, window or region from Windows or macOS. Scan the QR code to draw from a phone
  or tablet in its browser. A shared window follows you as you move or resize it.
- Sketch over a live interface with eight brushes, fifteen shapes and editable text. Group marks,
  move them together or zoom in to place an arrow precisely. Click through the ink on the computer.
- Invite another device to draw with you. Everyone sees the same ink, including edits and undo.
- Freeze a frame on your device while the computer moves on. Draw on the still image, then
  return to the live view without losing your marks.
- Copy an annotated image to the computer's clipboard or take a snapshot. Keep several on the
  clothesline, then drag one into a message or save it before quitting.
- Connect over a local network without an account, or use a USB cable with Android.
