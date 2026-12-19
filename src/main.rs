//! `kde-xmonad` — single native Rust binary for daemon, CLI/TUI, multi-desktop backends & GUI.

mod backends;
mod config;
mod ctl;
#[cfg(target_os = "linux")]
mod daemon;
#[cfg(not(target_os = "linux"))]
mod daemon_local;
mod gui;
mod i18n;
mod icon;
mod state;
mod theme;
mod updater;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

use crate::i18n::Lang;

#[derive(Parser)]
#[command(
    name = "monadspace",
    version = env!("CARGO_PKG_VERSION"),
    about = "Cross-OS xmonad-style per-monitor workspaces, greedyView, auto-launch & scratchpad (Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// One-command KDE Plasma setup & live activation (run after `apt install`)
    Setup,
    /// Restore all hidden windows and cleanly uninstall MonadSpace
    Uninstall {
        /// Also delete your configuration directory (~/.config/monadspace)
        #[arg(long)]
        purge: bool,
    },
    /// Run the session D-Bus daemon (io.monadspace.Daemon)
    Daemon,
    /// Open native Rust 4-tab Configurator GUI
    Config,
    /// Open frameless fuzzy Quick-Switcher popup
    Jump,
    /// Interactive localized terminal TUI
    Tui,
    /// Show live monitors, workspaces, layouts & windows
    Status,
    /// Dump live state as JSON (used by Plasma 6 Plasmoid)
    Json,
    /// Dump OS-localized UI strings as JSON (used by Plasma 6 Plasmoid & KWin)
    I18n,
    /// Inspect detected OS theme, accent color & compositor visual tier (glass / native / minimal)
    Theme,
    /// Check GitHub Releases for a newer version of MonadSpace
    CheckUpdate {
        /// Output raw JSON
        #[arg(long)]
        json: bool,
    },
    /// Download and install the latest MonadSpace release via the SHA-256-verified curl installer
    Update,
    /// Show the interactive update prompt with changelog (triggered automatically when a new version is found)
    UpdateDialog,
    /// Switch a specific monitor to a workspace
    Switch { screen: i32, ws: u32 },
    /// Swap workspaces between monitors (xmonad swap)
    Swap,
    /// Cycle layout (tall / monocle / floating)
    Layout { screen: Option<i32> },
    /// Toggle floating Scratchpad window
    Scratchpad,
    /// Capture visible windows on active workspace as auto-start + rule recipe
    Snapshot {
        #[arg(default_value_t = 0)]
        screen: i32,
    },
    /// Apply a named screen profile
    Profile { name: Vec<String> },
    /// Move a specific window by ID to (screen, ws)
    Move { id: String, screen: i32, ws: u32 },
    /// Focus a specific window by ID (switches to its workspace)
    Focus { id: String },
    /// Switch workspace model (xmonad_global | per_screen)
    Model { mode: String },
    /// Register a temporary pending launch route for slow apps
    PendingRoute { match_key: String, screen: i32, ws: i32 },
    /// Reload config & reapply rules
    Reload,
    /// Unhide all windows & reset taskbar/switcher flags
    Restore,
    /// Trigger immediate state sync from WM
    Sync,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    // GUI commands own the main thread (winit/eframe requirement)
    match cli.command {
        Some(Commands::Config) => return gui::run_config_gui(),
        Some(Commands::Jump) => return gui::run_jump_gui(),
        Some(Commands::UpdateDialog) => return gui::run_update_dialog(),
        Some(Commands::Update) => {
            println!("Updating MonadSpace via {} ...", updater::INSTALL_CURL_URL);
            let out = updater::run_self_update()?;
            println!("{out}");
            return Ok(());
        }
        Some(Commands::I18n) => {
            ctl::print_i18n_json();
            return Ok(());
        }
        Some(Commands::Setup) => return run_kde_setup(),
        Some(Commands::Uninstall { purge }) => return run_uninstall(purge),
        _ => {}
    }

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    rt.block_on(async move {
        match cli.command {
            Some(Commands::Daemon) => {
                #[cfg(target_os = "linux")]
                {
                    daemon::run_daemon().await?;
                }
                #[cfg(not(target_os = "linux"))]
                {
                    daemon_local::run_daemon().await?;
                }
            }
            None | Some(Commands::Tui) => {
                let c = ctl::Client::connect().await?;
                ctl::run_tui(&c).await?;
            }
            Some(Commands::Status) => {
                let c = ctl::Client::connect().await?;
                let st = c.get_state().await?;
                ctl::print_status(&st, Lang::detect());
            }
            Some(Commands::Json) => {
                let c = ctl::Client::connect().await?;
                println!("{}", c.get_state_raw().await?);
            }
            Some(Commands::Theme) => {
                let cfg = config::load_config();
                let t = theme::OsTheme::detect_async(&cfg.ui_style).await;
                println!("{}", serde_json::to_string_pretty(&t)?);
            }
            Some(Commands::CheckUpdate { json: as_json }) => {
                let (info, latest) = tokio::task::spawn_blocking(|| updater::check_for_update(true)).await?;
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "current": updater::CURRENT_VERSION,
                            "latest": latest,
                            "update_available": info
                        }))?
                    );
                } else {
                    let lang = Lang::detect();
                    if let Some(u) = info {
                        println!(
                            "⬆ {}: v{} -> v{}\n  Release: {}\n  Package: {}",
                            i18n::tr(lang, "update_available"),
                            u.current_version,
                            u.latest_version,
                            u.release_url,
                            if u.package_url.is_empty() { "-" } else { &u.package_url }
                        );
                    } else if latest.is_empty() {
                        println!("Could not reach GitHub Releases (current: v{}).", updater::CURRENT_VERSION);
                    } else {
                        println!(
                            "✓ {} (v{}, latest: v{})",
                            i18n::tr(lang, "up_to_date"),
                            updater::CURRENT_VERSION,
                            latest
                        );
                    }
                }
            }
            Some(Commands::Switch { screen, ws }) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "switch", "screen": screen, "ws": ws})).await?;
            }
            Some(Commands::Swap) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "swap_screens"})).await?;
            }
            Some(Commands::Layout { screen }) => {
                let c = ctl::Client::connect().await?;
                let cmd = match screen {
                    Some(s) => json!({"action": "cycle_layout", "screen": s}),
                    None => json!({"action": "cycle_layout"}),
                };
                c.send_command(&cmd).await?;
            }
            Some(Commands::Scratchpad) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "toggle_scratchpad"})).await?;
            }
            Some(Commands::Snapshot { screen }) => {
                let c = ctl::Client::connect().await?;
                println!("{}", c.snapshot_workspace(screen).await?);
            }
            Some(Commands::Profile { name }) => {
                let c = ctl::Client::connect().await?;
                let joined = name.join(" ");
                let ok = c.apply_profile(&joined).await?;
                if ok {
                    println!("OK");
                } else {
                    anyhow::bail!("Profile not found: {joined}");
                }
            }
            Some(Commands::Move { id, screen, ws }) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "move_window", "id": id, "screen": screen, "ws": ws}))
                    .await?;
            }
            Some(Commands::Focus { id }) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "focus_window", "id": id})).await?;
            }
            Some(Commands::Model { mode }) => {
                if mode != "xmonad_global" && mode != "per_screen" {
                    anyhow::bail!("Use 'xmonad_global' or 'per_screen'");
                }
                let c = ctl::Client::connect().await?;
                let mut cfg = c.get_config().await?;
                cfg.workspace_model = mode;
                c.save_config(&cfg, true).await?;
            }
            Some(Commands::PendingRoute { match_key, screen, ws }) => {
                let c = ctl::Client::connect().await?;
                c.register_pending_route(&match_key, screen, ws).await?;
            }
            Some(Commands::Reload) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "reload_config", "reapply": true})).await?;
            }
            Some(Commands::Restore) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "restore_all"})).await?;
            }
            Some(Commands::Sync) => {
                let c = ctl::Client::connect().await?;
                c.send_command(&json!({"action": "sync_state"})).await?;
            }
            Some(Commands::Config | Commands::Jump | Commands::I18n | Commands::Setup | Commands::Uninstall { .. } | Commands::Update | Commands::UpdateDialog) => unreachable!(),
        }
        Ok(())
    })
}

