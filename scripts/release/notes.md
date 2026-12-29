## Highlights

{{changes}}

## Install and update

- **Windows x64** — Run
  [`Strayink-v{{version}}-windows-x64.msi`](https://github.com/vicferpoy/strayink/releases/download/v{{version}}/Strayink-v{{version}}-windows-x64.msi)
  and open Strayink from Start, or place
  [`Strayink-v{{version}}-windows-x64.exe`](https://github.com/vicferpoy/strayink/releases/download/v{{version}}/Strayink-v{{version}}-windows-x64.exe)
  in a folder you'll keep alongside
  [`NOTICES.txt`](https://github.com/vicferpoy/strayink/releases/download/v{{version}}/NOTICES.txt).
  Allow private-network access if Windows asks. Quit Strayink before updating.
- **Mac with Apple silicon** — Open
  [`Strayink-v{{version}}-macos-arm64.dmg`](https://github.com/vicferpoy/strayink/releases/download/v{{version}}/Strayink-v{{version}}-macos-arm64.dmg),
  drag Strayink to Applications and allow **Screen Recording** in **System Settings → Privacy &
  Security** when prompted. Quit Strayink before updating.
- **Linux Wayland (experimental)** — When optional `strayink_{{version}}_amd64.deb` and
  `strayink_{{version}}_arm64.deb` files are attached, they are experimental builds with unverified
  GPU capture. Check the shared picture on your device before sharing sensitive material, and quit
  Strayink before updating. Build steps, CI packages and Wayland session limits are in the
  [Linux Wayland guide](https://github.com/vicferpoy/strayink/blob/v{{version}}/README.md#linux-wayland-experimental).

The Windows builds are unsigned and the Mac app is ad-hoc signed without Apple notarization, so
your system may warn or block the first launch. Verify downloads against
[`SHA256SUMS.txt`](https://github.com/vicferpoy/strayink/releases/download/v{{version}}/SHA256SUMS.txt).
Local network traffic is unencrypted, so use a trusted network or USB. See the
[guide](https://github.com/vicferpoy/strayink/blob/v{{version}}/README.md) and
[changelog](https://github.com/vicferpoy/strayink/blob/v{{version}}/CHANGELOG.md).
