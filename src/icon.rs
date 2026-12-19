//! Shared crisp programmatic MonadSpace icon (multi-pane xmonad grid).
//!
//! Used everywhere with zero external asset loading at runtime:
//!   - `eframe::IconData` (window titlebar, taskbar & Alt+Tab on Linux, Windows & macOS)
//!   - Win32 `HICON` via `CreateIconIndirect` in `src/backends/win32_tray.rs` (Windows System Tray)

/// Renders a crisp `size x size` RGBA8 MonadSpace icon:
/// rounded deep-slate badge with subtle border + glowing cyan/blue master pane
/// and two crisp stacked secondary panes (classic xmonad Tall layout).
pub fn render_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut buf = vec![0u8; (size * size * 4) as usize];

    let radius = s * 0.22;
    let pad = s * 0.06;

    // Signed distance to a rounded rectangle [x0, y0, x1, y1] with corner radius r
    let sdf_rrect = |px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = (x1 - x0) * 0.5 - r;
        let hy = (y1 - y0) * 0.5 - r;
        let dx = (px - cx).abs() - hx;
        let dy = (py - cy).abs() - hy;
        let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        let inside = dx.max(dy).min(0.0);
        outside + inside - r
    };

    let blend = |dst: &mut [u8], r: u8, g: u8, b: u8, a: f32| {
        if a <= 0.0 {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let da = dst[3] as f32 / 255.0;
        let out_a = a + da * (1.0 - a);
        if out_a > 0.0 {
            dst[0] = ((r as f32 * a + dst[0] as f32 * da * (1.0 - a)) / out_a).round() as u8;
            dst[1] = ((g as f32 * a + dst[1] as f32 * da * (1.0 - a)) / out_a).round() as u8;
            dst[2] = ((b as f32 * a + dst[2] as f32 * da * (1.0 - a)) / out_a).round() as u8;
            dst[3] = (out_a * 255.0).round() as u8;
        }
    };

    // Inner xmonad 3-pane geometry (left master + two right stacked panes)
    let inner_l = s * 0.19;
    let inner_r = s * 0.81;
    let inner_t = s * 0.21;
    let inner_b = s * 0.79;
    let gap = (s * 0.065).max(1.5);
    let split_x = inner_l + (inner_r - inner_l) * 0.52;
    let split_y = (inner_t + inner_b) * 0.5;
    let pane_r = (s * 0.075).max(1.5);

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let idx = ((y * size + x) * 4) as usize;
            let dst = &mut buf[idx..idx + 4];

            // 1. Deep navy-slate rounded tile background with subtle top-to-bottom gradient
            let d_bg = sdf_rrect(px, py, pad, pad, s - pad, s - pad, radius);
            let cov_bg = (0.5 - d_bg).clamp(0.0, 1.0);
            if cov_bg > 0.0 {
                let t = (py / s).clamp(0.0, 1.0);
                let bg_r = (26.0 + t * 8.0) as u8;
                let bg_g = (34.0 + t * 10.0) as u8;
                let bg_b = (48.0 + t * 14.0) as u8;
                blend(dst, bg_r, bg_g, bg_b, cov_bg);

                // Subtle luminous rim highlight
                let rim = ((1.2 - (d_bg + 0.8).abs()).clamp(0.0, 1.0)) * 0.35 * cov_bg;
                blend(dst, 120, 200, 250, rim);
            }

            // 2. Left master pane — bright MonadSpace sky-blue/cyan gradient
            let d_m = sdf_rrect(
                px,
                py,
                inner_l,
                inner_t,
                split_x - gap * 0.5,
                inner_b,
                pane_r,
            );
            let cov_m = (0.5 - d_m).clamp(0.0, 1.0);
            if cov_m > 0.0 {
                let t = ((py - inner_t) / (inner_b - inner_t)).clamp(0.0, 1.0);
                let mr = (52.0 - t * 24.0) as u8;
                let mg = (196.0 - t * 44.0) as u8;
                let mb = (248.0 - t * 14.0) as u8;
                blend(dst, mr, mg, mb, cov_m);
            }

            // 3. Top-right pane — warm crisp light-blue/white
            let d_tr = sdf_rrect(
                px,
                py,
                split_x + gap * 0.5,
                inner_t,
                inner_r,
                split_y - gap * 0.5,
                pane_r,
            );
            let cov_tr = (0.5 - d_tr).clamp(0.0, 1.0);
            if cov_tr > 0.0 {
                blend(dst, 224, 240, 255, cov_tr);
            }

            // 4. Bottom-right pane — cool indigo-blue accent
            let d_br = sdf_rrect(
                px,
                py,
                split_x + gap * 0.5,
                split_y + gap * 0.5,
                inner_r,
                inner_b,
                pane_r,
            );
            let cov_br = (0.5 - d_br).clamp(0.0, 1.0);
            if cov_br > 0.0 {
                blend(dst, 124, 152, 238, cov_br);
            }
        }
    }

    buf
}

pub fn egui_icon_data() -> egui::IconData {
    let size = 64;
    egui::IconData {
        rgba: render_rgba(size),
        width: size,
        height: size,
    }
}

/// Renders a full-bleed `size x size` RGBA8 icon optimized for 16x16–32x32 System Trays:
/// drops the dark outer container so the 3 workspace tiles fill ~88% of the tray slot
/// with crisp contrast on both Windows 11 Dark and Light taskbars.
#[cfg(target_os = "windows")]
pub fn render_tray_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut buf = vec![0u8; (size * size * 4) as usize];

    let sdf_rrect = |px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = (x1 - x0) * 0.5 - r;
        let hy = (y1 - y0) * 0.5 - r;
        let dx = (px - cx).abs() - hx;
        let dy = (py - cy).abs() - hy;
        (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
    };

    let m = (s * 0.06).max(1.0);
    let gap = (s * 0.09).max(2.0);
    let sx = m + (s - 2.0 * m) * 0.52;
    let sy = s * 0.5;
    let pr = (s * 0.11).max(2.0);

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let idx = ((y * size + x) * 4) as usize;

            let c_m = (0.5 - sdf_rrect(px, py, m, m, sx - gap * 0.5, s - m, pr)).clamp(0.0, 1.0);
            let c_tr = (0.5 - sdf_rrect(px, py, sx + gap * 0.5, m, s - m, sy - gap * 0.5, pr)).clamp(0.0, 1.0);
            let c_br = (0.5 - sdf_rrect(px, py, sx + gap * 0.5, sy + gap * 0.5, s - m, s - m, pr)).clamp(0.0, 1.0);

            if c_m > 0.0 {
                let t = ((py - m) / (s - 2.0 * m)).clamp(0.0, 1.0);
                buf[idx] = (52.0 - t * 24.0) as u8;
                buf[idx + 1] = (196.0 - t * 44.0) as u8;
                buf[idx + 2] = (248.0 - t * 14.0) as u8;
                buf[idx + 3] = (c_m * 255.0).round() as u8;
            } else if c_tr > 0.0 {
                buf[idx] = 235;
                buf[idx + 1] = 244;
                buf[idx + 2] = 255;
                buf[idx + 3] = (c_tr * 255.0).round() as u8;
            } else if c_br > 0.0 {
                buf[idx] = 124;
                buf[idx + 1] = 152;
                buf[idx + 2] = 238;
                buf[idx + 3] = (c_br * 255.0).round() as u8;
            }
        }
    }
    buf
}
