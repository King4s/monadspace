//! Pure-Rust D-Bus client & interactive OS-localized terminal TUI.

use std::io::{self, Write};
use std::process::{Command, Stdio};

use anyhow::Result;
use serde_json::json;
#[cfg(target_os = "linux")]
use serde_json::Value;
#[cfg(target_os = "linux")]
use zbus::{Connection, Proxy};

use crate::config::{LaunchEntry, WindowRule, WorkspaceConfig};
#[cfg(target_os = "linux")]
use crate::config::{Config, DesktopApp};
#[cfg(target_os = "linux")]
use crate::daemon::{INTERFACE_NAME, OBJECT_PATH, SERVICE_NAME};
use crate::i18n::{strings_map, tr, Lang};
use crate::state::StateSnapshot;

#[cfg(not(target_os = "linux"))]
pub use crate::daemon_local::LocalClient as Client;

#[cfg(target_os = "linux")]
pub struct Client {
    conn: Connection,
}

#[cfg(target_os = "linux")]
impl Client {
    pub async fn connect() -> Result<Self> {
        let conn = Connection::session().await?;
        Ok(Self { conn })
    }

    async fn proxy(&self) -> Result<Proxy<'_>> {
        Ok(Proxy::new(&self.conn, SERVICE_NAME, OBJECT_PATH, INTERFACE_NAME).await?)
    }

    pub async fn get_state_raw(&self) -> Result<String> {
        Ok(self.proxy().await?.call("GetState", &()).await?)
    }

    pub async fn get_state(&self) -> Result<StateSnapshot> {
        let raw = self.get_state_raw().await?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    pub async fn get_config(&self) -> Result<Config> {
        let raw: String = self.proxy().await?.call("GetConfig", &()).await?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    #[allow(dead_code)]
    pub async fn get_strings_raw(&self) -> Result<String> {
        Ok(self.proxy().await?.call("GetStrings", &()).await?)
    }

    pub async fn save_config(&self, cfg: &Config, reapply: bool) -> Result<bool> {
        let json_str = serde_json::to_string(cfg)?;
        Ok(self.proxy().await?.call("SaveConfig", &(json_str, reapply)).await?)
    }

    pub async fn send_command(&self, cmd: &Value) -> Result<bool> {
        let json_str = serde_json::to_string(cmd)?;
        Ok(self.proxy().await?.call("SendCommand", &(json_str,)).await?)
    }

    pub async fn snapshot_workspace(&self, screen_idx: i32) -> Result<String> {
        Ok(self.proxy().await?.call("SnapshotWorkspace", &(screen_idx,)).await?)
    }

    pub async fn apply_profile(&self, name: &str) -> Result<bool> {
        Ok(self.proxy().await?.call("ApplyProfile", &(name,)).await?)
    }

    pub async fn register_pending_route(&self, match_key: &str, screen: i32, ws: i32) -> Result<bool> {
        Ok(self.proxy().await?.call("RegisterPendingRoute", &(match_key, screen, ws)).await?)
    }

    pub async fn launch_app(&self, cmd: &[String]) -> Result<bool> {
        let j = serde_json::to_string(cmd)?;
        Ok(self.proxy().await?.call("LaunchApp", &(j,)).await?)
    }

    pub async fn list_desktop_apps(&self) -> Result<Vec<DesktopApp>> {
        let raw: String = self.proxy().await?.call("ListDesktopApps", &()).await?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }
}

pub fn print_status(state: &StateSnapshot, lang: Lang) {
    let sp = if state.scratchpad_visible {
        tr(lang, "osd_scratchpad_show")
    } else if state.scratchpad_running {
        tr(lang, "osd_scratchpad_hide")
    } else {
        "-"
    };
    println!(
        "\n=== {} v{} ({}) ===",
        tr(lang, "app_title"),
        state.version,
        lang.code()
    );
    println!(
        "  {}: {} ({}) | {}: {} | {}: {}",
        tr(lang, "desktop_backend"),
        state.desktop_backend,
        state.backend_active,
        tr(lang, "workspace_model"),
        state.workspace_model,
        tr(lang, "scratchpad"),
        sp
    );
    for s in &state.screens {
        let split_tag = if s.virtual_split { " [virtual split]" } else { "" };
        println!(
            "  {} {}: {}{}  -->  [{}] {}  ({}: {})",
            tr(lang, "screen"),
            s.idx,
            s.label,
            split_tag,
            s.active_ws,
            s.active_ws_name,
            tr(lang, "osd_layout"),
            s.layout
        );
    }

    println!("\n  {} ({}):", tr(lang, "windows"), state.windows.len());
    if state.windows.is_empty() {
        println!("    ({})", tr(lang, "no_windows"));
    }
    for (i, w) in state.windows.iter().enumerate() {
        let vis = if w.user_minimized {
            tr(lang, "user_minimized")
        } else if w.minimized {
            tr(lang, "hidden")
        } else {
            tr(lang, "visible")
        };
        let tb = if w.skip_taskbar { "skipTB" } else { "taskbar" };
        let act = if w.active { " *" } else { "" };
        let cap: String = w.caption.chars().take(40).collect();
        println!(
            "    {}. [{:<10}|{:<7}] S{} | WS {} | {:<15} | {}{}",
            i + 1,
            vis,
            tb,
            w.screen,
            w.ws,
            w.resource_class,
            cap,
            act
        );
    }
    if let Some(upd) = &state.update_available {
        println!(
            "\n  ⬆ {}: v{} -> v{}  ({})",
            tr(lang, "update_available"),
            upd.current_version,
            upd.latest_version,
            upd.release_url
        );
    }
    println!();
}

fn prompt(msg: &str) -> String {
    print!("{msg}");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
    buf.trim().to_string()
}

pub async fn run_tui(client: &Client) -> Result<()> {
    let lang = Lang::detect();
    loop {
        let state = client.get_state().await?;
        print_status(&state, lang);
        println!("  1) {} (switch)", tr(lang, "workspace"));
        println!("  2) {}", tr(lang, "swap_screens"));
        println!("  3) {}", tr(lang, "cycle_layout"));
        println!("  4) {}", tr(lang, "scratchpad"));
        println!("  5) {}", tr(lang, "snapshot"));
        println!("  6) {}", tr(lang, "tab_rules"));
        println!("  7) {}", tr(lang, "tab_autolaunch"));
        println!("  8) {}", tr(lang, "settings"));
        println!("  9) {}", tr(lang, "quick_switcher"));
        println!("  r) {}", tr(lang, "restore_all"));
        println!("  q) {}", tr(lang, "close"));

        match prompt("\n> ").to_lowercase().as_str() {
            "q" => break,
            "1" => {
                let s: i32 = prompt("Screen (0/1) [0]: ").parse().unwrap_or(0);
                let w: u32 = prompt("Workspace (1..9) [1]: ").parse().unwrap_or(1);
                client.send_command(&json!({"action": "switch", "screen": s, "ws": w})).await?;
            }
            "2" => {
                client.send_command(&json!({"action": "swap_screens"})).await?;
            }
            "3" => {
                client.send_command(&json!({"action": "cycle_layout"})).await?;
            }
            "4" => {
                client.send_command(&json!({"action": "toggle_scratchpad"})).await?;
            }
            "5" => {
                let s: i32 = prompt("Screen (0/1) [0]: ").parse().unwrap_or(0);
                println!("{}", client.snapshot_workspace(s).await?);
            }
            "6" => {
                let m = prompt("App / class (e.g. firefox, kate): ");
                if !m.is_empty() {
                    let s: i32 = prompt("Screen [0]: ").parse().unwrap_or(0);
                    let w: u32 = prompt("Workspace [1]: ").parse().unwrap_or(1);
                    let mut cfg = client.get_config().await?;
                    cfg.rules.push(WindowRule { r#match: m, screen: s, ws: w });
                    client.save_config(&cfg, true).await?;
                    println!("{}", tr(lang, "saved_ok"));
                }
            }
            "7" => {
                let w: u32 = prompt("Workspace (1..9) [1]: ").parse().unwrap_or(1);
                let cmd_s = prompt("Command (e.g. konsole): ");
                if let Ok(cmd) = shell_words::split(&cmd_s) {
                    if !cmd.is_empty() {
                        let mut cfg = client.get_config().await?;
                        let m = cmd[0].clone();
                        if let Some(ws) = cfg.workspaces.iter_mut().find(|x| x.id == w) {
                            ws.on_enter.push(LaunchEntry { cmd, match_name: None, r#match: m });
                        } else {
                            cfg.workspaces.push(WorkspaceConfig {
                                id: w,
                                name: format!("Workspace {w}"),
                                layout: "tall".into(),
                                on_enter: vec![LaunchEntry { cmd, match_name: None, r#match: m }],
                                on_leave: vec![],
                            });
                        }
                        client.save_config(&cfg, false).await?;
                        println!("{}", tr(lang, "saved_ok"));
                    }
                }
            }
            "8" => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe)
                        .arg("config")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
            }
            "9" => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe)
                        .arg("jump")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
            }
            "r" => {
                client.send_command(&json!({"action": "restore_all"})).await?;
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn print_i18n_json() {
    let lang = Lang::detect();
    println!("{}", serde_json::to_string(&strings_map(lang)).unwrap_or_else(|_| "{}".into()));
}
