//! Native pure-Rust GUI (eframe/egui) localized to the OS language:
//!   - 4-tab Configurator (`kde-xmonad config`)
//!   - Frameless Quick-Switcher (`kde-xmonad jump`)
//!   - Compact upward-expanding popup (`kde-xmonad popup`) for non-KDE desktops

use std::sync::Arc;

use anyhow::Result;
use eframe::egui;
use serde_json::{json, Value};

use crate::config::{Config, DesktopApp, LaunchEntry, WindowRule, WorkspaceConfig};
use crate::ctl::Client;
use crate::i18n::{tr, Lang};
use crate::state::StateSnapshot;
use crate::theme::OsTheme;

struct SyncBridge {
    rt: Arc<tokio::runtime::Runtime>,
}

impl SyncBridge {
    fn new() -> Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        Ok(Self { rt: Arc::new(rt) })
    }

    fn get_state(&self) -> StateSnapshot {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.get_state().await
            })
            .unwrap_or_default()
    }

    fn get_config(&self) -> Config {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.get_config().await
            })
            .unwrap_or_default()
    }

    fn list_apps(&self) -> Vec<DesktopApp> {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.list_desktop_apps().await
            })
            .unwrap_or_default()
    }

    fn send_cmd(&self, cmd: Value) -> bool {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.send_command(&cmd).await
            })
            .unwrap_or(false)
    }

    fn save_config(&self, cfg: &Config, reapply: bool) -> bool {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.save_config(cfg, reapply).await
            })
            .unwrap_or(false)
    }

    fn snapshot(&self, screen_idx: i32) -> String {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.snapshot_workspace(screen_idx).await
            })
            .unwrap_or_default()
    }

    fn apply_profile(&self, name: &str) -> bool {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.apply_profile(name).await
            })
            .unwrap_or(false)
    }

    fn launch_app(&self, cmd: &[String]) -> bool {
        self.rt
            .block_on(async {
                let c = Client::connect().await?;
                c.launch_app(cmd).await
            })
            .unwrap_or(false)
    }

    fn detect_theme(&self, ui_style: &str) -> OsTheme {
        let style = ui_style.to_string();
        self.rt.block_on(async move { OsTheme::detect_async(&style).await })
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    General,
    AutoLaunch,
    Rules,
    Windows,
}

struct ConfigApp {
    lang: Lang,
    bridge: SyncBridge,
    theme: OsTheme,
    tab: Tab,
    cfg: Config,
    state: StateSnapshot,
    apps: Vec<DesktopApp>,
    status_msg: String,
    // Add-form state
    new_launch_ws: u32,
    new_launch_cmd: String,
    new_launch_match: String,
    new_rule_match: String,
    new_rule_screen: i32,
    new_rule_ws: u32,
    move_screen: i32,
    move_ws: u32,
    scratchpad_cmd_buf: String,
    selected_profile: String,
}

impl ConfigApp {
    fn new(bridge: SyncBridge, theme: OsTheme) -> Self {
        let lang = Lang::detect();
        let cfg = bridge.get_config();
        let state = bridge.get_state();
        let apps = bridge.list_apps();
        let scratchpad_cmd_buf = cfg.scratchpad.cmd.join(" ");
        let selected_profile = cfg.profiles.keys().next().cloned().unwrap_or_default();
        Self {
            lang,
            bridge,
            theme,
            tab: Tab::General,
            cfg,
            state,
            apps,
            status_msg: String::new(),
            new_launch_ws: 1,
            new_launch_cmd: "konsole".into(),
            new_launch_match: "konsole".into(),
            new_rule_match: String::new(),
            new_rule_screen: 0,
            new_rule_ws: 1,
            move_screen: 0,
            move_ws: 1,
            scratchpad_cmd_buf,
            selected_profile,
        }
    }
}

impl eframe::App for ConfigApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.theme.is_transparent() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.window_fill().to_normalized_gamma_f32()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let l = self.lang;
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::General, tr(l, "tab_general"));
                ui.selectable_value(&mut self.tab, Tab::AutoLaunch, tr(l, "tab_autolaunch"));
                ui.selectable_value(&mut self.tab, Tab::Rules, tr(l, "tab_rules"));
                ui.selectable_value(&mut self.tab, Tab::Windows, tr(l, "tab_windows"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(format!(
                        "{}: {} | {:?}/{:?}",
                        tr(l, "desktop_backend"),
                        self.state.desktop_backend,
                        self.theme.color_scheme,
                        self.theme.surface_tier
                    ));
                });
            });
        });

        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr(l, "snapshot")).clicked() {
                    let res = self.bridge.snapshot(self.state.focused_screen);
                    self.cfg = self.bridge.get_config();
                    self.status_msg = format!("{} ({})", tr(l, "snapshot_ok"), res);
                }
                if !self.status_msg.is_empty() {
                    ui.label(&self.status_msg);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr(l, "close")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button(tr(l, "save_apply")).clicked() {
                        if let Ok(toks) = shell_words::split(&self.scratchpad_cmd_buf) {
                            if !toks.is_empty() {
                                self.cfg.scratchpad.cmd = toks;
                            }
                        }
                        if self.bridge.save_config(&self.cfg, true) {
                            self.status_msg = tr(l, "saved_ok").into();
                            self.state = self.bridge.get_state();
                        }
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::General => self.ui_general(ui),
                Tab::AutoLaunch => self.ui_autolaunch(ui),
                Tab::Rules => self.ui_rules(ui),
                Tab::Windows => self.ui_windows(ui),
            });
        });
    }
}

