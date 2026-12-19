#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/kde-xmonad-workspaces"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="$HOME/.local/bin"
KWIN_SCRIPT_DIR="$DATA_DIR/kwin/scripts/kde-xmonad-workspaces"
PLASMOID_ID="org.kde.plasma.xmonadworkspaces"
PLASMOID_DIR="$DATA_DIR/plasma/plasmoids/$PLASMOID_ID"
PLUGIN_ID="kde-xmonad-workspaces"
NON_INTERACTIVE=0
ADD_TO_PANEL=1

for arg in "$@"; do
  case "$arg" in
    --non-interactive|-y) NON_INTERACTIVE=1 ;;
    --no-panel-widget)    ADD_TO_PANEL=0 ;;
  esac
done

QDBUS="$(command -v qdbus6 || command -v qdbus || true)"
KWRITECONFIG="$(command -v kwriteconfig6 || command -v kwriteconfig5 || true)"

echo "=== KDE Xmonad Workspaces v1.0.0 (Rust) — Install ==="
echo "  Session: ${XDG_SESSION_TYPE:-unknown} | Locale: ${LC_ALL:-${LANG:-en}} | qdbus: ${QDBUS:-none}"

mkdir -p "$CONFIG_DIR" "$KWIN_SCRIPT_DIR" "$PLASMOID_DIR" "$DATA_DIR/applications" "$HOME/.config/autostart" "$BIN_DIR"

# 1. Build or locate native Rust binary `kde-xmonad` (atomic replace avoids ETXTBSY)
if [[ -x "$SCRIPT_DIR/target/release/kde-xmonad" ]]; then
  cp "$SCRIPT_DIR/target/release/kde-xmonad" "$BIN_DIR/kde-xmonad.tmp"
  mv -f "$BIN_DIR/kde-xmonad.tmp" "$BIN_DIR/kde-xmonad"
elif command -v cargo >/dev/null 2>&1; then
  echo "  Building native Rust binary (cargo build --release)..."
  (cd "$SCRIPT_DIR" && cargo build --release)
  cp "$SCRIPT_DIR/target/release/kde-xmonad" "$BIN_DIR/kde-xmonad.tmp"
  mv -f "$BIN_DIR/kde-xmonad.tmp" "$BIN_DIR/kde-xmonad"
elif [[ -x "/usr/bin/kde-xmonad" ]]; then
  ln -sf /usr/bin/kde-xmonad "$BIN_DIR/kde-xmonad"
else
  echo "Error: cargo not found and no prebuilt target/release/kde-xmonad binary available." >&2
  exit 1
fi
chmod +x "$BIN_DIR/kde-xmonad"
echo "  Installed Rust binary: $BIN_DIR/kde-xmonad"

if [[ ! -f "$CONFIG_DIR/config.json" ]]; then
  cp "$SCRIPT_DIR/config.example.json" "$CONFIG_DIR/config.json"
  echo "  Created default config: $CONFIG_DIR/config.json"
fi

# 2. Install KWin script & compact upward-expanding Plasma 6 Plasmoid
rm -rf "$KWIN_SCRIPT_DIR" "$PLASMOID_DIR"
cp -r "$SCRIPT_DIR/kwin-script" "$KWIN_SCRIPT_DIR"
cp -r "$SCRIPT_DIR/plasmoid/$PLASMOID_ID" "$PLASMOID_DIR"
echo "  Installed KWin script + Plasma 6 Plasmoid (compact single-icon popup)"

if [[ -n "$KWRITECONFIG" ]]; then
  "$KWRITECONFIG" --file kwinrc --group Plugins --key "${PLUGIN_ID}Enabled" true
fi

# 3. Desktop launchers & autostart
cat > "$DATA_DIR/applications/kde-xmonad-config.desktop" << EOF
[Desktop Entry]
Type=Application
Name=KDE Xmonad Workspaces Settings
Name[da]=KDE Xmonad Workspaces Opsætning
Comment=Configure per-monitor workspaces, auto-launch, scratchpad & window rules
Exec=$BIN_DIR/kde-xmonad config
Icon=preferences-desktop-virtual
Terminal=false
Categories=Settings;System;
EOF

cat > "$HOME/.config/autostart/kde-xmonad-daemon.desktop" << EOF
[Desktop Entry]
Type=Application
Name=KDE Xmonad Workspaces Daemon
Exec=$BIN_DIR/kde-xmonad daemon
Icon=preferences-desktop-virtual
Terminal=false
X-KDE-autostart-phase=2
EOF

# 4. Restart Rust daemon cleanly
for pid in $(pgrep -f "kde-xmonad daemon" || true); do
  [[ "$pid" != "$$" ]] && kill "$pid" 2>/dev/null || true
done
for pid in $(pgrep -f "kde_xmonad_daemon\.py" || true); do
  [[ "$pid" != "$$" ]] && kill "$pid" 2>/dev/null || true
done
for pid in $(pgrep -f "kde_xmonad_panel\.py" || true); do
  [[ "$pid" != "$$" ]] && kill "$pid" 2>/dev/null || true
done
sleep 0.3
nohup "$BIN_DIR/kde-xmonad" daemon > /tmp/kde-xmonad-daemon.log 2>&1 < /dev/null &
sleep 1

# 5. Live-load KWin script + attach compact Plasmoid icon to KDE panel
if [[ -n "$QDBUS" ]]; then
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
          if (ws[i].type === '$PLASMOID_ID') { ws[i].remove(); }
        }
        p.addWidget('$PLASMOID_ID');
        print('PLASMOID_INSTALLED_ON_PANEL');
      }
    " 2>/dev/null | sed 's/^/  Plasma panel: /' || true
  fi
fi

echo ""
echo "Done! Click the compact Xmonad icon in your KDE panel to expand upwards, or run:"
echo "  kde-xmonad status   | kde-xmonad tui | kde-xmonad config | kde-xmonad jump"
