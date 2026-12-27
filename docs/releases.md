# Preparing a release

1. Start a branch named `release/v<version>` from `main`. Set the version in `Cargo.toml`, refresh
   the Strayink entry in `Cargo.lock` and update the download links in the README. Move the
   user-facing changes in the changelog under the version, leaving `Unreleased` in place.
2. Push the branch. **Release packages** builds the disk image, the per-user MSI and the
   standalone EXE on hosted runners. It also runs on publication if the release has no checksum
   file, or manually from Actions. It has read access and cannot publish a release or create a tag.
3. Download both **Strayink** artifacts from the same successful run into an empty folder.
   Check the run's commit against the version being released. The Windows artifact includes
   `NOTICES.txt` for the portable EXE. Both the installed app and the Mac bundle include it too.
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

Check the five attachments and the target commit in the draft. The README download links
work once the release is published. Coordinate the README merge with publication.
