//! Native Windows 10/11 multi-monitor xmonad workspace backend (Win32 API).
//!
//! Uses real Win32 APIs:
//!   - `EnumDisplayMonitors` + `GetMonitorInfoW` for exact multi-monitor work areas (2, 3, 4+ displays)
//!   - `EnumWindows` + `DwmGetWindowAttribute(DWMWA_CLOAKED)` for real desktop windows
//!   - `SetWindowPos` / `ShowWindow` for xmonad `greedyView`, `per_screen`, `Tall`/`Monocle`/`Floating` layouts
//!   - Full `restore_all()` so no window is ever left hidden on exit

#![cfg(target_os = "windows")]

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;

use serde_json::Value;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, WS_CHILD,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::backends::DesktopBackend;
use crate::config::Config;
use crate::i18n::{tr, Lang};
use crate::state::{ScreenState, StateSnapshot, WindowState};

#[derive(Debug, Clone)]
struct MonitorRect {
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Debug, Clone)]
struct WinInfo {
    hwnd: isize,
    title: String,
    class: String,
    exe: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    minimized: bool,
}

#[derive(Debug, Clone)]
struct WinTag {
    screen_idx: i32,
    ws: u32,
    hidden_by_us: bool,
}

pub struct Win32Backend {
    cfg: Config,
    lang: Lang,
    monitors: Vec<MonitorRect>,
    active_ws: HashMap<i32, u32>,
    ws_layouts: HashMap<u32, String>,
    tags: HashMap<isize, WinTag>,
    focused_screen: i32,
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().into_owned()
}

unsafe extern "system" fn monitor_enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<MonitorRect>);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _) != 0 {
        let rc = info.monitorInfo.rcWork;
        let name = wide_to_string(&info.szDevice);
        list.push(MonitorRect {
            name: if name.is_empty() {
                format!("DISPLAY{}", list.len() + 1)
            } else {
                name.trim_start_matches(r"\\.\").to_string()
            },
            x: rc.left,
            y: rc.top,
            w: (rc.right - rc.left).max(320),
            h: (rc.bottom - rc.top).max(200),
        });
    }
    1
}

fn enumerate_monitors() -> Vec<MonitorRect> {
    let mut list: Vec<MonitorRect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(monitor_enum_proc),
            &mut list as *mut Vec<MonitorRect> as LPARAM,
        );
    }
    // Sort left-to-right, top-to-bottom for deterministic monitor numbering
    list.sort_by_key(|m| (m.x, m.y));
    if list.is_empty() {
        list.push(MonitorRect {
            name: "DISPLAY1".into(),
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        });
    }
    list
}

fn process_exe_name(hwnd: HWND) -> String {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if hproc.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(hproc, 0, buf.as_mut_ptr(), &mut len);
        windows_sys::Win32::Foundation::CloseHandle(hproc);
        if ok != 0 && len > 0 {
            let full = OsString::from_wide(&buf[..len as usize]).to_string_lossy().into_owned();
            return Path::new(&full)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
    }
    String::new()
}

unsafe extern "system" fn window_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam as *mut Vec<WinInfo>);
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (style & WS_CHILD) != 0 || (ex & WS_EX_TOOLWINDOW) != 0 || (ex & WS_EX_NOACTIVATE) != 0 {
        return 1;
    }
    // Skip UWP/cloaked windows (Windows 10/11 background apps)
    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        &mut cloaked as *mut u32 as *mut _,
        std::mem::size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return 1;
    }

    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return 1;
    }
    let mut tbuf = vec![0u16; (title_len + 1) as usize];
    let n = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tbuf.len() as i32);
    if n <= 0 {
        return 1;
    }
    let title = OsString::from_wide(&tbuf[..n as usize]).to_string_lossy().into_owned();
    let mut cbuf = [0u16; 256];
    let cn = GetClassNameW(hwnd, cbuf.as_mut_ptr(), cbuf.len() as i32);
    let class = if cn > 0 {
        OsString::from_wide(&cbuf[..cn as usize]).to_string_lossy().into_owned()
    } else {
        String::new()
    };

    // Exclude Windows shell chrome & MonadSpace own windows
    let cls_l = class.to_lowercase();
    let title_l = title.to_lowercase();
    if cls_l == "progman"
        || cls_l == "workerw"
        || cls_l == "shell_traywnd"
        || cls_l == "windows.ui.core.corewindow"
        || title_l.contains("monadspace")
    {
        return 1;
    }

    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut rect) == 0 {
        return 1;
    }
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w < 60 || h < 40 {
        return 1;
    }
    let exe = process_exe_name(hwnd);
    out.push(WinInfo {
        hwnd: hwnd as isize,
        title,
        class,
        exe,
        x: rect.left,
        y: rect.top,
        w,
        h,
        minimized: IsIconic(hwnd) != 0,
    });
    1
}

