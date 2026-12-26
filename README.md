<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/lockup-on-dark.svg">
    <img src="assets/logo/lockup-on-light.svg" alt="Strayink" width="270" height="56">
  </picture>
</h1>

Draw on top of any computer screen from a tablet with a stylus. The computer shows a transparent
overlay that lets every click through; the tablet only needs a browser, where it shows the
computer's screen live to draw on.

- Share a whole screen, an application window or a region you drag on the screen. A thin outline
  shows what is shared, and can be switched off. A window is followed as it moves and changes size,
  and whatever covers it is shared too.
- Eight brushes with their own thickness and opacity, from a pressure-sensitive pen to a
  highlighter, fifteen shapes with outline, tint or solid fills, and a stroke eraser.
- Without a pen, one finger draws. From the first time the page sees a pen, fingers only move the
  view, so the palm can rest, and the device remembers it. "Draw with finger" in the "More" panel
  brings finger drawing back.
- Write a note with the device's keyboard, dictation or pen handwriting, in a size from 12 to 96
  points, then tap where it goes. Long lines wrap to stay on the shared screen. It is one more stroke:
  erased, undone and copied like the others.
- Hold the pen still before lifting it to make a rectangle or ellipse as wide as it is tall, or to
  turn a line or arrow to the nearest 45°. A switch in the shapes panel does it without waiting.
- A grid of 165 tones, the latest colors used, any other one, or one picked from the shared screen.
- The toolbar folds away, and its drawing tools can move to the other side for the left hand. With a
  keyboard: `Ctrl+Z` undoes, `Ctrl+Shift+Z` redoes and `0` shows the whole screen.
- It works on a phone too, held either way: the toolbar is smaller, its panels open from the bottom
  and folding moves into the "More" panel. On a narrow one full screen does too, and copying while
  zoomed in.
- Pinch with two fingers to zoom in up to 800% and draw on small details. Tap the percentage to
  see the whole screen again. With a mouse or trackpad, hold `Ctrl` and use the wheel.
- The drawing lives on the computer. Every tablet shows the same one, and undoing, redoing or
  clearing it anywhere does so everywhere. Undo also brings back a cleared drawing.
- Once a tablet draws, a small bar shows at the top of what is shared, and stays out of captures.
  Unfold it to hide the drawing or the outline, clear the drawing, open the snapshots, share something
  else or stop. Drag it by its mark, its grip or any blank part. Hidden, it comes back from the icon
  next to the clock.
- The ink button hides the drawing on the computer. Tablets keep showing it, and can go on drawing.
  The outline has its own switch.
- While a tablet is connected, the app's window can also hide the drawing, clear it and stop sharing.
- The copy button puts a screenshot with the drawing on the computer's clipboard, hidden or not.
- The snapshot button keeps such a screenshot on the computer. Neither button changes the drawing, so
  several can show it step by step. Snapshots hang on a clothesline that comes out of the bar or below
  the header of the app's window, opened and closed by each Snapshots button.
- The app lives in the background. Once a tablet draws, its window goes away (unless its clothesline
  is open) and an icon stays next to the clock (in the menu bar on macOS), with a menu to open the
  window, change or stop what is shared, and quit. Minimize hides the window, bar and outline together
  until reopened from that icon. Closing the window doesn't quit, and only one copy runs: opening the
  app again brings the window back.

Early prototype: it has only been run on Windows.

## Run it

You need [Rust](https://rustup.rs) and a C++ toolchain: the Visual Studio C++ Build Tools on
Windows, or the Xcode Command Line Tools (`xcode-select --install`) on macOS.

```sh
cargo run --release
```

Choose what to share, then scan the QR code with the tablet. Both devices must be on the same
network.

## Connect over USB

USB avoids Wi-Fi delays and gives the page a secure context, which unlocks full-rate pen input and
keeps the tablet awake. Enable USB debugging on the tablet, then:

```sh
adb reverse tcp:7420 tcp:7420
```

Under **Over USB**, the app shows this command and the address to open on the tablet.

## Snapshots

The line runs from the oldest snapshot to the newest. Run it with the wheel, a trackpad, its
scrollbar or by dragging the bare cord. Pressing elsewhere takes the bar's line back; the window's
line stays open while you use the window. Each print can be copied, saved, deleted, dragged into
another app, or opened — over the whole screen from the bar, or inside the window — where it can also
be seen at its actual size. With the keyboard: arrows, `Home` and `End` move along the line and the
viewer, `Enter` opens and closes, `Delete` removes, `Shift+Delete` twice clears the line, `Ctrl+Z`
brings back the last removal while the line is out, `Ctrl+C` copies, `Ctrl+S` saves and `Esc` closes.

Snapshots are kept in memory only: quitting the app loses whatever was not copied or saved.

## Screenshots and screen sharing on Windows

The overlay hides from screen captures so the drawing isn't streamed back to the tablet that made
it. Other capture tools (Snipping Tool, OBS, video calls) don't see the drawing either; use the copy
button for screenshots. The app's own window is left out of captures too, as it shows thumbnails of
what there is to share. It adds the tablet's drawing to the picture of the screen the computer
already has, so nothing changes on the computer's screen.

## Security

Every launch creates a new pairing token, and only a device that has it can see the screen and draw.
Traffic, including the picture of the screen, is not encrypted: use a network you trust or USB.

## Font

The interface is set in [MuseoModerno](https://github.com/Omnibus-Type/MuseoModerno) by Omnibus-Type,
under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
