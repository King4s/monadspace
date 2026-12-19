//! Native Windows System Tray Icon (`Shell_NotifyIconW`) & Global Hotkeys (`RegisterHotKey`).
//!
//! Zero external tray/hotkey crates — pure Win32 message loop running on a dedicated thread
//! inside `monadspace daemon`:
//!   - Global Hotkeys:
//!       Win+Alt+1..4    -> Switch active monitor to Workspace 1..4 (xmonad greedyView)
//!       Win+Alt+S       -> Swap workspaces between monitors
//!       Win+Alt+Space   -> Cycle layout (Tall -> Monocle -> Floating)
//!       Win+Alt+G       -> Open Quick-Switcher (`monadspace jump`)
//!       Win+Alt+C       -> Open Settings GUI (`monadspace config`)
//!   - Compact System Tray Icon:
//!       Left-click      -> Quick-Switcher (`monadspace jump`)
//!       Right-click     -> Native context menu (Settings, Quick-Switcher, Swap, Layout, Check Updates, Restore All, Quit)

#![cfg(target_os = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPV5HEADER, BI_BITFIELDS, DIB_RGB_COLORS,
    HBITMAP,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_WIN, VK_SPACE,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON,
    ICONINFO, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_UID: u32 = 1001;

// Hotkey IDs
const HK_WS1: i32 = 1;
const HK_WS2: i32 = 2;
const HK_WS3: i32 = 3;
const HK_WS4: i32 = 4;
const HK_SWAP: i32 = 10;
const HK_LAYOUT: i32 = 11;
const HK_JUMP: i32 = 12;
const HK_CONFIG: i32 = 13;

// Context menu command IDs
const CMD_CONFIG: usize = 2001;
const CMD_JUMP: usize = 2002;
const CMD_SWAP: usize = 2003;
const CMD_LAYOUT: usize = 2004;
const CMD_UPDATES: usize = 2005;
const CMD_RESTORE: usize = 2006;
const CMD_QUIT: usize = 2007;

type CmdDispatcher = Arc<Mutex<Box<dyn FnMut(Value) + Send>>>;

static DISPATCHER: OnceLock<CmdDispatcher> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Builds a crisp 32x32 ARGB Win32 HICON from `crate::icon::render_tray_rgba(32)`.
unsafe fn create_monadspace_hicon() -> HICON {
    let size: i32 = 32;
    let rgba = crate::icon::render_tray_rgba(size as u32);

    let mut hdr: BITMAPV5HEADER = std::mem::zeroed();
    hdr.bV5Size = std::mem::size_of::<BITMAPV5HEADER>() as u32;
    hdr.bV5Width = size;
    hdr.bV5Height = -size; // top-down DIB
    hdr.bV5Planes = 1;
    hdr.bV5BitCount = 32;
    hdr.bV5Compression = BI_BITFIELDS;
    hdr.bV5RedMask = 0x00FF_0000;
    hdr.bV5GreenMask = 0x0000_FF00;
    hdr.bV5BlueMask = 0x0000_00FF;
    hdr.bV5AlphaMask = 0xFF00_0000;

    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let color_bmp: HBITMAP = CreateDIBSection(
        std::ptr::null_mut(),
        &hdr as *const BITMAPV5HEADER as *const _,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if color_bmp.is_null() || bits.is_null() {
        return LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
    }

    // Write BGRA pixels (Win32 32-bit ARGB DIB layout)
    let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
    for i in 0..(size * size) as usize {
        dst[i * 4] = rgba[i * 4 + 2];     // B
        dst[i * 4 + 1] = rgba[i * 4 + 1]; // G
        dst[i * 4 + 2] = rgba[i * 4];     // R
        dst[i * 4 + 3] = rgba[i * 4 + 3]; // A
    }

    // Monochrome AND mask (all 0s -> alpha channel governs transparency)
    let mask_bmp: HBITMAP = CreateBitmap(size, size, 1, 1, std::ptr::null());
    let ii = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let hicon = CreateIconIndirect(&ii);
    DeleteObject(color_bmp as *mut _);
    DeleteObject(mask_bmp as *mut _);

    if hicon.is_null() {
        LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
    } else {
        hicon
    }
}

fn spawn_self(arg: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg(arg).spawn();
    }
}

