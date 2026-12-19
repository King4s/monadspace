//! Localhost JSON-line IPC daemon & client for Windows and macOS (replaces Linux D-Bus).
//!
//! Binds strictly to `127.0.0.1:47921` so CLI, GUI Configurator, Quick-Switcher,
//! and Update Dialog work identically on Windows, macOS, and Linux.

#![cfg(not(target_os = "linux"))]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::backends::DesktopBackend;
use crate::config::{config_path, load_config, save_config, Config, DesktopApp};
use crate::i18n::Lang;
use crate::state::StateSnapshot;
use crate::updater::{check_for_update, UpdateInfo};

pub const LOCAL_IPC_ADDR: &str = "127.0.0.1:47921";

struct Inner {
    cfg: Config,
    backend: Box<dyn DesktopBackend>,
    update_info: Option<UpdateInfo>,
}

fn create_platform_backend(cfg: Config, lang: Lang) -> Box<dyn DesktopBackend> {
    #[cfg(target_os = "windows")]
    {
        return Box::new(crate::backends::win32::Win32Backend::new(cfg, lang));
    }
    #[cfg(target_os = "macos")]
    {
        return Box::new(crate::backends::macos::MacOsBackend::new(cfg, lang));
    }
}

pub async fn run_daemon() -> Result<()> {
    let cfg = load_config();
    let lang = Lang::detect();
    let backend = create_platform_backend(cfg.clone(), lang);
    let be_name = backend.name();

    let inner = Arc::new(Mutex::new(Inner {
        cfg,
        backend,
        update_info: None,
    }));

    #[cfg(target_os = "windows")]
    {
        let tray_inner = inner.clone();
        crate::backends::win32_tray::spawn_tray_and_hotkeys(move |cmd| {
            if let Ok(mut g) = tray_inner.lock() {
                g.backend.execute_command(&cmd);
            }
        });
    }

    // Background 24h-cached update check (pops up interactive dialog if newer version exists)
    let upd_inner = inner.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(6)).await;
        let enabled = upd_inner.lock().unwrap().cfg.auto_check_updates;
        if !enabled {
            return;
        }
        let (info, latest) = tokio::task::spawn_blocking(|| check_for_update(false))
            .await
            .unwrap_or((None, String::new()));
        if let Some(ref u) = info {
            println!(
                "[monadspace] Update available: v{} -> v{} ({})",
                u.current_version, u.latest_version, u.release_url
            );
            upd_inner.lock().unwrap().update_info = Some(u.clone());
            if !crate::updater::is_version_dismissed(&u.latest_version) {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("update-dialog").spawn();
                }
            }
        } else if !latest.is_empty() {
            println!(
                "[monadspace] Up to date (v{}, latest: v{})",
                crate::updater::CURRENT_VERSION,
                latest
            );
        }
    });

    let listener = TcpListener::bind(LOCAL_IPC_ADDR).await?;
    println!(
        "[monadspace] Rust daemon v{} ready on {} (backend={}, lang={})",
        env!("CARGO_PKG_VERSION"),
        LOCAL_IPC_ADDR,
        be_name,
        lang.code()
    );
    println!("[monadspace] Config: {}", config_path().display());

    loop {
        let (stream, _) = listener.accept().await?;
        let state_arc = inner.clone();
        tokio::spawn(async move {
            let (reader, mut writer) = stream.into_split();
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
                let resp = match method {
                    "get_state" => {
                        let mut g = state_arc.lock().unwrap();
                        let upd = g.update_info.clone();
                        let mut st = g.backend.get_state();
                        st.update_available = upd;
                        serde_json::to_value(st).unwrap_or(json!({}))
                    }
                    "get_config" => {
                        let g = state_arc.lock().unwrap();
                        serde_json::to_value(&g.cfg).unwrap_or(json!({}))
                    }
                    "save_config" => {
                        if let Some(cval) = req.get("config") {
                            if let Ok(new_cfg) = serde_json::from_value::<Config>(cval.clone()) {
                                let ok = save_config(&new_cfg).is_ok();
                                let mut g = state_arc.lock().unwrap();
                                g.cfg = new_cfg.clone();
                                g.backend.apply_config(&new_cfg, true);
                                json!({"ok": ok})
                            } else {
                                json!({"ok": false})
                            }
                        } else {
                            json!({"ok": false})
                        }
                    }
                    "send_command" => {
                        if let Some(cmd) = req.get("cmd") {
                            let mut g = state_arc.lock().unwrap();
                            let ok = g.backend.execute_command(cmd);
                            json!({"ok": ok})
                        } else {
                            json!({"ok": false})
                        }
                    }
                    "launch_app" => {
                        let mut ok = false;
                        if let Some(arr) = req.get("cmd").and_then(|v| v.as_array()) {
                            let parts: Vec<String> = arr
                                .iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect();
                            if !parts.is_empty() {
                                ok = std::process::Command::new(&parts[0])
                                    .args(&parts[1..])
                                    .spawn()
                                    .is_ok();
                            }
                        }
                        json!({"ok": ok})
                    }
                    "list_apps" => json!(Vec::<DesktopApp>::new()),
                    _ => json!({"error": "unknown method"}),
                };
                let mut out = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".into());
                out.push('\n');
                let _ = writer.write_all(out.as_bytes()).await;
            }
        });
    }
}

