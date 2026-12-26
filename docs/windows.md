# Building on Windows

- Close the app before building: Windows locks the running `.exe`.
- The firewall rule that lets the tablet connect is tied to the path of `release\strayink.exe`, so keep
  the same target folder.

From WSL, use the Windows toolchain with a target folder on the Windows drive:

```sh
export CARGO_TARGET_DIR="$(cmd.exe /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')\\strayink\\target"
export WSLENV=CARGO_TARGET_DIR
cargo.exe build --release
CARGO=cargo.exe scripts/test-changed.sh
```

Worktrees share that folder, so build again before running: the `.exe` may come from another one.
