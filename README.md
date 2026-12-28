<p align="center">
  <a href="#a-design-review-in-50-seconds">
    <img src="docs/media/cover.png" alt="Strayink — Draw what you mean." width="100%">
  </a>
</p>

<p align="center">
  Draw live on your Mac or Windows PC from the browser on your phone or tablet.<br>
  Circle a button, show where it belongs and share a snapshot.
</p>

<p align="center">
  <strong><a href="#a-design-review-in-50-seconds">Watch demo</a></strong> ·
  <a href="#install">Install</a> ·
  <a href="#draw">Draw</a> ·
  <a href="#snapshots">Snapshots</a>
</p>

## A design review in 50 seconds

https://github.com/user-attachments/assets/f4191645-ebe1-4d22-9068-736478e36ab7

## Install

**[Windows installer](https://github.com/vicferpoy/strayink/releases/download/v0.2.0/Strayink-v0.2.0-windows-x64.msi)**
· [Portable EXE](https://github.com/vicferpoy/strayink/releases/download/v0.2.0/Strayink-v0.2.0-windows-x64.exe)
· **[Mac disk image](https://github.com/vicferpoy/strayink/releases/download/v0.2.0/Strayink-v0.2.0-macos-arm64.dmg)**
· [Changelog](CHANGELOG.md)

- **Windows x64** — Run the installer and open Strayink from Start, or run the portable EXE
  from a folder you'll keep. Allow connections on your private network if Windows asks.
- **Mac with Apple silicon** — Open the disk image, drag Strayink to Applications and allow
  [Screen Recording](https://support.apple.com/guide/mac-help/control-access-to-screen-recording-on-mac-mchld6aa7d23/mac)
  when prompted.
- **Linux Wayland (testing preview)** — Build from source below, or from a folder containing only
  the testing `.deb` for your architecture on 64-bit Debian or Ubuntu, run
  `sudo apt install ./strayink_*.deb` (packages built on Ubuntu 24.04 require `glibc` 2.39 or
  newer and `libpipewire-0.3-0t64`).

The Windows builds are unsigned and the Mac app isn't notarized. Your system may warn you or
block the first launch. See the [release notes and checksums](https://github.com/vicferpoy/strayink/releases/tag/v0.2.0).

### Build from source

Install [Git](https://git-scm.com) and [Rust](https://rustup.rs), along with the platform prerequisites below.

- **Windows** — [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
  with the C++ desktop workload.
- **macOS** — Xcode Command Line Tools (`xcode-select --install`), plus
  [Screen Recording permission](https://support.apple.com/guide/mac-help/control-access-to-screen-recording-on-mac-mchld6aa7d23/mac)
  in **System Settings → Privacy & Security** for the app or terminal that launches Strayink.
- **Linux (Wayland testing preview)** — On 64-bit Debian or Ubuntu (`amd64` or `arm64`, built in CI
  on Ubuntu 24.04), install `build-essential`, `pkg-config`, `libpipewire-0.3-dev`,
  `libclang-dev`, `libxkbcommon-dev`, `libwayland-dev` and `libxcb1-dev`. Running a release build requires a Wayland desktop session, a
  working Vulkan driver (`libvulkan1`), `xdg-desktop-portal` with your desktop's screencast
  backend, `pipewire`, and either `zenity` or `kdialog` on `PATH` for startup error dialogs. To
  build a local testing `.deb`, run `cargo build --release --locked`, generate `target/NOTICES.txt`
  with `scripts/release/notices.sh` (requires `python3` and `cargo-about`), then install `dpkg-dev`
  and `desktop-file-utils` and run `scripts/release/linux.sh`.

```sh
git clone https://github.com/vicferpoy/strayink.git
cd strayink
cargo install --path . --locked
```

Run `strayink`, or run `cargo run --release` straight from the checkout.

## Privacy and connecting

Strayink runs locally with no accounts or external servers, and streams only while sharing with a
connected device. Each launch creates a new pairing link. Local traffic — including pictures of your
screen — is not encrypted, so use a network you trust or connect over USB.

Pick a **Screen**, **Window** or **Region**, scan the QR code with your phone or tablet on the
same network and open the link in its browser — nothing to install on your device. On Windows and
macOS, a shared window is followed as it moves and resizes, and anything covering it is shared too.

Draw with a pen or finger while clicks on the computer pass straight through the ink. Once
connected on Windows or macOS, the window steps aside for a small draggable bar and an icon by the
clock (in the menu bar on macOS). Switching to another source clears the ink. Use the bar, window
or icon menu to **Stop sharing**, and choose **Quit Strayink** from that icon to exit completely.

On the Linux testing preview, sharing requires a native Wayland desktop session (native X11
sessions are not supported). **Window** sharing requests a single application window through the
desktop portal chooser and PipeWire (tested in virtual machines on GNOME 46 and 51 and KDE Plasma
6.6.7 and 6.7.4), with no overlay or bar over the source window. Ink appears on your device, in snapshots and in the
separate borderless **Strayink presentation** window (dragged by its picture, resized from its
edges or closed with `Esc`). **Screen** and **Region** on Linux are available only in unsandboxed
KDE Plasma 6.6+ Wayland when you explicitly enable the temporary KWin script, which hides
Strayink's own windows from monitor captures before opening the system screen chooser. Multiple
non-overlapping displays are supported when exact position and dimensions identify the chosen
screen. A Strayink window still shows if you pick that window directly in another app, and desktop
menus drawn outside Strayink's process (such as the tray menu) can still appear in a shared screen
or region. For **Region**, grant the full screen in the system dialog and drag the rectangle on
that display so frames are cropped locally before anything goes to your device. Stop sharing first
before switching away from a Linux screen or region. When the last connected device leaves, Linux
pauses frame capture (leaving **Strayink presentation** blank until a device returns) while keeping
your chosen source and ink, and sends a fresh frame when a device reconnects — the portal grant,
its system sharing indicator and any KWin script stay active until **Stop sharing** or quit.
Revoking permission or locking or sleeping the desktop stops sharing immediately, and changing
display layout or losing KWin protection stops any screen or region share. Opening **Save as…** or
dragging a snapshot out stops any active screen or region share before external desktop UI opens,
and blocks starting a new share until the save dialog closes or the drag finishes. Launching Strayink again from your desktop
launcher or tray icon reopens the existing window (a terminal launch without an activation token
may only highlight it in the taskbar).

<details>
<summary><strong>Connect over USB on Android</strong></summary>

USB bypasses Wi-Fi. In supported browsers, Strayink can receive pen input between frames and
ask the browser to keep the screen awake.

Enable **USB debugging** on your Android phone or tablet, connect it by cable and forward port
`7420` with `adb` from [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools).

```sh
adb reverse tcp:7420 tcp:7420
```

Click **Over USB** in Strayink to copy this command and the `localhost` link to open on your
device.

</details>

## Draw

<p align="center">
  <img src="docs/media/brushes.png" alt="The Brushes panel open in the toolbar over the booking page, showing eight brush stroke samples with size and opacity sliders" width="49%">
  <img src="docs/media/shapes.png" alt="The Shapes panel open over the same booking page, showing fifteen shapes, outline, tint and solid fills, a size slider and the snap switch" width="49%">
</p>

- **Brushes and shapes.** Eight brushes with size and opacity (from a pressure-sensitive pen to a
  highlighter), fifteen shapes with outline, tint or solid fills (arrows, brackets, bubbles,
  numbered markers and more) and a stroke eraser. Hold still at the end — or use the snap switch —
  for squares, circles and 45° angles.
- **Notes and color.** Place wrapped notes with your device's keyboard, dictation or pen
  handwriting. Double-tap a note with Text or Select to edit it, even in a group. Change its size,
  make it bold or add a contrasting background. Pick from 165 colors, mix any shade, enter hex or
  sample from the screen.
- **Select.** Tap a mark or drag around several. Drag inside the frame to move them, a corner to
  resize them or the round handle to rotate them. Choose **Group** to keep them together.
- **Pen, palm and zoom.** Once a pen touches the screen, fingers only pan and pinch-zoom up to 800%
  (**Draw with finger** in **More** restores finger drawing). The toolbar folds, flips sides and
  adapts to phones.
- **Shared ink.** Connect more devices with **Add device** so strokes, undo and clear stay in sync
  everywhere. Toggle **Ink** to hide the computer's overlay while devices keep drawing.
- **Freeze frame.** Tap pause to keep drawing on the same picture while the computer moves on.
  Only your view freezes. Ink stays shared, and **Copy** and **Snapshot** use the frozen picture.
  Tap play to return to the live view with your ink intact.

<p align="center">
  <img src="docs/media/review.gif" alt="An arrow points from a handwritten 'Price?' to the circled 'Book a stay' button on a booking page" width="600">
</p>

## Snapshots

<p align="center">
  <img src="docs/media/desktop.png" alt="Strayink's window on the computer showing Screen selection below three snapshots hanging on the clothesline" width="600">
</p>

**Copy** puts the shared picture with ink on the computer's clipboard, even when ink is hidden.
**Snapshot** hangs a print on a clothesline from the bar or window without clearing the ink.

Copy, save, delete, drag a print into another app or click to view full size. Snapshots stay in
memory until you quit (on Linux, dragging a print to an app that takes a file stages a temporary
PNG in your private temporary folder, which can remain after quitting until a drag more than 24
hours later removes it).

<details>
<summary><strong>Keyboard shortcuts</strong></summary>

**In the browser**

- `Ctrl+Z` / `Cmd+Z` and `Ctrl+Shift+Z` / `Cmd+Shift+Z` — undo and redo
- `0` — show the whole shared screen
- `Ctrl` + wheel (or trackpad pinch) — zoom up to 800%
- `Ctrl+Enter` / `Cmd+Enter` — finish a note so the next tap places it
- `Esc` — close a panel or cancel color sampling

**In the snapshots line and viewer**

- `Left`, `Right`, `Home`, `End` — move along the snapshots
- `Enter` — open or close the viewer
- `Ctrl+C` / `Cmd+C` and `Ctrl+S` / `Cmd+S` — copy or save
- `Delete` — delete a snapshot (`Shift+Delete` twice clears all)
- `Ctrl+Z` / `Cmd+Z` — undo the last deletion or clear while the line is open
- `Esc` — leave the viewer, cancel confirmation or close the line

**When choosing a region**

- Arrow keys — move the region (`Shift` + arrow keys resize it)
- `Enter` / `Esc` — share or cancel

</details>

<a name="screen-capture-on-windows"></a>

## Presenting in a call

On Windows and macOS, keep your device connected and share your **entire screen** in the meeting
app. Draw a test stroke. If it doesn't show up in the preview, tap **Copy** and paste the image
into the chat on your computer.

On Linux, when sharing a **Window**, click **Show presentation window** and share **Strayink
presentation** in the meeting app so people in the call see the window with live ink and no
controls. Sharing the app window or your screen directly won't include the ink. When sharing a
**Screen** or **Region** on KDE Plasma with the KWin script active, KWin hides live ink from the
meeting app's screen share too, so tap **Copy** on your device and paste frames into chat.

## Contributing

Issues and pull requests are welcome. Read [`AGENTS.md`](AGENTS.md) and [`DESIGN.md`](DESIGN.md)
before changing code.

## License

Source-available under the MIT License with the Commons Clause 1.0 ([`LICENSE`](LICENSE)). Free to
use — including in paid work — and to fork, copy, modify and share under the same terms, keeping
both the MIT and Commons Clause notices. You may not sell Strayink or offer a paid product or
service (including paid hosting, consulting or support) whose value derives entirely or
substantially from its functionality.

Interface set in [MuseoModerno](https://github.com/Omnibus-Type/MuseoModerno) by Omnibus-Type,
under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
