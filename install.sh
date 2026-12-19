#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/monadspace"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="$HOME/.local/bin"
KWIN_SCRIPT_DIR="$DATA_DIR/kwin/scripts/monadspace"
PLASMOID_ID="org.kde.plasma.monadspace"
PLASMOID_DIR="$DATA_DIR/plasma/plasmoids/$PLASMOID_ID"
PLUGIN_ID="monadspace"
ADD_TO_PANEL=1

for arg in "$@"; do
  case "$arg" in
    --no-panel-widget) ADD_TO_PANEL=0 ;;
  esac
done

QDBUS="$(command -v qdbus6 || command -v qdbus || true)"
KWRITECONFIG="$(command -v kwriteconfig6 || command -v kwriteconfig5 || true)"

echo "=== MonadSpace v1.0.0 (Rust) — Install ==="
echo "  Session: ${XDG_SESSION_TYPE:-unknown} | Locale: ${LC_ALL:-${LANG:-en}} | qdbus: ${QDBUS:-none}"

mkdir -p "$CONFIG_DIR" "$KWIN_SCRIPT_DIR" "$PLASMOID_DIR" "$DATA_DIR/applications" "$HOME/.config/autostart" "$BIN_DIR"

# 1. Build or locate native Rust binary `monadspace` (atomic replace avoids ETXTBSY)
if [[ -x "$SCRIPT_DIR/target/release/monadspace" ]]; then
  cp "$SCRIPT_DIR/target/release/monadspace" "$BIN_DIR/monadspace.tmp"
  mv -f "$BIN_DIR/monadspace.tmp" "$BIN_DIR/monadspace"
elif command -v cargo >/dev/null 2>&1; then
  echo "  Building native Rust binary (cargo build --release)..."
  (cd "$SCRIPT_DIR" && cargo build --release)
  cp "$SCRIPT_DIR/target/release/monadspace" "$BIN_DIR/monadspace.tmp"
  mv -f "$BIN_DIR/monadspace.tmp" "$BIN_DIR/monadspace"
elif [[ -x "/usr/bin/monadspace" ]]; then
  ln -sf /usr/bin/monadspace "$BIN_DIR/monadspace"
else
  echo "Error: cargo not found and no prebuilt target/release/monadspace binary available." >&2
  exit 1
fi
chmod +x "$BIN_DIR/monadspace"
echo "  Installed Rust binary: $BIN_DIR/monadspace"

if [[ ! -f "$CONFIG_DIR/config.json" ]]; then
  cp "$SCRIPT_DIR/config.example.json" "$CONFIG_DIR/config.json"
  echo "  Created default config: $CONFIG_DIR/config.json"
fi

# 2. Clean up any legacy pre-rename kde-xmonad-workspaces installation
rm -rf "$DATA_DIR/kwin/scripts/kde-xmonad-workspaces" "$DATA_DIR/plasma/plasmoids/org.kde.plasma.xmonadworkspaces"
rm -f "$DATA_DIR/applications/kde-xmonad-config.desktop" "$DATA_DIR/applications/kde-xmonad-panel.desktop"
rm -f "$HOME/.config/autostart/kde-xmonad-daemon.desktop" "$BIN_DIR/kde-xmonad"

# 3. Install KWin script & compact upward-expanding Plasma 6 Plasmoid
rm -rf "$KWIN_SCRIPT_DIR" "$PLASMOID_DIR"
cp -r "$SCRIPT_DIR/kwin-script" "$KWIN_SCRIPT_DIR"
cp -r "$SCRIPT_DIR/plasmoid/$PLASMOID_ID" "$PLASMOID_DIR"
echo "  Installed KWin script + Plasma 6 Plasmoid (compact single-icon popup)"

if [[ -n "$KWRITECONFIG" ]]; then
  "$KWRITECONFIG" --file kwinrc --group Plugins --key "kde-xmonad-workspacesEnabled" false 2>/dev/null || true
  "$KWRITECONFIG" --file kwinrc --group Plugins --key "${PLUGIN_ID}Enabled" true
fi

# 4. Desktop launcher & autostart
cat > "$DATA_DIR/applications/monadspace-config.desktop" << EOF
[Desktop Entry]
Type=Application
Name=MonadSpace Settings
Name[da]=MonadSpace Opsætning
Name[de]=MonadSpace Einstellungen
Comment=Configure per-monitor workspaces, auto-launch, scratchpad & window rules
Exec=$BIN_DIR/monadspace config
Icon=preferences-desktop-virtual
Terminal=false
Categories=Settings;System;
EOF

cat > "$HOME/.config/autostart/monadspace-daemon.desktop" << EOF
[Desktop Entry]
Type=Application
Name=MonadSpace Daemon
Exec=$BIN_DIR/monadspace daemon
Icon=preferences-desktop-virtual
Terminal=false
X-KDE-autostart-phase=2
EOF

# 5. Restart Rust daemon cleanly
for pat in "monadspace daemon" "kde-xmonad daemon"; do
  for pid in $(pgrep -f "$pat" || true); do
    [[ "$pid" != "$$" ]] && kill "$pid" 2>/dev/null || true
  done
done
sleep 0.3
nohup "$BIN_DIR/monadspace" daemon > /tmp/monadspace-daemon.log 2>&1 < /dev/null &
sleep 1

# 6. Live-load KWin script + attach compact Plasmoid icon to KDE panel
if [[ -n "$QDBUS" ]]; then
  "$QDBUS" org.kde.KWin /Scripting unloadScript "kde-xmonad-workspaces" >/dev/null 2>&1 || true
  "$QDBUS" org.kde.KWin /Scripting unloadScript "$PLUGIN_ID" >/dev/null 2>&1 || true
  "$QDBUS" org.kde.KWin /Scripting loadScript "$KWIN_SCRIPT_DIR/contents/code/main.js" "$PLUGIN_ID" >/dev/null
  "$QDBUS" org.kde.KWin /Scripting start >/dev/null
  echo "  KWin script loaded live!"

  if [[ "$ADD_TO_PANEL" -eq 1 ]]; then
    "$QDBUS" org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "
      var ps = panels();
      if (ps.length > 0) {
        var p = ps[0];
        var ws = p.widgets();
        for (var i = 0; i < ws.length; i++) {
          if (ws[i].type === '$PLASMOID_ID' || ws[i].type === 'org.kde.plasma.xmonadworkspaces') {
            ws[i].remove();
          }
        }
        p.addWidget('$PLASMOID_ID');
        print('PLASMOID_INSTALLED_ON_PANEL');
      }
    " 2>/dev/null | sed 's/^/  Plasma panel: /' || true
  fi
fi

echo ""
echo "Done! Click the compact MonadSpace icon in your panel to expand upwards, or run:"
echo "  monadspace status | monadspace tui | monadspace config | monadspace jump"
