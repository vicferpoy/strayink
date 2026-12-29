#!/usr/bin/env bash
# Build the native experimental Debian package and verify its launcher and contents.
set -euo pipefail
cd "$(dirname "$0")/../.."
binary=${STRAYINK_BINARY:-${CARGO_TARGET_DIR:-target}/release/strayink}
version=$(sed -nE 's/^version = "([^"]+)".*/\1/p' Cargo.toml)
case "${GITHUB_EVENT_NAME:-}:${GITHUB_REF:-}:${RELEASE_VERSION:-}" in
  release:*|push:refs/heads/release/v"$version":*|workflow_dispatch:*:"$version") ;;
  *) version+="~test$(date -u +%Y%m%d%H%M%S)" ;;
esac
dpkg --validate-version "$version"
arch=$(dpkg --print-architecture)
case "$arch" in amd64|arm64) ;; *) exit 1 ;; esac
test -x "$binary"
test -s target/NOTICES.txt
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root=$stage/strayink
install -Dm755 "$binary" "$root/usr/bin/strayink"
install -Dm644 target/NOTICES.txt "$root/usr/share/doc/strayink/copyright"
install -Dm644 assets/logo/app-icon.svg "$root/usr/share/icons/hicolor/scalable/apps/app.strayink.svg"
mkdir -p "$stage/debian" "$root/DEBIAN" "$root/usr/share/applications"
desktop=$root/usr/share/applications/app.strayink.desktop
cat > "$desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Strayink
GenericName=Window and screen annotation (experimental)
Comment=Annotate Wayland app windows from a phone or tablet browser (experimental, unverified GPU capture)
Exec=strayink
StartupNotify=true
Icon=app.strayink
Terminal=false
Categories=Graphics;
EOF
desktop-file-validate "$desktop"
printf 'Source: strayink\n\nPackage: strayink\nArchitecture: any\n' > "$stage/debian/control"
deps=$(cd "$stage" && dpkg-shlibdeps -O -e"$root/usr/bin/strayink")
cat > "$root/DEBIAN/control" <<EOF
Package: strayink
Version: $version
Section: graphics
Priority: optional
Architecture: $arch
Maintainer: Strayink <vicferpoy@users.noreply.github.com>
Homepage: https://github.com/vicferpoy/strayink
Depends: ${deps#shlibs:Depends=}, libwayland-client0, libxkbcommon0, libvulkan1, libx11-6, libxcursor1, libxrandr2, libxi6, libxkbcommon-x11-0, xdg-desktop-portal, pipewire, zenity | kdialog
Description: Annotate Wayland app windows from a phone or tablet browser (experimental)
 Experimental build for Linux Wayland desktops with unverified GPU capture.
 Check the shared picture on your device before sharing sensitive material.
 Shares an application window via the desktop portal and PipeWire to a browser
 on your phone or tablet, with a separate presentation window for calls and
 snapshots and no overlay on the source window. Full-screen and region sharing
 with an on-screen ink overlay are available only in unsandboxed KDE Plasma
 6.6+ Wayland sessions through an explicit opt-in KWin script that hides
 Strayink windows in monitor captures (including screen-shared calls) and can
 pause the picture during desktop previews, while external thumbnails, desktop
 menus and direct window picks can still appear in captures. Native X11
 sessions are not supported.
EOF
mkdir -p target/packages
package="strayink_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$root" "target/packages/$package"
cd target/packages
dpkg-deb --info "$package"
dpkg-deb --extract "$package" "$stage/check"
diff -r "$root/usr" "$stage/check/usr"
sha256sum "$package" > "$package.sha256"
sha256sum --check "$package.sha256"
