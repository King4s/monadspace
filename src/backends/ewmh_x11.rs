//! Generic EWMH/X11 backend in Rust for XFCE, Cinnamon, MATE, LXQt, Budgie, GNOME X11, etc.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::process::Command;

use serde_json::Value;

use crate::backends::DesktopBackend;
use crate::config::Config;
use crate::i18n::{tr, Lang};
use crate::state::{ScreenState, StateSnapshot, WindowState};

const EXCLUDED: &[&str] = &[
    "monadspace",
    "plasmashell",
    "xfce4-panel",
    "xfdesktop",
    "plank",
    "polybar",
    "mate-panel",
    "lxqt-panel",
    "dock",
    "krunner",
];

#[derive(Debug, Clone)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Debug, Clone)]
struct LogicalScreen {
    idx: i32,
    key: String,
    label: String,
    virtual_split: bool,
    work_area: Rect,
}

#[derive(Debug, Clone)]
struct X11Win {
    id: String,
    dec_id: String,
    resource_class: String,
    resource_name: String,
    caption: String,
    minimized: bool,
    skip_taskbar: bool,
    active: bool,
}

fn which_exists(bin: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {} >/dev/null 2>&1", bin)])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_out(bin: &str, args: &[&str]) -> String {
    Command::new(bin)
        .args(args)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

pub struct EwmhX11Backend {
    cfg: Config,
    lang: Lang,
    active_ws: HashMap<i32, u32>,
    window_tags: HashMap<String, (i32, u32)>,
    layouts: HashMap<u32, String>,
    bar_mode: String,
    has_wmctrl: bool,
}

impl EwmhX11Backend {
    pub fn is_available() -> bool {
        env::var("DISPLAY").map(|s| !s.is_empty()).unwrap_or(false)
            && which_exists("xrandr")
            && which_exists("xdotool")
            && which_exists("xprop")
    }

    pub fn new(cfg: Config, lang: Lang) -> Self {
        let mut active_ws = HashMap::new();
        active_ws.insert(0, 1);
        active_ws.insert(1, 2);
        Self {
            bar_mode: cfg.bar_mode.clone(),
            cfg,
            lang,
            active_ws,
            window_tags: HashMap::new(),
            layouts: HashMap::new(),
            has_wmctrl: which_exists("wmctrl"),
        }
    }

    fn max_ws(&self) -> u32 {
        self.cfg.num_workspaces.clamp(1, 9)
    }

    fn is_global(&self) -> bool {
        self.cfg.workspace_model == "xmonad_global"
    }

    fn ws_name(&self, ws: u32) -> String {
        self.cfg
            .workspaces
            .iter()
            .find(|w| w.id == ws)
            .map(|w| w.name.clone())
            .unwrap_or_else(|| format!("{} {}", tr(self.lang, "workspace"), ws))
    }

    fn ws_layout(&self, ws: u32) -> String {
        if let Some(l) = self.layouts.get(&ws) {
            return l.clone();
        }
        if let Some(w) = self.cfg.workspaces.iter().find(|w| w.id == ws) {
            if !w.layout.is_empty() {
                return w.layout.clone();
            }
        }
        if self.cfg.auto_tile {
            "tall".into()
        } else {
            "floating".into()
        }
    }

    fn physical_screens(&self) -> Vec<(String, Rect)> {
        let out = run_out("xrandr", &["--query"]);
        let mut screens = Vec::new();
        for line in out.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[1] == "connected" {
                let geom_tok = parts.iter().find(|p| p.contains('x') && p.contains('+'));
                if let Some(tok) = geom_tok {
                    if let Some((wh, xy)) = tok.split_once('+') {
                        let wh_parts: Vec<&str> = wh.split('x').collect();
                        let xy_parts: Vec<&str> = xy.split('+').collect();
                        if wh_parts.len() == 2 && xy_parts.len() == 2 {
                            if let (Ok(w), Ok(h), Ok(x), Ok(y)) = (
                                wh_parts[0].parse::<i32>(),
                                wh_parts[1].parse::<i32>(),
                                xy_parts[0].parse::<i32>(),
                                xy_parts[1].parse::<i32>(),
                            ) {
                                screens.push((parts[0].to_string(), Rect { x, y, w, h }));
                            }
                        }
                    }
                }
            }
        }
        if screens.is_empty() {
            screens.push(("X11-0".into(), Rect { x: 0, y: 0, w: 1920, h: 1080 }));
        }
        screens
    }

    fn logical_screens(&self) -> Vec<LogicalScreen> {
        let phys = self.physical_screens();
        let top_m = if self.bar_mode == "full" {
            self.cfg.panel_top_margin.max(6)
        } else {
            6
        };
        let bot_m = self.cfg.panel_bottom_margin.max(0);
        let want_split = phys.len() == 1
            && match &self.cfg.virtual_split_screens {
                Value::Number(n) => n.as_i64() == Some(2),
                Value::Bool(b) => *b,
                Value::String(s) if s == "auto" => phys[0].1.w >= 1280,
                _ => false,
            };

        let s_word = tr(self.lang, "screen");
        if want_split {
            let (name, g) = &phys[0];
            let half = g.w / 2;
            let usable_y = g.y + top_m;
            let usable_h = (g.h - top_m - bot_m).max(250);
            return vec![
                LogicalScreen {
                    idx: 0,
                    key: format!("{name}:L"),
                    label: format!("{s_word} 1 ({})", tr(self.lang, "left")),
                    virtual_split: true,
                    work_area: Rect { x: g.x + 8, y: usable_y + 4, w: half - 14, h: usable_h - 8 },
                },
                LogicalScreen {
                    idx: 1,
                    key: format!("{name}:R"),
                    label: format!("{s_word} 2 ({})", tr(self.lang, "right")),
                    virtual_split: true,
                    work_area: Rect {
                        x: g.x + half + 6,
                        y: usable_y + 4,
                        w: g.w - half - 14,
                        h: usable_h - 8,
                    },
                },
            ];
        }

        phys.into_iter()
            .enumerate()
            .map(|(i, (name, g))| LogicalScreen {
                idx: i as i32,
                key: name.clone(),
                label: format!("{s_word} {} ({name})", i + 1),
                virtual_split: false,
                work_area: Rect {
                    x: g.x + 8,
                    y: g.y + top_m + 4,
                    w: g.w - 16,
                    h: (g.h - top_m - bot_m - 8).max(250),
                },
            })
            .collect()
    }

    fn list_windows(&self) -> Vec<X11Win> {
        let raw = run_out("xprop", &["-root", "_NET_CLIENT_LIST"]);
        let mut wids: Vec<String> = raw
            .split(|c: char| !c.is_ascii_hexdigit() && c != 'x' && c != 'X')
            .filter(|t| t.starts_with("0x") || t.starts_with("0X"))
            .map(str::to_string)
            .collect();

        if wids.is_empty() {
            let fallback = run_out("xdotool", &["search", "--onlyvisible", "--name", "."]);
            for tok in fallback.split_whitespace() {
                if let Ok(num) = tok.parse::<u64>() {
                    wids.push(format!("0x{:x}", num));
                }
            }
        }

        let active_dec = run_out("xdotool", &["getactivewindow"]).trim().to_string();
        let active_hex = active_dec
            .parse::<u64>()
            .map(|n| format!("0x{:x}", n))
            .unwrap_or_default();

        let mut seen = HashSet::new();
        let mut result = Vec::new();
        for wid in wids {
            let Ok(num) = u64::from_str_radix(wid.trim_start_matches("0x").trim_start_matches("0X"), 16) else {
                continue;
            };
            let norm = format!("0x{:x}", num);
            if !seen.insert(norm.clone()) {
                continue;
            }
            let props = run_out(
                "xprop",
                &[
                    "-id",
                    &norm,
                    "WM_CLASS",
                    "_NET_WM_NAME",
                    "WM_NAME",
                    "_NET_WM_STATE",
                    "_NET_WM_WINDOW_TYPE",
                ],
            );
            if props.is_empty()
                || props.contains("_NET_WM_WINDOW_TYPE_DOCK")
                || props.contains("_NET_WM_WINDOW_TYPE_DESKTOP")
            {
                continue;
            }

            let mut rname = String::new();
            let mut rcls = String::new();
            let mut title = String::new();
            for line in props.lines() {
                if line.starts_with("WM_CLASS") {
                    let quoted: Vec<&str> = line.split('"').collect();
                    if quoted.len() >= 4 {
                        rname = quoted[1].to_string();
                        rcls = quoted[3].to_string();
                    }
                } else if line.starts_with("_NET_WM_NAME") || (title.is_empty() && line.starts_with("WM_NAME")) {
                    let quoted: Vec<&str> = line.split('"').collect();
                    if quoted.len() >= 2 {
                        title = quoted[1].to_string();
                    }
                }
            }
            if rcls.is_empty() {
                rcls = rname.clone();
            }
            if EXCLUDED.contains(&rcls.to_lowercase().as_str())
                || EXCLUDED.contains(&rname.to_lowercase().as_str())
            {
                continue;
            }
            if title.is_empty() {
                title = rcls.clone();
            }
            let minimized = props.contains("_NET_WM_STATE_HIDDEN");
            let skip_taskbar = props.contains("_NET_WM_STATE_SKIP_TASKBAR");
            result.push(X11Win {
                id: norm.clone(),
                dec_id: num.to_string(),
                resource_class: rcls,
                resource_name: rname,
                caption: title,
                minimized,
                skip_taskbar,
                active: norm == active_hex,
            });
        }
        result
    }

    fn set_visibility(&self, dec_id: &str, visible: bool) {
        if visible {
            let _ = run_out("xdotool", &["windowmap", dec_id]);
            if self.has_wmctrl {
                let _ = run_out("wmctrl", &["-i", "-r", dec_id, "-b", "remove,hidden,skip_taskbar,skip_pager"]);
            }
        } else {
            if self.has_wmctrl && self.cfg.hide_from_taskbar {
                let _ = run_out("wmctrl", &["-i", "-r", dec_id, "-b", "add,skip_taskbar,skip_pager"]);
            }
            let _ = run_out("xdotool", &["windowminimize", dec_id]);
        }
    }

    fn set_geom(&self, dec_id: &str, r: &Rect) {
        let _ = run_out(
            "xdotool",
            &[
                "windowmove",
                dec_id,
                &r.x.to_string(),
                &r.y.to_string(),
                "windowsize",
                dec_id,
                &r.w.max(200).to_string(),
                &r.h.max(150).to_string(),
            ],
        );
    }

    fn tile_screen(&self, s_idx: i32, wins: &[X11Win], screens: &[LogicalScreen]) {
        let Some(scr) = screens.get(s_idx as usize) else { return };
        let ws = *self.active_ws.get(&s_idx).unwrap_or(&1);
        let lay = self.ws_layout(ws);
        if lay == "floating" {
            return;
        }
        let vis: Vec<&X11Win> = wins
            .iter()
            .filter(|w| self.window_tags.get(&w.id) == Some(&(s_idx, ws)))
            .collect();
        if vis.is_empty() {
            return;
        }
        if lay == "monocle" || vis.len() == 1 {
            for w in vis {
                self.set_geom(&w.dec_id, &scr.work_area);
            }
            return;
        }
        let gap = 8;
        let each_h = (scr.work_area.h - gap * (vis.len() as i32 - 1)) / vis.len() as i32;
        for (i, w) in vis.iter().enumerate() {
            self.set_geom(
                &w.dec_id,
                &Rect {
                    x: scr.work_area.x,
                    y: scr.work_area.y + i as i32 * (each_h + gap),
                    w: scr.work_area.w,
                    h: each_h,
                },
            );
        }
    }

    fn sync_windows(&mut self, reapply: bool) -> StateSnapshot {
        let screens = self.logical_screens();
        let mut wins = self.list_windows();
        let live_ids: HashSet<String> = wins.iter().map(|w| w.id.clone()).collect();
        self.window_tags.retain(|k, _| live_ids.contains(k));

        for w in &wins {
            if !self.window_tags.contains_key(&w.id) || reapply {
                let cls = w.resource_class.to_lowercase();
                let rname = w.resource_name.to_lowercase();
                let cap = w.caption.to_lowercase();
                let matched = self.cfg.rules.iter().find(|r| {
                    let n = r.r#match.to_lowercase();
                    !n.is_empty() && (cls.contains(&n) || rname.contains(&n) || cap.contains(&n))
                });
                let (s_idx, ws_n) = if let Some(rule) = matched {
                    (
                        rule.screen.clamp(0, (screens.len() as i32 - 1).max(0)),
                        rule.ws.clamp(1, self.max_ws()),
                    )
                } else {
                    (0, *self.active_ws.get(&0).unwrap_or(&1))
                };
                self.window_tags.insert(w.id.clone(), (s_idx, ws_n));
            }
        }

        let max_w = self.max_ws();
        let is_global = self.is_global();
        let hide_tb = self.cfg.hide_from_taskbar;
        for scr in &screens {
            let cur_ws = *self
                .active_ws
                .entry(scr.idx)
                .or_insert_with(|| ((scr.idx as u32) + 1).min(max_w));
            let mut vis_updates: Vec<(String, bool)> = Vec::new();
            for w in &mut wins {
                if let Some(tag) = self.window_tags.get_mut(&w.id) {
                    if is_global && tag.1 == cur_ws {
                        tag.0 = scr.idx;
                    }
                    if tag.0 == scr.idx {
                        let show = tag.1 == cur_ws;
                        vis_updates.push((w.dec_id.clone(), show));
                        w.minimized = !show;
                        w.skip_taskbar = !show && hide_tb;
                    }
                }
            }
            for (dec_id, show) in vis_updates {
                self.set_visibility(&dec_id, show);
            }
            self.tile_screen(scr.idx, &wins, &screens);
        }

        self.build_state(screens, wins)
    }

    fn build_state(&self, screens: Vec<LogicalScreen>, wins: Vec<X11Win>) -> StateSnapshot {
        let max_w = self.max_ws();
        let screen_states = screens
            .into_iter()
            .map(|s| {
                let ws = *self.active_ws.get(&s.idx).unwrap_or(&1);
                ScreenState {
                    idx: s.idx,
                    key: s.key,
                    label: s.label,
                    virtual_split: s.virtual_split,
                    active_ws: ws,
                    active_ws_name: self.ws_name(ws),
                    layout: self.ws_layout(ws),
                }
            })
            .collect();

        let win_states = wins
            .into_iter()
            .map(|w| {
                let (s_idx, ws) = self.window_tags.get(&w.id).copied().unwrap_or((0, 1));
                WindowState {
                    id: w.id,
                    resource_class: w.resource_class,
                    resource_name: w.resource_name,
                    caption: w.caption,
                    screen: s_idx,
                    ws,
                    minimized: w.minimized,
                    user_minimized: false,
                    skip_taskbar: w.skip_taskbar,
                    skip_switcher: w.skip_taskbar,
                    active: w.active,
                }
            })
            .collect();

        let mut layouts = BTreeMap::new();
        for i in 1..=max_w {
            layouts.insert(i.to_string(), self.ws_layout(i));
        }

        StateSnapshot {
            version: env!("CARGO_PKG_VERSION").into(),
            lang: self.lang.code().into(),
            desktop_backend: "ewmh_x11".into(),
            workspace_model: if self.is_global() { "xmonad_global".into() } else { "per_screen".into() },
            backend_active: "ewmh_x11".into(),
            native_67_available: false,
            hide_from_taskbar: self.cfg.hide_from_taskbar,
            bar_mode: self.bar_mode.clone(),
            scratchpad_running: false,
            scratchpad_visible: false,
            num_workspaces: max_w,
            workspaces: self.cfg.workspaces.clone(),
            layouts,
            screens: screen_states,
            windows: win_states,
            focused_screen: 0,
            update_available: None,
        }
    }
}

