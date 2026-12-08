//! Cloudflare × shadcn/ui dark studio interface for stock `unfr0zen` Lua themes.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::deploy::{self, SshConfig};
use crate::engine::soft::Renderer;
use crate::engine::theme::{diagnostic, Theme};
use crate::sim::{
    circular_rgba, export_showcase_grid, render_to_rgba, save_png, validate_theme, CheckReport, SimState, CONDITIONS,
    DIAL_320, DIAL_480, SCENE_PRESETS,
};

// Cloudflare × shadcn/ui dark neutral zinc palette + Cloudflare orange accent.
const BG_CANVAS: Color32 = Color32::from_rgb(9, 9, 11); // zinc-950
const BG_PANEL: Color32 = Color32::from_rgb(12, 12, 14);
const BG_CARD: Color32 = Color32::from_rgb(17, 17, 20);
const BG_MUTED: Color32 = Color32::from_rgb(24, 24, 27); // zinc-900
const BG_HOVER: Color32 = Color32::from_rgb(34, 34, 38);
const BG_ACTIVE: Color32 = Color32::from_rgb(39, 39, 42); // zinc-800
const BORDER: Color32 = Color32::from_rgb(39, 39, 42); // zinc-800
const BORDER_STRONG: Color32 = Color32::from_rgb(63, 63, 70); // zinc-700
const TEXT_PRIMARY: Color32 = Color32::from_rgb(250, 250, 250); // zinc-50
const TEXT_SECONDARY: Color32 = Color32::from_rgb(161, 161, 170); // zinc-400
const TEXT_MUTED: Color32 = Color32::from_rgb(113, 113, 122); // zinc-500

const CF_ORANGE: Color32 = Color32::from_rgb(246, 130, 31);
const CF_ORANGE_HOVER: Color32 = Color32::from_rgb(255, 148, 56);
const CF_ORANGE_TINT: Color32 = Color32::from_rgba_premultiplied(44, 24, 9, 255);
const SEMANTIC_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
const SEMANTIC_AMBER: Color32 = Color32::from_rgb(234, 179, 8);
const SEMANTIC_RED: Color32 = Color32::from_rgb(239, 68, 68);

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    General,
    System,
    Advanced,
}

#[derive(Clone)]
pub struct ThemeSource {
    pub label: String,
    pub dir: PathBuf,
}

#[derive(Clone)]
enum AsyncStatus {
    Idle,
    Busy(String),
    Ok(String),
    Err(String),
}

fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();
    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(path).spawn();
}

pub fn discover_themes(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("theme.lua").is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    names
}

fn dir_stamp(dir: &Path) -> Option<SystemTime> {
    let mut latest: Option<SystemTime> = None;
    fn walk(path: &Path, latest: &mut Option<SystemTime>) {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    walk(&p, latest);
                } else if let Ok(modified) = meta.modified() {
                    if latest.is_none_or(|prev| modified > prev) {
                        *latest = Some(modified);
                    }
                }
            }
        }
    }
    walk(dir, &mut latest);
    latest
}

pub fn apply_shadcn_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.faint_bg_color = BG_MUTED;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = CF_ORANGE_TINT;
    visuals.selection.stroke = Stroke::new(1.0, CF_ORANGE);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_MUTED;
    visuals.widgets.inactive.weak_bg_fill = BG_MUTED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, CF_ORANGE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.slider_width = 156.0;
    style.spacing.interact_size.y = 26.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

fn shadcn_card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(12.0).strong().color(TEXT_PRIMARY));
            ui.add_space(6.0);
            body(ui);
        });
    ui.add_space(8.0);
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(TEXT_SECONDARY));
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).strong().color(BG_CANVAS))
        .fill(CF_ORANGE)
        .stroke(Stroke::new(1.0, CF_ORANGE_HOVER))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

fn outline_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).color(TEXT_PRIMARY))
        .fill(BG_MUTED)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

fn chip_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    let (fill, stroke, text_col) = if active {
        (CF_ORANGE_TINT, Stroke::new(1.0, CF_ORANGE), TEXT_PRIMARY)
    } else {
        (BG_MUTED, Stroke::new(1.0, BORDER), TEXT_SECONDARY)
    };
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(text_col))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

fn segment_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    let (fill, stroke, text_col) = if active {
        (BG_ACTIVE, Stroke::new(1.0, BORDER_STRONG), TEXT_PRIMARY)
    } else {
        (Color32::TRANSPARENT, Stroke::NONE, TEXT_SECONDARY)
    };
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(text_col))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(5));
    ui.add(btn)
}

fn temp_slider(ui: &mut egui::Ui, sim: &SimState, temp_c: &mut f32, min_c: f32, max_c: f32, label: &str) -> bool {
    let mut shown = sim.to_shown_exact(*temp_c);
    let min_s = sim.to_shown_exact(min_c);
    let max_s = sim.to_shown_exact(max_c);
    let step = if sim.unit_f { 1.0 } else { 0.5 };
    let decimals = if sim.unit_f { 0 } else { 1 };
    let resp = ui.add(
        egui::Slider::new(&mut shown, min_s..=max_s)
            .step_by(step)
            .fixed_decimals(decimals)
            .suffix(sim.unit_suffix())
            .text(label),
    );
    if resp.changed() {
        *temp_c = sim.from_shown(shown).clamp(min_c, max_c);
        return true;
    }
    false
}

