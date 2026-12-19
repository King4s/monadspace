#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VERSION="$(grep -m1 '^version' "$SCRIPT_DIR/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
PKG_NAME="monadspace"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

BIN_PATH="$SCRIPT_DIR/target/release/monadspace"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Building release binary..."
  (cd "$SCRIPT_DIR" && cargo build --release)
fi

OUT_DEB="$SCRIPT_DIR/${PKG_NAME}_${VERSION}_${ARCH}.deb"
PKG_ROOT="$STAGE/${PKG_NAME}_${VERSION}_${ARCH}"

mkdir -p \
  "$PKG_ROOT/DEBIAN" \
  "$PKG_ROOT/usr/bin" \
  "$PKG_ROOT/usr/share/$PKG_NAME" \
  "$PKG_ROOT/usr/share/kwin/scripts/$PKG_NAME" \
  "$PKG_ROOT/usr/share/plasma/plasmoids/org.kde.plasma.monadspace" \
  "$PKG_ROOT/usr/share/applications" \
  "$PKG_ROOT/etc/xdg/autostart"

# Native stripped Rust binary
cp "$BIN_PATH" "$PKG_ROOT/usr/bin/monadspace"
chmod 755 "$PKG_ROOT/usr/bin/monadspace"

# Default config + KWin script + compact upward-expanding Plasma 6 Plasmoid
cp "$SCRIPT_DIR/config.example.json" "$PKG_ROOT/usr/share/$PKG_NAME/"
cp -r "$SCRIPT_DIR/kwin-script/"* "$PKG_ROOT/usr/share/kwin/scripts/$PKG_NAME/"
cp -r "$SCRIPT_DIR/plasmoid/org.kde.plasma.monadspace/"* "$PKG_ROOT/usr/share/plasma/plasmoids/org.kde.plasma.monadspace/"

cat > "$PKG_ROOT/usr/share/applications/monadspace-config.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=MonadSpace Settings
Name[da]=MonadSpace Opsætning
Name[de]=MonadSpace Einstellungen
Comment=Configure per-monitor workspaces, auto-launch, scratchpad & window rules
Exec=/usr/bin/monadspace config
Icon=preferences-desktop-virtual
Terminal=false
Categories=Settings;System;
EOF

cat > "$PKG_ROOT/etc/xdg/autostart/monadspace-daemon.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=MonadSpace Daemon
Exec=/usr/bin/monadspace daemon
Icon=preferences-desktop-virtual
Terminal=false
X-KDE-autostart-phase=2
EOF

cat > "$PKG_ROOT/DEBIAN/control" << EOF
Package: $PKG_NAME
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Depends: libc6
Recommends: plasma-workspace, xdotool, x11-xserver-utils, x11-utils
Maintainer: Marcin Brodzikowski <King4s@users.noreply.github.com>
Homepage: https://github.com/King4s/monadspace
Description: Cross-OS xmonad-style per-monitor workspaces in Rust
 Native Rust binary with pluggable desktop backends (KDE Plasma 5/6 KWin,
 generic X11/EWMH for XFCE/Cinnamon/MATE/LXQt, Hyprland/Sway/i3) bringing
 xmonad greedyView, per-monitor workspaces, scratchpad, Tall/Monocle/Floating
 layouts, auto-launch with pending launch routing, 1-click workspace recipes,
 OS locale support, and a compact upward-expanding Plasma 6 widget.
EOF

dpkg-deb --build --root-owner-group "$PKG_ROOT" "$OUT_DEB"
echo "Built package: $OUT_DEB"
dpkg-deb --info "$OUT_DEB"
