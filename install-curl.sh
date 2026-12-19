#!/usr/bin/env bash
# MonadSpace Universal 1-Line Installer (Linux x86_64/arm64 + macOS arm64)
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/King4s/monadspace/main/install-curl.sh | bash
set -euo pipefail

REPO="King4s/monadspace"
API_URL="https://api.github.com/repos/${REPO}/releases/latest"
NO_SETUP=false

for arg in "$@"; do
  case "$arg" in
    --no-setup) NO_SETUP=true ;;
    -h|--help)
      echo "MonadSpace universal installer"
      echo "  --no-setup  Install files only, skip live KDE activation"
      exit 0
      ;;
  esac
done

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"

case "$OS_RAW" in
  Linux)  OS="linux" ;;
  Darwin) OS="macos" ;;
  *)
    echo "Unsupported OS: $OS_RAW (on Windows use: irm https://raw.githubusercontent.com/${REPO}/main/install.ps1 | iex)" >&2
    exit 1
    ;;
esac

case "$ARCH_RAW" in
  x86_64|amd64)  ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  *)
    echo "Unsupported architecture: $ARCH_RAW (build from source with 'cargo build --release')." >&2
    exit 1
    ;;
esac

for cmd in curl tar; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: required command '$cmd' not found." >&2
    exit 1
  fi
done

DISTRO="$OS_RAW"
if [[ -r /etc/os-release ]]; then
  DISTRO="$(grep -m1 '^PRETTY_NAME=' /etc/os-release | cut -d= -f2- | tr -d '"' || echo Linux)"
fi
DE="${XDG_CURRENT_DESKTOP:-unknown}"
ASSET_SUFFIX="-${OS}-${ARCH}.tar.gz"
echo "==> Detected: ${DISTRO} (desktop: ${DE}, target: ${OS}-${ARCH})"