pub struct StudioApp {
    sources: Vec<ThemeSource>,
    source_idx: usize,
    available: Vec<String>,
    selected: String,
    theme: Option<Theme>,
    error: Option<String>,
    renderer: Renderer,
    renderer_px: u32,
    texture: Option<egui::TextureHandle>,
    started: Instant,
    last_watch: Instant,
    last_stamp: Option<SystemTime>,
    sim: SimState,
    active_preset: String,
    tab: InspectorTab,
    nudge: f32,
    changed_screen: f64,
    changed_target: f64,
    turned_target: f64,
    animating: bool,
    wake_at: Option<f64>,
    last_frame_ms: f32,
    smooth_frame_ms: f32,
    reload_count: u32,
    toast: Option<(String, Instant)>,
    ssh: SshConfig,
    ssh_port_str: String,
    deploy_status: Arc<Mutex<AsyncStatus>>,
    check_report: Option<Result<CheckReport, String>>,
    top_pill_w: f32,
    bottom_pill_w: f32,
    screenshot_out: Option<PathBuf>,
    screenshot_requested: bool,
    frames_drawn: u32,
    visuals_applied: bool,
}

impl StudioApp {
    pub fn new(sources: Vec<ThemeSource>, initial: Option<String>, screenshot_out: Option<PathBuf>) -> Self {
        let mut source_idx = 0;
        let mut available = sources.first().map_or_else(Vec::new, |s| discover_themes(&s.dir));
        let mut selected = String::new();
        if let Some(ref want) = initial {
            for (i, src) in sources.iter().enumerate() {
                let list = discover_themes(&src.dir);
                if list.contains(want) {
                    source_idx = i;
                    available = list;
                    selected = want.clone();
                    break;
                }
            }
        }
        if selected.is_empty() {
            selected = available
                .iter()
                .find(|n| *n == "solstice")
                .or_else(|| available.first())
                .cloned()
                .unwrap_or_default();
        }
        let ssh = SshConfig::default();
        let ssh_port_str = ssh.port.to_string();
        let mut app = Self {
            sources,
            source_idx,
            available,
            selected,
            theme: None,
            error: None,
            renderer: Renderer::new(DIAL_480, DIAL_480).expect("software renderer"),
            renderer_px: DIAL_480,
            texture: None,
            started: Instant::now(),
            last_watch: Instant::now(),
            last_stamp: None,
            sim: SimState::default(),
            active_preset: "Heating".into(),
            tab: InspectorTab::General,
            nudge: 0.0,
            changed_screen: 0.0,
            changed_target: 0.0,
            turned_target: -100.0,
            animating: true,
            wake_at: None,
            last_frame_ms: 0.0,
            smooth_frame_ms: 0.0,
            reload_count: 0,
            toast: None,
            ssh,
            ssh_port_str,
            deploy_status: Arc::new(Mutex::new(AsyncStatus::Idle)),
            check_report: None,
            top_pill_w: 0.0,
            bottom_pill_w: 0.0,
            screenshot_out,
            screenshot_requested: false,
            frames_drawn: 0,
            visuals_applied: false,
        };
        app.load_selected();
        app
    }

    fn themes_dir(&self) -> &Path {
        &self.sources[self.source_idx].dir
    }

