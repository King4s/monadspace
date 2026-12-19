#!/usr/bin/env bash
set -euo pipefail

# Builds a universal Linux tarball (works on any distro: Void, Gentoo, Solus, Alpine/glibc, SteamOS, Silverblue, etc.)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VERSION="$(grep -m1 '^version' "$SCRIPT_DIR/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
BIN="$SCRIPT_DIR/target/release/monadspace"

if [[ ! -x "$BIN" ]]; then
  echo "Building Rust release binary..."
  (cd "$SCRIPT_DIR" && cargo build --release)
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ROOT="$STAGE/monadspace-${VERSION}-linux-x86_64"
mkdir -p "$ROOT/target/release" "$ROOT/kwin-script/contents/code" "$ROOT/plasmoid/org.kde.plasma.monadspace/contents/ui"

install -m 755 "$BIN" "$ROOT/target/release/monadspace"
install -m 755 "$SCRIPT_DIR/install.sh" "$ROOT/install.sh"
install -m 755 "$SCRIPT_DIR/uninstall.sh" "$ROOT/uninstall.sh"
install -m 644 "$SCRIPT_DIR/config.example.json" "$ROOT/config.example.json"
install -m 644 "$SCRIPT_DIR/LICENSE" "$ROOT/LICENSE"
install -m 644 "$SCRIPT_DIR/README.md" "$ROOT/README.md"
install -m 644 "$SCRIPT_DIR/kwin-script/metadata.json" "$ROOT/kwin-script/metadata.json"
install -m 644 "$SCRIPT_DIR/kwin-script/contents/code/main.js" "$ROOT/kwin-script/contents/code/main.js"
install -m 644 "$SCRIPT_DIR/plasmoid/org.kde.plasma.monadspace/metadata.json" "$ROOT/plasmoid/org.kde.plasma.monadspace/metadata.json"
install -m 644 "$SCRIPT_DIR/plasmoid/org.kde.plasma.monadspace/contents/ui/main.qml" "$ROOT/plasmoid/org.kde.plasma.monadspace/contents/ui/main.qml"

OUT_TAR="$SCRIPT_DIR/monadspace-${VERSION}-linux-x86_64.tar.gz"
tar -C "$STAGE" -czf "$OUT_TAR" "monadspace-${VERSION}-linux-x86_64"
echo "Built universal tarball: $OUT_TAR"
ls -lh "$OUT_TAR"
