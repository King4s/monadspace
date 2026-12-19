//! `kde-xmonad` — single native Rust binary for daemon, CLI/TUI, multi-desktop backends & GUI.

mod backends;
mod config;
mod ctl;
mod daemon;
mod gui;
mod i18n;
mod state;
mod theme;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

use crate::i18n::Lang;

#[derive(Parser)]
#[command(
    name = "monadspace",
    version = "1.1.0",
    about = "Cross-OS xmonad-style per-monitor workspaces, greedyView, auto-launch & scratchpad (Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the session D-Bus daemon (dk.kde.XmonadWorkspaces)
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
        Some(Commands::I18n) => {
            ctl::print_i18n_json();
            return Ok(());
        }
        _ => {}
    }

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    rt.block_on(async move {
        match cli.command {
            Some(Commands::Daemon) => daemon::run_daemon().await?,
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
            Some(Commands::Config | Commands::Jump | Commands::I18n) => unreachable!(),
        }
        Ok(())
    })
}