impl DesktopBackend for EwmhX11Backend {
    fn name(&self) -> &'static str {
        "ewmh_x11"
    }

    fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    fn apply_config(&mut self, cfg: &Config, reapply: bool) {
        self.cfg = cfg.clone();
        self.sync_windows(reapply);
    }

    fn execute_command(&mut self, cmd: &Value) -> bool {
        let action = cmd.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let screens = self.logical_screens();
        match action {
            "switch" => {
                let s_idx = cmd
                    .get("screen")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .clamp(0, (screens.len() as i64 - 1).max(0)) as i32;
                let ws_num = cmd
                    .get("ws")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1)
                    .clamp(1, self.max_ws() as u64) as u32;
                let old_ws = *self.active_ws.get(&s_idx).unwrap_or(&1);
                if self.is_global() && screens.len() >= 2 {
                    let other = (0..screens.len() as i32)
                        .find(|&i| i != s_idx && self.active_ws.get(&i) == Some(&ws_num));
                    if let Some(o_idx) = other {
                        if old_ws != ws_num {
                            self.active_ws.insert(s_idx, ws_num);
                            self.active_ws.insert(o_idx, old_ws);
                            self.sync_windows(false);
                            return true;
                        }
                    }
                }
                self.active_ws.insert(s_idx, ws_num);
                self.sync_windows(false);
                true
            }
            "swap_screens" if screens.len() >= 2 => {
                let ws0 = *self.active_ws.get(&0).unwrap_or(&1);
                let ws1 = *self.active_ws.get(&1).unwrap_or(&2);
                for tag in self.window_tags.values_mut() {
                    if *tag == (0, ws0) {
                        tag.0 = 1;
                    } else if *tag == (1, ws1) {
                        tag.0 = 0;
                    }
                }
                self.active_ws.insert(0, ws1);
                self.active_ws.insert(1, ws0);
                self.sync_windows(false);
                true
            }
            "move_window" => {
                let wid = cmd.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if self.window_tags.contains_key(wid) {
                    let s_idx = cmd.get("screen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let ws_n = cmd.get("ws").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                    self.window_tags
                        .insert(wid.to_string(), (s_idx.clamp(0, (screens.len() as i32 - 1).max(0)), ws_n.clamp(1, self.max_ws())));
                    self.sync_windows(false);
                    return true;
                }
                false
            }
            "cycle_layout" => {
                let s_idx = cmd.get("screen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let ws = *self.active_ws.get(&s_idx).unwrap_or(&1);
                let order = ["tall", "monocle", "floating"];
                let cur = self.ws_layout(ws);
                let idx = order.iter().position(|&x| x == cur).unwrap_or(0);
                self.layouts.insert(ws, order[(idx + 1) % order.len()].to_string());
                self.sync_windows(false);
                true
            }
            "set_bar_mode" => {
                self.bar_mode = cmd.get("mode").and_then(|v| v.as_str()).unwrap_or("hidden").to_string();
                self.sync_windows(false);
                true
            }
            "reload_config" | "reapply_rules" => {
                self.sync_windows(true);
                true
            }
            "restore_all" => {
                for w in self.list_windows() {
                    self.set_visibility(&w.dec_id, true);
                }
                self.sync_windows(false);
                true
            }
            "sync_state" => {
                self.sync_windows(false);
                true
            }
            _ => false,
        }
    }

    fn get_state(&mut self) -> StateSnapshot {
        let screens = self.logical_screens();
        let wins = self.list_windows();
        self.build_state(screens, wins)
    }
}