/// One-command KDE activation after installing the `.deb` package:
/// enables KWin plugin, starts `monadspace daemon`, loads KWin script live,
/// and adds the compact upward-expanding `org.kde.plasma.monadspace` icon to the panel.
fn run_kde_setup() -> Result<()> {
    use std::path::Path;
    use std::process::{Command, Stdio};

    let qdbus = if Command::new("sh").args(["-c", "command -v qdbus6 >/dev/null"]).status().map(|s| s.success()).unwrap_or(false) {
        "qdbus6"
    } else {
        "qdbus"
    };
    let kwrite = if Command::new("sh").args(["-c", "command -v kwriteconfig6 >/dev/null"]).status().map(|s| s.success()).unwrap_or(false) {
        "kwriteconfig6"
    } else {
        "kwriteconfig5"
    };

    let _ = Command::new(kwrite)
        .args(["--file", "kwinrc", "--group", "Plugins", "--key", "monadspaceEnabled", "true"])
        .status();

    let script_candidates = [
        dirs::data_local_dir().map(|d| d.join("kwin/scripts/monadspace/contents/code/main.js")),
        Some(Path::new("/usr/share/kwin/scripts/monadspace/contents/code/main.js").to_path_buf()),
    ];
    let script_path = script_candidates
        .into_iter()
        .flatten()
        .find(|p| p.exists())
        .ok_or_else(|| anyhow::anyhow!("Could not find KWin script main.js"))?;

    // Ensure daemon is running
    let running = Command::new("pgrep")
        .args(["-f", "monadspace daemon"])
        .stdout(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !running {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe)
                .arg("daemon")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            std::thread::sleep(std::time::Duration::from_millis(800));
        }
    }

    let _ = Command::new(qdbus).args(["org.kde.KWin", "/Scripting", "unloadScript", "monadspace"]).status();
    if let Ok(out) = Command::new(qdbus)
        .args(["org.kde.KWin", "/Scripting", "loadScript", &script_path.to_string_lossy(), "monadspace"])
        .output()
    {
        let sid = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !sid.is_empty() && sid.chars().all(|c| c.is_ascii_digit()) {
            // Plasma 5 KWin requires explicit `/<id> org.kde.kwin.Script.run`
            let _ = Command::new(qdbus)
                .args(["org.kde.KWin", &format!("/{sid}"), "org.kde.kwin.Script.run"])
                .status();
        }
    }
    let _ = Command::new(qdbus).args(["org.kde.KWin", "/Scripting", "start"]).status();

    let js = r#"
      var ps = panels();
      if (ps.length > 0) {
        var p = ps[0];
        var exists = false;
        var ws = p.widgets();
        for (var i = 0; i < ws.length; i++) {
          if (ws[i].type === 'org.kde.plasma.monadspace') { exists = true; break; }
        }
        if (!exists) { p.addWidget('org.kde.plasma.monadspace'); print('ADDED'); }
      }
    "#;
    let _ = Command::new(qdbus)
        .args(["org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", js])
        .status();

    println!("MonadSpace activated live! Click the compact icon in your KDE panel or run `monadspace status`.");
    Ok(())
}

