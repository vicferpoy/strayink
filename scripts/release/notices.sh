#!/usr/bin/env bash
# Collect the notices for both packages from the same locked dependency graph.
set -euo pipefail
mkdir -p target
cargo metadata --locked --format-version 1 > target/release-metadata.json
rune=$(python3 -c 'import json, pathlib
packages = json.load(open("target/release-metadata.json"))["packages"]
print(next(pathlib.Path(p["manifest_path"]).parents[2] for p in packages if p["name"] == "rune"))')

{
  cat LICENSE assets/fonts/OFL.txt
  printf '\nRune\n\n'
  cat "$rune/LICENSE" "$rune/THIRD_PARTY_NOTICES.md"
  printf '\nRust dependencies\n\n'
  cargo-about generate --frozen --config scripts/release/about.toml scripts/release/notices.hbs |
    sed 's/Copyright (c) <year> <copyright holders>/Rune © 2026 Anomaly. Windows crates © Microsoft Corporation.\
Chrono © 2014–2026 Kang Seonghoon and contributors.\
objc2, block2 and dispatch2 © their respective contributors./'
} > target/NOTICES.txt
