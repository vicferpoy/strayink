#!/usr/bin/env bash
# Runs only the tests affected by the files that differ from a base commit, uncommitted ones included.
# Usage: [CARGO=cargo.exe] scripts/test-changed.sh [base, origin/main by default]
set -euo pipefail
cd "$(dirname "$0")/.."

base=$(git merge-base "${1:-origin/main}" HEAD)
changed=$(git diff --name-only --no-renames "$base"; git ls-files --others --exclude-standard)

filters=()
release=false
while read -r file; do
  case $file in
    scripts/release/*.py | scripts/release/notes.md | .github/workflows/packages.yml) release=true ;;
    src/linux/* | src/control/picker.rs)
      if [[ $(uname -s) == Linux ]]; then filters+=(linux:: control::picker:: screen:: flows::live_screen flows::stop_sharing); fi ;;
    src/ink.rs | src/paint.rs) filters+=(flows::shared_drawing flows::stop_sharing flows::live_screen_pauses) ;;
    src/source.rs) filters+=(source:: linux::pipewire::) ;;
    src/screen.rs | crates/strayink-capture/*) filters+=(screen:: flows::live_screen flows::snapshots) ;;
    src/server.rs | src/flows.rs) filters+=(flows::) ;;
    src/snapshots/store.rs) filters+=(flows::snapshots) ;;
    src/snapshots/rope.rs) filters+=(snapshots::rope) ;;
    src/sharing.rs) filters+=(flows::stop_sharing flows::live_screen_rejects_a_restored_layout) ;;
    src/bar/motion.rs) filters+=(bar::motion) ;;
    src/control/drawer.rs) filters+=(control::drawer) ;;
    src/spring.rs) filters+=(bar::motion snapshots::rope control::drawer) ;;
    Cargo.toml | Cargo.lock | build.rs | rust-toolchain.toml | assets/logo/icon.rc | assets/logo/icon.ico | \
      scripts/test-changed.sh | .github/workflows/test.yml)
      filters+=(::) ;; # Matches every test.
  esac
done <<< "$changed"

if $release; then
  python3 -B -m unittest discover -s scripts/release
fi
if ((${#filters[@]} == 0)); then
  if ! $release; then echo "No tests cover the changed files."; fi
  exit 0
fi
echo "Running: ${filters[*]}"
"${CARGO:-cargo}" test -- "${filters[@]}"