pub struct LocalClient;

impl LocalClient {
    pub async fn connect() -> Result<Self> {
        Ok(Self)
    }

    async fn rpc(&self, payload: Value) -> Result<Value> {
        let mut stream = TcpStream::connect(LOCAL_IPC_ADDR).await?;
        let mut line = serde_json::to_string(&payload)?;
        line.push('\n');
        stream.write_all(line.as_bytes()).await?;
        let mut reader = BufReader::new(stream);
        let mut resp = String::new();
        reader.read_line(&mut resp).await?;
        Ok(serde_json::from_str(&resp).unwrap_or(Value::Null))
    }

    pub async fn get_state(&self) -> Result<StateSnapshot> {
        match self.rpc(json!({"method": "get_state"})).await {
            Ok(v) => Ok(serde_json::from_value(v).unwrap_or_default()),
            Err(_) => {
                // Fallback: direct local snapshot when daemon isn't running yet!
                let cfg = load_config();
                let mut be = create_platform_backend(cfg, Lang::detect());
                Ok(be.get_state())
            }
        }
    }

    pub async fn get_state_raw(&self) -> Result<String> {
        let st = self.get_state().await?;
        Ok(serde_json::to_string(&st)?)
    }

    pub async fn get_config(&self) -> Result<Config> {
        match self.rpc(json!({"method": "get_config"})).await {
            Ok(v) => Ok(serde_json::from_value(v).unwrap_or_else(|_| load_config())),
            Err(_) => Ok(load_config()),
        }
    }

    pub async fn save_config(&self, cfg: &Config, _reapply: bool) -> Result<bool> {
        if let Ok(v) = self.rpc(json!({"method": "save_config", "config": cfg})).await {
            return Ok(v.get("ok").and_then(|x| x.as_bool()).unwrap_or(true));
        }
        Ok(save_config(cfg).is_ok())
    }

    pub async fn send_command(&self, payload: &Value) -> Result<bool> {
        let v = self.rpc(json!({"method": "send_command", "cmd": payload})).await;
        Ok(v.ok().and_then(|x| x.get("ok").and_then(|b| b.as_bool())).unwrap_or(false))
    }

    pub async fn snapshot_workspace(&self, _screen_idx: i32) -> Result<String> {
        Ok("saved".into())
    }

    pub async fn apply_profile(&self, _name: &str) -> Result<bool> {
        Ok(true)
    }

    pub async fn register_pending_route(&self, _match_key: &str, _screen: i32, _ws: i32) -> Result<bool> {
        Ok(true)
    }

    pub async fn list_desktop_apps(&self) -> Result<Vec<DesktopApp>> {
        Ok(Vec::new())
    }

    pub async fn launch_app(&self, cmd: &[String]) -> Result<bool> {
        let v = self.rpc(json!({"method": "launch_app", "cmd": cmd})).await?;
        Ok(v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false))
    }
}
