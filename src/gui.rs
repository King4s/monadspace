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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let l = self.lang;
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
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

        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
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

        egui::CentralPanel::default().show(ctx, |ui| {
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

struct JumpApp {
    lang: Lang,
    bridge: SyncBridge,
    query: String,
    entries: Vec<(String, Value)>,
    selected: usize,
}

impl JumpApp {
    fn new(bridge: SyncBridge) -> Self {
        let lang = Lang::detect();
        let state = bridge.get_state();
        let mut entries = Vec::new();
        for w in &state.windows {
            let vis = if w.minimized { tr(lang, "hidden") } else { tr(lang, "visible") };
            entries.push((
                format!("[S{} WS {} · {}] {} — {}", w.screen + 1, w.ws, vis, w.resource_class, w.caption),
                json!({"action": "focus_window", "id": w.id}),
            ));
        }
        for ws in &state.workspaces {
            entries.push((
                format!("[{} {}] {} ({})", tr(lang, "workspace"), ws.id, ws.name, ws.layout),
                json!({"action": "switch", "screen": state.focused_screen, "ws": ws.id}),
            ));
        }
        entries.push((format!("[Action] {}", tr(lang, "scratchpad")), json!({"action": "toggle_scratchpad"})));
        entries.push((format!("[Action] {}", tr(lang, "swap_screens")), json!({"action": "swap_screens"})));
        entries.push((format!("[Action] {}", tr(lang, "cycle_layout")), json!({"action": "cycle_layout"})));

        Self {
            lang,
            bridge,
            query: String::new(),
            entries,
            selected: 0,
        }
    }
}

impl eframe::App for JumpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let l = self.lang;
        let q = self.query.trim().to_lowercase();
        let filtered: Vec<(String, Value)> = self
            .entries
            .iter()
            .filter(|(label, _)| q.is_empty() || label.to_lowercase().contains(&q))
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
            if let Some((_, payload)) = filtered.get(self.selected) {
                self.bridge.send_cmd(payload.clone());
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(10, 7))
                    .hint_text(tr(l, "search_placeholder")),
            );
            resp.request_focus();
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (i, (label, payload)) in filtered.iter().enumerate() {
                        if ui.selectable_label(i == self.selected, label).clicked() {
                            self.bridge.send_cmd(payload.clone());
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                });
            });
        });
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
        .with_inner_size([540.0, 440.0])
        .with_icon(std::sync::Arc::new(crate::icon::egui_icon_data()))
        .with_decorations(false)
        .with_always_on_top();
    if theme.is_transparent() {
        vp = vp.with_transparent(true);
        crate::theme::request_kwin_blur_behind(&title);
    }
    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };
    eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            theme.apply_to_egui(&cc.egui_ctx);
            Ok(Box::new(JumpApp::new(bridge)))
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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

        egui::TopBottomPanel::bottom("upd_footer").show(ctx, |ui| {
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

        egui::CentralPanel::default().show(ctx, |ui| {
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