echo "==> Fetching latest MonadSpace release from GitHub (${REPO})..."
RELEASE_JSON="$(curl -fsSL -H "Accept: application/vnd.github+json" -H "User-Agent: monadspace-installer" "$API_URL")"
TAG="$(printf '%s' "$RELEASE_JSON" | grep -oE '"tag_name"[[:space:]]*:[[:space:]]*"[^"]+"' | cut -d'"' -f4 | sed -n '1p')"

find_asset_url() {
  local ext="$1"
  printf '%s' "$RELEASE_JSON" \
    | grep -oE '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]+"' \
    | cut -d'"' -f4 \
    | grep -F -- "$ext" \
    | sed -n '1p' || true
}

TAR_URL="$(find_asset_url "$ASSET_SUFFIX")"
SUMS_URL="$(find_asset_url "SHA256SUMS.txt")"

if [[ -z "$TAR_URL" ]]; then
  echo "Error: could not find asset matching *${ASSET_SUFFIX} in release ${TAG}." >&2
  exit 1
fi

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

TAR_FILE="$TMPDIR/$(basename "$TAR_URL")"
echo "==> Downloading MonadSpace ${TAG} ($(basename "$TAR_URL"))..."
curl -fL --progress-bar "$TAR_URL" -o "$TAR_FILE"

if [[ -n "$SUMS_URL" ]]; then
  echo "==> Verifying SHA-256 checksum..."
  curl -fsSL "$SUMS_URL" -o "$TMPDIR/SHA256SUMS.txt"
  EXPECTED="$(grep -F -- "$(basename "$TAR_FILE")" "$TMPDIR/SHA256SUMS.txt" | awk '{print $1}' | sed -n '1p' || true)"
  if [[ -n "$EXPECTED" ]]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL="$(sha256sum "$TAR_FILE" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL="$(shasum -a 256 "$TAR_FILE" | awk '{print $1}')"
    else
      ACTUAL="$EXPECTED"
    fi
    if [[ "$EXPECTED" != "$ACTUAL" ]]; then
      echo "ERROR: SHA-256 mismatch! Expected $EXPECTED, got $ACTUAL" >&2
      exit 1
    fi
    echo "    SHA-256 verified OK."
  fi
fi

echo "==> Installing to ~/.local (no root required)..."
tar -xzf "$TAR_FILE" -C "$TMPDIR"
EXTRACT_DIR="$(find "$TMPDIR" -mindepth 1 -maxdepth 1 -type d | sed -n '1p')"

BIN_DIR="$HOME/.local/bin"
CFG_DIR="$HOME/.config/monadspace"
IS_UPGRADE=false
if [[ -x "$BIN_DIR/monadspace" ]]; then
  IS_UPGRADE=true
fi
mkdir -p "$BIN_DIR" "$CFG_DIR"

# Atomic binary swap (safe even if daemon is already running)
cp -f "$EXTRACT_DIR/target/release/monadspace" "$BIN_DIR/monadspace.tmp"
chmod +x "$BIN_DIR/monadspace.tmp"
mv -f "$BIN_DIR/monadspace.tmp" "$BIN_DIR/monadspace"

if [[ ! -f "$CFG_DIR/config.json" && -f "$EXTRACT_DIR/config.example.json" ]]; then
  cp -f "$EXTRACT_DIR/config.example.json" "$CFG_DIR/config.json"
fi

if [[ "$OS" == "linux" ]]; then
  KWIN_DIR="$HOME/.local/share/kwin/scripts/monadspace"
  PLASMOID_DIR="$HOME/.local/share/plasma/plasmoids/org.kde.plasma.monadspace"
  AUTOSTART_DIR="$HOME/.config/autostart"
  APPS_DIR="$HOME/.local/share/applications"
  ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
  mkdir -p "$KWIN_DIR/contents/code" "$PLASMOID_DIR/contents/ui" "$AUTOSTART_DIR" "$APPS_DIR" "$ICON_DIR"
  if [[ -f "$EXTRACT_DIR/assets/monadspace.svg" ]]; then
    cp -f "$EXTRACT_DIR/assets/monadspace.svg" "$ICON_DIR/monadspace.svg"
  fi
  cp -f "$EXTRACT_DIR/kwin-script/metadata.json" "$KWIN_DIR/metadata.json"
  cp -f "$EXTRACT_DIR/kwin-script/contents/code/main.js" "$KWIN_DIR/contents/code/main.js"
  cp -f "$EXTRACT_DIR/plasmoid/org.kde.plasma.monadspace/metadata.json" "$PLASMOID_DIR/metadata.json"
  cp -f "$EXTRACT_DIR/plasmoid/org.kde.plasma.monadspace/contents/ui/main.qml" "$PLASMOID_DIR/contents/ui/main.qml"

  cat > "$AUTOSTART_DIR/monadspace-daemon.desktop" << EOF
[Desktop Entry]
Type=Application
Name=MonadSpace Daemon
Comment=Rust D-Bus daemon for per-monitor xmonad workspaces
Exec=${BIN_DIR}/monadspace daemon
Terminal=false
OnlyShowIn=KDE;XFCE;X-Cinnamon;MATE;LXQt;GNOME;Hyprland;sway;i3;
X-GNOME-Autostart-enabled=true
EOF

  cat > "$APPS_DIR/monadspace.desktop" << EOF
[Desktop Entry]
Type=Application
Name=MonadSpace Settings
Comment=Configure per-monitor xmonad workspaces, auto-launch & layouts
Exec=${BIN_DIR}/monadspace config
Icon=monadspace
Terminal=false
Categories=Settings;DesktopSettings;Utility;
EOF
fi

echo "==> Installed: $("$BIN_DIR/monadspace" --version) (${BIN_DIR}/monadspace)"

if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
  echo "    Tip: add ~/.local/bin to your PATH:  export PATH=\"\$HOME/.local/bin:\$PATH\""
fi

if [[ "$OS" == "linux" && "$NO_SETUP" == "false" && ( -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ) ]]; then
  if command -v qdbus6 >/dev/null 2>&1 || command -v qdbus >/dev/null 2>&1; then
    echo "==> Activating live in KDE Plasma..."
    "$BIN_DIR/monadspace" setup || true
  fi
  if [[ "$IS_UPGRADE" == "false" ]]; then
    echo "==> Opening MonadSpace Settings..."
    nohup "$BIN_DIR/monadspace" config >/dev/null 2>&1 &
  fi
fi

echo "==> Ready! Run 'monadspace config' to configure workspaces or 'monadspace status' to inspect."