impl Win32Backend {
    pub fn new(cfg: Config, lang: Lang) -> Self {
        let monitors = enumerate_monitors();
        let mut active_ws = HashMap::new();
        for i in 0..monitors.len() {
            active_ws.insert(i as i32, ((i as u32) % cfg.num_workspaces.max(1)) + 1);
        }
        let mut ws_layouts = HashMap::new();
        for ws in &cfg.workspaces {
            ws_layouts.insert(ws.id, ws.layout.clone());
        }
        Self {
            cfg,
            lang,
            monitors,
            active_ws,
            ws_layouts,
            tags: HashMap::new(),
            focused_screen: 0,
        }
    }

    fn is_global(&self) -> bool {
        self.cfg.workspace_model != "per_screen"
    }

    fn monitor_for_point(&self, cx: i32, cy: i32) -> i32 {
        for (i, m) in self.monitors.iter().enumerate() {
            if cx >= m.x && cx < m.x + m.w && cy >= m.y && cy < m.y + m.h {
                return i as i32;
            }
        }
        0
    }

    fn current_ws(&self, screen: i32) -> u32 {
        *self
            .active_ws
            .get(&screen)
            .unwrap_or(&((screen as u32 % self.cfg.num_workspaces.max(1)) + 1))
    }

    fn match_rule(&self, w: &WinInfo) -> Option<(i32, u32)> {
        let hay = format!("{} {} {}", w.exe, w.class, w.title).to_lowercase();
        for r in &self.cfg.rules {
            let needle = r.r#match.trim().to_lowercase();
            if !needle.is_empty() && hay.contains(&needle) {
                let scr = r.screen.clamp(0, (self.monitors.len().saturating_sub(1)) as i32);
                let ws = r.ws.clamp(1, self.cfg.num_workspaces.max(1));
                return Some((scr, ws));
            }
        }
        None
    }

    fn scan_windows(&mut self) -> Vec<WinInfo> {
        self.monitors = enumerate_monitors();
        let mut visible: Vec<WinInfo> = Vec::new();
        unsafe {
            EnumWindows(
                Some(window_enum_proc),
                &mut visible as *mut Vec<WinInfo> as LPARAM,
            );
        }
        // Keep track of live windows (including ones we intentionally hid)
        let mut live_ids: HashSet<isize> = visible.iter().map(|w| w.hwnd).collect();
        let hidden_ids: Vec<isize> = self
            .tags
            .iter()
            .filter(|(_, t)| t.hidden_by_us)
            .map(|(id, _)| *id)
            .collect();
        for hid in hidden_ids {
            if unsafe { IsWindow(hid as HWND) } != 0 {
                live_ids.insert(hid);
                if !visible.iter().any(|w| w.hwnd == hid) {
                    let mut tbuf = [0u16; 256];
                    let n = unsafe { GetWindowTextW(hid as HWND, tbuf.as_mut_ptr(), 256) };
                    let title = if n > 0 {
                        OsString::from_wide(&tbuf[..n as usize]).to_string_lossy().into_owned()
                    } else {
                        String::new()
                    };
                    visible.push(WinInfo {
                        hwnd: hid,
                        title,
                        class: String::new(),
                        exe: process_exe_name(hid as HWND),
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                        minimized: true,
                    });
                }
            }
        }
        self.tags.retain(|id, _| live_ids.contains(id));

        for w in &visible {
            if !self.tags.contains_key(&w.hwnd) {
                let (scr, ws) = self.match_rule(w).unwrap_or_else(|| {
                    let s = self.monitor_for_point(w.x + w.w / 2, w.y + w.h / 2);
                    (s, self.current_ws(s))
                });
                self.tags.insert(
                    w.hwnd,
                    WinTag {
                        screen_idx: scr,
                        ws,
                        hidden_by_us: false,
                    },
                );
            }
        }
        visible
    }