fn dispatch(cmd: Value) {
    if let Some(cb) = DISPATCHER.get() {
        if let Ok(mut f) = cb.lock() {
            (f)(cmd);
        }
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let add = |id: usize, label: &str| {
        let w = to_wide(label);
        AppendMenuW(menu, MF_STRING, id, w.as_ptr());
    };
    add(CMD_JUMP, "Quick-Switcher (Win+Alt+G)");
    add(CMD_CONFIG, "MonadSpace Settings... (Win+Alt+C)");
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    add(CMD_SWAP, "Swap Monitors (Win+Alt+S)");
    add(CMD_LAYOUT, "Cycle Layout (Win+Alt+Space)");
    add(CMD_RESTORE, "Restore All Windows");
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    add(CMD_UPDATES, "Check for Updates...");
    add(CMD_QUIT, "Quit MonadSpace");

    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            match wparam as i32 {
                HK_WS1 => dispatch(json!({"action": "switch", "screen": 0, "ws": 1})),
                HK_WS2 => dispatch(json!({"action": "switch", "screen": 0, "ws": 2})),
                HK_WS3 => dispatch(json!({"action": "switch", "screen": 0, "ws": 3})),
                HK_WS4 => dispatch(json!({"action": "switch", "screen": 0, "ws": 4})),
                HK_SWAP => dispatch(json!({"action": "swap_screens"})),
                HK_LAYOUT => dispatch(json!({"action": "cycle_layout", "screen": 0})),
                HK_JUMP => spawn_self("jump"),
                HK_CONFIG => spawn_self("config"),
                _ => {}
            }
            0
        }
        WM_TRAYICON => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                spawn_self("jump");
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                CMD_CONFIG => spawn_self("config"),
                CMD_JUMP => spawn_self("jump"),
                CMD_SWAP => dispatch(json!({"action": "swap_screens"})),
                CMD_LAYOUT => dispatch(json!({"action": "cycle_layout", "screen": 0})),
                CMD_UPDATES => spawn_self("update-dialog"),
                CMD_RESTORE => dispatch(json!({"action": "restore_all"})),
                CMD_QUIT => {
                    dispatch(json!({"action": "restore_all"}));
                    DestroyWindow(hwnd);
                    std::process::exit(0);
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            for id in [HK_WS1, HK_WS2, HK_WS3, HK_WS4, HK_SWAP, HK_LAYOUT, HK_JUMP, HK_CONFIG] {
                UnregisterHotKey(hwnd, id);
            }
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = TRAY_UID;
            Shell_NotifyIconW(NIM_DELETE, &nid);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Spawns the native Win32 Tray Icon + Global Hotkey thread.
pub fn spawn_tray_and_hotkeys<F>(on_cmd: F)
where
    F: FnMut(Value) + Send + 'static,
{
    let _ = DISPATCHER.set(Arc::new(Mutex::new(Box::new(on_cmd))));
    std::thread::spawn(|| unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide("MonadSpaceTrayClass");
        let custom_icon = create_monadspace_hicon();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: custom_icon,
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let title = to_wide("MonadSpace Tray");
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            DestroyIcon(custom_icon);
            return;
        }

        // Register Win+Alt global hotkeys
        let mods = MOD_WIN | MOD_ALT | MOD_NOREPEAT;
        let _ = RegisterHotKey(hwnd, HK_WS1, mods, b'1' as u32);
        let _ = RegisterHotKey(hwnd, HK_WS2, mods, b'2' as u32);
        let _ = RegisterHotKey(hwnd, HK_WS3, mods, b'3' as u32);
        let _ = RegisterHotKey(hwnd, HK_WS4, mods, b'4' as u32);
        let _ = RegisterHotKey(hwnd, HK_SWAP, mods, b'S' as u32);
        let _ = RegisterHotKey(hwnd, HK_LAYOUT, mods, VK_SPACE as u32);
        let _ = RegisterHotKey(hwnd, HK_JUMP, mods, b'G' as u32);
        let _ = RegisterHotKey(hwnd, HK_CONFIG, mods, b'C' as u32);

        // Add compact System Tray icon (custom 3-pane MonadSpace icon)
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = custom_icon;
        let tip = to_wide("MonadSpace — Left-click: Quick-Switcher | Right-click: Menu");
        for (i, ch) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = *ch;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);

        println!("[monadspace] Windows Tray Icon + Global Hotkeys active (Win+Alt+1..4, S, Space, G, C)");

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DestroyIcon(custom_icon);
    });
}
