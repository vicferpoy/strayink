<p align="center">
  <a href="#a-design-review-in-50-seconds">
    <img src="docs/media/cover.png" alt="Strayink — Draw what you mean." width="100%">
  </a>
</p>

<p align="center">
  Draw live on Windows, macOS or Linux Wayland (experimental) from the browser on your phone or tablet.<br>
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

**[Windows installer](https://github.com/vicferpoy/strayink/releases/download/v0.3.0/Strayink-v0.3.0-windows-x64.msi)**
· [Portable EXE](https://github.com/vicferpoy/strayink/releases/download/v0.3.0/Strayink-v0.3.0-windows-x64.exe)
· **[Mac disk image](https://github.com/vicferpoy/strayink/releases/download/v0.3.0/Strayink-v0.3.0-macos-arm64.dmg)**
· [Changelog](CHANGELOG.md)

- **Windows x64** — Run the installer and open Strayink from Start, or run the portable EXE
  from a folder you'll keep. Allow connections on your private network if Windows asks.
- **Mac with Apple silicon** — Open the disk image, drag Strayink to Applications and allow
  [Screen Recording](https://support.apple.com/guide/mac-help/control-access-to-screen-recording-on-mac-mchld6aa7d23/mac)
  when prompted.
- **Linux Wayland (experimental)** — Build from source below, or install an experimental 64-bit
  Debian or Ubuntu `.deb` (`amd64` or `arm64`, check with `dpkg --print-architecture`, built on
  Ubuntu 24.04 for `libc6` 2.39+ and `libpipewire-0.3-0t64`, quit Strayink first when updating).
  GPU capture on Linux is unverified, so check the shared picture on your device before sharing
  sensitive material. When a [release](https://github.com/vicferpoy/strayink/releases) includes
  optional experimental `.deb` assets, download the `.deb` and `SHA256SUMS.txt` into an empty
  folder and run `sha256sum --check --ignore-missing ./SHA256SUMS.txt`. For a CI build from any
  revision, sign in to GitHub, open a successful
  [**Release packages**](https://github.com/vicferpoy/strayink/actions/workflows/packages.yml) run,
  download `Strayink-LinuxX64` or `Strayink-LinuxARM64`, extract only that archive with its
  `.deb.sha256` sidecar into an empty folder and run `sha256sum --check ./strayink_*.deb.sha256`.
  Then install the verified package.

  ```sh
  sudo apt install ./strayink_*.deb
  ```

The Windows builds are unsigned and the Mac app isn't notarized. Your system may warn you or
block the first launch. See the [release notes and checksums](https://github.com/vicferpoy/strayink/releases/tag/v0.3.0).

### Build from source

Install [Git](https://git-scm.com) and [Rust](https://rustup.rs), along with the platform prerequisites below.

- **Windows** — [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
  with the C++ desktop workload.
- **macOS** — Xcode Command Line Tools (`xcode-select --install`), plus
  [Screen Recording permission](https://support.apple.com/guide/mac-help/control-access-to-screen-recording-on-mac-mchld6aa7d23/mac)
  in **System Settings → Privacy & Security** for the app or terminal that launches Strayink.
- **Linux Wayland (experimental)** — On 64-bit Debian or Ubuntu (`amd64` or `arm64`), install
  `build-essential`, `pkg-config`, `libpipewire-0.3-dev`, `libclang-dev`, `libxkbcommon-dev`,
  `libwayland-dev` and `libxcb1-dev`. Running a release build also needs a Wayland session,
  `libvulkan1`, `pipewire`, `xdg-desktop-portal` with a screencast backend, and `zenity` or
  `kdialog` on `PATH` for startup error dialogs. To package a local `.deb`, build with
  `cargo build --release --locked`, run `scripts/release/notices.sh` (needs `python3` and
  `cargo-about`), install `dpkg-dev` and `desktop-file-utils`, and run `scripts/release/linux.sh`.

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

Draw with a pen or finger while clicks on the computer pass straight through the on-screen ink. On
Windows and macOS (and on KDE Plasma **Screen** or **Region** shares with a tray icon), connecting
hides the main window and leaves a small draggable bar at the top of the shared screen plus an icon
by the clock (in the menu bar on macOS). Click **Change** to browse tabs without interrupting your
session. Switching sources clears the ink, and on a Linux **Screen** or **Region** share opening
the system chooser stops sharing right away even if canceled. Use the bar, window or tray menu to
**Stop sharing**, and choose **Quit Strayink** from the tray menu to exit (without a tray icon and
with no system chooser waiting, closing the window quits).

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

<a name="linux-wayland-in-testing"></a>

### Linux Wayland (experimental)

Experimental support with unverified GPU capture. Check the shared picture on your device before
sharing sensitive material. Requires a native Wayland session (no X11), and Wayland asks
permission each time you share.

| Mode | Requirement | On your computer |
|---|---|---|
| **Window** | Wayland portal with single-window capture and hidden cursor, such as GNOME or KDE Plasma (use on GNOME) | Control window stays open, no source overlay or bar. Ink shows on your device, in snapshots and in **Strayink presentation** |
| **Screen**, **Region** | Unsandboxed KDE Plasma 6.6+ Wayland via **Choose screen with KWin** or **Choose region with KWin** | On-screen ink and bar while a temporary KWin script hides Strayink's windows in monitor captures (not guaranteed for every version or plugin) |

- **Region and monitors** — Grant the monitor in the system dialog and drag the crop locally before
  anything is sent. Multiple non-overlapping monitors need exact portal position and size.
- **Pauses and limits** — On Plasma **Screen** or **Region**, known desktop previews and switchers
  pause the picture until closed while devices keep drawing. External menus, uncovered effects and
  direct Strayink window picks can still appear.
- **Changing and exporting** — **Change** browses tabs safely, while opening the system chooser
  from **Screen** or **Region** stops sharing and clears ink even if canceled. **Save as…** or
  snapshot drags also stop **Screen** or **Region** (or an unconfirmed choice), keep **Window**
  active, and block new shares until done.
- **Disconnects and revocation** — When the last device leaves, capture pauses (**Strayink
  presentation** blanks) while keeping your source, ink, portal grant and KWin script until **Stop
  sharing** or quit. Revoking permission or locking or sleeping stops sharing, and display changes
  or lost KWin protection end **Screen** or **Region**.

<details>
<summary><strong>Linux troubleshooting</strong></summary>

- **Startup** — Needs a Wayland login and working Vulkan. Port `7420` must be free at launch (a
  running Strayink already uses `7420`).
- **Chooser or KWin** — Needs `pipewire` and `xdg-desktop-portal` with a screencast backend. On
  Plasma, close open previews if verification waits, and run unsandboxed with a private temp
  folder.
- **Wi-Fi** — Allow local TCP `7420` in your firewall, or use **Over USB** above.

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
  everywhere. Toggle **Ink** to hide ink on the computer while devices keep drawing.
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

**Copy** puts the shared picture with ink on the computer's clipboard, even when ink is hidden (on
GNOME and other Wayland desktops that block background clipboard updates, focus the Strayink window
first). **Snapshot** hangs a print on a clothesline from the bar or window without clearing the
ink.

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

On Linux Wayland, sharing the original window or a KWin-protected monitor directly in a call leaves
out your live ink. Follow these steps in **Window**, **Screen** or **Region**.

- Connect your device and keep **Ink on computer** turned on. If the Strayink window hid on
  connection, reopen it from the Strayink logo on the floating bar, **Open Strayink** in the tray
  menu or your desktop app launcher.
- Click **Show presentation window** and share only **Strayink presentation** as a window in the
  meeting app (drag its picture, resize its edges or press `Esc` to close). On a Plasma **Screen**
  or **Region** share, place it on another monitor or behind the meeting app to avoid double ink
  locally.
- Draw a test stroke and check the call preview, or tap **Copy** to paste annotated frames into
  chat (focus the Strayink window first if your desktop blocks background clipboard updates).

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
