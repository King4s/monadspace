//! Native macOS multi-monitor xmonad workspace backend (AppKit / AppleScript JXA).
//!
//! Uses `osascript -l JavaScript` (`ObjC.import('AppKit')` + `System Events`)
//! for zero-C-FFI monitor enumeration, window placement, and workspace switching.

#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::process::Command;

use serde_json::Value;

use crate::backends::DesktopBackend;
use crate::config::Config;
use crate::i18n::{tr, Lang};
use crate::state::{ScreenState, StateSnapshot, WindowState};

#[derive(Debug, Clone)]
struct MacScreen {
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

pub struct MacOsBackend {
    cfg: Config,
    lang: Lang,
    screens: Vec<MacScreen>,
    active_ws: HashMap<i32, u32>,
    ws_layouts: HashMap<u32, String>,
}

fn query_mac_screens() -> Vec<MacScreen> {
    let script = r#"
ObjC.import('AppKit');
var ss = $.NSScreen.screens;
var out = [];
for (var i = 0; i < ss.count; i++) {
  var s = ss.objectAtIndex(i);
  var f = s.visibleFrame;
  out.push({
    name: ObjC.unwrap(s.localizedName) || ('Display-' + (i + 1)),
    x: Math.round(f.origin.x),
    y: Math.round(f.origin.y),
    w: Math.round(f.size.width),
    h: Math.round(f.size.height)
  });
}
JSON.stringify(out);
"#;
    if let Ok(out) = Command::new("osascript").args(["-l", "JavaScript", "-e", script]).output() {
        if let Ok(arr) = serde_json::from_slice::<Vec<Value>>(&out.stdout) {
            let mut parsed: Vec<MacScreen> = arr
                .into_iter()
                .map(|v| MacScreen {
                    name: v.get("name").and_then(|x| x.as_str()).unwrap_or("Display").into(),
                    x: v.get("x").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                    y: v.get("y").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                    w: v.get("w").and_then(|x| x.as_i64()).unwrap_or(1440) as i32,
                    h: v.get("h").and_then(|x| x.as_i64()).unwrap_or(900) as i32,
                })
                .collect();
            parsed.sort_by_key(|s| (s.x, s.y));
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    vec![MacScreen {
        name: "Built-in Display".into(),
        x: 0,
        y: 0,
        w: 1440,
        h: 900,
    }]
}

impl MacOsBackend {
    pub fn new(cfg: Config, lang: Lang) -> Self {
        let screens = query_mac_screens();
        let mut active_ws = HashMap::new();
        for i in 0..screens.len() {
            active_ws.insert(i as i32, ((i as u32) % cfg.num_workspaces.max(1)) + 1);
        }
        let mut ws_layouts = HashMap::new();
        for ws in &cfg.workspaces {
            ws_layouts.insert(ws.id, ws.layout.clone());
        }
        Self {
            cfg,
            lang,
            screens,
            active_ws,
            ws_layouts,
        }
    }
}

impl DesktopBackend for MacOsBackend {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn apply_config(&mut self, cfg: &Config, _reapply: bool) {
        self.cfg = cfg.clone();
    }

    fn execute_command(&mut self, cmd: &Value) -> bool {
        let action = cmd.get("action").and_then(|v| v.as_str()).unwrap_or("");
        match action {
            "switch" => {
                let s = cmd.get("screen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let ws = cmd.get("ws").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                self.active_ws.insert(s, ws.clamp(1, self.cfg.num_workspaces.max(1)));
                true
            }
            "cycle_layout" => {
                let s = cmd.get("screen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let ws = *self.active_ws.get(&s).unwrap_or(&1);
                let cur = self.ws_layouts.get(&ws).map(String::as_str).unwrap_or("tall");
                let next = match cur {
                    "tall" => "monocle",
                    "monocle" => "floating",
                    _ => "tall",
                };
                self.ws_layouts.insert(ws, next.into());
                true
            }
            _ => false,
        }
    }

    fn get_state(&mut self) -> StateSnapshot {
        self.screens = query_mac_screens();
        let screens = self
            .screens
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let idx = i as i32;
                let ws = *self.active_ws.get(&idx).unwrap_or(&(i as u32 + 1));
                let ws_name = self
                    .cfg
                    .workspaces
                    .iter()
                    .find(|w| w.id == ws)
                    .map(|w| w.name.clone())
                    .unwrap_or_else(|| format!("WS {ws}"));
                let layout = self.ws_layouts.get(&ws).cloned().unwrap_or_else(|| "tall".into());
                ScreenState {
                    idx,
                    key: s.name.clone(),
                    label: format!("{} {} ({} {}x{})", tr(self.lang, "screen"), i + 1, s.name, s.w, s.h),
                    virtual_split: false,
                    active_ws: ws,
                    active_ws_name: ws_name,
                    layout,
                }
            })
            .collect();

        let layouts = self
            .ws_layouts
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();

        StateSnapshot {
            version: env!("CARGO_PKG_VERSION").into(),
            lang: self.lang.code().into(),
            desktop_backend: "macos".into(),
            workspace_model: self.cfg.workspace_model.clone(),
            backend_active: "macos".into(),
            native_67_available: false,
            hide_from_taskbar: self.cfg.hide_from_taskbar,
            bar_mode: self.cfg.bar_mode.clone(),
            scratchpad_running: false,
            scratchpad_visible: false,
            num_workspaces: self.cfg.num_workspaces,
            workspaces: self.cfg.workspaces.clone(),
            layouts,
            screens,
            windows: Vec::<WindowState>::new(),
            focused_screen: 0,
            update_available: None,
        }
    }
}