/// Restores all hidden windows and cleanly removes MonadSpace on Linux, Windows, or macOS.
fn run_uninstall(purge: bool) -> Result<()> {
    use std::fs;
    use std::process::Command;

    // 1. Restore any hidden windows via running daemon first (best-effort)
    if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
        let _ = rt.block_on(async {
            if let Ok(c) = ctl::Client::connect().await {
                let _ = c.send_command(&json!({"action": "restore_all"})).await;
            }
        });
    }

    #[cfg(target_os = "linux")]
    {
        let qdbus = if Command::new("sh").args(["-c", "command -v qdbus6 >/dev/null"]).status().map(|s| s.success()).unwrap_or(false) {
            "qdbus6"
        } else {
            "qdbus"
        };
        let kwrite = if Command::new("sh").args(["-c", "command -v kwriteconfig6 >/dev/null"]).status().map(|s| s.success()).unwrap_or(false) {
            "kwriteconfig6"
        } else {
            "kwriteconfig5"
        };
        let _ = Command::new(qdbus).args(["org.kde.KWin", "/Scripting", "unloadScript", "monadspace"]).status();
        let _ = Command::new(kwrite)
            .args(["--file", "kwinrc", "--group", "Plugins", "--key", "monadspaceEnabled", "false"])
            .status();
        let js = r#"
          var ps = panels();
          for (var i = 0; i < ps.length; i++) {
            var ws = ps[i].widgets();
            for (var j = 0; j < ws.length; j++) {
              if (ws[j].type === 'org.kde.plasma.monadspace') { ws[j].remove(); }
            }
          }
        "#;
        let _ = Command::new(qdbus)
            .args(["org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", js])
            .status();
        let _ = Command::new("pkill").args(["-f", "monadspace daemon"]).status();

        if let Some(data) = dirs::data_local_dir() {
            let _ = fs::remove_dir_all(data.join("kwin/scripts/monadspace"));
            let _ = fs::remove_dir_all(data.join("plasma/plasmoids/org.kde.plasma.monadspace"));
            let _ = fs::remove_file(data.join("applications/monadspace.desktop"));
        }
        if let Some(cfg) = dirs::config_dir() {
            let _ = fs::remove_file(cfg.join("autostart/monadspace-daemon.desktop"));
        }
        if let Some(home) = dirs::home_dir() {
            let _ = fs::remove_file(home.join(".local/bin/monadspace"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("pkill").args(["-f", "monadspace daemon"]).status();
        if let Some(home) = dirs::home_dir() {
            let _ = fs::remove_file(home.join(".local/bin/monadspace"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        // Remove Windows Start Menu shortcuts, Autostart & Installed Apps registration
        let ps_cleanup = r#"
          Get-Process -Name 'monadspace' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $PID } | Stop-Process -Force -ErrorAction SilentlyContinue
          Remove-Item -Path (Join-Path ([Environment]::GetFolderPath('Programs')) 'MonadSpace') -Recurse -Force -ErrorAction SilentlyContinue
          Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'MonadSpace' -ErrorAction SilentlyContinue
          Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MonadSpace' -Recurse -Force -ErrorAction SilentlyContinue
        "#;
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps_cleanup])
            .status();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for f in ["launch-daemon.vbs", "launch-config.vbs", "launch-jump.vbs"] {
                    let _ = fs::remove_file(dir.join(f));
                }
            }
            // Schedule self-deletion right after process exits
            let cmd = format!("ping 127.0.0.1 -n 2 >nul & del /f /q \"{}\"", exe.display());
            let _ = Command::new("cmd").args(["/C", &cmd]).spawn();
        }
    }

    if let Some(cache) = dirs::cache_dir() {
        let _ = fs::remove_dir_all(cache.join("monadspace"));
    }
    if purge {
        if let Some(cfg) = dirs::config_dir() {
            let _ = fs::remove_dir_all(cfg.join("monadspace"));
        }
    }

    println!(
        "MonadSpace uninstalled cleanly (all windows restored{}).",
        if purge { ", config purged" } else { ", config kept" }
    );
    Ok(())
}
