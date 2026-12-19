# MonadSpace

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/King4s/monadspace/actions/workflows/ci.yml/badge.svg)](https://github.com/King4s/monadspace/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/OS-Linux%20%7C%20Windows%20%7C%20macOS-1d99f3.svg)](#supported-platforms--backends)

> [!IMPORTANT]
> ## Quick 1-Line Install (Auto-Detects OS, Architecture & Desktop · SHA-256 Verified)
>
> **Linux (`x86_64` / `arm64`) & macOS (`arm64`):**
> ```bash
> curl -fsSL https://raw.githubusercontent.com/King4s/monadspace/main/install-curl.sh | bash
> ```
>
> **Windows 10 / 11 (PowerShell):**
> ```powershell
> irm https://raw.githubusercontent.com/King4s/monadspace/main/install.ps1 | iex
> ```
>
> No root/admin required · Automatic update popup with changelog · Auto-activates KDE Plasma 5 & 6 live without logout.

**Cross-OS xmonad-style per-monitor workspaces, `greedyView`, automatic app launching, auto-move window rules, floating scratchpad, per-workspace layouts, and adaptive OS visuals — without replacing your desktop environment.**

Built in **Rust** (`monadspace`, single native binary, zero Python/Qt runtime dependencies) with pluggable backends for **Linux** (KDE Plasma 5 & 6, X11/EWMH desktops, Hyprland/Sway/i3), **Windows 10/11** (Win32 API), and **macOS**.

> *Dansk kort intro:* Savner du xmonads uafhængige workspaces pr. skærm, automatisk opstart af programmer på bestemte workspaces og automatisk placering af vinduer — uden at skifte desktop environment? **MonadSpace** samler det hele i én hurtig Rust-binær med et lille panelikon der udvider opad, automatisk OS-sprog, adaptivt OS-tema og 1-linjes `curl`-installation.

---

## Screenshots

| Compact Plasma 6 Widget (Expanded Upwards) | Quick-Switcher (`Meta+Alt+G`, Breeze Light Auto) |
| :---: | :---: |
| ![MonadSpace Plasma 6 Popup](docs/screenshots/plasmoid-popup.png) | ![MonadSpace Quick-Switcher](docs/screenshots/quick-switcher.png) |

### Adaptive OS Visuals — Automatically Matches Your Desktop

MonadSpace inspects **XDG Desktop Portal** (`color-scheme` & `accent-color`), **KDE `kdeglobals`**, **GTK settings**, and your **live compositor/blur effects** (`KWin`, `Hyprland`, `X11`) to automatically pick **Light/Dark**, your exact OS accent color, and the matching surface richness (**`Glass`** / **`Native`** / **`Minimal`**):

| Auto-Detected KDE Breeze Light (`Native`) | Full Compositor / Blur Desktop (`Dark / Glass`) |
| :---: | :---: |
| ![MonadSpace Breeze Light Native](docs/screenshots/configurator-light.png) | ![MonadSpace Dark Glass](docs/screenshots/configurator-dark-glass.png) |

### Interactive Update Prompt (OS-Themed, Inline Changelog & 1-Click Self-Update)

![MonadSpace Update Popup](docs/screenshots/update-dialog.png)

---

## Supported Platforms & Backends

| Platform / Desktop | Backend | Status |
|---|---|---|
| **KDE Plasma 5 & 6** (Kubuntu, Wayland & X11, Plasma 6.7+ native auto-detect) | `kwin` + compact Plasma 6 Plasmoid | Ready & live-tested |
| **XFCE, Cinnamon, MATE, LXQt, Budgie, GNOME X11** | `ewmh_x11` (`xrandr` + `xdotool` + `xprop`) | Ready & live-tested |
| **Hyprland, Sway, i3** | `tiling_ipc` (`hyprctl` / `swaymsg` / `i3-msg`) | Ready |
| **Windows 11** (Win32 + Virtual Desktops) | `win32` | Planned |
| **macOS** (Accessibility API / Spaces) | `macos` | Planned |

---

## Key Features

* **Independent Workspaces per Monitor (`xmonad_global` / `per_screen`):**
  * **`xmonad_global` (default — true xmonad `greedyView`):** Workspaces `1–9` form a shared pool. Calling a workspace that is already visible on Monitor 2 onto Monitor 1 automatically swaps the two monitors.
  * **`per_screen`:** Independent workspace stacks per monitor.
  * **Virtual Split-Screen (`"auto"` / `2` / `0`):** Uses physical monitors when ≥ 2 screens are connected, or splits a wide single monitor (ultrawide / laptop) into *Left* and *Right* independent virtual screens.
* **Compact Single-Icon Panel Widget (Expands Upwards):**
  * Occupies only **one standard icon slot** in your KDE panel / tray area with a tiny active-workspace badge (e.g. `2·4`).
  * Left-click expands **upwards** into a popup with per-monitor workspace pickers, Swap, Layout, Scratchpad, 1-click Recipe Snapshot, Quick-Switcher, Settings, and a clickable live window list.
  * Middle-click swaps monitors immediately.
* **Auto-Launch + Pending Launch Routing:**
  * Entering a workspace automatically launches configured apps **idempotently** (checks live window list + `pgrep -x`, never spawns duplicates).
  * **Pending Launch Routing:** Slow-starting apps (Firefox, Chromium, etc.) are routed back to the workspace that spawned them — even if you switch away while they load.
  * Supports optional `on_leave` hooks and KDE Activity auto-launch.
* **Auto-Move Window Rules + 1-Click Workspace Recipes:**
  * Matching windows automatically open on their assigned `(screen, workspace)`.
  * Click **Save Recipe** (`monadspace snapshot`) to capture all currently visible apps on your workspace into `rules` + `on_enter` automatically.
* **Taskbar & Alt+Tab Isolation + Manual Minimize Preservation:**
  * Inactive workspace windows are hidden with `skipTaskbar` and `skipSwitcher`, while windows you minimize manually stay minimized when switching back.
* **Per-Workspace Layouts & Floating Scratchpad:**
  * Cycle **Tall** (master-stack), **Monocle** (full work area), and **Floating** per workspace (`Meta+Alt+Space`).
  * Toggle a centered floating **Scratchpad** (`Meta+Alt+T`) across all workspaces (tracked by OS PID + window title).
* **Adaptive OS Theme & Compositor Richness (`ui_style: "auto" | "glass" | "native" | "minimal"`):**
  * Automatically reads Light/Dark mode and exact OS accent color via **XDG Desktop Portal**, **KDE `kdeglobals`**, and **GTK settings**, plus detects whether compositing & blur are active (`KWin` / `Hyprland` / `X11`).
  * Renders **`Glass`** (translucent viewport, 10 px soft corners) on full glass/blur desktops, **`Native`** (crisp opaque OS palette, 6 px corners) on standard Breeze/Adwaita desktops, and **`Minimal`** (sharp 2 px corners, zero shadows/transparency) on lightweight/non-composited WMs.
  * Inspect what was detected anytime with `monadspace theme`.
* **Automatic Update Check & Interactive Update Popup (`auto_check_updates` / `monadspace update`):**
  * Non-blocking 24h-cached background check against GitHub Releases (toggleable in Settings or `config.json`).
  * When a newer version is available, displays an OS-themed confirmation popup showing the inline **Changelog** + link to GitHub Release Notes, with **Update now** (runs the SHA-256-verified `install-curl.sh`), **Later**, or **Skip this version**.
* **Automatic OS Language Support (i18n):**
  * Reads your OS locale (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`, or override via `MONADSPACE_LANG`) across the Rust CLI/TUI, native Rust `egui` Configurator & Quick-Switcher, KWin OSD, and Plasma 6 Plasmoid.
  * Built-in translations: **English (`en`), Danish (`da`), German (`de`), Swedish (`sv`), Norwegian (`nb`/`nn`), French (`fr`), Spanish (`es`), Dutch (`nl`), Polish (`pl`)**.

---

## Installation

### Universal 1-Line Installer (Works on Any Linux Distro — No Root Needed)

Automatically detects your distro and desktop environment, downloads the latest verified release (`SHA-256`), installs to `~/.local/bin/monadspace`, sets up autostart, and activates live in KDE Plasma (5 & 6):

```bash
curl -fsSL https://raw.githubusercontent.com/King4s/monadspace/main/install-curl.sh | bash
```

To update later, just re-run the same command (uses atomic binary swap — safe while running).

### Build From Source

```bash
git clone https://github.com/King4s/monadspace.git
cd monadspace
./install.sh
```

---

## Keyboard Shortcuts

Customize all KWin shortcuts in **System Settings → Keyboard → Shortcuts → KWin** (under `MonadSpace`):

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

Everything lives inside the single `monadspace` binary:

```bash
monadspace status                     # Show live monitors, workspaces, layouts & windows
monadspace tui                        # Interactive localized terminal menu
monadspace config                     # Open native Rust 4-tab Configurator GUI
monadspace jump                       # Open frameless fuzzy Quick-Switcher
monadspace switch 0 2                 # Switch Monitor 0 to Workspace 2
monadspace swap                       # Swap Monitor 0 and Monitor 1
monadspace layout                     # Cycle layout on active monitor
monadspace scratchpad                 # Toggle floating Scratchpad
monadspace snapshot 0                 # Save visible apps on Monitor 0's active WS as a recipe
monadspace profile "Multi-monitor"    # Apply a named screen profile
monadspace model per_screen           # Switch between 'xmonad_global' and 'per_screen'
monadspace restore                    # Unhide all windows & reset skipTaskbar/skipSwitcher
```

---

## Configuration (`~/.config/monadspace/config.json`)

Configure interactively via `monadspace config` (or the **Settings** button in the panel popup), or edit `config.json` directly:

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
    "cmd": ["konsole", "--separate", "-p", "LocalTabTitleFormat=MonadSpaceScratchpad"],
    "match": "monadspacescratchpad",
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

`"desktop_backend": "auto"` detects **KWin → Hyprland/Sway/i3 → EWMH/X11**. Override via `config.json` or environment variable:

```bash
MONADSPACE_DESKTOP_BACKEND=ewmh_x11 monadspace daemon
```

---

## Architecture

```text
┌──────────────────────────────────────────────────────────┐
│  Panel Widget (Plasma 6 compact single icon → opens up)  │
│  Native Rust GUI (`egui`: Configurator + Quick-Switcher) │
│  Rust CLI / TUI (`monadspace`)                           │
└─────────────────────────┬────────────────────────────────┘
                          │ IPC (Session D-Bus: io.monadspace.Daemon)
                          ▼
┌──────────────────────────────────────────────────────────┐
│  MonadSpace Rust Core (`monadspace daemon`)              │
│  • OS Locale i18n (9 languages)                          │
│  • Auto-launch + Pending Launch Routing                  │
│  • PID-tracked Scratchpad & 1-click Snapshot Recipes     │
│  • Pluggable Backends: KWin | EWMH/X11 | Hyprland/Sway/i3│
│                        (+ planned Windows / macOS)       │
└─────────────────────────┬────────────────────────────────┘
                          │ Two-way Backend Adapter
                          ▼
┌──────────────────────────────────────────────────────────┐
│  Active OS / Desktop Backend                             │
│  • xmonad greedyView & per-screen workspaces             │
│  • Taskbar/Alt+Tab isolation + userMinimized tracking    │
│  • Tall / Monocle / Floating tiling + OSD                │
└──────────────────────────────────────────────────────────┘
```

---

## Uninstall

Restores all hidden windows and taskbar/Alt+Tab flags before removing the KWin script, Plasmoid, autostart entry, and binary — works on Linux, Windows, and macOS even if installed via the 1-line `curl`/`irm` installer:

```bash
monadspace uninstall          # Keeps your config directory
monadspace uninstall --purge  # Also deletes your config directory
```

## License

MIT — see [LICENSE](LICENSE).
