# KDE Xmonad Workspaces (Rust)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![KDE Plasma 5 & 6](https://img.shields.io/badge/KDE%20Plasma-5%20%26%206-1d99f3.svg)](https://kde.org/plasma-desktop/)

**Xmonad-style per-monitor workspaces, `greedyView`, automatic app launching, auto-move window rules, floating scratchpad, per-workspace layouts, and a compact single-icon Plasma 6 widget — without leaving KDE Plasma.**

Built in **Rust** (`kde-xmonad`, single native binary, zero Python/Qt runtime dependencies) with a thin KWin 5/6 script and a compact single-icon **KDE Plasma 6 Plasmoid** that takes only one icon slot in your panel/system tray and **expands upwards** on click.

> *Dansk kort intro:* Savner du xmonads uafhængige workspaces pr. skærm, automatisk opstart af programmer på bestemte workspaces og automatisk placering af vinduer i KDE (Kubuntu) — uden at droppe Plasma? Dette projekt giver dig det hele som en hurtig Rust-binær + lille KDE-panelikon der åbner opad + færdig `.deb`-pakke til Kubuntu.

---

## Key Features

* **Independent Workspaces per Monitor (`xmonad_global` / `per_screen`):**
  * **`xmonad_global` (default — true xmonad `greedyView`):** Workspaces `1–9` form a shared pool. Calling a workspace that is already visible on Monitor 2 onto Monitor 1 automatically swaps the two monitors.
  * **`per_screen`:** Independent workspace stacks per monitor.
  * **Virtual Split-Screen (`"auto"` / `2` / `0`):** Uses physical monitors when ≥ 2 screens are connected, or splits a wide single monitor (ultrawide / laptop demo) into *Left* and *Right* independent virtual screens.
* **Compact Single-Icon Panel Widget (Expands Upwards):**
  * Occupies only **one standard icon slot** in your KDE panel / tray area with a tiny active-workspace badge (e.g. `2·4`).
  * Left-click expands **upwards** into a popup with per-monitor workspace pickers, Swap, Layout, Scratchpad, 1-click Recipe Snapshot, Quick-Switcher, Settings, and a clickable live window list.
  * Middle-click swaps monitors immediately.
