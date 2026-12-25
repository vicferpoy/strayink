<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/lockup-on-dark.svg">
    <img src="assets/logo/lockup-on-light.svg" alt="Inkpane" width="283" height="72">
  </picture>
</h1>

Draw on top of any computer screen from a tablet with a stylus. The computer shows a transparent
overlay that lets every click through; the tablet only needs a browser, where it shows the
computer's screen live to draw on.

- Share a whole display, an application window or a region you drag on the screen. A thin outline
  shows what is shared, and can be switched off. A window is followed as it moves and changes size,
  and whatever covers it is shared too.
- Pen with pressure, arrows, rectangles and ellipses. Fingers never draw, so the palm can rest.
  Hold the pen still before lifting it to make a rectangle or ellipse as wide as it is tall, or to
  turn an arrow to the nearest 45°.
- Pinch with two fingers to zoom in up to 800% and draw on small details. Tap the percentage to
  see the whole screen again. With a mouse or trackpad, hold `Ctrl` and use the wheel.
- The drawing lives on the computer. Every tablet shows the same one, and undoing or clearing it
  anywhere does so everywhere. Undo also brings back a cleared drawing.
- The eye button hides the drawing on the computer. Tablets keep showing it, and can go on drawing.
  The outline has its own switch, and the app's window says that the drawing is hidden.
- The copy button puts a screenshot with the drawing on the computer's clipboard, hidden or not.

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

Open the USB address the app shows next to the QR code.

## Screenshots and screen sharing on Windows

The overlay hides from screen captures so the drawing isn't streamed back to the tablet that made
it. Other capture tools (Snipping Tool, OBS, video calls) don't see the drawing either; use the copy
button for screenshots. The app's own window is left out of captures too, as it shows thumbnails of
what there is to share. It adds the tablet's drawing to the picture of the screen the computer
already has, so nothing changes on the computer's screen.

## Security

Every launch creates a new pairing token, and only a device that has it can see the screen and draw.
Traffic, including the picture of the screen, is not encrypted: use a network you trust or USB.