impl ConfigApp {
    fn ui_general(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        egui::Grid::new("gen_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(tr(l, "num_workspaces"));
            ui.add(egui::Slider::new(&mut self.cfg.num_workspaces, 2..=9));
            ui.end_row();

            ui.label(tr(l, "workspace_model"));
            egui::ComboBox::from_id_salt("ws_model")
                .selected_text(if self.cfg.workspace_model == "xmonad_global" {
                    tr(l, "model_global")
                } else {
                    tr(l, "model_per_screen")
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.cfg.workspace_model, "xmonad_global".into(), tr(l, "model_global"));
                    ui.selectable_value(&mut self.cfg.workspace_model, "per_screen".into(), tr(l, "model_per_screen"));
                });
            ui.end_row();

            ui.label(tr(l, "screen_mode"));
            let cur_split = match &self.cfg.virtual_split_screens {
                Value::Number(n) if n.as_i64() == Some(2) => "2 (Split-screen)",
                Value::Number(n) if n.as_i64() == Some(0) => "0 (Physical only)",
                _ => "auto",
            };
            egui::ComboBox::from_id_salt("split_mode")
                .selected_text(cur_split)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(cur_split == "auto", "auto").clicked() {
                        self.cfg.virtual_split_screens = json!("auto");
                    }
                    if ui.selectable_label(cur_split.starts_with('2'), "2 (Split-screen)").clicked() {
                        self.cfg.virtual_split_screens = json!(2);
                    }
                    if ui.selectable_label(cur_split.starts_with('0'), "0 (Physical only)").clicked() {
                        self.cfg.virtual_split_screens = json!(0);
                    }
                });
            ui.end_row();

            ui.label(tr(l, "desktop_backend"));
            egui::ComboBox::from_id_salt("desk_be")
                .selected_text(&self.cfg.desktop_backend)
                .show_ui(ui, |ui| {
                    for opt in ["auto", "kwin", "ewmh_x11", "tiling_ipc"] {
                        ui.selectable_value(&mut self.cfg.desktop_backend, opt.into(), opt);
                    }
                });
            ui.end_row();

            ui.label(tr(l, "ui_style"));
            let prev_style = self.cfg.ui_style.clone();
            egui::ComboBox::from_id_salt("ui_style_box")
                .selected_text(&self.cfg.ui_style)
                .show_ui(ui, |ui| {
                    for opt in ["auto", "glass", "native", "minimal"] {
                        ui.selectable_value(&mut self.cfg.ui_style, opt.into(), opt);
                    }
                });
            if self.cfg.ui_style != prev_style {
                self.theme = self.bridge.detect_theme(&self.cfg.ui_style);
                self.theme.apply_to_egui(ui.ctx());
            }
            ui.end_row();

            if !self.cfg.profiles.is_empty() {
                ui.label(tr(l, "profile"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("prof_box")
                        .selected_text(&self.selected_profile)
                        .show_ui(ui, |ui| {
                            for name in self.cfg.profiles.keys() {
                                ui.selectable_value(&mut self.selected_profile, name.clone(), name);
                            }
                        });
                    if ui.button(tr(l, "apply_profile")).clicked() && !self.selected_profile.is_empty() {
                        if self.bridge.apply_profile(&self.selected_profile) {
                            self.cfg = self.bridge.get_config();
                            self.status_msg = format!("{}: {}", tr(l, "apply_profile"), self.selected_profile);
                        }
                    }
                });
                ui.end_row();
            }

            ui.label(format!("{} (Meta+Alt+T)", tr(l, "scratchpad")));
            ui.add(egui::TextEdit::singleline(&mut self.scratchpad_cmd_buf).desired_width(480.0));
            ui.end_row();
        });

        ui.add_space(8.0);
        ui.checkbox(&mut self.cfg.auto_tile, tr(l, "auto_tile"));
        ui.checkbox(&mut self.cfg.hide_from_taskbar, tr(l, "hide_taskbar"));
        ui.checkbox(&mut self.cfg.show_osd, tr(l, "show_osd"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.cfg.auto_check_updates, tr(l, "auto_check_updates"));
            if ui.button(tr(l, "check_updates")).clicked() {
                let (info, latest) = crate::updater::check_for_update(true);
                if let Some(u) = info {
                    self.status_msg = format!(
                        "{}: v{} -> v{} ({})",
                        tr(l, "update_available"),
                        u.current_version,
                        u.latest_version,
                        u.release_url
                    );
                    self.state.update_available = Some(u);
                } else if !latest.is_empty() {
                    self.status_msg = format!("{} (v{})", tr(l, "up_to_date"), latest);
                }
            }
        });
        if let Some(ref upd) = self.state.update_available {
            ui.horizontal(|ui| {
                ui.colored_label(
                    self.theme.accent.to_c32(255),
                    format!(
                        "{}: v{} -> v{}",
                        tr(l, "update_available"),
                        upd.current_version,
                        upd.latest_version
                    ),
                );
                if ui.button(tr(l, "update_now")).clicked() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).arg("update-dialog").spawn();
                    }
                }
                ui.hyperlink_to(tr(l, "view_full_changelog"), &upd.release_url);
            });
        }

        ui.add_space(10.0);
        ui.heading(tr(l, "workspaces"));
        let n = self.cfg.num_workspaces;
        for id in 1..=n {
            if !self.cfg.workspaces.iter().any(|w| w.id == id) {
                self.cfg.workspaces.push(WorkspaceConfig {
                    id,
                    name: format!("Workspace {id}"),
                    layout: "tall".into(),
                    on_enter: vec![],
                    on_leave: vec![],
                });
            }
        }
        self.cfg.workspaces.retain(|w| w.id <= n);
        self.cfg.workspaces.sort_by_key(|w| w.id);

        for ws in &mut self.cfg.workspaces {
            ui.horizontal(|ui| {
                ui.label(format!("WS {}:", ws.id));
                ui.text_edit_singleline(&mut ws.name);
                egui::ComboBox::from_id_salt(format!("lay_{}", ws.id))
                    .selected_text(&ws.layout)
                    .show_ui(ui, |ui| {
                        for lay in ["tall", "monocle", "floating"] {
                            ui.selectable_value(&mut ws.layout, lay.into(), lay);
                        }
                    });
            });
        }
    }

    fn ui_autolaunch(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        let mut to_remove: Option<(u32, usize)> = None;
        for ws in &self.cfg.workspaces {
            for (idx, entry) in ws.on_enter.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("WS {} ({}):", ws.id, ws.name));
                    ui.monospace(entry.cmd.join(" "));
                    ui.small(format!("[{}]", entry.effective_match()));
                    if ui.button("▶").clicked() {
                        self.bridge.launch_app(&entry.cmd);
                    }
                    if ui.button(tr(l, "remove")).clicked() {
                        to_remove = Some((ws.id, idx));
                    }
                });
            }
        }
        if let Some((ws_id, idx)) = to_remove {
            if let Some(ws) = self.cfg.workspaces.iter_mut().find(|w| w.id == ws_id) {
                if idx < ws.on_enter.len() {
                    ws.on_enter.remove(idx);
                }
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.new_launch_ws).range(1..=9).prefix("WS "));
            ui.text_edit_singleline(&mut self.new_launch_cmd);
            egui::ComboBox::from_id_salt("app_pick").selected_text("Apps...").show_ui(ui, |ui| {
                for app in &self.apps {
                    if ui.selectable_label(false, format!("{} ({})", app.name, app.r#match)).clicked() {
                        self.new_launch_cmd = app.cmd.join(" ");
                        self.new_launch_match = app.r#match.clone();
                    }
                }
            });
            if ui.button(format!("+ {}", tr(l, "add"))).clicked() {
                if let Ok(cmd) = shell_words::split(&self.new_launch_cmd) {
                    if !cmd.is_empty() {
                        let m = if self.new_launch_match.trim().is_empty() {
                            cmd[0].clone()
                        } else {
                            self.new_launch_match.clone()
                        };
                        if let Some(ws) = self.cfg.workspaces.iter_mut().find(|w| w.id == self.new_launch_ws) {
                            ws.on_enter.push(LaunchEntry { cmd, match_name: None, r#match: m });
                        }
                    }
                }
            }
        });
    }

    fn ui_rules(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        let mut del_idx = None;
        for (i, r) in self.cfg.rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut r.r#match);
                ui.add(egui::DragValue::new(&mut r.screen).range(0..=4).prefix("S"));
                ui.add(egui::DragValue::new(&mut r.ws).range(1..=9).prefix("WS "));
                if ui.button(tr(l, "remove")).clicked() {
                    del_idx = Some(i);
                }
            });
        }
        if let Some(i) = del_idx {
            self.cfg.rules.remove(i);
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_rule_match);
            ui.add(egui::DragValue::new(&mut self.new_rule_screen).range(0..=4).prefix("S"));
            ui.add(egui::DragValue::new(&mut self.new_rule_ws).range(1..=9).prefix("WS "));
            if ui.button(format!("+ {}", tr(l, "add"))).clicked() && !self.new_rule_match.trim().is_empty() {
                self.cfg.rules.push(WindowRule {
                    r#match: self.new_rule_match.trim().to_string(),
                    screen: self.new_rule_screen,
                    ws: self.new_rule_ws,
                });
                self.new_rule_match.clear();
            }
        });
    }

    fn ui_windows(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        ui.horizontal(|ui| {
            if ui.button(format!("↻ {}", tr(l, "refresh"))).clicked() {
                self.state = self.bridge.get_state();
            }
            ui.add(egui::DragValue::new(&mut self.move_screen).range(0..=4).prefix("→ S"));
            ui.add(egui::DragValue::new(&mut self.move_ws).range(1..=9).prefix("WS "));
        });
        ui.separator();

        if self.state.windows.is_empty() {
            ui.label(tr(l, "no_windows"));
            return;
        }
        let wins = self.state.windows.clone();
        for w in wins {
            ui.horizontal(|ui| {
                let status = if w.user_minimized {
                    tr(l, "user_minimized")
                } else if w.minimized {
                    tr(l, "hidden")
                } else {
                    tr(l, "visible")
                };
                ui.monospace(format!("[S{} WS{} {}]", w.screen, w.ws, status));
                ui.label(format!("{} — {}", w.resource_class, w.caption));
                if ui.button(tr(l, "move")).clicked() {
                    self.bridge.send_cmd(json!({
                        "action": "move_window",
                        "id": w.id,
                        "screen": self.move_screen,
                        "ws": self.move_ws
                    }));
                    self.state = self.bridge.get_state();
                }
                if ui.button(tr(l, "make_rule")).clicked() {
                    self.cfg.rules.push(WindowRule {
                        r#match: w.resource_class.clone(),
                        screen: self.move_screen,
                        ws: self.move_ws,
                    });
                    self.tab = Tab::Rules;
                }
            });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JumpCategory {
    Windows,
    Workspaces,
    Actions,
}

#[derive(Debug, Clone)]
enum JumpGlyph {
    Monogram(char, egui::Color32),
    WorkspaceLayout(String),
    ActionScratchpad,
    ActionSwap,
    ActionLayout,
}

#[derive(Debug, Clone)]
struct JumpEntry {
    category: JumpCategory,
    glyph: JumpGlyph,
    title: String,
    subtitle: String,
    /// Optional status dot: Some(true) = visible (green), Some(false) = hidden (muted)
    visible_dot: Option<bool>,
    /// Right-aligned soft metadata pill (e.g. "S1 · W2" or "tall")
    meta_pill: String,
    /// Right-aligned keycap badge (e.g. "1", "Alt+S")
    keycap: String,
    search_blob: String,
    payload: Value,
}

struct JumpApp {
    lang: Lang,
    theme: OsTheme,
    bridge: SyncBridge,
    query: String,
    entries: Vec<JumpEntry>,
    selected: usize,
}

fn app_monogram_color(name: &str) -> egui::Color32 {
    const PALETTE: [egui::Color32; 6] = [
        egui::Color32::from_rgb(56, 189, 248), // sky
        egui::Color32::from_rgb(129, 140, 248), // indigo
        egui::Color32::from_rgb(52, 211, 153), // emerald
        egui::Color32::from_rgb(251, 146, 60), // orange
        egui::Color32::from_rgb(244, 114, 182), // pink
        egui::Color32::from_rgb(167, 139, 250), // violet
    ];
    let hash: usize = name
        .to_lowercase()
        .bytes()
        .enumerate()
        .fold(0usize, |acc, (i, b)| acc.wrapping_mul(37).wrapping_add((b as usize) ^ (i * 17)));
    PALETTE[hash % PALETTE.len()]
}

fn clean_app_display(cls: &str, caption: &str) -> (String, String) {
    let raw_app = cls
        .rsplit('.')
        .next()
        .unwrap_or(cls)
        .trim_end_matches(".exe")
        .trim();
    let app_title = if raw_app.is_empty() {
        caption.trim().to_string()
    } else {
        let mut chs = raw_app.chars();
        match chs.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chs.as_str()),
            None => String::new(),
        }
    };
    let cap = caption.trim();
    if cap.is_empty() || cap.eq_ignore_ascii_case(&app_title) || cap.eq_ignore_ascii_case(raw_app) {
        (app_title, String::new())
    } else {
        (app_title, cap.to_string())
    }
}

