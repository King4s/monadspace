#!/usr/bin/env bash
set -euo pipefail

DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="$HOME/.local/bin"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/monadspace"
PLUGIN_ID="monadspace"
PLASMOID_ID="org.kde.plasma.monadspace"

QDBUS="$(command -v qdbus6 || command -v qdbus || true)"
KWRITECONFIG="$(command -v kwriteconfig6 || command -v kwriteconfig5 || true)"

echo "=== Uninstalling MonadSpace ==="

if [[ -x "$BIN_DIR/monadspace" ]]; then
  "$BIN_DIR/monadspace" restore 2>/dev/null || true
  sleep 0.4
elif command -v monadspace >/dev/null 2>&1; then
  monadspace restore 2>/dev/null || true
  sleep 0.4
fi

if [[ -n "$QDBUS" ]]; then
  "$QDBUS" org.kde.KWin /Scripting unloadScript "$PLUGIN_ID" >/dev/null 2>&1 || true
  "$QDBUS" org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "
    var ps = panels();
    for (var i = 0; i < ps.length; i++) {
      var ws = ps[i].widgets();
      for (var j = 0; j < ws.length; j++) {
        if (ws[j].type === '$PLASMOID_ID') {
          ws[j].remove();
          print('REMOVED_PLASMOID');
        }
      }
    }
  " 2>/dev/null || true
fi

if [[ -n "$KWRITECONFIG" ]]; then
  "$KWRITECONFIG" --file kwinrc --group Plugins --key "${PLUGIN_ID}Enabled" false
fi

for pid in $(pgrep -f "monadspace daemon" || true); do
  [[ "$pid" != "$$" ]] && kill "$pid" 2>/dev/null || true
done

rm -rf "$DATA_DIR/kwin/scripts/$PLUGIN_ID" "$DATA_DIR/plasma/plasmoids/$PLASMOID_ID"
rm -f "$DATA_DIR/applications/monadspace-config.desktop" "$HOME/.config/autostart/monadspace-daemon.desktop"
rm -f "$BIN_DIR/monadspace"

if [[ "${1:-}" == "--purge" ]]; then
  rm -rf "$CONFIG_DIR"
  echo "  Purged config: $CONFIG_DIR"
else
  echo "  Kept config: $CONFIG_DIR (pass --purge to delete)"
fi

echo "Uninstall complete — all windows restored."