    fn selected_dir(&self) -> PathBuf {
        self.themes_dir().join(&self.selected)
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn ensure_renderer_size(&mut self) {
        if self.renderer_px == self.sim.dial_px {
            return;
        }
        if let Ok(mut next) = Renderer::new(self.sim.dial_px, self.sim.dial_px) {
            if let Some(theme) = &self.theme {
                let _ = next.use_fonts(&theme.fonts);
            }
            self.renderer = next;
            self.renderer_px = self.sim.dial_px;
            self.texture = None;
        }
    }

    fn current_stamp(&self) -> Option<SystemTime> {
        let root = self.themes_dir();
        let a = dir_stamp(&root.join(&self.selected));
        let b = dir_stamp(&root.join("common"));
        match (a, b) {
            (Some(x), Some(y)) => Some(x.max(y)),
            (x, y) => x.or(y),
        }
    }

    fn load_selected(&mut self) {
        self.theme = None;
        self.error = None;
        self.check_report = None;
        self.last_stamp = self.current_stamp();
        let dir = self.selected_dir();
        if !dir.join("theme.lua").is_file() {
            self.error = Some(format!("No theme.lua in {}", dir.display()));
            return;
        }
        match Theme::load(&dir).and_then(|theme| {
            self.renderer.use_fonts(&theme.fonts)?;
            Ok(theme)
        }) {
            Ok(theme) => {
                self.theme = Some(theme);
                self.reload_count += 1;
                let now = self.started.elapsed().as_secs_f64();
                self.changed_screen = now;
                self.animating = true;
            }
            Err(err) => {
                let _ = self.renderer.use_fonts(&[]);
                self.error = Some(err);
            }
        }
    }

    fn trigger_screen_wake(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        self.changed_screen = now;
        self.animating = true;
    }

    fn step_ring(&mut self, dir: f32) {
        let now = self.started.elapsed().as_secs_f64();
        self.turned_target = now;
        self.changed_target = now;
        let step_c = self.sim.step_c();
        if self.sim.mode == "heat-cool" {
            if matches!(self.sim.range_mode, 2 | 4) {
                self.sim.high_c = (self.sim.high_c + dir * step_c).clamp(self.sim.low_c + 1.5, 32.0);
            } else {
                self.sim.low_c = (self.sim.low_c + dir * step_c).clamp(9.0, self.sim.high_c - 1.5);
            }
        } else {
            self.sim.target_c = (self.sim.target_c + dir * step_c).clamp(9.0, 32.0);
        }
        self.nudge = 0.0;
        self.animating = true;
    }

    fn render_dial(&mut self, ctx: &egui::Context) {
        self.sim.sanitize();
        self.ensure_renderer_size();
        let now = self.started.elapsed().as_secs_f64();
        let design = self.theme.as_ref().map_or(480.0, |t| t.design);
        let ui = self.sim.build_ui(
            now,
            design,
            self.nudge,
            self.changed_screen,
            self.changed_target,
            self.turned_target,
        );
        let frame_start = Instant::now();
        self.renderer.begin(self.sim.dial_px as f32, design);

        if let Some(err) = &self.error {
            let mut painter = self.renderer.painter(Path::new(""));
            diagnostic(&mut painter, &ui, &self.selected, err);
            self.animating = false;
            self.wake_at = None;
        } else if let Some(theme) = &self.theme {
            let mut painter = self.renderer.painter(&theme.dir);
            match theme.draw(&mut painter, &ui) {
                Ok(anim) => {
                    self.animating = anim;
                    self.wake_at = theme.wake().map(|d| now + d.as_secs_f64());
                }
                Err(err) => {
                    let _ = self.renderer.use_fonts(&[]);
                    self.renderer.begin(self.sim.dial_px as f32, design);
                    let mut diag_painter = self.renderer.painter(Path::new(""));
                    diagnostic(&mut diag_painter, &ui, &self.selected, &err);
                    self.error = Some(err);
                    self.animating = false;
                }
            }
        }
        self.last_frame_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        self.smooth_frame_ms = if self.smooth_frame_ms <= 0.01 {
            self.last_frame_ms
        } else {
            self.smooth_frame_ms * 0.82 + self.last_frame_ms * 0.18
        };

        let px = self.sim.dial_px;
        let rgba = circular_rgba(self.renderer.pixmap.data(), px, true);
        let image = egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], &rgba);
        match &mut self.texture {
            Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("nest-dial", image, egui::TextureOptions::LINEAR)),
        }
    }

    fn save_current_png(&mut self) {
        let Some(theme) = &self.theme else {
            self.set_toast("No active theme to export");
            return;
        };
        let px = self.sim.dial_px;
        let default_name = format!("{}-{}-{}-{}px.png", self.selected, self.sim.mode, self.sim.hvac, px);
        let Some(out) = rfd::FileDialog::new()
            .set_title("Save Theme Snapshot PNG")
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        else {
            return;
        };
        let now = self.started.elapsed().as_secs_f64();
        let ui = self.sim.build_ui(
            now,
            theme.design,
            self.nudge,
            self.changed_screen,
            self.changed_target,
            self.turned_target,
        );
        match render_to_rgba(theme, &mut self.renderer, &ui, px).and_then(|rgba| save_png(&out, &rgba, px, px)) {
            Ok(()) => self.set_toast(format!("Saved {}", out.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.set_toast(format!("Export failed: {e}")),
        }
    }

    fn save_showcase_grid(&mut self) {
        let default_name = format!("{}-showcase.png", self.selected);
        let Some(out) = rfd::FileDialog::new()
            .set_title("Save 2×2 Showcase Grid PNG")
            .set_file_name(&default_name)
            .add_filter("PNG Image", &["png"])
            .save_file()
        else {
            return;
        };
        let dir = self.selected_dir();
        match export_showcase_grid(&dir, &self.sim, &out) {
            Ok(()) => self.set_toast(format!("Saved {}", out.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.set_toast(format!("Grid export failed: {e}")),
        }
    }

    fn save_tarball(&mut self) {
        let default_name = format!("{}.tar.gz", self.selected);
        let Some(out) = rfd::FileDialog::new()
            .set_title("Export Theme Archive")
            .set_file_name(&default_name)
            .add_filter("Gzipped Tar Archive", &["tar.gz", "tgz"])
            .save_file()
        else {
            return;
        };
        let dir = self.selected_dir();
        match deploy::export_tarball(&dir, &self.selected, &out) {
            Ok(saved) => self.set_toast(format!("Exported {}", saved.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.set_toast(e),
        }
    }

    fn run_validation(&mut self) {
        let dir = self.selected_dir();
        let id = self.selected.clone();
        self.check_report = Some(validate_theme(&dir, &id));
    }

    fn spawn_ssh_job(&mut self, busy_msg: String, job: impl FnOnce(SshConfig) -> Result<String, String> + Send + 'static) {
        self.ssh.port = self.ssh_port_str.trim().parse::<u16>().unwrap_or(22);
        let cfg = self.ssh.clone();
        let status = self.deploy_status.clone();
        *status.lock().unwrap() = AsyncStatus::Busy(busy_msg);
        std::thread::spawn(move || {
            let next = match job(cfg) {
                Ok(msg) => AsyncStatus::Ok(msg),
                Err(err) => AsyncStatus::Err(err),
            };
            *status.lock().unwrap() = next;
        });
    }

    fn draw_general_tab(&mut self, ui: &mut egui::Ui) {
        let now = self.started.elapsed().as_secs_f64();

        shadcn_card(ui, "Mode & Activity", |ui| {
            field_label(ui, "Mode");
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                for (id, label) in [
                    ("heat", "Heat"),
                    ("cool", "Cool"),
                    ("heat-cool", "Heat·Cool"),
                    ("eco", "Eco"),
                    ("off", "Off"),
                ] {
                    if chip_button(ui, self.sim.mode == id, label).clicked() {
                        self.sim.mode = id.into();
                        self.active_preset = "Custom".into();
                        self.sim.sanitize();
                    }
                }
            });

            ui.add_space(6.0);
            field_label(ui, "HVAC state");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let allow_heat = self.sim.can_heat && matches!(self.sim.mode.as_str(), "heat" | "heat-cool" | "eco");
                let allow_cool = self.sim.can_cool && matches!(self.sim.mode.as_str(), "cool" | "heat-cool" | "eco");
                if chip_button(ui, self.sim.hvac == "idle", "Idle").clicked() {
                    self.sim.hvac = "idle";
                }
                ui.add_enabled_ui(allow_heat, |ui| {
                    if chip_button(ui, self.sim.hvac == "heating", "Heating").clicked() {
                        self.sim.hvac = "heating";
                    }
                });
                ui.add_enabled_ui(allow_cool, |ui| {
                    if chip_button(ui, self.sim.hvac == "cooling", "Cooling").clicked() {
                        self.sim.hvac = "cooling";
                    }
                });
            });
        });

        shadcn_card(ui, "Temperatures", |ui| {
            if self.sim.mode == "heat-cool" {
                let mut low_c = self.sim.low_c;
                let mut high_c = self.sim.high_c;
                let changed_l = temp_slider(ui, &self.sim, &mut low_c, 9.0, 30.5, "Heat low");
                let changed_h = temp_slider(ui, &self.sim, &mut high_c, 10.5, 32.0, "Cool high");
                if changed_l || changed_h {
                    self.sim.low_c = low_c;
                    self.sim.high_c = high_c.max(low_c + 1.5).min(32.0);
                    self.changed_target = now;
                    self.turned_target = now;
                }
                ui.add_space(4.0);
                field_label(ui, "Dial focus (heat-cool)");
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for (val, label) in [(0, "None"), (1, "Low"), (2, "High"), (3, "Edit L"), (4, "Edit H")] {
                        if chip_button(ui, self.sim.range_mode == val, label).clicked() {
                            self.sim.range_mode = val;
                        }
                    }
                });
            } else {
                let mut target_c = self.sim.target_c;
                if temp_slider(ui, &self.sim, &mut target_c, 9.0, 32.0, "Target") {
                    self.sim.target_c = target_c;
                    self.changed_target = now;
                    self.turned_target = now;
                }
            }
            let mut current_c = self.sim.current_c;
            if temp_slider(ui, &self.sim, &mut current_c, 9.0, 32.0, "Indoor") {
                self.sim.current_c = current_c;
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sim.show_humidity, "");
                ui.add_enabled(
                    self.sim.show_humidity,
                    egui::Slider::new(&mut self.sim.humidity, 10.0..=90.0)
                        .fixed_decimals(0)
                        .suffix("%")
                        .text("Humidity"),
                );
            });
            ui.add(egui::Slider::new(&mut self.sim.time_to_target, 0..=120).suffix("m").text("Time to target"));
        });

        shadcn_card(ui, "Outdoor Weather", |ui| {
            ui.horizontal(|ui| {
                field_label(ui, "Condition");
                egui::ComboBox::from_id_salt("weather_picker")
                    .width(185.0)
                    .selected_text(&self.sim.condition)
                    .show_ui(ui, |ui| {
                        for &c in CONDITIONS {
                            ui.selectable_value(&mut self.sim.condition, c.into(), c);
                        }
                    });
            });
            let has_weather = self.sim.condition != "none";
            ui.add_enabled_ui(has_weather, |ui| {
                let mut outdoor_c = self.sim.outdoor_c;
                if temp_slider(ui, &self.sim, &mut outdoor_c, -20.0, 45.0, "Outdoor") {
                    self.sim.outdoor_c = outdoor_c;
                }
                ui.add(egui::Slider::new(&mut self.sim.outdoor_humidity, 5..=100).suffix("%").text("Humidity"));
                ui.checkbox(&mut self.sim.show_forecast, "Include hourly & daily forecast");
            });
        });
    }

    fn draw_system_tab(&mut self, ui: &mut egui::Ui) {
        shadcn_card(ui, "Clock & Time of Day", |ui| {
            ui.horizontal(|ui| {
                field_label(ui, "Format");
                if chip_button(ui, self.sim.twelve_hour, "12-hour").clicked() {
                    self.sim.twelve_hour = true;
                }
                if chip_button(ui, !self.sim.twelve_hour, "24-hour").clicked() {
                    self.sim.twelve_hour = false;
                }
            });
            ui.add_space(4.0);
            ui.checkbox(&mut self.sim.live_clock, "Use live system clock");
            if !self.sim.live_clock {
                ui.add(egui::Slider::new(&mut self.sim.manual_hour, 0..=23).text("Hour"));
                ui.add(egui::Slider::new(&mut self.sim.manual_minute, 0..=59).text("Minute"));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (label, h, m) in [("Dawn", 6, 40), ("Noon", 13, 0), ("Dusk", 18, 55), ("Night", 23, 15)] {
                    if outline_button(ui, label).clicked() {
                        self.sim.live_clock = false;
                        self.sim.manual_hour = h;
                        self.sim.manual_minute = m;
                    }
                }
            });
        });

        shadcn_card(ui, "Status Flags", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (flag, label) in [
                    (&mut self.sim.leaf_on, "Leaf"),
                    (&mut self.sim.fan_on, "Fan"),
                    (&mut self.sim.early_on, "Early-On"),
                    (&mut self.sim.sunblock, "Sunblock"),
                    (&mut self.sim.aux, "Aux Heat"),
                    (&mut self.sim.emergency, "Emergency"),
                    (&mut self.sim.locked, "PIN Lock"),
                ] {
                    if chip_button(ui, *flag, label).clicked() {
                        *flag = !*flag;
                    }
                }
            });
        });

        shadcn_card(ui, "Eco & Safety Limits", |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sim.eco_low_enabled, "");
                let mut v = self.sim.eco_low_c;
                ui.add_enabled_ui(self.sim.eco_low_enabled, |ui| {
                    if temp_slider(ui, &self.sim, &mut v, 4.5, 21.0, "Eco min") {
                        self.sim.eco_low_c = v;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sim.eco_high_enabled, "");
                let mut v = self.sim.eco_high_c;
                ui.add_enabled_ui(self.sim.eco_high_enabled, |ui| {
                    if temp_slider(ui, &self.sim, &mut v, 24.0, 32.0, "Eco max") {
                        self.sim.eco_high_c = v;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sim.safety_low_enabled, "");
                let mut v = self.sim.safety_low_c;
                ui.add_enabled_ui(self.sim.safety_low_enabled, |ui| {
                    if temp_slider(ui, &self.sim, &mut v, 1.5, 10.0, "Safety min") {
                        self.sim.safety_low_c = v;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sim.safety_high_enabled, "");
                let mut v = self.sim.safety_high_c;
                ui.add_enabled_ui(self.sim.safety_high_enabled, |ui| {
                    if temp_slider(ui, &self.sim, &mut v, 29.0, 38.0, "Safety max") {
                        self.sim.safety_high_c = v;
                    }
                });
            });
            ui.add_space(2.0);
            ui.checkbox(&mut self.sim.safety_active, "Safety shutoff active");
        });

        egui::Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::CollapsingHeader::new(RichText::new("Wiring & Multi-Stage").size(12.0).color(TEXT_SECONDARY))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.sim.can_heat, "Can heat");
                            ui.add_space(8.0);
                            ui.checkbox(&mut self.sim.can_cool, "Can cool");
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            field_label(ui, "Stage");
                            for s in [1u8, 2, 3] {
                                if chip_button(ui, self.sim.stage == s, &format!("{s}")).clicked() {
                                    self.sim.stage = s;
                                }
                            }
                            ui.add_space(10.0);
                            field_label(ui, "Alt");
                            for a in [0u8, 1, 2] {
                                if chip_button(ui, self.sim.alt == a, &format!("{a}")).clicked() {
                                    self.sim.alt = a;
                                }
                            }
                        });
                    });
            });
        ui.add_space(8.0);
    }

    fn draw_advanced_tab(&mut self, ui: &mut egui::Ui) {
        shadcn_card(ui, "Thermostat Deploy (SSH)", |ui| {
            ui.horizontal(|ui| {
                field_label(ui, "Host");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ssh.host)
                        .hint_text("192.168.1.50 or root@host")
                        .desired_width(190.0),
                );
                field_label(ui, "Port");
                ui.add(egui::TextEdit::singleline(&mut self.ssh_port_str).desired_width(42.0));
            });
            ui.horizontal(|ui| {
                field_label(ui, "Pass");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ssh.password)
                        .password(true)
                        .hint_text("unfr0zen (blank = SSH key)")
                        .desired_width(248.0),
                );
            });
            ui.add_space(6.0);

            let status_snapshot = self.deploy_status.lock().unwrap().clone();
            let busy = matches!(status_snapshot, AsyncStatus::Busy(_));
            let has_host = !self.ssh.host.trim().is_empty();
            let can_deploy = has_host && !busy && !self.selected.is_empty();

            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(can_deploy, |ui| {
                    if primary_button(ui, "Deploy & Activate").clicked() {
                        let dir = self.selected_dir();
                        let id = self.selected.clone();
                        self.spawn_ssh_job(format!("Deploying '{id}' over SSH..."), move |cfg| {
                            deploy::deploy_theme(&cfg, &dir, &id)
                        });
                    }
                });
                ui.add_enabled_ui(has_host && !busy, |ui| {
                    if outline_button(ui, "Test SSH").clicked() {
                        self.spawn_ssh_job("Testing SSH connection...".into(), move |cfg| deploy::test_connection(&cfg));
                    }
                    if outline_button(ui, "Switch to Stock").clicked() {
                        self.spawn_ssh_job("Switching thermostat to Stock dial...".into(), move |cfg| {
                            deploy::activate_stock(&cfg)
                        });
                    }
                });
            });

            match status_snapshot {
                AsyncStatus::Idle => {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Pushes to /media/scratch/.unfr0zen/themes/<id> and reloads automatically.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                }
                AsyncStatus::Busy(msg) => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(msg).size(11.5).color(CF_ORANGE));
                }
                AsyncStatus::Ok(msg) => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(msg).size(11.5).color(SEMANTIC_GREEN));
                }
                AsyncStatus::Err(err) => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(SEMANTIC_RED));
                }
            }
        });

        shadcn_card(ui, "Theme Validation", |ui| {
            ui.horizontal(|ui| {
                if outline_button(ui, "Run 12-Scene Check (320px & 480px)").clicked() {
                    self.run_validation();
                }
            });
            match &self.check_report {
                None => {
                    ui.label(
                        RichText::new("Verifies manifest, file limits, and all stock modes/weather across both dial sizes.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                }
                Some(Ok(r)) => {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "PASS · {}/{} scenes · load {:.1} ms · avg {:.1} ms / max {:.1} ms",
                            r.scene_count, r.scene_count, r.load_ms, r.avg_ms, r.max_ms
                        ))
                        .size(11.5)
                        .color(SEMANTIC_GREEN),
                    );
                    for w in &r.warnings {
                        ui.label(RichText::new(format!("Warning: {w}")).size(11.0).color(SEMANTIC_AMBER));
                    }
                }
                Some(Err(err)) => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("FAIL: {err}")).size(11.5).color(SEMANTIC_RED));
                }
            }
        });

        shadcn_card(ui, "Export", |ui| {
            ui.horizontal_wrapped(|ui| {
                if outline_button(ui, "Save PNG…").clicked() {
                    self.save_current_png();
                }
                if outline_button(ui, "2×2 Showcase…").clicked() {
                    self.save_showcase_grid();
                }
                if outline_button(ui, "Export .tar.gz…").clicked() {
                    self.save_tarball();
                }
            });
        });

        shadcn_card(ui, "AI Agent Prompts", |ui| {
            let ctx = ui.ctx().clone();
            let current = self.selected.clone();
            ui.horizontal_wrapped(|ui| {
                if outline_button(ui, "Copy New Theme Prompt")
                    .on_hover_text("Copy a ready-to-paste prompt for creating a new theme with your AI agent")
                    .clicked()
                {
                    let launcher = if cfg!(windows) { r".\run.ps1" } else { "./run.sh" };
                    let prompt = format!(
                        "Read AGENTS.md in this repo. Create a new stock-unfr0zen theme under themes/<my-theme>/ starting from themes/starter/ based on this design: <describe your theme look, colors, layout, and animations here>. Keep unfr0zen Theme Studio open for live preview, run `{launcher} --check <my-theme>` to verify all 12 scenes at 320px and 480px, and render `{launcher} --grid <my-theme> previews/<my-theme>-grid.png` so you can visually inspect the result."
                    );
                    ctx.copy_text(prompt);
                    self.set_toast("Copied New Theme AI prompt to clipboard");
                }
                if outline_button(ui, &format!("Copy Edit '{current}' Prompt"))
                    .on_hover_text("Copy a prompt targeting the currently selected theme")
                    .clicked()
                {
                    let launcher = if cfg!(windows) { r".\run.ps1" } else { "./run.sh" };
                    let prompt = format!(
                        "Read AGENTS.md in this repo. Edit the theme in themes/{current}/ to make these changes: <describe changes here>. unfr0zen Theme Studio is open and hot-reloads automatically; after editing, run `{launcher} --check {current}` and inspect `{launcher} --grid {current} previews/{current}-grid.png` to verify both 320px and 480px."
                    );
                    ctx.copy_text(prompt);
                    self.set_toast(format!("Copied Edit '{current}' AI prompt to clipboard"));
                }
            });
            ui.label(
                RichText::new("Paste into Claude Code, Cursor, Codex, or Antigravity to design or iterate live.")
                    .size(11.0)
                    .color(TEXT_MUTED),
            );
        });
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.visuals_applied {
            apply_shadcn_visuals(&ctx);
            self.visuals_applied = true;
        }
        self.frames_drawn = self.frames_drawn.saturating_add(1);
        if let Some(out_path) = self.screenshot_out.clone() {
            let captured = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                let w = img.size[0] as u32;
                let h = img.size[1] as u32;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
                let _ = save_png(&out_path, &bytes, w, h);
                self.screenshot_out = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !self.screenshot_requested && self.frames_drawn >= 12 {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
        }

        // Hot-reload poll every 250ms.
        if self.last_watch.elapsed() >= Duration::from_millis(250) {
            self.last_watch = Instant::now();
            self.available = discover_themes(self.themes_dir());
            let stamp = self.current_stamp();
            if stamp != self.last_stamp {
                self.load_selected();
            }
        }

        // Keyboard shortcut: R to reload (ignored while typing).
        if !ctx.egui_wants_keyboard_input() {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::R) {
                    self.load_selected();
                }
            });
        }

        self.render_dial(&ctx);

        // Right inspector panel (Cloudflare × shadcn/ui sidebar).
        egui::Panel::right("inspector")
            .resizable(false)
            .default_size(390.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(16, 14)),
            )
            .show(ui, |ui| {
                // Header row.
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.5, CF_ORANGE);
                    ui.label(RichText::new("unfr0zen Theme Studio").size(15.5).strong().color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if outline_button(ui, "Folder").on_hover_text("Open theme folder").clicked() {
                            open_folder(&self.selected_dir());
                        }
                        if outline_button(ui, "Reload").on_hover_text("Force reload (R)").clicked() {
                            self.available = discover_themes(self.themes_dir());
                            self.load_selected();
                        }
                    });
                });
                ui.add_space(10.0);

                // Source & Theme selector row.
                ui.horizontal(|ui| {
                    if self.sources.len() > 1 {
                        let before_src = self.source_idx;
                        egui::Frame::new()
                            .fill(BG_MUTED)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for (i, src) in self.sources.iter().enumerate() {
                                        if segment_button(ui, self.source_idx == i, &src.label).clicked() {
                                            self.source_idx = i;
                                        }
                                    }
                                });
                            });
                        if self.source_idx != before_src {
                            self.available = discover_themes(self.themes_dir());
                            self.selected = self.available.first().cloned().unwrap_or_default();
                            self.load_selected();
                        }
                    }
                    let before = self.selected.clone();
                    egui::ComboBox::from_id_salt("theme_picker")
                        .width(ui.available_width())
                        .selected_text(&self.selected)
                        .show_ui(ui, |ui| {
                            for name in &self.available {
                                ui.selectable_value(&mut self.selected, name.clone(), name);
                            }
                        });
                    if self.selected != before {
                        self.load_selected();
                    }
                });

                ui.add_space(8.0);

                // Global bar: °F/°C · 480px/320px · Scene preset.
                ui.horizontal(|ui| {
                    // Scale segmented control.
                    egui::Frame::new()
                        .fill(BG_MUTED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if segment_button(ui, self.sim.unit_f, "°F").clicked() {
                                    self.sim.unit_f = true;
                                }
                                if segment_button(ui, !self.sim.unit_f, "°C").clicked() {
                                    self.sim.unit_f = false;
                                }
                            });
                        });

                    // Display generation dropdown.
                    let gen_label = if self.sim.dial_px == DIAL_480 {
                        "Gen 3 (480px)"
                    } else {
                        "Gen 1/2/E (320px)"
                    };
                    egui::ComboBox::from_id_salt("dial_gen_picker")
                        .width(126.0)
                        .selected_text(gen_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.sim.dial_px, DIAL_480, "Gen 3 (480px)");
                            ui.selectable_value(&mut self.sim.dial_px, DIAL_320, "Gen 1 / 2 / E (320px)");
                        });

                    // Scene preset picker.
                    egui::ComboBox::from_id_salt("scene_preset_picker")
                        .width(ui.available_width())
                        .selected_text(&self.active_preset)
                        .show_ui(ui, |ui| {
                            for preset in SCENE_PRESETS {
                                if ui.selectable_label(self.active_preset == preset.label, preset.label).clicked() {
                                    self.sim.apply_preset(preset.id);
                                    self.active_preset = preset.label.into();
                                }
                            }
                        });
                });

                ui.add_space(10.0);

                // Segmented 3-tab bar: General · System · Advanced.
                egui::Frame::new()
                    .fill(BG_MUTED)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.columns(3, |cols| {
                            let tabs = [
                                (InspectorTab::General, "General"),
                                (InspectorTab::System, "System"),
                                (InspectorTab::Advanced, "Advanced"),
                            ];
                            for (i, (tab, label)) in tabs.into_iter().enumerate() {
                                cols[i].vertical_centered_justified(|ui| {
                                    if segment_button(ui, self.tab == tab, label).clicked() {
                                        self.tab = tab;
                                    }
                                });
                            }
                        });
                    });

                ui.add_space(10.0);
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| match self.tab {
                    InspectorTab::General => self.draw_general_tab(ui),
                    InspectorTab::System => self.draw_system_tab(ui),
                    InspectorTab::Advanced => self.draw_advanced_tab(ui),
                });
            });

        // Center hardware preview stage.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::symmetric(24, 18)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    // Top telemetry badge bar (shrink-wrapped & centered).
                    let avail = ui.available_width();
                    ui.horizontal(|ui| {
                        if self.top_pill_w > 0.0 && avail > self.top_pill_w {
                            ui.add_space((avail - self.top_pill_w) * 0.5);
                        }
                        let pill = egui::Frame::new()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(Margin::symmetric(14, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot_col, state_txt) = if self.error.is_some() {
                                        (SEMANTIC_RED, "Error".to_string())
                                    } else if self.animating {
                                        (SEMANTIC_GREEN, "Animating".to_string())
                                    } else if let Some(wake) = self.wake_at {
                                        let left = (wake - self.started.elapsed().as_secs_f64()).max(0.0);
                                        (CF_ORANGE, format!("Idle · wake {left:.0}s"))
                                    } else {
                                        (TEXT_MUTED, "Idle".to_string())
                                    };
                                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot_rect.center(), 3.8, dot_col);
                                    ui.label(RichText::new(state_txt).size(11.5).strong().color(TEXT_PRIMARY));
                                    ui.label(RichText::new("·").color(BORDER_STRONG));
                                    let ms_col = if self.smooth_frame_ms < 8.0 {
                                        SEMANTIC_GREEN
                                    } else if self.smooth_frame_ms < 25.0 {
                                        SEMANTIC_AMBER
                                    } else {
                                        SEMANTIC_RED
                                    };
                                    ui.label(
                                        RichText::new(format!("{:.1} ms", self.smooth_frame_ms))
                                            .size(11.5)
                                            .color(ms_col),
                                    )
                                    .on_hover_text("Host software render time (device budget: 16ms GPU / 33ms CPU)");
                                    ui.label(RichText::new("·").color(BORDER_STRONG));
                                    let gen_badge = if self.sim.dial_px == DIAL_480 {
                                        "Gen 3 · 480px"
                                    } else {
                                        "Gen 1/2/E · 320px"
                                    };
                                    ui.label(RichText::new(gen_badge).size(11.5).color(TEXT_SECONDARY));
                                    ui.label(RichText::new("·").color(BORDER_STRONG));
                                    ui.label(
                                        RichText::new(format!("#{}", self.reload_count)).size(11.5).color(TEXT_MUTED),
                                    );
                                });
                            });
                        self.top_pill_w = pill.response.rect.width();
                    });

                    ui.add_space(20.0);

                    // Nest hardware dial viewport (pure preview — ring controlled by buttons below).
                    let display_px = DIAL_480 as f32;
                    let bezel_pad = 22.0;
                    let stage_size = Vec2::splat(display_px + bezel_pad * 2.0);
                    let (stage_rect, _) = ui.allocate_exact_size(stage_size, egui::Sense::hover());
                    let center = stage_rect.center();
                    let dial_r = display_px * 0.5;
                    let dial_rect = egui::Rect::from_center_size(center, Vec2::splat(display_px));

                    let painter = ui.painter();
                    for i in (1..=4).rev() {
                        let extra = bezel_pad + i as f32 * 3.5;
                        let a = (6 - i) as u8 * 8;
                        painter.circle_filled(center + Vec2::new(0.0, 6.0), dial_r + extra, Color32::from_black_alpha(a));
                    }
                    // Minimal dark brushed bezel matching Cloudflare zinc hardware feel.
                    painter.circle_filled(center, dial_r + 18.0, Color32::from_rgb(44, 44, 48));
                    painter.circle_stroke(center, dial_r + 18.0, Stroke::new(1.5, Color32::from_rgb(113, 113, 122)));
                    painter.circle_stroke(center, dial_r + 14.0, Stroke::new(3.5, Color32::from_rgb(63, 63, 70)));
                    painter.circle_stroke(center, dial_r + 11.0, Stroke::new(1.0, Color32::from_rgb(138, 138, 146)));
                    painter.circle_filled(center, dial_r + 9.0, Color32::from_rgb(9, 9, 11));
                    painter.circle_stroke(center, dial_r + 1.0, Stroke::new(1.0, BORDER));

                    if let Some(tex) = &self.texture {
                        painter.image(
                            tex.id(),
                            dial_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    ui.add_space(18.0);

                    // Compact bottom ring stepper pill (shrink-wrapped & centered).
                    let avail = ui.available_width();
                    ui.horizontal(|ui| {
                        if self.bottom_pill_w > 0.0 && avail > self.bottom_pill_w {
                            ui.add_space((avail - self.bottom_pill_w) * 0.5);
                        }
                        let pill = egui::Frame::new()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if outline_button(ui, " − ").on_hover_text("Step setpoint down").clicked() {
                                        self.step_ring(-1.0);
                                    }
                                    ui.label(RichText::new("Ring").size(11.5).color(TEXT_SECONDARY));
                                    if outline_button(ui, " + ").on_hover_text("Step setpoint up").clicked() {
                                        self.step_ring(1.0);
                                    }
                                });
                            });
                        self.bottom_pill_w = pill.response.rect.width();
                    });

                    if let Some((msg, at)) = &self.toast {
                        if at.elapsed() < Duration::from_secs(5) {
                            ui.add_space(8.0);
                            ui.label(RichText::new(msg).size(11.5).color(CF_ORANGE));
                        }
                    }

                    if let Some(err) = &self.error {
                        ui.add_space(8.0);
                        ui.label(RichText::new(err).size(11.5).color(SEMANTIC_RED));
                    } else {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Auto-reloads on file save · Press R to reload")
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    }
                });
            });

        if self.animating || matches!(*self.deploy_status.lock().unwrap(), AsyncStatus::Busy(_)) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if let Some(wake) = self.wake_at {
            let left = (wake - self.started.elapsed().as_secs_f64()).clamp(0.05, 0.25);
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}