impl JumpApp {
    fn new(bridge: SyncBridge, theme: OsTheme) -> Self {
        let lang = Lang::detect();
        let state = bridge.get_state();
        let mut entries = Vec::new();

        for w in &state.windows {
            let (title, subtitle) = clean_app_display(&w.resource_class, &w.caption);
            let initial = title
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('W')
                .to_ascii_uppercase();
            let col = app_monogram_color(&w.resource_class);
            let pill = format!("S{} · W{}", w.screen + 1, w.ws);
            let search_blob = format!("{} {} {} {}", title, subtitle, w.resource_class, pill).to_lowercase();
            entries.push(JumpEntry {
                category: JumpCategory::Windows,
                glyph: JumpGlyph::Monogram(initial, col),
                title,
                subtitle,
                visible_dot: Some(!w.minimized),
                meta_pill: pill,
                keycap: String::new(),
                search_blob,
                payload: json!({"action": "focus_window", "id": w.id, "winId": w.id}),
            });
        }

        for ws in &state.workspaces {
            let search_blob = format!("workspace {} {} {}", ws.id, ws.name, ws.layout).to_lowercase();
            entries.push(JumpEntry {
                category: JumpCategory::Workspaces,
                glyph: JumpGlyph::WorkspaceLayout(ws.layout.clone()),
                title: ws.name.clone(),
                subtitle: String::new(),
                visible_dot: None,
                meta_pill: ws.layout.clone(),
                keycap: ws.id.to_string(),
                search_blob,
                payload: json!({"action": "switch", "screen": state.focused_screen, "ws": ws.id}),
            });
        }

        let sp_lbl = tr(lang, "scratchpad").to_string();
        entries.push(JumpEntry {
            category: JumpCategory::Actions,
            glyph: JumpGlyph::ActionScratchpad,
            search_blob: format!("action scratchpad {}", sp_lbl).to_lowercase(),
            title: sp_lbl,
            subtitle: String::new(),
            visible_dot: None,
            meta_pill: String::new(),
            keycap: "Alt+T".into(),
            payload: json!({"action": "toggle_scratchpad"}),
        });

        let sw_lbl = tr(lang, "swap_screens").to_string();
        entries.push(JumpEntry {
            category: JumpCategory::Actions,
            glyph: JumpGlyph::ActionSwap,
            search_blob: format!("action swap screens {}", sw_lbl).to_lowercase(),
            title: sw_lbl,
            subtitle: String::new(),
            visible_dot: None,
            meta_pill: String::new(),
            keycap: "Alt+S".into(),
            payload: json!({"action": "swap_screens"}),
        });

        let ly_lbl = tr(lang, "cycle_layout").to_string();
        entries.push(JumpEntry {
            category: JumpCategory::Actions,
            glyph: JumpGlyph::ActionLayout,
            search_blob: format!("action cycle layout {}", ly_lbl).to_lowercase(),
            title: ly_lbl,
            subtitle: String::new(),
            visible_dot: None,
            meta_pill: String::new(),
            keycap: "Alt+Space".into(),
            payload: json!({"action": "cycle_layout"}),
        });

        Self {
            lang,
            theme,
            bridge,
            query: String::new(),
            entries,
            selected: 0,
        }
    }

