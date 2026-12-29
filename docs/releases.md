# Preparing a release

The `release` GitHub environment is restricted to `main` with `vicferpoy` as a required reviewer
and self-review allowed for this single-maintainer repository. Starting the workflow and approving
or rejecting the `release` deployment in GitHub are the only manual steps.

## Start a run

- Keep user-facing changes under `## Unreleased` in `CHANGELOG.md`. Open **Actions → Release
  packages → Run workflow** on `main` and enter a bare `X.Y.Z` `version` higher than `Cargo.toml`,
  such as `0.3.0` without `v`. Leave `include_linux` off unless attaching both Linux testing `.deb`
  packages after physical GPU checks on this candidate.
- Leaving `version` blank with `include_linux` off builds packages only (with a
  `~testYYYYMMDDHHMMSS` UTC Debian suffix), as do `release/v*` pushes and the `release` event
  fallback when `SHA256SUMS.txt` is absent. Entering a `version` outside `main` rehearses the
  candidate and uploads review artifacts without requesting deployment or publishing.
- A versioned run moves `## Unreleased` under the new version, renders `scripts/release/notes.md`
  (falling back to a comparison link when `Unreleased` is empty), updates `Cargo.toml`,
  `Cargo.lock` and `README.md`, and tests and packages that commit across Windows x64, Apple
  silicon macOS and `amd64` and `arm64` Ubuntu 24.04 (`NOTICES.txt` embedded in the MSI, Mac
  bundle and `.deb` packages and placed beside the portable EXE). Windows checks include a clean
  MSI install, an upgrade from the previous published MSI and uninstall. The run posts a summary
  and uploads `release-candidate` (`notes.md`, `release.bundle` and `dist/` with `SHA256SUMS.txt`,
  adding both `.deb` files only when `include_linux` is enabled while leaving the normal
  `README.md` download links unchanged).

## Review and approve

- Before deciding in **Review deployments → release → Approve and deploy** (or rejecting to leave
  `main`, tags and Releases untouched), inspect the run summary and `release-candidate`
  (`notes.md`, `SHA256SUMS.txt` and `release.bundle`).
- Recommended smoke checks on `dist/` downloads include opening Strayink on a clean machine,
  pairing a device, drawing with a pen, saving a snapshot and testing an upgrade in place after
  quitting Strayink, keeping pairing links and QR codes out of logs and screenshots.
- Required when `include_linux` is enabled — verify `SHA256SUMS.txt` and test
  `strayink_<version>_amd64.deb` from `dist/` on a physical `x86_64` Linux PC with a real GPU
  across launch, Wayland **Window** sharing and KDE Plasma **Screen** sharing before approving.
  Each path must either stream clean frames or fail visibly without sending an unsafe frame. Keep
  Linux framed as testing, and claim GPU support in release notes only when clean captured frames
  are verified on that machine. Approving with `include_linux` enabled certifies those checks for
  this candidate.

## Publish and recovery

- After approval, the publish job verifies the authorized `main` run and checks `release.bundle`,
  `notes.md` and `dist/` checksums. If `main` moved while waiting for approval, it stops without
  touching refs or releases. Otherwise it uses `GITHUB_TOKEN` to push a temporary
  `release/v<version>` branch, create a draft release, upload and verify every asset, atomically
  advance `main` and `v<version>` while removing `release/v<version>`, and publish the release.
- Rerun failed jobs of the same workflow run for a temporary outage or failed upload. For an
  obsolete candidate or one needing fixes, start over on the new `main`. If `main` moved during
  upload after approval, atomic promotion refuses the ref update and can leave the verified draft
  and `release/v<version>` branch behind, which a fresh run for that version will refuse. Inspect
  them and remove only those belonging to the abandoned candidate before reusing the version. Never
  replace an unrelated branch, tag or published release.
