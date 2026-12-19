//! Multi-desktop & cross-OS backend trait and implementations.

#[cfg(target_os = "linux")]
pub mod ewmh_x11;
#[cfg(target_os = "linux")]
pub mod tiling_ipc;
#[cfg(target_os = "windows")]
pub mod win32;
#[cfg(target_os = "windows")]
pub mod win32_tray;
#[cfg(target_os = "macos")]
pub mod macos;

use serde_json::Value;

use crate::config::Config;
use crate::i18n::Lang;
use crate::state::StateSnapshot;

#[allow(dead_code)]
pub trait DesktopBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn apply_config(&mut self, cfg: &Config, reapply: bool);
    fn execute_command(&mut self, cmd: &Value) -> bool;
    fn get_state(&mut self) -> StateSnapshot;
    fn set_lang(&mut self, _lang: Lang) {}
}