    fn paint_search_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
        let r = 6.0;
        let circle_c = egui::pos2(center.x - 1.5, center.y - 1.5);
        painter.circle_stroke(circle_c, r, egui::Stroke::new(1.7_f32, color));
        painter.line_segment(
            [
                egui::pos2(circle_c.x + r * 0.72, circle_c.y + r * 0.72),
                egui::pos2(center.x + 7.0, center.y + 7.0),
            ],
            egui::Stroke::new(1.9_f32, color),
        );
    }

    fn paint_row_glyph(
        painter: &egui::Painter,
        rect: egui::Rect,
        glyph: &JumpGlyph,
        accent: egui::Color32,
        fg: egui::Color32,
        is_dark: bool,
    ) {
        let subtle_bg = if is_dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        } else {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 14)
        };

        match glyph {
            JumpGlyph::Monogram(ch, col) => {
                let tint = egui::Color32::from_rgba_unmultiplied(
                    col.r(),
                    col.g(),
                    col.b(),
                    if is_dark { 64 } else { 52 },
                );
                let stroke_c = egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 145);
                painter.rect(
                    rect,
                    egui::CornerRadius::same(6),
                    tint,
                    egui::Stroke::new(1.0_f32, stroke_c),
                    egui::StrokeKind::Inside,
                );
                let txt_c = if is_dark { egui::Color32::WHITE } else { fg };
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    ch.to_string(),
                    egui::FontId::proportional(13.0),
                    txt_c,
                );
            }
            JumpGlyph::WorkspaceLayout(layout) => {
                painter.rect_filled(rect, egui::CornerRadius::same(6), subtle_bg);
                let inner = rect.shrink(5.5);
                let stroke = egui::Stroke::new(1.2_f32, accent);
                match layout.as_str() {
                    "monocle" => {
                        painter.rect_filled(
                            inner,
                            egui::CornerRadius::same(2),
                            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65),
                        );
                        painter.rect_stroke(inner, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
                    }
                    "floating" => {
                        let back = egui::Rect::from_min_max(
                            inner.min,
                            egui::pos2(inner.max.x - 3.5, inner.max.y - 3.5),
                        );
                        let front = egui::Rect::from_min_max(
                            egui::pos2(inner.min.x + 3.5, inner.min.y + 3.5),
                            inner.max,
                        );
                        painter.rect_stroke(back, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
                        painter.rect_filled(
                            front,
                            egui::CornerRadius::same(2),
                            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 95),
                        );
                    }
                    _ => {
                        // Tall master + 2 stack panes
                        let mid_x = inner.min.x + inner.width() * 0.52;
                        let mid_y = inner.center().y;
                        let left = egui::Rect::from_min_max(inner.min, egui::pos2(mid_x - 1.0, inner.max.y));
                        let tr = egui::Rect::from_min_max(
                            egui::pos2(mid_x + 1.0, inner.min.y),
                            egui::pos2(inner.max.x, mid_y - 1.0),
                        );
                        let br = egui::Rect::from_min_max(
                            egui::pos2(mid_x + 1.0, mid_y + 1.0),
                            inner.max,
                        );
                        let dim = egui::Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 150);
                        painter.rect_filled(left, egui::CornerRadius::same(1), accent);
                        painter.rect_filled(tr, egui::CornerRadius::same(1), dim);
                        painter.rect_filled(br, egui::CornerRadius::same(1), dim);
                    }
                }
            }
            JumpGlyph::ActionScratchpad => {
                painter.rect_filled(rect, egui::CornerRadius::same(6), subtle_bg);
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    ">_",
                    egui::FontId::monospace(11.0),
                    accent,
                );
            }
            JumpGlyph::ActionSwap => {
                painter.rect_filled(rect, egui::CornerRadius::same(6), subtle_bg);
                let c = rect.center();
                let st = egui::Stroke::new(1.4_f32, accent);
                painter.line_segment([egui::pos2(c.x - 5.5, c.y - 2.5), egui::pos2(c.x + 5.5, c.y - 2.5)], st);
                painter.line_segment([egui::pos2(c.x + 2.5, c.y - 5.0), egui::pos2(c.x + 5.5, c.y - 2.5)], st);
                painter.line_segment([egui::pos2(c.x - 5.5, c.y + 2.5), egui::pos2(c.x + 5.5, c.y + 2.5)], st);
                painter.line_segment([egui::pos2(c.x - 2.5, c.y + 5.0), egui::pos2(c.x - 5.5, c.y + 2.5)], st);
            }
            JumpGlyph::ActionLayout => {
                painter.rect_filled(rect, egui::CornerRadius::same(6), subtle_bg);
                let inner = rect.shrink(6.0);
                let c = inner.center();
                let s = egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 210);
                for (rx, ry) in [(inner.min.x, inner.min.y), (c.x + 1.0, inner.min.y), (inner.min.x, c.y + 1.0), (c.x + 1.0, c.y + 1.0)] {
                    let cell = egui::Rect::from_min_size(egui::pos2(rx, ry), egui::vec2(inner.width() * 0.42, inner.height() * 0.42));
                    painter.rect_filled(cell, egui::CornerRadius::same(1), s);
                }
            }
        }
    }

    fn paint_pill(
        painter: &egui::Painter,
        right_x: f32,
        center_y: f32,
        text: &str,
        bg: egui::Color32,
        border: egui::Color32,
        txt_col: egui::Color32,
    ) -> f32 {
        let galley = painter.layout_no_wrap(
            text.to_string(),
            egui::FontId::proportional(11.0),
            txt_col,
        );
        let pad_x = 7.0;
        let w = galley.size().x + pad_x * 2.0;
        let h = 20.0;
        let rect = egui::Rect::from_min_size(egui::pos2(right_x - w, center_y - h * 0.5), egui::vec2(w, h));
        painter.rect(
            rect,
            egui::CornerRadius::same(5),
            bg,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(rect.min.x + pad_x, center_y - galley.size().y * 0.5),
            galley,
            txt_col,
        );
        rect.min.x - 6.0
    }
}

