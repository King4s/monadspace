//! Shared live state structs exchanged over D-Bus between daemon, KWin, Plasmoid & GUI.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::WorkspaceConfig;
use crate::updater::UpdateInfo;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScreenState {
    pub idx: i32,
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub virtual_split: bool,
    pub active_ws: u32,
    #[serde(default)]
    pub active_ws_name: String,
    #[serde(default = "default_tall")]
    pub layout: String,
}

fn default_tall() -> String {
    "tall".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WindowState {
    pub id: String,
    #[serde(default)]
    pub resource_class: String,
    #[serde(default)]
    pub resource_name: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub screen: i32,
    #[serde(default = "default_ws_one")]
    pub ws: u32,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub user_minimized: bool,
    #[serde(default)]
    pub skip_taskbar: bool,
    #[serde(default)]
    pub skip_switcher: bool,
    #[serde(default)]
    pub active: bool,
}

fn default_ws_one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateSnapshot {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default = "default_kwin")]
    pub desktop_backend: String,
    #[serde(default = "default_model")]
    pub workspace_model: String,
    #[serde(default = "default_emulated")]
    pub backend_active: String,
    #[serde(default)]
    pub native_67_available: bool,
    #[serde(default = "default_true")]
    pub hide_from_taskbar: bool,
    #[serde(default = "default_bar")]
    pub bar_mode: String,
    #[serde(default)]
    pub scratchpad_running: bool,
    #[serde(default)]
    pub scratchpad_visible: bool,
    #[serde(default = "default_four")]
    pub num_workspaces: u32,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceConfig>,
    #[serde(default)]
    pub layouts: BTreeMap<String, String>,
    #[serde(default)]
    pub screens: Vec<ScreenState>,
    #[serde(default)]
    pub windows: Vec<WindowState>,
    #[serde(default)]
    pub focused_screen: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_available: Option<UpdateInfo>,
}

fn default_version() -> String { env!("CARGO_PKG_VERSION").into() }
fn default_lang() -> String { "en".into() }
fn default_kwin() -> String { "kwin".into() }
fn default_model() -> String { "xmonad_global".into() }
fn default_emulated() -> String { "emulated".into() }
fn default_bar() -> String { "hidden".into() }
fn default_true() -> bool { true }
fn default_four() -> u32 { 4 }

impl Default for StateSnapshot {
    fn default() -> Self {
        Self {
            version: default_version(),
            lang: default_lang(),
            desktop_backend: default_kwin(),
            workspace_model: default_model(),
            backend_active: default_emulated(),
            native_67_available: false,
            hide_from_taskbar: true,
            bar_mode: default_bar(),
            scratchpad_running: false,
            scratchpad_visible: false,
            num_workspaces: 4,
            workspaces: vec![],
            layouts: BTreeMap::new(),
            screens: vec![],
            windows: vec![],
            focused_screen: 0,
            update_available: None,
        }
    }
}
