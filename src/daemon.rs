#![cfg(target_os = "linux")]

//! Pure-Rust Session D-Bus daemon (`io.monadspace.Daemon` at `/Manager`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use futures_util::StreamExt;
use serde_json::{json, Value};
use zbus::object_server::SignalEmitter;
use zbus::{interface, Connection, Proxy};

use crate::backends::ewmh_x11::EwmhX11Backend;
use crate::backends::tiling_ipc::TilingIpcBackend;
use crate::backends::DesktopBackend;
use crate::config::{
    config_path, load_config, save_config, scan_desktop_apps, state_cache_path, Config, LaunchEntry,
    WindowRule, WorkspaceConfig,
};
use crate::i18n::{strings_map, Lang};
use crate::state::StateSnapshot;
use crate::updater::{check_for_update, UpdateInfo};

pub const SERVICE_NAME: &str = "io.monadspace.Daemon";
pub const OBJECT_PATH: &str = "/Manager";
pub const INTERFACE_NAME: &str = "io.monadspace.Manager";

#[derive(Debug, Clone)]
struct PendingRoute {
    match_key: String,
    screen: i32,
    ws: u32,
    expires: Instant,
}

struct Inner {
    lang: Lang,
    cfg: Config,
    state: StateSnapshot,
    #[allow(dead_code)]
    desktop_backend_name: String,
    alt_backend: Option<Box<dyn DesktopBackend>>,
    cmd_queue: VecDeque<Value>,
    recent_launches: HashMap<String, Instant>,
    pending_routes: Vec<PendingRoute>,
    scratchpad_pid: i32,
    update_info: Option<UpdateInfo>,
}

#[derive(Clone)]
struct XmonadManager {
    conn: Connection,
    inner: Arc<Mutex<Inner>>,
}

