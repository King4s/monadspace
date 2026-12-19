//! Configuration schema, persistence, and `.desktop` app catalog scanning.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchEntry {
    pub cmd: Vec<String>,
    #[serde(default)]
    pub match_name: Option<String>,
    #[serde(rename = "match", default)]
    pub r#match: String,
}

impl LaunchEntry {
    pub fn effective_match(&self) -> String {
        if !self.r#match.trim().is_empty() {
            return self.r#match.clone();
        }
        if let Some(m) = &self.match_name {
            if !m.trim().is_empty() {
                return m.clone();
            }
        }
        self.cmd.first().cloned().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    pub id: u32,
    pub name: String,
    #[serde(default = "default_layout")]
    pub layout: String,
    #[serde(default)]
    pub on_enter: Vec<LaunchEntry>,
    #[serde(default)]
    pub on_leave: Vec<LaunchEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowRule {
    #[serde(rename = "match")]
    pub r#match: String,
    #[serde(default)]
    pub screen: i32,
    #[serde(default = "default_ws")]
    pub ws: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScratchpadConfig {
    #[serde(default = "default_scratchpad_cmd")]
    pub cmd: Vec<String>,
    #[serde(rename = "match", default = "default_scratchpad_match")]
    pub r#match: String,
    #[serde(default = "default_w_pct")]
    pub width_pct: f64,
    #[serde(default = "default_h_pct")]
    pub height_pct: f64,
}

impl Default for ScratchpadConfig {
    fn default() -> Self {
        Self {
            cmd: default_scratchpad_cmd(),
            r#match: default_scratchpad_match(),
            width_pct: default_w_pct(),
            height_pct: default_h_pct(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityConfig {
    #[serde(default)]
    pub on_enter: Vec<LaunchEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_auto")]
    pub desktop_backend: String,
    #[serde(default = "default_num_ws")]
    pub num_workspaces: u32,
    #[serde(default = "default_model")]
    pub workspace_model: String,
    #[serde(default = "default_auto")]
    pub backend: String,
    #[serde(default = "default_auto")]
    pub ui_style: String,
    #[serde(default = "default_bar_mode")]
    pub bar_mode: String,
    #[serde(default = "default_split_value")]
    pub virtual_split_screens: Value,
    #[serde(default = "default_true")]
    pub auto_tile: bool,
    #[serde(default = "default_true")]
    pub hide_from_taskbar: bool,
    #[serde(default = "default_true")]
    pub show_osd: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_ttl")]
    pub pending_route_ttl: u64,
    #[serde(default = "default_top_margin")]
    pub panel_top_margin: i32,
    #[serde(default = "default_bottom_margin")]
    pub panel_bottom_margin: i32,
    #[serde(default = "default_key_prefix")]
    pub key_prefix: String,
    #[serde(default)]
    pub scratchpad: ScratchpadConfig,
    #[serde(default = "default_workspaces")]
    pub workspaces: Vec<WorkspaceConfig>,
    #[serde(default = "default_rules")]
    pub rules: Vec<WindowRule>,
    #[serde(default = "default_profiles")]
    pub profiles: BTreeMap<String, Value>,
    #[serde(default)]
    pub activities: BTreeMap<String, ActivityConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopApp {
    pub name: String,
    pub cmd: Vec<String>,
    #[serde(rename = "match")]
    pub r#match: String,
}

fn default_auto() -> String { "auto".to_string() }
fn default_num_ws() -> u32 { 4 }
fn default_ws() -> u32 { 1 }
fn default_layout() -> String { "tall".to_string() }
fn default_model() -> String { "xmonad_global".to_string() }
fn default_bar_mode() -> String { "hidden".to_string() }
fn default_split_value() -> Value { Value::String("auto".to_string()) }
fn default_true() -> bool { true }
fn default_ttl() -> u64 { 15 }
fn default_top_margin() -> i32 { 6 }
fn default_bottom_margin() -> i32 { 48 }
fn default_key_prefix() -> String { "Meta+Alt".to_string() }
fn default_scratchpad_cmd() -> Vec<String> {
    vec![
        "konsole".into(),
        "--separate".into(),
        "-p".into(),
        "LocalTabTitleFormat=MonadSpaceScratchpad".into(),
    ]
}
fn default_scratchpad_match() -> String { "monadspacescratchpad".to_string() }
fn default_w_pct() -> f64 { 0.62 }
fn default_h_pct() -> f64 { 0.58 }

fn default_workspaces() -> Vec<WorkspaceConfig> {
    vec![
        WorkspaceConfig {
            id: 1,
            name: "Web".into(),
            layout: "monocle".into(),
            on_enter: vec![LaunchEntry { cmd: vec!["chromium".into()], match_name: None, r#match: "chromium".into() }],
            on_leave: vec![],
        },
        WorkspaceConfig {
            id: 2,
            name: "Editor".into(),
            layout: "tall".into(),
            on_enter: vec![LaunchEntry { cmd: vec!["kate".into()], match_name: None, r#match: "kate".into() }],
            on_leave: vec![],
        },
        WorkspaceConfig {
            id: 3,
            name: "Files".into(),
            layout: "tall".into(),
            on_enter: vec![LaunchEntry { cmd: vec!["dolphin".into()], match_name: None, r#match: "dolphin".into() }],
            on_leave: vec![],
        },
        WorkspaceConfig {
            id: 4,
            name: "Terminal".into(),
            layout: "tall".into(),
            on_enter: vec![LaunchEntry { cmd: vec!["konsole".into()], match_name: None, r#match: "konsole".into() }],
            on_leave: vec![],
        },
    ]
}

fn default_rules() -> Vec<WindowRule> {
    vec![
        WindowRule { r#match: "firefox".into(), screen: 0, ws: 1 },
        WindowRule { r#match: "chromium".into(), screen: 0, ws: 1 },
        WindowRule { r#match: "kate".into(), screen: 0, ws: 2 },
        WindowRule { r#match: "kwrite".into(), screen: 0, ws: 2 },
        WindowRule { r#match: "code".into(), screen: 0, ws: 2 },
        WindowRule { r#match: "dolphin".into(), screen: 1, ws: 3 },
        WindowRule { r#match: "konsole".into(), screen: 1, ws: 4 },
        WindowRule { r#match: "thunderbird".into(), screen: 1, ws: 1 },
    ]
}

fn default_profiles() -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    m.insert("Multi-monitor".into(), serde_json::json!({"virtual_split_screens": 0, "auto_tile": true}));
    m.insert("Split-screen (2 virtual)".into(), serde_json::json!({"virtual_split_screens": 2, "auto_tile": true}));
    m.insert("Single screen".into(), serde_json::json!({"virtual_split_screens": 0, "auto_tile": false}));
    m
}

impl Default for Config {
    fn default() -> Self {
        Self {
            desktop_backend: default_auto(),
            num_workspaces: default_num_ws(),
            workspace_model: default_model(),
            backend: default_auto(),
            ui_style: default_auto(),
            bar_mode: default_bar_mode(),
            virtual_split_screens: default_split_value(),
            auto_tile: true,
            hide_from_taskbar: true,
            show_osd: true,
            auto_check_updates: true,
            pending_route_ttl: default_ttl(),
            panel_top_margin: default_top_margin(),
            panel_bottom_margin: default_bottom_margin(),
            key_prefix: default_key_prefix(),
            scratchpad: ScratchpadConfig::default(),
            workspaces: default_workspaces(),
            rules: default_rules(),
            profiles: default_profiles(),
            activities: BTreeMap::new(),
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = env::var("MONADSPACE_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config"));
    base.join("monadspace").join("config.json")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn state_cache_path() -> PathBuf {
    let base = env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"));
    base.join("monadspace-state.json")
}

pub fn load_config() -> Config {
    let path = config_path();
    if !path.exists() {
        let cfg = Config::default();
        let _ = save_config(&cfg);
        return cfg;
    }
    match fs::read_to_string(&path).and_then(|s| {
        serde_json::from_str::<Config>(&s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }) {
        Ok(cfg) => cfg,
        Err(_) => Config::default(),
    }
}

pub fn save_config(cfg: &Config) -> Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(cfg)? + "\n";
    fs::write(path, text)?;
    Ok(())
}

/// Scans standard XDG `.desktop` application directories so the configurator
/// and snapshot recipe builder can offer real installed programs.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn scan_desktop_apps() -> Vec<DesktopApp> {
    let mut dirs_to_scan = vec![PathBuf::from("/usr/share/applications")];
    if let Some(data) = dirs::data_local_dir() {
        dirs_to_scan.push(data.join("applications"));
    }

    let mut seen = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs_to_scan {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else { continue };
            let mut in_main = false;
            let mut name = String::new();
            let mut exec_raw = String::new();
            let mut app_type = String::new();
            let mut no_display = false;

            for line in content.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    in_main = line == "[Desktop Entry]";
                    continue;
                }
                if !in_main || line.starts_with('#') || !line.contains('=') {
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else { continue };
                match k.trim() {
                    "Name" if name.is_empty() => name = v.trim().to_string(),
                    "Exec" if exec_raw.is_empty() => exec_raw = v.trim().to_string(),
                    "Type" => app_type = v.trim().to_string(),
                    "NoDisplay" if v.trim().eq_ignore_ascii_case("true") => no_display = true,
                    _ => {}
                }
            }

            if no_display || app_type != "Application" || name.is_empty() || exec_raw.is_empty() {
                continue;
            }
            let Ok(tokens) = shell_words::split(&exec_raw) else { continue };
            let cmd: Vec<String> = tokens.into_iter().filter(|t| !t.starts_with('%')).collect();
            let Some(first) = cmd.first() else { continue };
            let binary = Path::new(first)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(first)
                .to_string();
            let key = binary.to_lowercase();
            if seen.insert(key) {
                apps.push(DesktopApp { name, cmd, r#match: binary });
            }
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}
