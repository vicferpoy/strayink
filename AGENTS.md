# Strayink

Draw with a tablet's stylus on top of a computer screen, mostly for notes and feedback on user
interfaces. A Rust app for Windows and macOS, with a Linux testing build, shares the screen and
shows the ink. The tablet opens a web page that the app serves.

## Read before you change

Each file has rules that the code can't show in one place. Read the ones your change touches.

| Change | Read |
|---|---|
| Strokes, tools, text, undo or messages: `src/ink.rs`, `src/paint.rs`, `src/server.rs`, `web/ink.js`, `web/text.js` | [docs/drawing.md](docs/drawing.md) |
| The tablet page: `web/`, `src/tablet.rs` | [docs/tablet.md](docs/tablet.md) |
| What is shared, recording, captures, connections or quitting in `src/sharing.rs`, `src/source.rs`, `src/screen.rs`, `src/linux/`, `src/server.rs` or `src/main.rs` | [docs/sharing.md](docs/sharing.md) |
| The window, the bar, the tray icon, the snapshots or their motion in `src/control/`, `src/linux/control.rs`, `src/bar/`, `src/snapshots/`, `src/tray.rs`, `src/actions.rs` or `src/spring.rs` | [docs/desktop.md](docs/desktop.md) |
| How anything looks, reads or moves | [DESIGN.md](DESIGN.md): follow it, or update it. It also describes parts not built yet |
| Icons, logo or font | The README in [assets/icons](assets/icons/README.md), [assets/logo](assets/logo/README.md) or [assets/fonts](assets/fonts/README.md) |
| Building on Windows or from WSL | [docs/windows.md](docs/windows.md) |

Every file in `src/` starts with what it is for. [README.md](README.md) says what the app
does for its users.

## Decisions

- **We build it ourselves.** Building the tool is the point: don't suggest an existing one.
- **Rust with [Rune](https://github.com/anomalyco/rune)**, not Electron or Blood, which
  [can't capture the screen](https://github.com/anomalyco/blood/issues/798). Rune is a prerelease pinned to
  one commit in `Cargo.toml`: read the source of that commit, not memory or newer docs.
- **Windows and macOS,** plus a Linux Wayland testing build from source or a testing `.deb`
  package where clean capture is verified.
- **The tablet only needs a browser.** There is no Android app. The main one is a Galaxy Tab S11 with
  S Pen, in Chrome.
- **The computer owns the drawing.** Tablets send changes, and it relays them.
- **One font, MuseoModerno,** for the whole interface, never below 13 px.

## Rules for any change

- `src/ink.rs` and `web/app.js`, and `src/paint.rs` and `web/ink.js`, are the same thing written twice.
  Change both sides together.
- Strayink's ink and controls must never be in the picture that goes back to the tablet.
- A release build has no console. Show in the interface any failure the person has to know about.
- Choose the simplest implementation that meets the current requirements, and prefer established
  libraries over custom code. Don't keep backward compatibility.
- Define a rule that must change together once on each side, and leave look-alike code separate
  when it serves different purposes. Skip pass-through helpers and speculative cases without a real
  caller.
- Before deleting code or checks that look unused, search beyond imports across platform builds,
  configuration, install and packaging files, embedded assets, callbacks and dynamic loads.
- State can change while a callback or job waits. Tie a result to the operation it belongs to and
  recheck state before applying it, since two shares can have the same size.

## Check

```sh
scripts/test-changed.sh [base]              # only the tests your change affects, against origin/main
cargo clippy --all-targets -- -D warnings   # CI doesn't run it
cargo check --target aarch64-apple-darwin   # the Mac build, from any system. CI checks Windows, macOS and Linux
```

- Don't run `cargo fmt`: the code doesn't follow its defaults, and it would rewrite most of it.
- Don't run the whole suite "just in case", nor repeat tests that passed on the same code.
- The page has no automated tests. Try a change in drawing, connection or streaming in Chrome with
  simulated pen input, and say what was not tried on a real tablet.

## Tests

Most changes need no new tests.

- For important behavior that must not change, add a flow test to `src/flows.rs`, which connects
  simulated tablets to the real server.
- Write a unit test only for critical logic that can break unnoticed and that a flow can't cover well.
- Give each test a specific failure to catch on the real path and assert the exact result. In relay
  flows, checking the very next message catches duplicates that skipping ahead hides.
- Never test anything visual. Look at it.
- Add new source files with tests and any covered production files to `paths` in
  `.github/workflows/test.yml` so CI starts, and keep `scripts/test-changed.sh` selecting every
  test or flow a changed file affects. Keep CI fast: no lints or release builds there.

## Conventions

- Code, comments, documentation and commit messages are in English.
- Explain non-obvious constraints or reasons in comments, and skip restating the code.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org): imperative, lowercase, no
  trailing period. No co-author trailers or "generated by" lines.
- What is pending, untried or known to fail goes in GitHub issues, not in these files.
- Keep this file to what every change needs. A rule about one area goes in its file in `docs/`, and one
  about a single place in the code goes in a comment there.