impl eframe::App for JumpApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.theme.is_transparent() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.window_fill().to_normalized_gamma_f32()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let l = self.lang;
        let is_dark = self.theme.color_scheme == crate::theme::ColorScheme::Dark;
        let fg = self.theme.fg.to_c32(255);
        let muted = self.theme.muted_fg.to_c32(255);
        let accent = self.theme.accent_accessible();
        let hairline = if is_dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 24)
        };
        let pill_bg = if is_dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 20)
        } else {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 14)
        };
        let pill_border = if is_dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 34)
        } else {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 32)
        };
        let pill_fg = if is_dark {
            egui::Color32::from_rgb(206, 214, 224)
        } else {
            egui::Color32::from_rgb(66, 74, 86)
        };
        let keycap_bg = if is_dark {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 240)
        };

        let q = self.query.trim().to_lowercase();
        let filtered: Vec<JumpEntry> = self
            .entries
            .iter()
            .filter(|e| q.is_empty() || e.search_blob.contains(&q))
            .cloned()
            .collect();

        if self.selected >= filtered.len() {
            self.selected = 0;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) && !filtered.is_empty() {
            self.selected = (self.selected + 1) % filtered.len();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) && !filtered.is_empty() {
            self.selected = (self.selected + filtered.len() - 1) % filtered.len();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(entry) = filtered.get(self.selected) {
                self.bridge.send_cmd(entry.payload.clone());
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let panel_frame = egui::Frame::NONE
            .fill(self.theme.window_bg.to_c32(self.theme.surface_alpha));

        // Slim Footer Bar
        egui::Panel::bottom("jump_footer")
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.panel_bg.to_c32(if self.theme.is_transparent() { 215 } else { 255 }))
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| {
                let top_y = ui.max_rect().min.y - 8.0;
                ui.painter().line_segment(
                    [egui::pos2(0.0, top_y), egui::pos2(ui.ctx().viewport_rect().max.x, top_y)],
                    egui::Stroke::new(1.0_f32, hairline),
                );
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} results", filtered.len()))
                            .size(11.0)
                            .color(muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (hint, key) in [("Close", "Esc"), ("Open", "Enter"), ("Navigate", "Up/Down")] {
                            ui.label(egui::RichText::new(hint).size(11.0).color(muted));
                            egui::Frame::NONE
                                .fill(keycap_bg)
                                .stroke(egui::Stroke::new(1.0_f32, pill_border))
                                .corner_radius(egui::CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(key).size(10.5).color(fg));
                                });
                            ui.add_space(6.0);
                        }
                    });
                });
            });

        // Borderless Spotlight Search Header
        egui::Panel::top("jump_search_header")
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.window_bg.to_c32(self.theme.surface_alpha))
                    .inner_margin(egui::Margin::symmetric(20, 13)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 26.0), egui::Sense::hover());
                    Self::paint_search_icon(ui.painter(), icon_rect.center(), muted);
                    ui.add_space(7.0);

                    let avail = ui.available_width().max(180.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .frame(egui::Frame::NONE)
                            .font(egui::FontId::proportional(17.0))
                            .desired_width(avail)
                            .hint_text(
                                egui::RichText::new(tr(l, "search_placeholder"))
                                    .size(17.0)
                                    .color(muted),
                            ),
                    );
                    resp.request_focus();
                });
                let btm = ui.max_rect().max.y + 13.0;
                ui.painter().line_segment(
                    [egui::pos2(0.0, btm), egui::pos2(ui.ctx().viewport_rect().max.x, btm)],
                    egui::Stroke::new(1.0_f32, hairline),
                );
            });

        // Grouped Results List (seamless unified surface, crisp outer border painted on viewport)
        egui::CentralPanel::default()
            .frame(panel_frame.inner_margin(egui::Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut last_cat: Option<JumpCategory> = None;
                        let mut clicked_payload: Option<Value> = None;

                        for (idx, entry) in filtered.iter().enumerate() {
                            if last_cat != Some(entry.category) {
                                if last_cat.is_some() {
                                    ui.add_space(8.0);
                                }
                                let header_txt = match entry.category {
                                    JumpCategory::Windows => tr(l, "tab_windows").to_uppercase(),
                                    JumpCategory::Workspaces => {
                                        let w = tr(l, "workspaces");
                                        if w.is_empty() || w == "workspaces" {
                                            "WORKSPACES".to_string()
                                        } else {
                                            w.to_uppercase()
                                        }
                                    }
                                    JumpCategory::Actions => "ACTIONS".to_string(),
                                };
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new(header_txt)
                                            .size(10.5)
                                            .color(muted)
                                            .strong(),
                                    );
                                });
                                ui.add_space(3.0);
                                last_cat = Some(entry.category);
                            }

                            let is_sel = idx == self.selected;
                            let row_h = 38.0;
                            let row_w = ui.available_width();
                            let (row_rect, resp) =
                                ui.allocate_exact_size(egui::vec2(row_w, row_h), egui::Sense::click());

                            if resp.hovered() {
                                self.selected = idx;
                            }
                            if resp.clicked() {
                                clicked_payload = Some(entry.payload.clone());
                            }

                            let painter = ui.painter();
                            if is_sel {
                                let wash = egui::Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    if is_dark { 40 } else { 28 },
                                );
                                let border = egui::Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    if is_dark { 85 } else { 75 },
                                );
                                painter.rect(
                                    row_rect,
                                    egui::CornerRadius::same(8),
                                    wash,
                                    egui::Stroke::new(1.0_f32, border),
                                    egui::StrokeKind::Inside,
                                );
                                // Crisp 3px accent bar on left edge
                                let bar = egui::Rect::from_min_size(
                                    egui::pos2(row_rect.min.x + 3.0, row_rect.min.y + 8.0),
                                    egui::vec2(3.0, row_rect.height() - 16.0),
                                );
                                painter.rect_filled(bar, egui::CornerRadius::same(2), accent);
                            }

                            // 1. Left 24x24 icon badge (aligned vertically with magnifying glass & headers)
                            let icon_rect = egui::Rect::from_min_size(
                                egui::pos2(row_rect.min.x + 12.0, row_rect.center().y - 12.0),
                                egui::vec2(24.0, 24.0),
                            );
                            Self::paint_row_glyph(painter, icon_rect, &entry.glyph, accent, fg, is_dark);

                            // 2. Right-aligned metadata pills, keycaps & status dot (painted right-to-left)
                            let mut right_x = row_rect.max.x - 10.0;
                            let cy = row_rect.center().y;

                            if !entry.keycap.is_empty() {
                                right_x = Self::paint_pill(
                                    painter,
                                    right_x,
                                    cy,
                                    &entry.keycap,
                                    keycap_bg,
                                    pill_border,
                                    fg,
                                );
                            }
                            if !entry.meta_pill.is_empty() {
                                let p_bg = if is_sel {
                                    if is_dark {
                                        egui::Color32::from_rgba_unmultiplied(15, 23, 36, 175)
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 225)
                                    }
                                } else {
                                    pill_bg
                                };
                                let p_fg = if is_sel { fg } else { pill_fg };
                                right_x = Self::paint_pill(
                                    painter,
                                    right_x,
                                    cy,
                                    &entry.meta_pill,
                                    p_bg,
                                    pill_border,
                                    p_fg,
                                );
                            }
                            if let Some(is_vis) = entry.visible_dot {
                                let dot_col = if is_vis {
                                    egui::Color32::from_rgb(52, 211, 153)
                                } else if is_sel {
                                    pill_fg
                                } else {
                                    muted
                                };
                                let dot_c = egui::pos2(right_x - 6.0, cy);
                                painter.circle_filled(dot_c, 3.5, dot_col);
                                right_x -= 18.0;
                            }

                            // 3. Center-left primary title + optional muted subtitle (strictly aligned!)
                            let text_x = icon_rect.max.x + 11.0;
                            let max_text_w = (right_x - text_x - 8.0).max(40.0);
                            let title_col = if is_sel && is_dark { egui::Color32::WHITE } else { fg };
                            let sub_col = if is_sel { pill_fg } else { muted };
                            let title_galley = painter.layout_no_wrap(
                                entry.title.clone(),
                                egui::FontId::proportional(14.0),
                                title_col,
                            );
                            let title_w = title_galley.size().x;
                            let clip_rect = egui::Rect::from_min_max(
                                egui::pos2(text_x, row_rect.min.y),
                                egui::pos2(text_x + max_text_w, row_rect.max.y),
                            );
                            let clipped = painter.with_clip_rect(clip_rect);
                            clipped.galley(
                                egui::pos2(text_x, cy - title_galley.size().y * 0.5),
                                title_galley,
                                title_col,
                            );

                            if !entry.subtitle.is_empty() && title_w + 18.0 < max_text_w {
                                let sub_galley = clipped.layout_no_wrap(
                                    entry.subtitle.clone(),
                                    egui::FontId::proportional(12.5),
                                    sub_col,
                                );
                                clipped.galley(
                                    egui::pos2(text_x + title_w + 9.0, cy - sub_galley.size().y * 0.5),
                                    sub_galley,
                                    sub_col,
                                );
                            }

                            ui.add_space(2.0);
                        }
                        ui.add_space(6.0);

                        if let Some(payload) = clicked_payload {
                            self.bridge.send_cmd(payload);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
            });

        // Subtle crisp 1px outer frame around entire frameless Spotlight window
        let screen = ctx.viewport_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("jump_outer_frame"),
        ))
            .rect_stroke(
                screen.shrink(0.5),
                egui::CornerRadius::ZERO,
                egui::Stroke::new(
                    1.0_f32,
                    if is_dark {
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 42)
                    },
                ),
                egui::StrokeKind::Inside,
            );
    }
}

