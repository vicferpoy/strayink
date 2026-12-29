# Preparing a release

1. Start a branch named `release/v<version>` from `main`. Set the version in `Cargo.toml`, refresh
   the Strayink entry in `Cargo.lock` and update the download links in the README. Move the
   user-facing changes in the changelog under the version, leaving `Unreleased` in place.
2. Push the branch. **Release packages** builds the Mac disk image, the Windows per-user MSI and
   standalone EXE, and the `amd64` and `arm64` Debian Wayland testing `.deb` packages
   (`scripts/release/linux.sh` on Ubuntu 24.04) on hosted runners. Development and manual runs add
   a `~testYYYYMMDDHHMMSS` UTC Debian version suffix, while `release/v<version>` pushes and
   published releases use the `Cargo.toml` version. The workflow also runs on publication if the
   release has no checksum file, or manually from Actions. It has read access and cannot publish a
   release or create a tag.
3. Download the `Strayink-Windows` and `Strayink-macOS` artifacts from the same successful run into
   an empty folder (and `Strayink-LinuxX64` or `Strayink-LinuxARM64` only when attaching a
   verified Linux testing package). Check the run's commit against the version being released. The
   Windows artifact includes `NOTICES.txt` for the portable EXE, and the installed Windows app, Mac
   bundle and Debian package include it too.
4. Try the packages on a clean machine. Open Strayink, pair a device, draw and save a snapshot.
   Keep the pairing link and QR code out of logs and screenshots. Test updates by quitting
   Strayink and installing the next package in the same location.
5. Write the release notes in `notes.md` alongside the downloads. Include the highlights,
   installation steps, signing status and platform limits. From that folder, set `version` to
   the Cargo version and `commit` to the full build SHA, then prepare the draft.

```sh
shasum -a 256 *.dmg *.msi *.exe NOTICES.txt > SHA256SUMS.txt
gh release create "v$version" --repo vicferpoy/strayink --target "$commit" \
  --draft --title "Strayink $version" --notes-file notes.md \
  *.dmg *.msi *.exe NOTICES.txt SHA256SUMS.txt
```

Check the five attachments and the target commit in the draft. Before attaching either Linux
testing `.deb` to a release, test the `amd64` `.deb` on a physical `x86_64` Linux PC with a real
GPU across launch, Wayland **Window** sharing and KDE Plasma **Screen** sharing. Each path must
either stream clean frames or fail visibly without sending an unsafe frame, and release notes may
claim GPU support only when clean captured frames are verified there. When attaching one or both
testing `.deb` packages, verify their `.deb.sha256` sidecars first, place only the `.deb` files in
the release folder and add `*.deb` to both `shasum -a 256` and `gh release create`, keeping the
normal README download links unchanged. The README download links work once the release is
published. Coordinate the README merge with publication.