fn is_process_running(needle: &str, windows: &[crate::state::WindowState]) -> bool {
    let n = needle.trim().to_lowercase();
    if n.is_empty() {
        return false;
    }
    for w in windows {
        if w.resource_class.to_lowercase().contains(&n) || w.resource_name.to_lowercase().contains(&n) {
            return true;
        }
    }
    Command::new("pgrep")
        .args(["-x", "-i", &n])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn command_exists(bin: &str) -> bool {
    if Path::new(bin).exists() {
        return true;
    }
    Command::new("sh")
        .args(["-c", &format!("command -v {} >/dev/null 2>&1", bin)])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn spawn_detached(cmd: &[String]) -> Option<u32> {
    let (exe, args) = cmd.split_first()?;
    if !command_exists(exe) {
        return None;
    }
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
        .map(|c| c.id())
}

impl XmonadManager {
    async fn ping_kwin(&self) -> bool {
        let Ok(proxy) = Proxy::new(
            &self.conn,
            "org.kde.kglobalaccel",
            "/component/kwin",
            "org.kde.kglobalaccel.Component",
        )
        .await
        else {
            return false;
        };
        proxy.call::<_, _, ()>("invokeShortcut", &("MonadSpaceProcessCommand",)).await.is_ok()
    }

    fn write_state_cache(json_str: &str) {
        let path = state_cache_path();
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, json_str).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }

    fn spawn_app_if_needed(
        guard: &mut Inner,
        cmd: &[String],
        match_key: &str,
        reason: &str,
        route: Option<(i32, u32)>,
    ) {
        if cmd.is_empty() {
            return;
        }
        let key = if match_key.trim().is_empty() {
            cmd[0].to_lowercase()
        } else {
            match_key.trim().to_lowercase()
        };
        let now = Instant::now();
        if let Some(prev) = guard.recent_launches.get(&key) {
            if now.duration_since(*prev) < Duration::from_secs(4) {
                return;
            }
        }
        if is_process_running(&key, &guard.state.windows) {
            println!("[kde-xmonad] [{reason}] already running: {key}");
            return;
        }
        if let Some((scr, ws)) = route {
            let ttl = Duration::from_secs(guard.cfg.pending_route_ttl.max(3));
            guard.pending_routes.retain(|r| r.expires > now && r.match_key != key);
            guard.pending_routes.push(PendingRoute {
                match_key: key.clone(),
                screen: scr,
                ws,
                expires: now + ttl,
            });
            println!("[kde-xmonad] pending route ({}s): {key} -> S{scr} WS{ws}", ttl.as_secs());
        }
        if spawn_detached(cmd).is_some() {
            guard.recent_launches.insert(key, now);
            println!("[kde-xmonad] [{reason}] auto-launched: {}", cmd.join(" "));
        }
    }
}

#[interface(name = "io.monadspace.Manager")]
impl XmonadManager {
    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, state_json: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn config_changed(emitter: &SignalEmitter<'_>, config_json: &str) -> zbus::Result<()>;

    async fn get_config(&self) -> String {
        let cfg = load_config();
        let mut g = self.inner.lock().unwrap();
        g.cfg = cfg.clone();
        serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into())
    }

    async fn get_strings(&self) -> String {
        let lang = self.inner.lock().unwrap().lang;
        serde_json::to_string(&strings_map(lang)).unwrap_or_else(|_| "{}".into())
    }

    async fn save_config(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        config_json: String,
        reapply: bool,
    ) -> bool {
        let Ok(parsed) = serde_json::from_str::<Config>(&config_json) else {
            return false;
        };
        if save_config(&parsed).is_err() {
            return false;
        }
        let (use_alt, alt_state_json) = {
            let mut g = self.inner.lock().unwrap();
            g.cfg = parsed.clone();
            if let Some(be) = g.alt_backend.as_mut() {
                be.apply_config(&parsed, reapply);
                let st = be.get_state();
                g.state = st.clone();
                (true, serde_json::to_string(&st).ok())
            } else {
                g.cmd_queue.push_back(json!({"action": "reload_config", "reapply": reapply}));
                (false, None)
            }
        };
        let _ = Self::config_changed(&emitter, &config_json).await;
        if use_alt {
            if let Some(sj) = alt_state_json {
                Self::write_state_cache(&sj);
                let _ = Self::state_changed(&emitter, &sj).await;
            }
        } else {
            self.ping_kwin().await;
        }
        true
    }

    async fn pop_command(&self) -> String {
        let mut g = self.inner.lock().unwrap();
        g.cmd_queue
            .pop_front()
            .and_then(|v| serde_json::to_string(&v).ok())
            .unwrap_or_default()
    }

    async fn pop_commands(&self) -> String {
        let mut g = self.inner.lock().unwrap();
        let batch: Vec<Value> = g.cmd_queue.drain(..).collect();
        serde_json::to_string(&batch).unwrap_or_else(|_| "[]".into())
    }

    async fn send_command(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        cmd_json: String,
    ) -> bool {
        let Ok(cmd) = serde_json::from_str::<Value>(&cmd_json) else {
            return false;
        };
        if !cmd.is_object() {
            return false;
        }
        let alt_res = {
            let mut g = self.inner.lock().unwrap();
            if let Some(be) = g.alt_backend.as_mut() {
                let ok = be.execute_command(&cmd);
                let st = be.get_state();
                g.state = st.clone();
                Some((ok, serde_json::to_string(&st).ok()))
            } else {
                g.cmd_queue.push_back(cmd);
                None
            }
        };
        if let Some((ok, sj)) = alt_res {
            if let Some(s) = sj {
                Self::write_state_cache(&s);
                let _ = Self::state_changed(&emitter, &s).await;
            }
            return ok;
        }
        self.ping_kwin().await
    }

    async fn on_workspace_entered(
        &self,
        screen_idx: i32,
        _screen_key: String,
        screen_label: String,
        ws_num: i32,
        ws_name: String,
    ) {
        let mut g = self.inner.lock().unwrap();
        println!("[kde-xmonad] {screen_label} -> [{ws_num}] {ws_name}");
        let entries: Vec<LaunchEntry> = g
            .cfg
            .workspaces
            .iter()
            .find(|w| w.id == ws_num as u32)
            .map(|w| w.on_enter.clone())
            .unwrap_or_default();
        for app in entries {
            let m = app.effective_match();
            Self::spawn_app_if_needed(
                &mut g,
                &app.cmd,
                &m,
                &format!("WS {ws_num}:{ws_name}"),
                Some((screen_idx, ws_num as u32)),
            );
        }
    }

    async fn on_workspace_left(&self, _screen_idx: i32, old_ws_num: i32, _old_ws_name: String) {
        let entries: Vec<LaunchEntry> = {
            let g = self.inner.lock().unwrap();
            g.cfg
                .workspaces
                .iter()
                .find(|w| w.id == old_ws_num as u32)
                .map(|w| w.on_leave.clone())
                .unwrap_or_default()
        };
        for app in entries {
            let _ = spawn_detached(&app.cmd);
        }
    }

    async fn claim_pending_route(&self, resource_class: String, resource_name: String) -> String {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        g.pending_routes.retain(|r| r.expires > now);
        let cls = resource_class.to_lowercase();
        let name = resource_name.to_lowercase();
        if let Some(pos) = g
            .pending_routes
            .iter()
            .position(|r| cls.contains(&r.match_key) || name.contains(&r.match_key))
        {
            let rt = g.pending_routes.remove(pos);
            println!(
                "[kde-xmonad] claimed pending route: {} -> S{} WS{}",
                if !cls.is_empty() { &cls } else { &name },
                rt.screen,
                rt.ws
            );
            return json!({"screen": rt.screen, "ws": rt.ws}).to_string();
        }
        String::new()
    }

    async fn register_pending_route(&self, match_key: String, screen_idx: i32, ws_num: i32) -> bool {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        let ttl = Duration::from_secs(g.cfg.pending_route_ttl.max(3));
        let key = match_key.trim().to_lowercase();
        if key.is_empty() {
            return false;
        }
        g.pending_routes.retain(|r| r.expires > now && r.match_key != key);
        g.pending_routes.push(PendingRoute {
            match_key: key,
            screen: screen_idx,
            ws: ws_num as u32,
            expires: now + ttl,
        });
        true
    }

    async fn ensure_scratchpad(&self) -> i32 {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        if let Some(prev) = g.recent_launches.get("__scratchpad__") {
            if now.duration_since(*prev) < Duration::from_secs(3) && g.scratchpad_pid > 0 {
                return g.scratchpad_pid;
            }
        }
        let cmd = g.cfg.scratchpad.cmd.clone();
        if let Some(pid) = spawn_detached(&cmd) {
            g.recent_launches.insert("__scratchpad__".into(), now);
            g.scratchpad_pid = pid as i32;
            println!("[kde-xmonad] spawned scratchpad pid={pid}: {}", cmd.join(" "));
            return g.scratchpad_pid;
        }
        0
    }

    async fn open_quick_switcher(&self) -> bool {
        if let Ok(exe) = env::current_exe() {
            let _ = Command::new(exe)
                .arg("jump")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            return true;
        }
        false
    }

    async fn snapshot_workspace(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        screen_idx: i32,
    ) -> String {
        let (state, mut cfg) = {
            let mut g = self.inner.lock().unwrap();
            let st = if let Some(be) = g.alt_backend.as_mut() {
                be.get_state()
            } else {
                g.state.clone()
            };
            (st, load_config())
        };
        let Some(scr) = state
            .screens
            .iter()
            .find(|s| s.idx == screen_idx)
            .or_else(|| state.screens.first())
        else {
            return json!({"ok": false, "error": "No screens reported"}).to_string();
        };

        let s_idx = scr.idx;
        let ws_num = scr.active_ws;
        let vis_wins: Vec<_> = state
            .windows
            .iter()
            .filter(|w| w.screen == s_idx && w.ws == ws_num && !w.minimized)
            .collect();
        if vis_wins.is_empty() {
            return json!({"ok": false, "error": format!("No visible windows on Screen {s_idx} WS {ws_num}")})
                .to_string();
        }

        let catalog = scan_desktop_apps();
        if !cfg.workspaces.iter().any(|w| w.id == ws_num) {
            cfg.workspaces.push(WorkspaceConfig {
                id: ws_num,
                name: format!("Workspace {ws_num}"),
                layout: scr.layout.clone(),
                on_enter: vec![],
                on_leave: vec![],
            });
        }
        let existing_rules: HashSet<(String, u32)> =
            cfg.rules.iter().map(|r| (r.r#match.to_lowercase(), r.ws)).collect();
        let mut added_rules = existing_rules;
        let mut captured = Vec::new();

        for w in vis_wins {
            let short = if !w.resource_name.trim().is_empty() {
                w.resource_name.trim().to_string()
            } else {
                w.resource_class.split('.').last().unwrap_or("").trim().to_string()
            };
            if short.is_empty() {
                continue;
            }
            let key = short.to_lowercase();
            let cmd = catalog
                .iter()
                .find(|a| a.r#match.eq_ignore_ascii_case(&key) || a.r#match.to_lowercase().contains(&key))
                .map(|a| a.cmd.clone())
                .unwrap_or_else(|| vec![short.clone()]);

            if added_rules.insert((key.clone(), ws_num)) {
                cfg.rules.push(WindowRule {
                    r#match: key.clone(),
                    screen: s_idx,
                    ws: ws_num,
                });
            }
            if let Some(ws_cfg) = cfg.workspaces.iter_mut().find(|x| x.id == ws_num) {
                ws_cfg.layout = scr.layout.clone();
                if !ws_cfg.on_enter.iter().any(|e| e.effective_match().eq_ignore_ascii_case(&key)) {
                    ws_cfg.on_enter.push(LaunchEntry {
                        cmd: cmd.clone(),
                        match_name: None,
                        r#match: key.clone(),
                    });
                }
            }
            captured.push(json!({"match": key, "cmd": cmd}));
        }

        let _ = save_config(&cfg);
        if let Ok(cfg_json) = serde_json::to_string(&cfg) {
            let _ = Self::config_changed(&emitter, &cfg_json).await;
        }
        {
            let mut g = self.inner.lock().unwrap();
            g.cfg = cfg;
            if g.alt_backend.is_none() {
                g.cmd_queue.push_back(json!({"action": "reload_config", "reapply": false}));
            }
        }
        self.ping_kwin().await;
        json!({"ok": true, "screen": s_idx, "ws": ws_num, "layout": scr.layout, "captured": captured})
            .to_string()
    }

    async fn apply_profile(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        profile_name: String,
    ) -> bool {
        let mut cfg_val = match serde_json::to_value(load_config()) {
            Ok(v) => v,
            Err(_) => return false,
        };
        let Some(prof) = cfg_val
            .get("profiles")
            .and_then(|p| p.get(&profile_name))
            .and_then(|p| p.as_object())
            .cloned()
        else {
            return false;
        };
        if let Some(root) = cfg_val.as_object_mut() {
            for (k, v) in prof {
                root.insert(k, v);
            }
        }
        let Ok(json_str) = serde_json::to_string(&cfg_val) else {
            return false;
        };
        self.save_config(emitter, json_str, true).await
    }

    async fn report_state(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        state_json: String,
    ) {
        if let Ok(mut parsed) = serde_json::from_str::<StateSnapshot>(&state_json) {
            let enriched = {
                let mut g = self.inner.lock().unwrap();
                parsed.lang = g.lang.code().to_string();
                parsed.update_available = g.update_info.clone();
                g.state = parsed.clone();
                serde_json::to_string(&parsed).unwrap_or(state_json)
            };
            Self::write_state_cache(&enriched);
            let _ = Self::state_changed(&emitter, &enriched).await;
        }
    }

    async fn get_state(&self) -> String {
        let mut g = self.inner.lock().unwrap();
        let upd = g.update_info.clone();
        if let Some(be) = g.alt_backend.as_mut() {
            let mut st = be.get_state();
            st.update_available = upd;
            g.state = st;
        } else {
            g.state.update_available = upd;
        }
        serde_json::to_string(&g.state).unwrap_or_else(|_| "{}".into())
    }

    async fn check_update(&self, force: bool) -> String {
        let (info, latest) = tokio::task::spawn_blocking(move || check_for_update(force))
            .await
            .unwrap_or((None, String::new()));
        {
            let mut g = self.inner.lock().unwrap();
            g.update_info = info.clone();
            g.state.update_available = info.clone();
        }
        json!({
            "current": crate::updater::CURRENT_VERSION,
            "latest": latest,
            "update_available": info
        })
        .to_string()
    }

    async fn launch_app(&self, cmd_json: String) -> bool {
        let cmd: Vec<String> = if let Ok(v) = serde_json::from_str::<Vec<String>>(&cmd_json) {
            v
        } else if let Ok(s) = serde_json::from_str::<String>(&cmd_json) {
            shell_words::split(&s).unwrap_or_default()
        } else {
            vec![]
        };
        spawn_detached(&cmd).is_some()
    }

    async fn list_desktop_apps(&self) -> String {
        serde_json::to_string(&scan_desktop_apps()).unwrap_or_else(|_| "[]".into())
    }
}

async fn detect_desktop_backend(conn: &Connection, requested: &str) -> String {
    let env_req = env::var("MONADSPACE_DESKTOP_BACKEND").unwrap_or_default();
    let req = if !env_req.trim().is_empty() {
        env_req.trim().to_lowercase()
    } else {
        requested.trim().to_lowercase()
    };
    if matches!(req.as_str(), "kwin" | "ewmh_x11" | "tiling_ipc") {
        return req;
    }
    if let Ok(dbus_proxy) = zbus::fdo::DBusProxy::new(conn).await {
        if let Ok(name) = "org.kde.KWin".try_into() {
            if dbus_proxy.name_has_owner(name).await.unwrap_or(false) {
                return "kwin".into();
            }
        }
    }
    if TilingIpcBackend::is_available() {
        return "tiling_ipc".into();
    }
    if EwmhX11Backend::is_available() {
        return "ewmh_x11".into();
    }
    "kwin".into()
}

pub async fn run_daemon() -> Result<()> {
    let conn = Connection::session().await?;
    let lang = Lang::detect();
    let cfg = load_config();
    let backend_name = detect_desktop_backend(&conn, &cfg.desktop_backend).await;

    let alt_backend: Option<Box<dyn DesktopBackend>> = match backend_name.as_str() {
        "ewmh_x11" => Some(Box::new(EwmhX11Backend::new(cfg.clone(), lang))),
        "tiling_ipc" => Some(Box::new(TilingIpcBackend::new(cfg.clone(), lang))),
        _ => None,
    };

    let mut initial_state = StateSnapshot::default();
    initial_state.lang = lang.code().into();
    initial_state.desktop_backend = backend_name.clone();
    initial_state.workspace_model = cfg.workspace_model.clone();
    initial_state.num_workspaces = cfg.num_workspaces;
    initial_state.workspaces = cfg.workspaces.clone();
    initial_state.bar_mode = cfg.bar_mode.clone();

    let manager = XmonadManager {
        conn: conn.clone(),
        inner: Arc::new(Mutex::new(Inner {
            lang,
            cfg,
            state: initial_state,
            desktop_backend_name: backend_name.clone(),
            alt_backend,
            cmd_queue: VecDeque::new(),
            recent_launches: HashMap::new(),
            pending_routes: Vec::new(),
            scratchpad_pid: 0,
            update_info: None,
        })),
    };

    conn.object_server().at(OBJECT_PATH, manager.clone()).await?;
    conn.request_name(SERVICE_NAME).await?;

    println!(
        "[monadspace] Rust D-Bus daemon v{} ready: {SERVICE_NAME} {OBJECT_PATH} (backend={backend_name}, lang={})",
        env!("CARGO_PKG_VERSION"),
        lang.code()
    );
    println!("[monadspace] Config: {}", config_path().display());

    // Automatic background update check (24h cached, non-blocking, respects auto_check_updates)
    let upd_inner = manager.inner.clone();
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
            {
                let mut g = upd_inner.lock().unwrap();
                g.update_info = Some(u.clone());
                g.state.update_available = Some(u.clone());
            }
            // Show interactive update popup with changelog unless user skipped this version
            let has_gui = env::var("DISPLAY").map(|s| !s.is_empty()).unwrap_or(false)
                || env::var("WAYLAND_DISPLAY").map(|s| !s.is_empty()).unwrap_or(false);
            if has_gui && !crate::updater::is_version_dismissed(&u.latest_version) {
                if let Ok(exe) = env::current_exe() {
                    let _ = Command::new(exe)
                        .arg("update-dialog")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
            }
        } else if !latest.is_empty() {
            println!(
                "[monadspace] Up to date (v{}, latest on GitHub: v{})",
                crate::updater::CURRENT_VERSION,
                latest
            );
        }
    });

    // Listen to KDE ActivityManager CurrentActivityChanged signals for Activity auto-launch
    let act_conn = conn.clone();
    let act_inner = manager.inner.clone();
    tokio::spawn(async move {
        let Ok(proxy) = Proxy::new(
            &act_conn,
            "org.kde.ActivityManager",
            "/ActivityManager/Activities",
            "org.kde.ActivityManager.Activities",
        )
        .await
        else {
            return;
        };
        let Ok(mut stream) = proxy.receive_signal("CurrentActivityChanged").await else {
            return;
        };
        println!("[monadspace] Subscribed to KDE ActivityManager CurrentActivityChanged");
        while let Some(msg) = stream.next().await {
            let Ok(act_id) = msg.body().deserialize::<String>() else {
                continue;
            };
            let act_name: String = proxy
                .call("ActivityName", &(&act_id,))
                .await
                .unwrap_or_else(|_| act_id.clone());
            let mut g = act_inner.lock().unwrap();
            let entries: Vec<LaunchEntry> = g
                .cfg
                .activities
                .get(&act_name)
                .map(|a| a.on_enter.clone())
                .unwrap_or_default();
            for app in entries {
                let m = app.effective_match();
                XmonadManager::spawn_app_if_needed(
                    &mut g,
                    &app.cmd,
                    &m,
                    &format!("Activity:{act_name}"),
                    None,
                );
            }
        }
    });

    // Initial sync with KWin or alt backend after 400ms
    let init_mgr = manager.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let is_alt = {
            let mut g = init_mgr.inner.lock().unwrap();
            if let Some(be) = g.alt_backend.as_mut() {
                be.execute_command(&json!({"action": "sync_state"}));
                let st = be.get_state();
                g.state = st.clone();
                if let Ok(sj) = serde_json::to_string(&st) {
                    XmonadManager::write_state_cache(&sj);
                }
                true
            } else {
                g.cmd_queue.push_back(json!({"action": "reload_config", "reapply": true}));
                false
            }
        };
        if !is_alt {
            init_mgr.ping_kwin().await;
        }
    });

    // Keep daemon alive forever
    std::future::pending::<()>().await;
    Ok(())
}
