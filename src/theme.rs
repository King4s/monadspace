//! Adaptive Cross-OS Theme & Compositor Richness Engine.
//!
//! Automatically aligns MonadSpace's native Rust UI with whatever OS & desktop is running:
//!   - Linux:
//!       1. XDG Desktop Portal (`org.freedesktop.portal.Settings` — KDE, GNOME, Hyprland, Sway)
//!       2. KDE `~/.config/kdeglobals` (`Colors:Window`, `Colors:View`, `Colors:Selection`)
//!       3. GTK `~/.config/gtk-3.0/settings.ini` & `GTK_THEME`
//!       4. Compositor/Blur via KWin D-Bus (`/Compositor`, `/Effects blur`), `hyprctl`, X11 `_NET_WM_CM_S0`
//!       5. Real KWin Blur Behind (`_KDE_NET_WM_BLUR_BEHIND_REGION`) when `Glass` is active
//!   - Windows 10/11:
//!       - Registry `Personalize\AppsUseLightTheme`, `EnableTransparency`, `DWM\AccentColor`
//!   - macOS:
//!       - `defaults read -g AppleInterfaceStyle` + vibrancy (`Glass`)

use std::env;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
#[cfg(not(target_os = "windows"))]
use std::process::Command;

use egui::{Color32, CornerRadius, Shadow, Stroke, Visuals};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use zbus::zvariant::OwnedValue;
#[cfg(target_os = "linux")]
use zbus::{Connection, Proxy};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceTier {
    Glass,
    Native,
    Minimal,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_c32(self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.r, self.g, self.b, alpha)
    }

    pub fn blend(self, other: Rgb, t: f32) -> Rgb {
        let inv = 1.0 - t;
        Rgb {
            r: (self.r as f32 * inv + other.r as f32 * t).round().clamp(0.0, 255.0) as u8,
            g: (self.g as f32 * inv + other.g as f32 * t).round().clamp(0.0, 255.0) as u8,
            b: (self.b as f32 * inv + other.b as f32 * t).round().clamp(0.0, 255.0) as u8,
        }
    }

    pub fn luma(self) -> f32 {
        0.299 * self.r as f32 + 0.587 * self.g as f32 + 0.114 * self.b as f32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsTheme {
    pub color_scheme: ColorScheme,
    pub surface_tier: SurfaceTier,
    pub compositor_active: bool,
    pub blur_active: bool,
    pub source: String,
    pub window_bg: Rgb,
    pub panel_bg: Rgb,
    pub widget_bg: Rgb,
    pub fg: Rgb,
    pub muted_fg: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub corner_radius: f32,
    pub surface_alpha: u8,
}

#[cfg(target_os = "linux")]
fn parse_kde_rgb(val: &str) -> Option<Rgb> {
    let parts: Vec<&str> = val.trim().split(',').collect();
    if parts.len() >= 3 {
        let r = parts[0].trim().parse::<u8>().ok()?;
        let g = parts[1].trim().parse::<u8>().ok()?;
        let b = parts[2].trim().parse::<u8>().ok()?;
        return Some(Rgb::new(r, g, b));
    }
    None
}

#[derive(Default)]
struct KdeGlobalsData {
    scheme_name: Option<String>,
    window_bg: Option<Rgb>,
    window_fg: Option<Rgb>,
    view_bg: Option<Rgb>,
    button_bg: Option<Rgb>,
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    accent: Option<Rgb>,
}

#[cfg(target_os = "linux")]
fn read_kdeglobals() -> KdeGlobalsData {
    let mut out = KdeGlobalsData::default();
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config"));
    let Ok(content) = fs::read_to_string(base.join("kdeglobals")) else {
        return out;
    };
    let mut section = String::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match (section.as_str(), k) {
            ("General", "ColorScheme") => out.scheme_name = Some(v.to_string()),
            ("General", "AccentColor") => {
                if let Some(c) = parse_kde_rgb(v) {
                    out.accent = Some(c);
                }
            }
            ("Colors:Window", "BackgroundNormal") => out.window_bg = parse_kde_rgb(v),
            ("Colors:Window", "ForegroundNormal") => out.window_fg = parse_kde_rgb(v),
            ("Colors:View", "BackgroundNormal") => out.view_bg = parse_kde_rgb(v),
            ("Colors:Button", "BackgroundNormal") => out.button_bg = parse_kde_rgb(v),
            ("Colors:Selection", "BackgroundNormal") => {
                if out.accent.is_none() {
                    out.accent = parse_kde_rgb(v);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn read_kdeglobals() -> KdeGlobalsData {
    KdeGlobalsData::default()
}

#[cfg(target_os = "linux")]
fn read_gtk_dark_hint() -> Option<ColorScheme> {
    if let Ok(t) = env::var("GTK_THEME") {
        if t.to_lowercase().contains("dark") {
            return Some(ColorScheme::Dark);
        }
    }
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config"));
    for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
        if let Ok(content) = fs::read_to_string(base.join(rel)) {
            for line in content.lines() {
                let l = line.trim().to_lowercase();
                if l.starts_with("gtk-application-prefer-dark-theme") {
                    if l.ends_with("true") || l.ends_with('1') {
                        return Some(ColorScheme::Dark);
                    }
                    if l.ends_with("false") || l.ends_with('0') {
                        return Some(ColorScheme::Light);
                    }
                }
                if l.starts_with("gtk-theme-name") && l.contains("dark") {
                    return Some(ColorScheme::Dark);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
async fn query_portal_and_kwin() -> (Option<ColorScheme>, Option<Rgb>, Option<bool>, Option<bool>) {
    let Ok(conn) = Connection::session().await else {
        return (None, None, None, None);
    };
    let mut portal_scheme: Option<ColorScheme> = None;
    let mut portal_accent: Option<Rgb> = None;
    let mut compositor_active: Option<bool> = None;
    let mut blur_active: Option<bool> = None;

    if let Ok(proxy) = Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await
    {
        if let Ok(val) = proxy
            .call::<_, _, OwnedValue>("Read", &("org.freedesktop.appearance", "color-scheme"))
            .await
        {
            let inner: Option<u32> = val
                .downcast_ref::<zbus::zvariant::Value>()
                .ok()
                .and_then(|v| v.downcast_ref::<u32>().ok())
                .or_else(|| val.downcast_ref::<u32>().ok());
            match inner {
                Some(1) => portal_scheme = Some(ColorScheme::Dark),
                Some(2) => portal_scheme = Some(ColorScheme::Light),
                _ => {}
            }
        }
        if let Ok(val) = proxy
            .call::<_, _, OwnedValue>("Read", &("org.freedesktop.appearance", "accent-color"))
            .await
        {
            let tuple: Option<(f64, f64, f64)> = val
                .try_clone()
                .ok()
                .and_then(|v| <(f64, f64, f64)>::try_from(v).ok())
                .or_else(|| {
                    val.downcast_ref::<zbus::zvariant::Value>()
                        .ok()
                        .and_then(|v| <(f64, f64, f64)>::try_from(v.try_clone().ok()?).ok())
                });
            if let Some((r, g, b)) = tuple {
                if (0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b) {
                    portal_accent = Some(Rgb::new(
                        (r * 255.0).round() as u8,
                        (g * 255.0).round() as u8,
                        (b * 255.0).round() as u8,
                    ));
                }
            }
        }
    }

    if let Ok(comp) = Proxy::new(&conn, "org.kde.KWin", "/Compositor", "org.kde.kwin.Compositing").await {
        if let Ok(active) = comp.get_property::<bool>("active").await {
            compositor_active = Some(active);
        }
    }
    if let Ok(eff) = Proxy::new(&conn, "org.kde.KWin", "/Effects", "org.kde.kwin.Effects").await {
        if let Ok(loaded) = eff.call::<_, _, bool>("isEffectLoaded", &("blur",)).await {
            blur_active = Some(loaded);
        }
    }
    (portal_scheme, portal_accent, compositor_active, blur_active)
}

#[cfg(target_os = "linux")]
fn detect_non_kde_compositor() -> (bool, bool) {
    if env::var("WAYLAND_DISPLAY").map(|s| !s.is_empty()).unwrap_or(false) {
        if env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() {
            if let Ok(out) = Command::new("hyprctl").args(["getoption", "decoration:blur:enabled"]).output() {
                let s = String::from_utf8_lossy(&out.stdout);
                if s.contains("int: 1") {
                    return (true, true);
                }
            }
        }
        return (true, false);
    }
    if env::var("I3SOCK").is_ok() {
        return (false, false);
    }
    if let Ok(out) = Command::new("xprop").args(["-root", "_NET_WM_CM_S0"]).output() {
        let s = String::from_utf8_lossy(&out.stdout);
        let has_cm = !s.contains("not found") && !s.contains("0x0");
        return (has_cm, false);
    }
    (false, false)
}

/// Request KWin Blur Behind on X11/XWayland windows when Glass tier is active.
#[cfg(target_os = "linux")]
pub fn request_kwin_blur_behind(window_title: &str) {
    let title = window_title.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if let Ok(out) = Command::new("xdotool")
            .args(["search", "--onlyvisible", "--name", &title])
            .output()
        {
            if let Some(wid) = String::from_utf8_lossy(&out.stdout).lines().last() {
                let wid = wid.trim();
                if !wid.is_empty() {
                    let _ = Command::new("xprop")
                        .args(["-id", wid, "-f", "_KDE_NET_WM_BLUR_BEHIND_REGION", "32c", "-set", "_KDE_NET_WM_BLUR_BEHIND_REGION", "0"])
                        .output();
                }
            }
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn request_kwin_blur_behind(_window_title: &str) {}

/// Applies native Windows 11 DWM chrome (dark/light titlebar, native rounded corners,
/// and Mica/Acrylic translucent backdrop when `Glass` is active) to an open window.
#[cfg(target_os = "windows")]
pub fn apply_windows_dwm_chrome(window_title: &str, theme: &OsTheme, is_transient: bool) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWCP_ROUND,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let title = window_title.to_string();
    let is_dark = theme.color_scheme == ColorScheme::Dark;
    let tier = theme.surface_tier;

    std::thread::spawn(move || {
        let wide: Vec<u16> = OsStr::new(&title).encode_wide().chain(std::iter::once(0)).collect();
        // Wait briefly for winit/eframe to create the Win32 HWND
        let mut hwnd = std::ptr::null_mut();
        for _ in 0..30 {
            hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
            if !hwnd.is_null() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
        }
        if hwnd.is_null() {
            return;
        }
        unsafe {
            // 1. Immersive Dark/Light titlebar (Windows 10 20H1+ & Windows 11)
            let dark_val: i32 = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark_val as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            // 2. Native Windows 11 rounded corners (or sharp corners in Minimal tier)
            let corner: i32 = if tier == SurfaceTier::Minimal {
                DWMWCP_DONOTROUND
            } else {
                DWMWCP_ROUND
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &corner as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            // 3. Windows 11 22H2+ native Mica (2) / Acrylic (3) backdrop when transparency is on
            let backdrop: i32 = match tier {
                SurfaceTier::Glass => {
                    if is_transient {
                        3 // DWMSBT_TRANSIENTWINDOW (Acrylic)
                    } else {
                        2 // DWMSBT_MAINWINDOW (Mica)
                    }
                }
                _ => 1, // DWMSBT_NONE
            };
            if tier == SurfaceTier::Glass {
                let margins = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            }
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                &backdrop as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn apply_windows_dwm_chrome(_window_title: &str, _theme: &OsTheme, _is_transient: bool) {}

#[cfg(target_os = "windows")]
fn read_windows_registry_dword(subkey: &str, value_name: &str) -> Option<u32> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let sub: Vec<u16> = OsStr::new(subkey).encode_wide().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = OsStr::new(value_name).encode_wide().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if res == 0 {
            Some(data)
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_registry_bytes(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let sub: Vec<u16> = OsStr::new(subkey).encode_wide().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = OsStr::new(value_name).encode_wide().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut size: u32 = 0;
        let mut reg_type: u32 = 0;
        if RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut size,
        ) != 0
            || size == 0
        {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let res = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr(),
            &mut size,
        );
        RegCloseKey(hkey);
        if res == 0 {
            Some(buf)
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_accent_for_scheme(scheme: ColorScheme) -> Option<Rgb> {
    // Prefer Windows 11 Explorer\Accent\AccentPalette (8x RGBA slots matching WinUI 3):
    //   Slot 1 (AccentLight2, e.g. #4CC2FF) for Dark Mode,
    //   Slot 4 (AccentDark1, e.g. #0067C0) for Light Mode.
    if let Some(bytes) = read_windows_registry_bytes(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentPalette",
    ) {
        if bytes.len() >= 20 {
            let slot = match scheme {
                ColorScheme::Light => 4,
                ColorScheme::Dark => 1,
            };
            let o = slot * 4;
            return Some(Rgb::new(bytes[o], bytes[o + 1], bytes[o + 2]));
        }
    }
    read_windows_registry_dword(r"Software\Microsoft\Windows\DWM", "AccentColor")
        .map(|abgr| Rgb::new((abgr & 0xFF) as u8, ((abgr >> 8) & 0xFF) as u8, ((abgr >> 16) & 0xFF) as u8))
        .or_else(|| {
            read_windows_registry_dword(r"Software\Microsoft\Windows\DWM", "ColorizationColor").map(|argb| {
                Rgb::new(((argb >> 16) & 0xFF) as u8, ((argb >> 8) & 0xFF) as u8, (argb & 0xFF) as u8)
            })
        })
}

#[cfg(target_os = "windows")]
fn detect_windows_theme() -> (Option<ColorScheme>, Option<Rgb>, bool, bool) {
    let light = read_windows_registry_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .or_else(|| {
        read_windows_registry_dword(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme",
        )
    });
    let scheme = light.map(|v| if v == 0 { ColorScheme::Dark } else { ColorScheme::Light });

    let transparency = read_windows_registry_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "EnableTransparency",
    )
    .map(|v| v != 0)
    .unwrap_or(true);

    let accent = read_windows_accent_for_scheme(scheme.unwrap_or(ColorScheme::Dark));
    (scheme, accent, true, transparency)
}

#[cfg(target_os = "macos")]
fn detect_macos_theme() -> (Option<ColorScheme>, Option<Rgb>, bool, bool) {
    let dark = Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("Dark"))
        .unwrap_or(false);
    let scheme = Some(if dark { ColorScheme::Dark } else { ColorScheme::Light });

    let accent = Command::new("defaults")
        .args(["read", "-g", "AppleAccentColor"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<i32>().ok())
        .map(|code| match code {
            -1 => Rgb::new(142, 142, 147), // Graphite
            0 => Rgb::new(255, 69, 58),    // Red
            1 => Rgb::new(255, 159, 10),   // Orange
            2 => Rgb::new(255, 214, 10),   // Yellow
            3 => Rgb::new(48, 209, 88),    // Green
            5 => Rgb::new(191, 90, 242),   // Purple
            6 => Rgb::new(255, 55, 95),    // Pink
            _ => Rgb::new(10, 132, 255),   // Blue
        })
        .unwrap_or_else(|| if dark { Rgb::new(10, 132, 255) } else { Rgb::new(0, 122, 255) });

    (scheme, Some(accent), true, true)
}

impl OsTheme {
    pub async fn detect_async(ui_style_override: &str) -> Self {
        let kde = read_kdeglobals();

        #[cfg(target_os = "linux")]
        let (portal_scheme, portal_accent, kwin_comp, kwin_blur, base_source) = {
            let (ps, pa, kc, kb) = query_portal_and_kwin().await;
            (ps, pa, kc, kb, "linux")
        };

        #[cfg(target_os = "windows")]
        let (portal_scheme, portal_accent, kwin_comp, kwin_blur, base_source) = {
            let (s, a, c, b) = detect_windows_theme();
            (s, a, Some(c), Some(b), "windows-registry")
        };

        #[cfg(target_os = "macos")]
        let (portal_scheme, portal_accent, kwin_comp, kwin_blur, base_source) = {
            let (s, a, c, b) = detect_macos_theme();
            (s, a, Some(c), Some(b), "macos-defaults")
        };

        let env_scheme = env::var("MONADSPACE_COLOR_SCHEME").ok().and_then(|s| {
            match s.trim().to_lowercase().as_str() {
                "dark" => Some(ColorScheme::Dark),
                "light" => Some(ColorScheme::Light),
                _ => None,
            }
        });

        let kde_scheme = kde
            .window_bg
            .map(|bg| if bg.luma() < 128.0 { ColorScheme::Dark } else { ColorScheme::Light })
            .or_else(|| {
                kde.scheme_name.as_deref().map(|n| {
                    if n.to_lowercase().contains("dark") {
                        ColorScheme::Dark
                    } else {
                        ColorScheme::Light
                    }
                })
            });

        #[cfg(target_os = "linux")]
        let gtk_hint = read_gtk_dark_hint();
        #[cfg(not(target_os = "linux"))]
        let gtk_hint: Option<ColorScheme> = None;

        let color_scheme = env_scheme
            .or(portal_scheme)
            .or(kde_scheme)
            .or(gtk_hint)
            .unwrap_or(ColorScheme::Dark);

        #[cfg(target_os = "linux")]
        let (compositor_active, blur_active) = match (kwin_comp, kwin_blur) {
            (Some(c), Some(b)) => (c, b),
            (Some(c), None) => (c, false),
            _ => detect_non_kde_compositor(),
        };
        #[cfg(not(target_os = "linux"))]
        let (compositor_active, blur_active) = (kwin_comp.unwrap_or(true), kwin_blur.unwrap_or(false));

        let glass_theme_hint = kde
            .scheme_name
            .as_deref()
            .map(|s| {
                let l = s.to_lowercase();
                l.contains("glass") || l.contains("transluc") || l.contains("blur") || l.contains("kvantum")
            })
            .unwrap_or(false);

        let env_style = env::var("MONADSPACE_UI_STYLE").unwrap_or_default();
        let requested_style = if !env_style.trim().is_empty() {
            env_style.trim().to_lowercase()
        } else {
            ui_style_override.trim().to_lowercase()
        };

        let is_minimal_wm = env::var("I3SOCK").is_ok()
            || env::var("XDG_CURRENT_DESKTOP")
                .map(|d| {
                    let l = d.to_lowercase();
                    l.contains("i3") || l.contains("lxqt") || l.contains("openbox") || l.contains("fluxbox")
                })
                .unwrap_or(false);

        let surface_tier = match requested_style.as_str() {
            "glass" => SurfaceTier::Glass,
            "native" => SurfaceTier::Native,
            "minimal" => SurfaceTier::Minimal,
            _ => {
                if compositor_active && (blur_active || glass_theme_hint) {
                    SurfaceTier::Glass
                } else if !compositor_active || is_minimal_wm {
                    SurfaceTier::Minimal
                } else {
                    SurfaceTier::Native
                }
            }
        };

        let default_accent = Rgb::new(61, 174, 233);
        #[cfg(target_os = "windows")]
        let accent = read_windows_accent_for_scheme(color_scheme)
            .or(portal_accent)
            .unwrap_or(default_accent);
        #[cfg(not(target_os = "windows"))]
        let accent = portal_accent.or(kde.accent).unwrap_or(default_accent);

        #[cfg(target_os = "windows")]
        let (default_light, default_dark) = (
            // Windows 11 Fluent Light surfaces
            (Rgb::new(243, 243, 243), Rgb::new(251, 251, 251), Rgb::new(255, 255, 255), Rgb::new(26, 26, 26)),
            // Windows 11 Fluent Dark surfaces
            (Rgb::new(32, 32, 32), Rgb::new(39, 39, 39), Rgb::new(45, 45, 45), Rgb::new(255, 255, 255)),
        );
        #[cfg(target_os = "macos")]
        let (default_light, default_dark) = (
            (Rgb::new(246, 246, 246), Rgb::new(255, 255, 255), Rgb::new(255, 255, 255), Rgb::new(28, 28, 30)),
            (Rgb::new(30, 30, 30), Rgb::new(38, 38, 40), Rgb::new(48, 48, 52), Rgb::new(245, 245, 247)),
        );
        #[cfg(target_os = "linux")]
        let (default_light, default_dark) = (
            (Rgb::new(239, 240, 241), Rgb::new(252, 252, 252), Rgb::new(247, 248, 249), Rgb::new(35, 38, 41)),
            (Rgb::new(30, 33, 38), Rgb::new(22, 25, 30), Rgb::new(43, 48, 56), Rgb::new(235, 238, 242)),
        );

        let (window_bg, panel_bg, widget_bg, fg, muted_fg, border) = match color_scheme {
            ColorScheme::Light => {
                let w_bg = kde.window_bg.unwrap_or(default_light.0);
                let p_bg = kde.view_bg.unwrap_or(default_light.1);
                let btn_bg = kde.button_bg.unwrap_or(default_light.2);
                let fg_c = kde.window_fg.unwrap_or(default_light.3);
                let muted = fg_c.blend(w_bg, 0.45);
                let brd = w_bg.blend(fg_c, 0.18);
                (w_bg, p_bg, btn_bg, fg_c, muted, brd)
            }
            ColorScheme::Dark => {
                let w_bg = kde.window_bg.unwrap_or(default_dark.0);
                let p_bg = kde.view_bg.unwrap_or(default_dark.1);
                let btn_bg = kde.button_bg.unwrap_or(default_dark.2);
                let fg_c = kde.window_fg.unwrap_or(default_dark.3);
                let muted = fg_c.blend(w_bg, 0.38);
                let brd = w_bg.blend(fg_c, 0.16);
                (w_bg, p_bg, btn_bg, fg_c, muted, brd)
            }
        };

        let (corner_radius, surface_alpha) = match surface_tier {
            #[cfg(target_os = "windows")]
            SurfaceTier::Glass => (8.0, 212),
            #[cfg(not(target_os = "windows"))]
            SurfaceTier::Glass => (10.0, 218),
            SurfaceTier::Native => (8.0, 255),
            SurfaceTier::Minimal => (2.0, 255),
        };

        let mut sources = Vec::new();
        if !env_style.is_empty() || env_scheme.is_some() || (!requested_style.is_empty() && requested_style != "auto") {
            sources.push("override");
        }
        if base_source != "linux" {
            sources.push(base_source);
        } else {
            if portal_scheme.is_some() || portal_accent.is_some() {
                sources.push("xdg-portal");
            }
            if kde.window_bg.is_some() || kde.scheme_name.is_some() {
                sources.push("kdeglobals");
            }
            if kwin_comp.is_some() {
                sources.push("kwin");
            }
        }
        if sources.is_empty() {
            sources.push("default");
        }

        Self {
            color_scheme,
            surface_tier,
            compositor_active,
            blur_active,
            source: sources.join("+"),
            window_bg,
            panel_bg,
            widget_bg,
            fg,
            muted_fg,
            border,
            accent,
            corner_radius,
            surface_alpha,
        }
    }

    pub fn is_transparent(&self) -> bool {
        self.surface_tier == SurfaceTier::Glass
    }

    /// Returns a WCAG-AA-legible accent color for light/dark text links and primary buttons.
    pub fn accent_accessible(&self) -> Color32 {
        if self.color_scheme == ColorScheme::Light && self.accent.luma() > 130.0 {
            // Deepen bright sky-blue accents (e.g. Breeze #3daee9) so white text & light-bg links stay crisp
            self.accent.blend(Rgb::new(12, 42, 74), 0.35).to_c32(255)
        } else {
            self.accent.to_c32(255)
        }
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        // Prefer native OS UI font when available (Segoe UI on Windows 10/11, Noto/Inter on Linux)
        #[cfg(target_os = "windows")]
        {
            if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
                let mut fonts = egui::FontDefinitions::default();
                fonts
                    .font_data
                    .insert("segoe_ui".to_owned(), egui::FontData::from_owned(bytes).into());
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "segoe_ui".to_owned());
                ctx.set_fonts(fonts);
            }
        }

        // Explicitly sync egui's active theme with the detected OS scheme
        ctx.set_theme(match self.color_scheme {
            ColorScheme::Light => egui::Theme::Light,
            ColorScheme::Dark => egui::Theme::Dark,
        });

        let mut visuals = match self.color_scheme {
            ColorScheme::Light => Visuals::light(),
            ColorScheme::Dark => Visuals::dark(),
        };

        let alpha = self.surface_alpha;
        let r = CornerRadius::same(self.corner_radius.round() as u8);
        let small_r = CornerRadius::same((self.corner_radius * 0.75).round().max(1.0) as u8);

        let bg = self.window_bg.to_c32(alpha);
        let faint = self.panel_bg.to_c32(alpha);
        let extreme = self.panel_bg.to_c32(if self.is_transparent() { 232 } else { 255 });
        let btn = self.widget_bg.to_c32(if self.is_transparent() { 228 } else { 255 });
        let hover_bg = self.widget_bg.blend(self.accent, 0.18).to_c32(255);
        let active_bg = self.accent.to_c32(255);
        let fg = self.fg.to_c32(255);
        let border_c = if self.surface_tier == SurfaceTier::Glass {
            self.fg.to_c32(48)
        } else {
            self.border.to_c32(255)
        };
        let accent_c = self.accent.to_c32(255);
        let on_accent = if self.accent.luma() > 155.0 {
            Color32::from_rgb(20, 22, 26)
        } else {
            Color32::WHITE
        };

        visuals.override_text_color = Some(fg);
        visuals.hyperlink_color = accent_c;
        visuals.panel_fill = bg;
        visuals.window_fill = bg;
        visuals.faint_bg_color = faint;
        visuals.extreme_bg_color = extreme;
        visuals.window_corner_radius = r;
        visuals.menu_corner_radius = small_r;
        visuals.window_stroke = Stroke::new(1.0_f32, border_c);

        visuals.window_shadow = match self.surface_tier {
            SurfaceTier::Minimal => Shadow::NONE,
            SurfaceTier::Native => Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(45),
            },
            SurfaceTier::Glass => Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 1,
                color: Color32::from_black_alpha(75),
            },
        };
        visuals.popup_shadow = visuals.window_shadow;

        visuals.selection.bg_fill = self.accent.to_c32(if self.color_scheme == ColorScheme::Light { 55 } else { 95 });
        visuals.selection.stroke = Stroke::new(1.2_f32, accent_c);

        visuals.widgets.noninteractive.bg_fill = bg;
        visuals.widgets.noninteractive.weak_bg_fill = faint;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border_c);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, fg);
        visuals.widgets.noninteractive.corner_radius = small_r;

        visuals.widgets.inactive.bg_fill = btn;
        visuals.widgets.inactive.weak_bg_fill = btn;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border_c);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, fg);
        visuals.widgets.inactive.corner_radius = small_r;

        visuals.widgets.hovered.bg_fill = hover_bg;
        visuals.widgets.hovered.weak_bg_fill = hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, accent_c);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, fg);
        visuals.widgets.hovered.corner_radius = small_r;

        visuals.widgets.active.bg_fill = active_bg;
        visuals.widgets.active.weak_bg_fill = active_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, accent_c);
        visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, on_accent);
        visuals.widgets.active.corner_radius = small_r;

        visuals.widgets.open.bg_fill = hover_bg;
        visuals.widgets.open.weak_bg_fill = hover_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.2_f32, accent_c);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, fg);
        visuals.widgets.open.corner_radius = small_r;

        ctx.set_visuals(visuals);

        let item_spacing = match self.surface_tier {
            SurfaceTier::Minimal => egui::vec2(6.0, 5.0),
            SurfaceTier::Native => egui::vec2(8.0, 7.0),
            SurfaceTier::Glass => egui::vec2(10.0, 8.0),
        };
        let button_padding = match self.surface_tier {
            SurfaceTier::Minimal => egui::vec2(7.0, 3.0),
            SurfaceTier::Native => egui::vec2(10.0, 5.0),
            SurfaceTier::Glass => egui::vec2(12.0, 6.0),
        };
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = item_spacing;
            style.spacing.button_padding = button_padding;
        });
    }
}