pub fn run_config_gui() -> Result<()> {
    let bridge = SyncBridge::new()?;
    let cfg = bridge.get_config();
    let theme = bridge.detect_theme(&cfg.ui_style);
    let title = tr(Lang::detect(), "settings_title").to_string();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([820.0, 640.0])
        .with_icon(std::sync::Arc::new(crate::icon::egui_icon_data()));
    if theme.is_transparent() {
        vp = vp.with_transparent(true);
        crate::theme::request_kwin_blur_behind(&title);
    }
    crate::theme::apply_windows_dwm_chrome(&title, &theme, false);
    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            theme.apply_to_egui(&cc.egui_ctx);
            Ok(Box::new(ConfigApp::new(bridge, theme)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}

pub fn run_jump_gui() -> Result<()> {
    let bridge = SyncBridge::new()?;
    let cfg = bridge.get_config();
    let theme = bridge.detect_theme(&cfg.ui_style);
    let title = tr(Lang::detect(), "jump_title").to_string();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([620.0, 480.0])
        .with_icon(std::sync::Arc::new(crate::icon::egui_icon_data()))
        .with_decorations(false)
        .with_always_on_top();
    if theme.is_transparent() {
        vp = vp.with_transparent(true);
        crate::theme::request_kwin_blur_behind(&title);
    }
    crate::theme::apply_windows_dwm_chrome(&title, &theme, true);
    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            theme.apply_to_egui(&cc.egui_ctx);
            Ok(Box::new(JumpApp::new(bridge, theme)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}

// ---------------------------------------------------------------------------
// Interactive Update Prompt Popup (with inline Changelog & 1-click self-update)
// ---------------------------------------------------------------------------

enum UpdateState {
    Idle,
    Running(std::sync::mpsc::Receiver<std::result::Result<(), String>>),
    Done,
    Failed(String),
}

struct UpdateDialogApp {
    lang: Lang,
    theme: OsTheme,
    info: crate::updater::UpdateInfo,
    state: UpdateState,
}

impl eframe::App for UpdateDialogApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.theme.is_transparent() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.window_fill().to_normalized_gamma_f32()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let l = self.lang;
        let fg = self.theme.fg.to_c32(255);
        let accent = self.theme.accent_accessible();
        let on_accent = egui::Color32::WHITE;

        // Poll background installer if running
        let mut next_state: Option<UpdateState> = None;
        if let UpdateState::Running(ref rx) = self.state {
            if let Ok(res) = rx.try_recv() {
                next_state = Some(match res {
                    Ok(()) => UpdateState::Done,
                    Err(e) => UpdateState::Failed(e),
                });
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
        }
        if let Some(ns) = next_state {
            self.state = ns;
        }

        egui::Panel::bottom("upd_footer").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let busy = matches!(self.state, UpdateState::Running(_));
                let done = matches!(self.state, UpdateState::Done);

                if !done {
                    let primary = egui::Button::new(
                        egui::RichText::new(tr(l, "update_now"))
                            .color(on_accent)
                            .strong(),
                    )
                    .fill(accent);
                    if ui.add_enabled(!busy, primary).clicked() {
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let r = crate::updater::run_self_update()
                                .map(|_| ())
                                .map_err(|e| e.to_string());
                            let _ = tx.send(r);
                        });
                        self.state = UpdateState::Running(rx);
                    }

                    if ui.add_enabled(!busy, egui::Button::new(tr(l, "later"))).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr(l, "skip_version")))
                            .clicked()
                        {
                            crate::updater::dismiss_version(&self.info.latest_version);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                } else if ui.button(tr(l, "close")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(4.0);
            ui.heading(egui::RichText::new(tr(l, "update_prompt_title")).color(fg));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "v{}  ->  v{}",
                        self.info.current_version, self.info.latest_version
                    ))
                    .color(fg)
                    .strong(),
                );
                ui.separator();
                ui.hyperlink_to(
                    egui::RichText::new(tr(l, "view_full_changelog"))
                        .color(accent)
                        .underline(),
                    &self.info.release_url,
                );
            });
            ui.add_space(6.0);
            ui.label(tr(l, "update_prompt_ask"));
            ui.add_space(8.0);

            ui.label(egui::RichText::new(tr(l, "changelog")).color(fg).strong());
            ui.add_space(4.0);
            let avail_h = (ui.available_height() - 28.0).max(120.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .min_scrolled_height(avail_h)
                    .max_height(avail_h)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let notes = if self.info.changelog.trim().is_empty() {
                            self.info.release_url.as_str()
                        } else {
                            self.info.changelog.as_str()
                        };
                        ui.label(notes);
                    });
            });

            ui.add_space(6.0);
            match &self.state {
                UpdateState::Idle => {}
                UpdateState::Running(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr(l, "updating"));
                    });
                }
                UpdateState::Done => {
                    ui.colored_label(
                        accent,
                        egui::RichText::new(tr(l, "updated_ok")).color(accent).strong(),
                    );
                }
                UpdateState::Failed(err) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 60, 60), err);
                }
            }
        });
    }
}

pub fn run_update_dialog() -> Result<()> {
    let (maybe_info, _) = crate::updater::check_for_update(false);
    let Some(info) = maybe_info else {
        return Ok(());
    };
    let bridge = SyncBridge::new()?;
    let cfg = bridge.get_config();
    let theme = bridge.detect_theme(&cfg.ui_style);
    let lang = Lang::detect();
    let title = tr(lang, "update_prompt_title").to_string();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([560.0, 380.0])
        .with_icon(std::sync::Arc::new(crate::icon::egui_icon_data()))
        .with_always_on_top();
    if theme.is_transparent() {
        vp = vp.with_transparent(true);
        crate::theme::request_kwin_blur_behind(&title);
    }
    crate::theme::apply_windows_dwm_chrome(&title, &theme, true);
    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            theme.apply_to_egui(&cc.egui_ctx);
            Ok(Box::new(UpdateDialogApp {
                lang,
                theme,
                info,
                state: UpdateState::Idle,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}