    fn refresh_screen(&mut self, screen_idx: i32) {
        let Some(mon) = self.monitors.get(screen_idx as usize).cloned() else {
            return;
        };
        let ws = self.current_ws(screen_idx);
        let layout = self
            .ws_layouts
            .get(&ws)
            .cloned()
            .unwrap_or_else(|| "tall".into());
        let gap = 8_i32;

        let mut visible_here: Vec<isize> = Vec::new();
        for (&hwnd, tag) in self.tags.iter_mut() {
            if tag.screen_idx != screen_idx {
                continue;
            }
            if tag.ws == ws {
                if tag.hidden_by_us {
                    unsafe {
                        ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE);
                    }
                    tag.hidden_by_us = false;
                }
                visible_here.push(hwnd);
            } else if !tag.hidden_by_us {
                unsafe {
                    ShowWindow(hwnd as HWND, SW_HIDE);
                }
                tag.hidden_by_us = true;
            }
        }

        if !self.cfg.auto_tile || layout == "floating" || visible_here.is_empty() {
            return;
        }
        let n = visible_here.len();
        for (idx, hwnd) in visible_here.iter().enumerate() {
            let (rx, ry, rw, rh) = if layout == "monocle" || n == 1 {
                (mon.x + gap, mon.y + gap, mon.w - 2 * gap, mon.h - 2 * gap)
            } else {
                let master_w = ((mon.w - 3 * gap) as f64 * 0.55).round() as i32;
                if idx == 0 {
                    (mon.x + gap, mon.y + gap, master_w, mon.h - 2 * gap)
                } else {
                    let stack_n = (n - 1) as i32;
                    let stack_x = mon.x + 2 * gap + master_w;
                    let stack_w = mon.w - 3 * gap - master_w;
                    let each_h = (mon.h - (stack_n + 1) * gap) / stack_n.max(1);
                    let stack_y = mon.y + gap + (idx as i32 - 1) * (each_h + gap);
                    (stack_x, stack_y, stack_w, each_h)
                }
            };
            unsafe {
                SetWindowPos(
                    *hwnd as HWND,
                    std::ptr::null_mut(),
                    rx,
                    ry,
                    rw.max(200),
                    rh.max(150),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn switch_screen(&mut self, screen_idx: i32, target_ws: u32) {
        let ws = target_ws.clamp(1, self.cfg.num_workspaces.max(1));
        if self.is_global() {
            let other = self
                .active_ws
                .iter()
                .find(|(&s, &w)| s != screen_idx && w == ws)
                .map(|(&s, _)| s);
            if let Some(other_s) = other {
                let prev_ws = self.current_ws(screen_idx);
                for tag in self.tags.values_mut() {
                    if tag.screen_idx == screen_idx && tag.ws == prev_ws {
                        tag.screen_idx = other_s;
                    } else if tag.screen_idx == other_s && tag.ws == ws {
                        tag.screen_idx = screen_idx;
                    }
                }
                self.active_ws.insert(other_s, prev_ws);
                self.active_ws.insert(screen_idx, ws);
                self.refresh_screen(other_s);
                self.refresh_screen(screen_idx);
                return;
            }
        }
        self.active_ws.insert(screen_idx, ws);
        self.refresh_screen(screen_idx);
    }

    fn swap_screens(&mut self) {
        let count = self.monitors.len() as i32;
        if count < 2 {
            return;
        }
        let a = self.focused_screen.clamp(0, count - 1);
        let b = (a + 1) % count;
        let ws_a = self.current_ws(a);
        let ws_b = self.current_ws(b);
        for tag in self.tags.values_mut() {
            if tag.screen_idx == a && tag.ws == ws_a {
                tag.screen_idx = b;
            } else if tag.screen_idx == b && tag.ws == ws_b {
                tag.screen_idx = a;
            }
        }
        self.active_ws.insert(a, ws_b);
        self.active_ws.insert(b, ws_a);
        self.refresh_screen(a);
        self.refresh_screen(b);
    }
}

impl DesktopBackend for Win32Backend {
    fn name(&self) -> &'static str {
        "win32"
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
                self.scan_windows();
                self.switch_screen(s, ws);
                true
            }
            "swap_screens" => {
                self.scan_windows();
                self.swap_screens();
                true
            }
            "cycle_layout" => {
                let s = cmd.get("screen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let ws = self.current_ws(s);
                let cur = self.ws_layouts.get(&ws).map(String::as_str).unwrap_or("tall");
                let next = match cur {
                    "tall" => "monocle",
                    "monocle" => "floating",
                    _ => "tall",
                };
                self.ws_layouts.insert(ws, next.into());
                self.scan_windows();
                self.refresh_screen(s);
                true
            }
            "focus_window" => {
                if let Some(id) = cmd.get("winId").and_then(|v| v.as_str()).and_then(|s| s.parse::<isize>().ok()) {
                    if let Some(tag) = self.tags.get(&id).cloned() {
                        self.switch_screen(tag.screen_idx, tag.ws);
                    }
                    unsafe {
                        ShowWindow(id as HWND, SW_RESTORE);
                        SetForegroundWindow(id as HWND);
                    }
                    return true;
                }
                false
            }
            "restore_all" => {
                for (&hwnd, tag) in self.tags.iter_mut() {
                    if tag.hidden_by_us {
                        unsafe {
                            ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE);
                        }
                        tag.hidden_by_us = false;
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn get_state(&mut self) -> StateSnapshot {
        let wins = self.scan_windows();
        let fg = unsafe { GetForegroundWindow() as isize };
        let screens = self
            .monitors
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let s = i as i32;
                let ws = self.current_ws(s);
                let ws_name = self
                    .cfg
                    .workspaces
                    .iter()
                    .find(|w| w.id == ws)
                    .map(|w| w.name.clone())
                    .unwrap_or_else(|| format!("WS {ws}"));
                let layout = self
                    .ws_layouts
                    .get(&ws)
                    .cloned()
                    .unwrap_or_else(|| "tall".into());
                ScreenState {
                    idx: s,
                    key: m.name.clone(),
                    label: format!("{} {} ({} {}x{})", tr(self.lang, "screen"), i + 1, m.name, m.w, m.h),
                    virtual_split: false,
                    active_ws: ws,
                    active_ws_name: ws_name,
                    layout,
                }
            })
            .collect();

        let windows = wins
            .into_iter()
            .map(|w| {
                let tag = self.tags.get(&w.hwnd);
                let scr = tag.map(|t| t.screen_idx).unwrap_or(0);
                let ws = tag.map(|t| t.ws).unwrap_or(1);
                let hidden = tag.map(|t| t.hidden_by_us).unwrap_or(false);
                let cls = if w.exe.is_empty() { w.class.clone() } else { w.exe.clone() };
                WindowState {
                    id: w.hwnd.to_string(),
                    resource_class: cls.clone(),
                    resource_name: cls,
                    caption: w.title,
                    screen: scr,
                    ws,
                    minimized: hidden || w.minimized,
                    user_minimized: w.minimized && !hidden,
                    skip_taskbar: hidden,
                    skip_switcher: hidden,
                    active: w.hwnd == fg,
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
            desktop_backend: "win32".into(),
            workspace_model: if self.is_global() {
                "xmonad_global".into()
            } else {
                "per_screen".into()
            },
            backend_active: "win32".into(),
            native_67_available: false,
            hide_from_taskbar: self.cfg.hide_from_taskbar,
            bar_mode: self.cfg.bar_mode.clone(),
            scratchpad_running: false,
            scratchpad_visible: false,
            num_workspaces: self.cfg.num_workspaces,
            workspaces: self.cfg.workspaces.clone(),
            layouts,
            screens,
            windows,
            focused_screen: self.focused_screen,
            update_available: None,
        }
    }
}