* **Auto-Launch + Pending Launch Routing:**
  * Entering a workspace automatically launches configured apps **idempotently** (checks KWin's live window list + `pgrep -x`, never spawns duplicates).
  * **Pending Launch Routing:** Slow-starting apps (Firefox, Chromium, etc.) are routed back to the workspace that spawned them — even if you switch away while they load.
  * Also supports optional `on_leave` hooks and KDE Activity auto-launch.
* **Auto-Move Window Rules + 1-Click Workspace Recipes:**
  * Matching windows automatically open on their assigned `(screen, workspace)`.
  * Click **Save Recipe** (`kde-xmonad snapshot`) to capture all currently visible apps on your workspace into `rules` + `on_enter` automatically.
* **Taskbar & Alt+Tab Isolation + Manual Minimize Preservation:**
  * Inactive workspace windows are hidden with `skipTaskbar` and `skipSwitcher`, while windows you minimize manually stay minimized when switching back.
* **Per-Workspace Layouts & Floating Scratchpad:**
  * Cycle **Tall** (master-stack), **Monocle** (full work area), and **Floating** per workspace (`Meta+Alt+Space`).
  * Toggle a centered floating **Scratchpad** (`Meta+Alt+T`) across all workspaces (tracked by OS PID + window title so it works even for apps like Konsole on Wayland).
* **Automatic OS Language Support (i18n):**
  * Automatically follows your OS locale (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`, or override via `KDE_XMONAD_LANG`) across the Rust CLI/TUI, native Rust `egui` Configurator & Quick-Switcher, KWin OSD, and Plasma 6 Plasmoid.
  * Built-in translations: **English (`en`), Danish (`da`), German (`de`), Swedish (`sv`), Norwegian (`nb`/`nn`), French (`fr`), Spanish (`es`), Dutch (`nl`), Polish (`pl`)**.
* **Multi-Desktop Support:**
  * **KDE Plasma 5 & 6** (Wayland & X11, plus auto-detection of Plasma 6.7+ native per-output virtual desktops).
  * **Generic X11 / EWMH desktops** (XFCE, Cinnamon, MATE, LXQt, Budgie, GNOME X11) via pure-Rust `xrandr` + `xdotool` + `xprop` backend.
  * **Hyprland / Sway / i3** via native JSON IPC adapter.

---

## Installation

### Option 1: Install `.deb` Package (Kubuntu / Ubuntu / Debian — Recommended)

Download the latest `.deb` from **[GitHub Releases](../../releases)** and install:

```bash
sudo apt install ./kde-xmonad-workspaces_1.0.0_amd64.deb
```

Then activate in your KDE session (no logout required):

```bash
kwriteconfig6 --file kwinrc --group Plugins --key kde-xmonad-workspacesEnabled true
kde-xmonad daemon &
qdbus6 org.kde.KWin /Scripting loadScript /usr/share/kwin/scripts/kde-xmonad-workspaces/contents/code/main.js kde-xmonad-workspaces
qdbus6 org.kde.KWin /Scripting start
```

Finally, right-click your KDE Panel → **Add Widgets…** → search for **Xmonad Workspaces** and drop the compact icon into your panel.

### Option 2: Build & Install from Source (Rust + One-Command Script)

Prerequisites: Rust toolchain (`cargo` / `rustc`).

```bash
git clone https://github.com/King4s/kde-xmonad-workspaces.git
cd kde-xmonad-workspaces
chmod +x install.sh uninstall.sh build-deb.sh
./install.sh
```

`install.sh` compiles the stripped release binary `kde-xmonad`, installs it to `~/.local/bin/kde-xmonad`, installs the KWin script and compact upward-expanding Plasma 6 Plasmoid, starts the Rust D-Bus daemon, loads the KWin script live, and adds the icon directly to your KDE panel.

### Building the `.deb` Package Yourself

```bash
./build-deb.sh
# Output: ./kde-xmonad-workspaces_1.0.0_amd64.deb
```

---

## Keyboard Shortcuts

All KWin shortcuts can be customized in **System Settings → Keyboard → Shortcuts → KWin**:

| Shortcut | Action |
|---|---|
| `Meta+Alt+1` … `4` | Switch active monitor to workspace 1–4 (`greedyView` swaps if open on another monitor) |
| `Meta+Alt+Shift+1` … `4` | Move active window to workspace 1–4 |
| `Meta+Alt+S` | Swap workspaces between Monitor 1 and Monitor 2 |
| `Meta+Alt+Space` | Cycle workspace layout (`tall` → `monocle` → `floating`) |
| `Meta+Alt+T` | Toggle floating Scratchpad window |
| `Meta+Alt+G` | Open frameless Quick-Switcher (fuzzy search windows & workspaces) |
| `Meta+Alt+Tab` | Focus next monitor |
| `Meta+Alt+R` | Restore all hidden windows & reset taskbar/Alt+Tab flags |

---

## CLI, Interactive TUI & Native Rust GUI

Everything lives inside the single `kde-xmonad` binary:

```bash
kde-xmonad status                     # Show live monitors, workspaces, layouts & windows
kde-xmonad tui                        # Interactive localized terminal menu
kde-xmonad config                     # Open native Rust 4-tab Configurator GUI
kde-xmonad jump                       # Open frameless fuzzy Quick-Switcher
kde-xmonad switch 0 2                 # Switch Monitor 0 to Workspace 2
kde-xmonad swap                       # Swap Monitor 0 and Monitor 1
kde-xmonad layout                     # Cycle layout on active monitor
kde-xmonad scratchpad                 # Toggle floating Scratchpad
kde-xmonad snapshot 0                 # Save visible apps on Monitor 0's active WS as a recipe
kde-xmonad profile "Multi-monitor"    # Apply a named screen profile
kde-xmonad model per_screen           # Switch between 'xmonad_global' and 'per_screen'
kde-xmonad restore                    # Unhide all windows & reset skipTaskbar/skipSwitcher
```

---

## Configuration (`~/.config/kde-xmonad-workspaces/config.json`)

You can configure everything interactively via `kde-xmonad config` (or click the **Settings** button inside the panel popup), or edit `config.json` directly:

```json
{
  "desktop_backend": "auto",
  "num_workspaces": 4,
  "workspace_model": "xmonad_global",
  "virtual_split_screens": "auto",
  "auto_tile": true,
  "hide_from_taskbar": true,
  "show_osd": true,
  "pending_route_ttl": 15,
  "scratchpad": {
    "cmd": ["konsole", "--separate", "-p", "LocalTabTitleFormat=XmonadScratchpad"],
    "match": "xmonadscratchpad",
    "width_pct": 0.62,
    "height_pct": 0.58
  },
  "workspaces": [
    { "id": 1, "name": "Web",      "layout": "monocle", "on_enter": [{ "cmd": ["firefox"], "match": "firefox" }] },
    { "id": 2, "name": "Editor",   "layout": "tall",    "on_enter": [{ "cmd": ["kate"],    "match": "kate" }] },
    { "id": 3, "name": "Files",    "layout": "tall",    "on_enter": [{ "cmd": ["dolphin"], "match": "dolphin" }] },
    { "id": 4, "name": "Terminal", "layout": "tall",    "on_enter": [{ "cmd": ["konsole"], "match": "konsole" }] }
  ],
  "rules": [
    { "match": "firefox", "screen": 0, "ws": 1 },
    { "match": "kate",    "screen": 0, "ws": 2 },
    { "match": "dolphin", "screen": 1, "ws": 3 },
    { "match": "konsole", "screen": 1, "ws": 4 }
  ]
}
```

### Selecting a Non-KDE Desktop Backend

By default `"desktop_backend": "auto"` detects **KWin → Hyprland/Sway/i3 → EWMH/X11**. You can force a backend via `config.json` or environment variable:

```bash
KDE_XMONAD_DESKTOP_BACKEND=ewmh_x11 kde-xmonad daemon
```

---

## Architecture

```text
┌──────────────────────────────────────────────────────────┐
│  KDE Plasma 6 Panel (Compact single icon → expands up)   │
│  Native Rust GUI (`egui`: Configurator + Quick-Switcher) │
│  Rust CLI / TUI (`kde-xmonad`)                           │
└─────────────────────────┬────────────────────────────────┘
                          │ Session D-Bus (dk.kde.XmonadWorkspaces)
                          ▼
┌──────────────────────────────────────────────────────────┐
│  Rust Daemon (`kde-xmonad daemon` via pure-Rust `zbus`)  │
│  • OS Locale i18n (9 languages)                          │
│  • Auto-launch + Pending Launch Routing                  │
│  • PID-tracked Scratchpad & 1-click Snapshot Recipes     │
│  • Pluggable Backends: KWin | EWMH/X11 | Hyprland/Sway/i3│
└─────────────────────────┬────────────────────────────────┘
                          │ Two-way D-Bus RPC + kglobalaccel
                          ▼
┌──────────────────────────────────────────────────────────┐
│  KWin 5/6 Script (`kwin-script/contents/code/main.js`)   │
│  • xmonad greedyView & per-screen workspaces             │
│  • Taskbar/Alt+Tab isolation + userMinimized tracking    │
│  • Tall / Monocle / Floating tiling + Plasma OSD         │
└──────────────────────────────────────────────────────────┘
```

---

## Uninstall

Restores all hidden windows and taskbar/Alt+Tab flags before removing the KWin script, Plasmoid, autostart entry, and binary:

```bash
./uninstall.sh          # Keeps ~/.config/kde-xmonad-workspaces/config.json
./uninstall.sh --purge  # Also deletes your config directory
```

## Note on KDE Plasma 6.7+ (Wayland)

KDE Plasma 6.7 introduced native per-output virtual desktops on Wayland (*"Switch desktops independently for each screen"*). `kde-xmonad-workspaces` automatically detects native Plasma 6.7+ support and still adds `greedyView` swapping, auto-launch with pending launch routing, scratchpad, layouts, 1-click workspace recipes, and the compact upward-expanding widget on top — while also working on Plasma 5.27–6.6 (including Kubuntu LTS) and X11 desktops.

## License

MIT — see [LICENSE](LICENSE).
