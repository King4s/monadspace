//! Native IPC backend adapter for Hyprland, Sway, and i3 in pure Rust.

use std::collections::BTreeMap;
use std::env;
use std::process::Command;

use serde_json::Value;

use crate::backends::DesktopBackend;
use crate::config::Config;
use crate::i18n::{tr, Lang};
use crate::state::{ScreenState, StateSnapshot, WindowState};

fn which_exists(bin: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {} >/dev/null 2>&1", bin)])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_json(bin: &str, args: &[&str]) -> Option<Value> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

pub struct TilingIpcBackend {
    cfg: Config,
    lang: Lang,
    wm: &'static str,
}

impl TilingIpcBackend {
    pub fn detect_wm() -> Option<&'static str> {
        if env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() && which_exists("hyprctl") {
            return Some("hyprland");
        }
        if env::var("SWAYSOCK").is_ok() && which_exists("swaymsg") {
            return Some("sway");
        }
        if env::var("I3SOCK").is_ok() && which_exists("i3-msg") {
            return Some("i3");
        }
        None
    }

    pub fn is_available() -> bool {
        Self::detect_wm().is_some()
    }

    pub fn new(cfg: Config, lang: Lang) -> Self {
        Self {
            cfg,
            lang,
            wm: Self::detect_wm().unwrap_or("tiling_ipc"),
        }
    }
}

impl DesktopBackend for TilingIpcBackend {
    fn name(&self) -> &'static str {
        self.wm
    }

    fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    fn apply_config(&mut self, cfg: &Config, _reapply: bool) {
        self.cfg = cfg.clone();
    }

    fn execute_command(&mut self, cmd: &Value) -> bool {
        let action = cmd.get("action").and_then(|v| v.as_str()).unwrap_or("");
        match (self.wm, action) {
            ("hyprland", "switch") => {
                let ws = cmd.get("ws").and_then(|v| v.as_u64()).unwrap_or(1);
                Command::new("hyprctl").args(["dispatch", "workspace", &ws.to_string()]).status().is_ok()
            }
            ("hyprland", "swap_screens") => {
                Command::new("hyprctl").args(["dispatch", "swapactiveworkspaces", "0", "1"]).status().is_ok()
            }
            ("sway" | "i3", "switch") => {
                let tool = if self.wm == "sway" { "swaymsg" } else { "i3-msg" };
                let ws = cmd.get("ws").and_then(|v| v.as_u64()).unwrap_or(1);
                Command::new(tool).arg(format!("workspace number {ws}")).status().is_ok()
            }
            _ => false,
        }
    }

    fn get_state(&mut self) -> StateSnapshot {
        let mut screens = Vec::new();
        let mut windows = Vec::new();
        let s_word = tr(self.lang, "screen");

        if self.wm == "hyprland" {
            if let Some(arr) = run_json("hyprctl", &["-j", "monitors"]).and_then(|v| v.as_array().cloned()) {
                for (i, m) in arr.iter().enumerate() {
                    let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("M");
                    let ws_id = m.pointer("/activeWorkspace/id").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                    let ws_name = m.pointer("/activeWorkspace/name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    screens.push(ScreenState {
                        idx: i as i32,
                        key: name.into(),
                        label: format!("{s_word} {} ({name})", i + 1),
                        virtual_split: false,
                        active_ws: ws_id,
                        active_ws_name: ws_name,
                        layout: "native".into(),
                    });
                }
            }
            if let Some(arr) = run_json("hyprctl", &["-j", "clients"]).and_then(|v| v.as_array().cloned()) {
                for c in arr {
                    windows.push(WindowState {
                        id: c.get("address").and_then(|v| v.as_str()).unwrap_or("").into(),
                        resource_class: c.get("class").and_then(|v| v.as_str()).unwrap_or("").into(),
                        resource_name: c.get("initialClass").and_then(|v| v.as_str()).unwrap_or("").into(),
                        caption: c.get("title").and_then(|v| v.as_str()).unwrap_or("").into(),
                        screen: c.get("monitor").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                        ws: c.pointer("/workspace/id").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
                        minimized: c.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
                        user_minimized: false,
                        skip_taskbar: false,
                        skip_switcher: false,
                        active: false,
                    });
                }
            }
        } else if self.wm == "sway" || self.wm == "i3" {
            let tool = if self.wm == "sway" { "swaymsg" } else { "i3-msg" };
            if let Some(arr) = run_json(tool, &["-t", "get_outputs"]).and_then(|v| v.as_array().cloned()) {
                for (i, o) in arr.iter().enumerate() {
                    if !o.get("active").and_then(|v| v.as_bool()).unwrap_or(true) {
                        continue;
                    }
                    let name = o.get("name").and_then(|v| v.as_str()).unwrap_or("O");
                    let ws_name = o.get("current_workspace").and_then(|v| v.as_str()).unwrap_or("1");
                    let ws_num = ws_name.split(':').next().and_then(|s| s.parse().ok()).unwrap_or(1);
                    screens.push(ScreenState {
                        idx: i as i32,
                        key: name.into(),
                        label: format!("{s_word} {} ({name})", i + 1),
                        virtual_split: false,
                        active_ws: ws_num,
                        active_ws_name: ws_name.into(),
                        layout: "native".into(),
                    });
                }
            }
        }

        StateSnapshot {
            version: env!("CARGO_PKG_VERSION").into(),
            lang: self.lang.code().into(),
            desktop_backend: self.wm.into(),
            workspace_model: "native".into(),
            backend_active: self.wm.into(),
            native_67_available: false,
            hide_from_taskbar: false,
            bar_mode: "hidden".into(),
            scratchpad_running: false,
            scratchpad_visible: false,
            num_workspaces: self.cfg.num_workspaces,
            workspaces: self.cfg.workspaces.clone(),
            layouts: BTreeMap::new(),
            screens,
            windows,
            focused_screen: 0,
            update_available: None,
        }
    }
}
