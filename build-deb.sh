#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VERSION="1.0.0"
PKG_NAME="kde-xmonad-workspaces"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

BIN_PATH="$SCRIPT_DIR/target/release/kde-xmonad"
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
  "$PKG_ROOT/usr/share/plasma/plasmoids/org.kde.plasma.xmonadworkspaces" \
  "$PKG_ROOT/usr/share/applications" \
  "$PKG_ROOT/etc/xdg/autostart"

# Native stripped Rust binary
cp "$BIN_PATH" "$PKG_ROOT/usr/bin/kde-xmonad"
chmod 755 "$PKG_ROOT/usr/bin/kde-xmonad"

# Default config + KWin script + Plasma 6 compact upward-expanding Plasmoid
cp "$SCRIPT_DIR/config.example.json" "$PKG_ROOT/usr/share/$PKG_NAME/"
cp -r "$SCRIPT_DIR/kwin-script/"* "$PKG_ROOT/usr/share/kwin/scripts/$PKG_NAME/"
cp -r "$SCRIPT_DIR/plasmoid/org.kde.plasma.xmonadworkspaces/"* "$PKG_ROOT/usr/share/plasma/plasmoids/org.kde.plasma.xmonadworkspaces/"

cat > "$PKG_ROOT/usr/share/applications/kde-xmonad-config.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=KDE Xmonad Workspaces Settings
Name[da]=KDE Xmonad Workspaces Opsætning
Name[de]=KDE Xmonad Arbeitsflächen Einstellungen
Comment=Configure per-monitor workspaces, auto-launch, scratchpad & window rules
Exec=/usr/bin/kde-xmonad config
Icon=preferences-desktop-virtual
Terminal=false
Categories=Settings;System;
EOF

cat > "$PKG_ROOT/etc/xdg/autostart/kde-xmonad-daemon.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=KDE Xmonad Workspaces Daemon
Exec=/usr/bin/kde-xmonad daemon
Icon=preferences-desktop-virtual
Terminal=false
X-KDE-autostart-phase=2
EOF

cat > "$PKG_ROOT/DEBIAN/control" << EOF
Package: $PKG_NAME
Version: $VERSION
Section: kde
Priority: optional
Architecture: $ARCH
Depends: libc6
Recommends: plasma-workspace, xdotool, x11-xserver-utils, x11-utils
Maintainer: Marcin Brodzikowski <King4s@users.noreply.github.com>
Homepage: https://github.com/King4s/kde-xmonad-workspaces
Description: Xmonad-style per-monitor workspaces for KDE Plasma & X11 desktops (Rust)
 Native Rust binary, KWin 5/6 script, and compact single-icon upward-expanding
 Plasma 6 Plasmoid bringing xmonad greedyView, per-monitor workspaces,
 scratchpad, Tall/Monocle/Floating layouts, auto-launch with pending launch
 routing, 1-click workspace recipes, and OS locale support to KDE Plasma,
 XFCE, Cinnamon, MATE, LXQt (EWMH/X11), and Hyprland/Sway/i3.
EOF

dpkg-deb --build --root-owner-group "$PKG_ROOT" "$OUT_DEB"
echo "Built package: $OUT_DEB"
dpkg-deb --info "$OUT_DEB"
