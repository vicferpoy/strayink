#!/usr/bin/env bash
# Package the release binary with the Rune CLI pinned in Cargo.toml.
set -euo pipefail
version=$(sed -nE 's/^version = "([^"]+)".*/\1/p' Cargo.toml)
out="$PWD/target/packages"
mkdir -p "$out"
build=$(mktemp -d "$PWD/target/mac.XXXXXX")
trap 'rm -rf "$build"' EXIT
mkdir "$build/Strayink.iconset" "$build/image"
for size in 16 32 128 256 512; do
  icon="$build/Strayink.iconset/icon_${size}x${size}"
  sips -z "$size" "$size" assets/logo/icon-dock.png --out "$icon.png" >/dev/null
  if (( size < 512 )); then
    sips -z "$((size*2))" "$((size*2))" assets/logo/icon-dock.png --out "$icon@2x.png" >/dev/null
  fi
done
iconutil -c icns "$build/Strayink.iconset"

rune bundle --format app --target aarch64-apple-darwin --bin-path target/release/strayink \
  --out-dir "$build" --name Strayink --id com.vicferpoy.strayink \
  --version "$version" --build-version "$version" --min-macos 13.0 \
  --usage 'NSLocalNetworkUsageDescription=Connect to your phone or tablet to share your screen and drawings.' \
  --usage 'NSScreenCaptureUsageDescription=Show the screen, window or region you choose on your connected devices.' \
  --icon "$build/Strayink.icns" --resource target/NOTICES.txt --sign-identity -

# Leave Rune's receipt (including local build paths) outside the disk image.
mv "$build/Strayink.app" "$build/image/"
ln -s /Applications "$build/image/Applications"
dmg="$out/Strayink-v$version-macos-arm64.dmg"
hdiutil create -ov -volname Strayink -srcfolder "$build/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
hdiutil attach -nobrowse -readonly -mountpoint "$build/volume" "$dmg"
trap 'hdiutil detach "$build/volume" && rm -rf "$build"' EXIT
app="$build/volume/Strayink.app"
plist="$app/Contents/Info.plist"
plutil -lint "$plist"
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = com.vicferpoy.strayink
test "$(plutil -extract CFBundleExecutable raw "$plist")" = strayink
test "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$version"
test "$(plutil -extract CFBundleVersion raw "$plist")" = "$version"
test "$(lipo -archs "$app/Contents/MacOS/strayink")" = arm64
test "$(readlink "$build/volume/Applications")" = /Applications
test ! -e "$build/volume/strayink.bundle.json"
test -s "$app/Contents/Resources/Strayink.icns"
cmp target/NOTICES.txt "$app/Contents/Resources/NOTICES.txt"
codesign --verify --deep --strict --verbose=2 "$app"
