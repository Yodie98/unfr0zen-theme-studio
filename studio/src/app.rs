//! Cloudflare × shadcn/ui dark two-page studio (`Studio` + `Catalog`) with
//! self-bootstrapping workspace, `+ New` / `Remix` scaffolding, `.tar.gz` import,
//! and live AI agent control (`ipc`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::bootstrap;
use crate::catalog::{self, CatalogTheme, ThemeOrigin};
use crate::deploy::{self, SshConfig};
use crate::engine::soft::Renderer;
use crate::engine::theme::{diagnostic, Theme};
use crate::ipc::{self, CtlCommand, LiveState};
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
const CF_ORANGE_TINT: Color32 = Color32::from_rgb(44, 24, 9);

const BADGE_OFFICIAL_BG: Color32 = Color32::from_rgb(17, 27, 46);
const BADGE_OFFICIAL_FG: Color32 = Color32::from_rgb(125, 185, 255);
const BADGE_OFFICIAL_BORDER: Color32 = Color32::from_rgb(34, 58, 96);

const BADGE_COMMUNITY_BG: Color32 = Color32::from_rgb(44, 24, 9);
const BADGE_COMMUNITY_FG: Color32 = Color32::from_rgb(253, 166, 92);
const BADGE_COMMUNITY_BORDER: Color32 = Color32::from_rgb(104, 54, 18);

const BADGE_REMIX_BG: Color32 = Color32::from_rgb(12, 36, 24);
const BADGE_REMIX_FG: Color32 = Color32::from_rgb(74, 222, 128);
const BADGE_REMIX_BORDER: Color32 = Color32::from_rgb(26, 78, 50);

const SEMANTIC_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
const SEMANTIC_AMBER: Color32 = Color32::from_rgb(234, 179, 8);
const SEMANTIC_RED: Color32 = Color32::from_rgb(239, 68, 68);
const SEMANTIC_RED_BG: Color32 = Color32::from_rgb(48, 18, 22);
const SEMANTIC_RED_BORDER: Color32 = Color32::from_rgb(127, 29, 29);

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppPage {
    Studio,
    Catalog,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    General,
    System,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogFilter {
    All,
    Official,
    Community,
    Cached,
}

#[derive(Clone)]
enum AsyncStatus {
    Idle,
    Busy(String),
    Ok(String),
    Err(String),
}

#[derive(Clone, Debug)]
struct ThemeEntry {
    id: String,
    dir: PathBuf,
    in_workspace: bool,
}

struct DownloadOutcome {
    id: String,
    open_after: bool,
    remix_after: bool,
    result: Result<(), String>,
}

#[derive(Default)]
struct CatalogShared {
    loading: bool,
    fetched: bool,
    error: Option<String>,
    themes: Vec<CatalogTheme>,
    pending_thumbs: HashMap<String, (u32, u32, Vec<u8>)>,
    downloading_id: Option<String>,
    download_done: Option<DownloadOutcome>,
}

#[derive(Default)]
struct NewThemeModal {
    open: bool,
    name_input: String,
    base_id: Option<String>, // None = blank starter; Some(id) = remix from existing theme
    error: Option<String>,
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

fn scan_theme_folder(root: &Path, in_workspace: bool) -> Vec<ThemeEntry> {
    let mut out: Vec<ThemeEntry> = std::fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_str() != Some("common") && e.path().join("theme.lua").is_file())
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_owned();
            Some(ThemeEntry { id, dir: e.path(), in_workspace })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn discover_all_themes(ws_themes: &Path, cache_themes: &Path) -> Vec<ThemeEntry> {
    let mut items = scan_theme_folder(ws_themes, true);
    if cache_themes != ws_themes {
        for cached in scan_theme_folder(cache_themes, false) {
            if !items.iter().any(|x| x.id == cached.id) {
                items.push(cached);
            }
        }
    }
    items.sort_by(|a, b| a.id.cmp(&b.id));
    items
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
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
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

fn origin_colors(origin: ThemeOrigin) -> (Color32, Color32, Color32) {
    match origin {
        ThemeOrigin::Official => (BADGE_OFFICIAL_BG, BADGE_OFFICIAL_FG, BADGE_OFFICIAL_BORDER),
        ThemeOrigin::Community => (BADGE_COMMUNITY_BG, BADGE_COMMUNITY_FG, BADGE_COMMUNITY_BORDER),
        ThemeOrigin::Remix => (BADGE_REMIX_BG, BADGE_REMIX_FG, BADGE_REMIX_BORDER),
    }
}

fn origin_badge(ui: &mut egui::Ui, origin: ThemeOrigin) {
    let (bg, fg, border) = origin_colors(origin);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(origin.label()).size(10.0).strong().color(fg));
        });
}

#[allow(clippy::too_many_arguments)]
fn styled_button(
    ui: &mut egui::Ui,
    label: &str,
    size: f32,
    strong: bool,
    radius: u8,
    bg_idle: Color32,
    stroke_idle: Stroke,
    fg_idle: Color32,
    bg_hover: Color32,
    stroke_hover: Stroke,
    fg_hover: Color32,
    bg_active: Color32,
    stroke_active: Stroke,
) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = bg_idle;
        w.inactive.bg_fill = bg_idle;
        w.inactive.bg_stroke = stroke_idle;
        w.inactive.fg_stroke = Stroke::new(1.0, fg_idle);
        w.inactive.corner_radius = CornerRadius::same(radius);

        w.hovered.weak_bg_fill = bg_hover;
        w.hovered.bg_fill = bg_hover;
        w.hovered.bg_stroke = stroke_hover;
        w.hovered.fg_stroke = Stroke::new(1.0, fg_hover);
        w.hovered.corner_radius = CornerRadius::same(radius);
        w.hovered.expansion = 0.0;

        w.active.weak_bg_fill = bg_active;
        w.active.bg_fill = bg_active;
        w.active.bg_stroke = stroke_active;
        w.active.fg_stroke = Stroke::new(1.0, fg_hover);
        w.active.corner_radius = CornerRadius::same(radius);
        w.active.expansion = 0.0;

        let mut rt = RichText::new(label).size(size);
        if strong {
            rt = rt.strong();
        }
        ui.add(egui::Button::new(rt).corner_radius(CornerRadius::same(radius)))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    styled_button(
        ui,
        label,
        12.0,
        true,
        6,
        CF_ORANGE,
        Stroke::new(1.0, CF_ORANGE_HOVER),
        BG_CANVAS,
        Color32::from_rgb(255, 152, 66),
        Stroke::new(1.0, Color32::from_rgb(255, 188, 122)),
        BG_CANVAS,
        Color32::from_rgb(218, 108, 18),
        Stroke::new(1.0, CF_ORANGE),
    )
}

fn outline_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    styled_button(
        ui,
        label,
        12.0,
        false,
        6,
        BG_MUTED,
        Stroke::new(1.0, BORDER),
        TEXT_PRIMARY,
        BG_HOVER,
        Stroke::new(1.0, BORDER_STRONG),
        Color32::WHITE,
        BG_ACTIVE,
        Stroke::new(1.0, CF_ORANGE),
    )
}

fn danger_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    styled_button(
        ui,
        label,
        12.0,
        true,
        6,
        SEMANTIC_RED_BG,
        Stroke::new(1.0, SEMANTIC_RED_BORDER),
        SEMANTIC_RED,
        Color32::from_rgb(84, 22, 28),
        Stroke::new(1.0, SEMANTIC_RED),
        Color32::from_rgb(254, 128, 128),
        Color32::from_rgb(112, 26, 34),
        Stroke::new(1.0, SEMANTIC_RED),
    )
}

fn subtle_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    styled_button(
        ui,
        label,
        11.5,
        false,
        6,
        BG_MUTED,
        Stroke::new(1.0, BORDER),
        TEXT_SECONDARY,
        BG_HOVER,
        Stroke::new(1.0, BORDER_STRONG),
        TEXT_PRIMARY,
        BG_ACTIVE,
        Stroke::new(1.0, BORDER_STRONG),
    )
}

fn chip_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    if active {
        styled_button(
            ui,
            label,
            11.5,
            false,
            6,
            CF_ORANGE_TINT,
            Stroke::new(1.0, CF_ORANGE),
            TEXT_PRIMARY,
            Color32::from_rgb(66, 34, 14),
            Stroke::new(1.0, CF_ORANGE_HOVER),
            Color32::WHITE,
            Color32::from_rgb(78, 40, 16),
            Stroke::new(1.0, CF_ORANGE_HOVER),
        )
    } else {
        styled_button(
            ui,
            label,
            11.5,
            false,
            6,
            BG_MUTED,
            Stroke::new(1.0, BORDER),
            TEXT_SECONDARY,
            BG_HOVER,
            Stroke::new(1.0, BORDER_STRONG),
            TEXT_PRIMARY,
            BG_ACTIVE,
            Stroke::new(1.0, CF_ORANGE),
        )
    }
}

fn segment_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    if active {
        styled_button(
            ui,
            label,
            11.5,
            false,
            5,
            BG_ACTIVE,
            Stroke::new(1.0, BORDER_STRONG),
            TEXT_PRIMARY,
            Color32::from_rgb(48, 48, 54),
            Stroke::new(1.0, BORDER_STRONG),
            Color32::WHITE,
            BG_ACTIVE,
            Stroke::new(1.0, BORDER_STRONG),
        )
    } else {
        styled_button(
            ui,
            label,
            11.5,
            false,
            5,
            Color32::TRANSPARENT,
            Stroke::NONE,
            TEXT_SECONDARY,
            BG_HOVER,
            Stroke::new(1.0, BORDER),
            TEXT_PRIMARY,
            BG_ACTIVE,
            Stroke::new(1.0, BORDER_STRONG),
        )
    }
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
    workspace: PathBuf,
    ws_themes: PathBuf,
    cache_themes: PathBuf,
    items: Vec<ThemeEntry>,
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
    page: AppPage,
    tab: InspectorTab,
    modal: NewThemeModal,
    confirm_delete: Option<ThemeEntry>,
    match_device_fps: bool,
    force_dial_render: bool,
    last_dial_draw: Instant,
    nudge: f32,
    changed_screen: f64,
    changed_target: f64,
    turned_target: f64,
    animating: bool,
    wake_at: Option<f64>,
    last_frame_ms: f32,
    smooth_frame_ms: f32,
    reload_count: u32,
    last_ctl_seq: u64,
    pending_ctl: Arc<Mutex<Vec<CtlCommand>>>,
    shared_state: Arc<Mutex<LiveState>>,
    ctl_screenshot_out: Option<PathBuf>,
    ctl_screenshot_requested: bool,
    ctl_activity: Vec<(String, Instant)>,
    toast: Option<(String, Instant)>,
    ssh: SshConfig,
    ssh_port_str: String,
    deploy_status: Arc<Mutex<AsyncStatus>>,
    check_report: Option<Result<CheckReport, String>>,
    catalog: Arc<Mutex<CatalogShared>>,
    catalog_search: String,
    catalog_filter: CatalogFilter,
    catalog_thumbs: HashMap<String, egui::TextureHandle>,
    top_pill_w: f32,
    bottom_pill_w: f32,
    screenshot_out: Option<PathBuf>,
    screenshot_requested: bool,
    frames_drawn: u32,
    visuals_applied: bool,
}

impl StudioApp {
    pub fn new(
        ctx: egui::Context,
        workspace: PathBuf,
        ws_themes: PathBuf,
        cache_themes: PathBuf,
        initial: Option<String>,
        screenshot_out: Option<PathBuf>,
    ) -> Self {
        let items = discover_all_themes(&ws_themes, &cache_themes);
        let selected = initial
            .filter(|w| items.iter().any(|x| &x.id == w))
            .or_else(|| items.iter().find(|x| x.id == "solstice").map(|x| x.id.clone()))
            .or_else(|| items.first().map(|x| x.id.clone()))
            .unwrap_or_default();
        let ssh = SshConfig::default();
        let ssh_port_str = ssh.port.to_string();
        let pending_ctl = Arc::new(Mutex::new(Vec::<CtlCommand>::new()));
        let shared_state = Arc::new(Mutex::new(LiveState {
            workspace: workspace.to_string_lossy().to_string(),
            page: "studio".into(),
            theme: selected.clone(),
            origin: "Remix".into(),
            mode: "heat".into(),
            hvac: "heating".into(),
            unit: "F".into(),
            dial_px: DIAL_480,
            condition: "partlycloudy".into(),
            ..Default::default()
        }));
        {
            let ws = workspace.clone();
            let ws_t = ws_themes.clone();
            let cache_t = cache_themes.clone();
            let queue = pending_ctl.clone();
            let mirror = shared_state.clone();
            std::thread::spawn(move || loop {
                if let Some(cmd) = ipc::poll_command(&ws) {
                    // Apply & acknowledge immediately even when the GUI window is occluded on macOS.
                    let snapshot = {
                        let mut st = mirror.lock().unwrap();
                        st.last_seq = cmd.seq;
                        st.updated_epoch_ms = ipc::now_epoch_ms();
                        if let Some(ref p) = cmd.page {
                            st.page = if p.eq_ignore_ascii_case("catalog") { "catalog".into() } else { "studio".into() };
                        }
                        if let Some(ref t) = cmd.theme {
                            st.theme = t.clone();
                            st.page = "studio".into();
                        }
                        if let Some(ref preset) = cmd.preset {
                            let mut tmp = SimState::default();
                            tmp.apply_preset(preset);
                            st.mode = tmp.mode;
                            st.hvac = tmp.hvac.into();
                            st.condition = tmp.condition;
                        }
                        if let Some(ref m) = cmd.mode {
                            if matches!(m.as_str(), "heat" | "cool" | "heat-cool" | "eco" | "off") {
                                st.mode = m.clone();
                            }
                        }
                        if let Some(ref h) = cmd.hvac {
                            st.hvac = match h.as_str() {
                                "heating" => "heating".into(),
                                "cooling" => "cooling".into(),
                                _ => "idle".into(),
                            };
                        }
                        if let Some(ref u) = cmd.unit {
                            st.unit = if u.eq_ignore_ascii_case("c") { "C".into() } else { "F".into() };
                        }
                        if let Some(px) = cmd.dial_px {
                            st.dial_px = if px <= DIAL_320 { DIAL_320 } else { DIAL_480 };
                        }
                        if let Some(ref c) = cmd.condition {
                            if CONDITIONS.contains(&c.as_str()) {
                                st.condition = c.clone();
                            }
                        }
                        st.clone()
                    };
                    if let Some(ref shot_path) = cmd.screenshot {
                        let dir = [ws_t.join(&snapshot.theme), cache_t.join(&snapshot.theme)]
                            .into_iter()
                            .find(|p| p.join("theme.lua").is_file());
                        if let Some(dir) = dir {
                            if let Ok(theme) = Theme::load(&dir) {
                                let px = snapshot.dial_px.max(DIAL_320);
                                if let Ok(mut r) = Renderer::new(px, px) {
                                    if r.use_fonts(&theme.fonts).is_ok() {
                                        let mut s = SimState {
                                            dial_px: px,
                                            unit_f: snapshot.unit != "C",
                                            mode: snapshot.mode.clone(),
                                            hvac: match snapshot.hvac.as_str() {
                                                "heating" => "heating",
                                                "cooling" => "cooling",
                                                _ => "idle",
                                            },
                                            condition: snapshot.condition.clone(),
                                            ..SimState::default()
                                        };
                                        s.sanitize();
                                        let ui = s.build_ui(2.4, theme.design, 0.0, 0.0, 0.0, -100.0);
                                        if let Ok(rgba) = render_to_rgba(&theme, &mut r, &ui, px) {
                                            let _ = save_png(Path::new(shot_path), &rgba, px, px);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ipc::write_state(&ws, &snapshot);
                    let mut gui_cmd = cmd;
                    gui_cmd.screenshot = None; // already rendered reliably above
                    queue.lock().unwrap().push(gui_cmd);
                    ctx.request_repaint();
                }
                std::thread::sleep(Duration::from_millis(40));
            });
        }
        let mut app = Self {
            workspace,
            ws_themes,
            cache_themes,
            items,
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
            page: AppPage::Studio,
            tab: InspectorTab::General,
            modal: NewThemeModal::default(),
            confirm_delete: None,
            match_device_fps: true,
            force_dial_render: true,
            last_dial_draw: Instant::now(),
            nudge: 0.0,
            changed_screen: 0.0,
            changed_target: 0.0,
            turned_target: -100.0,
            animating: true,
            wake_at: None,
            last_frame_ms: 0.0,
            smooth_frame_ms: 0.0,
            reload_count: 0,
            last_ctl_seq: 0,
            pending_ctl,
            shared_state,
            ctl_screenshot_out: None,
            ctl_screenshot_requested: false,
            ctl_activity: Vec::new(),
            toast: None,
            ssh,
            ssh_port_str,
            deploy_status: Arc::new(Mutex::new(AsyncStatus::Idle)),
            check_report: None,
            catalog: Arc::new(Mutex::new(CatalogShared::default())),
            catalog_search: String::new(),
            catalog_filter: CatalogFilter::All,
            catalog_thumbs: HashMap::new(),
            top_pill_w: 0.0,
            bottom_pill_w: 0.0,
            screenshot_out,
            screenshot_requested: false,
            frames_drawn: 0,
            visuals_applied: false,
        };
        app.load_selected();
        app.publish_live_state(&[]);
        app.refresh_catalog();
        app
    }

    fn selected_entry(&self) -> Option<&ThemeEntry> {
        self.items.iter().find(|x| x.id == self.selected)
    }

    fn selected_dir(&self) -> PathBuf {
        self.selected_entry()
            .map(|e| e.dir.clone())
            .unwrap_or_else(|| self.ws_themes.join(&self.selected))
    }

    fn entry_origin(&self, entry: &ThemeEntry, catalog_themes: &[CatalogTheme]) -> ThemeOrigin {
        if !entry.in_workspace {
            let classified = catalog::classify_local_theme(&entry.id, catalog_themes);
            if classified == ThemeOrigin::Remix {
                ThemeOrigin::Community
            } else {
                classified
            }
        } else {
            catalog::classify_local_theme(&entry.id, catalog_themes)
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn build_ai_prompt(&self, target_id: Option<&str>) -> String {
        let ws = self.workspace.display();
        let bin = std::env::current_exe()
            .ok()
            .map(|p| format!("\"{}\"", p.display()))
            .unwrap_or_else(|| "./run.sh".into());
        match target_id {
            Some(id) => format!(
                "Read \"{ws}/AGENTS.md\" to learn the unfr0zen theme API and live Studio CLI. \
                 unfr0zen Theme Studio is open on workspace \"{ws}\" (CLI binary: {bin}). \
                 Inspect the files in \"{ws}/themes/{id}/\", ensure the live Studio window is showing it via \
                 `{bin} ctl --workspace \"{ws}\" --theme {id}`, and briefly tell me what is currently in the theme \
                 before asking what I'd like to build or change. As we iterate, verify with `{bin} check {id} --workspace \"{ws}\"` \
                 and `{bin} grid {id} \"{ws}/previews/{id}-showcase.png\" --workspace \"{ws}\"`."
            ),
            None => format!(
                "Read \"{ws}/AGENTS.md\" to learn the unfr0zen theme API and live Studio CLI. \
                 unfr0zen Theme Studio is open on workspace \"{ws}\" (CLI binary: {bin}). \
                 Check what themes are currently in \"{ws}/themes/\", confirm live Studio connectivity with \
                 `{bin} ctl --workspace \"{ws}\" --status`, and ask me what theme name and style I'd like to create \
                 before scaffolding anything."
            ),
        }
    }

    fn open_new_modal(&mut self, base_id: Option<String>) {
        let default_name = match &base_id {
            Some(base) => format!("{base}-remix"),
            None => String::new(),
        };
        self.modal = NewThemeModal {
            open: true,
            name_input: default_name,
            base_id,
            error: None,
        };
    }

    fn switch_workspace(&mut self, new_ws: PathBuf) {
        match bootstrap::ensure_workspace(&new_ws) {
            Ok(ws_themes) => {
                self.workspace = new_ws;
                self.ws_themes = ws_themes;
                self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                if !self.items.iter().any(|x| x.id == self.selected) {
                    self.selected = self.items.first().map(|x| x.id.clone()).unwrap_or_default();
                }
                self.load_selected();
                self.set_toast(format!("Switched workspace to {}", self.workspace.display()));
            }
            Err(err) => self.set_toast(err),
        }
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
        let dir = self.selected_dir();
        let a = dir_stamp(&dir);
        let b = dir.parent().and_then(|p| dir_stamp(&p.join("common")));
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
                self.force_dial_render = true;
            }
            Err(err) => {
                let _ = self.renderer.use_fonts(&[]);
                self.error = Some(err);
                self.force_dial_render = true;
            }
        }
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
        self.force_dial_render = true;
    }

    fn publish_live_state(&self, catalog_themes: &[CatalogTheme]) {
        let origin = self
            .selected_entry()
            .map(|e| self.entry_origin(e, catalog_themes).label())
            .unwrap_or("Remix");
        let state = LiveState {
            last_seq: self.last_ctl_seq,
            updated_epoch_ms: ipc::now_epoch_ms(),
            workspace: self.workspace.to_string_lossy().to_string(),
            page: match self.page {
                AppPage::Studio => "studio".into(),
                AppPage::Catalog => "catalog".into(),
            },
            theme: self.selected.clone(),
            origin: origin.into(),
            mode: self.sim.mode.clone(),
            hvac: self.sim.hvac.into(),
            unit: if self.sim.unit_f { "F".into() } else { "C".into() },
            dial_px: self.sim.dial_px,
            condition: self.sim.condition.clone(),
            animating: self.animating,
            frame_ms: (self.smooth_frame_ms * 100.0).round() / 100.0,
            reload_count: self.reload_count,
            error: self.error.clone(),
        };
        *self.shared_state.lock().unwrap() = state.clone();
        ipc::write_state(&self.workspace, &state);
    }

    fn apply_ctl_command(&mut self, cmd: CtlCommand, catalog_themes: &[CatalogTheme]) {
        self.last_ctl_seq = cmd.seq;
        self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
        let mut actions: Vec<String> = Vec::new();
        if let Some(page) = cmd.page.as_deref() {
            self.page = if page.eq_ignore_ascii_case("catalog") {
                actions.push("Catalog".into());
                AppPage::Catalog
            } else {
                AppPage::Studio
            };
        }
        if let Some(ref want) = cmd.theme {
            if self.items.iter().any(|x| &x.id == want) {
                self.selected = want.clone();
                self.page = AppPage::Studio;
                self.load_selected();
                actions.push(format!("theme {want}"));
            }
        } else if cmd.reload {
            self.load_selected();
            actions.push("reload".into());
        }
        if let Some(ref preset) = cmd.preset {
            self.sim.apply_preset(preset);
            self.active_preset = SCENE_PRESETS
                .iter()
                .find(|p| p.id == preset)
                .map_or_else(|| "Custom".into(), |p| p.label.into());
            actions.push(preset.clone());
        }
        if let Some(ref mode) = cmd.mode {
            if matches!(mode.as_str(), "heat" | "cool" | "heat-cool" | "eco" | "off") {
                self.sim.mode = mode.clone();
                self.sim.sanitize();
                actions.push(format!("mode {mode}"));
            }
        }
        if let Some(ref hvac) = cmd.hvac {
            self.sim.hvac = match hvac.as_str() {
                "heating" => "heating",
                "cooling" => "cooling",
                _ => "idle",
            };
            self.sim.sanitize();
            actions.push(self.sim.hvac.to_string());
        }
        if let Some(ref unit) = cmd.unit {
            self.sim.unit_f = !unit.eq_ignore_ascii_case("c");
            actions.push(if self.sim.unit_f { "°F".into() } else { "°C".into() });
        }
        if let Some(px) = cmd.dial_px {
            self.sim.dial_px = if px <= DIAL_320 { DIAL_320 } else { DIAL_480 };
            actions.push(format!("{}px", self.sim.dial_px));
        }
        if let Some(ref cond) = cmd.condition {
            if CONDITIONS.contains(&cond.as_str()) {
                self.sim.condition = cond.clone();
                actions.push(cond.clone());
            }
        }
        if let Some(steps) = cmd.ring_steps {
            if steps != 0 {
                let sign = if steps > 0 { 1.0 } else { -1.0 };
                for _ in 0..steps.unsigned_abs() {
                    self.step_ring(sign);
                }
                actions.push(format!("ring {:+}", steps));
            }
        }
        if let Some(shot) = cmd.screenshot {
            self.ctl_screenshot_out = Some(PathBuf::from(shot));
            self.ctl_screenshot_requested = false;
            actions.push("screenshot".into());
        }
        if !actions.is_empty() {
            let now = Instant::now();
            self.ctl_activity.retain(|(_, at)| at.elapsed() < Duration::from_secs(8));
            self.ctl_activity.push((actions.join(" · "), now));
            if self.ctl_activity.len() > 6 {
                let excess = self.ctl_activity.len() - 6;
                self.ctl_activity.drain(0..excess);
            }
        }
        self.force_dial_render = true;
        self.publish_live_state(catalog_themes);
    }

    fn target_frame_interval(&self) -> Duration {
        if self.sim.dial_px <= DIAL_320 {
            Duration::from_nanos(33_333_333) // 30 FPS (CPU framebuffer: Gen 1 / Gen 2 / E)
        } else {
            Duration::from_nanos(16_666_667) // 60 FPS (GLES2 panel rate: Gen 3)
        }
    }

    fn maybe_render_dial(&mut self, ctx: &egui::Context) {
        if self.texture.is_none() || self.force_dial_render {
            self.render_dial(ctx);
            self.last_dial_draw = Instant::now();
            self.force_dial_render = false;
            return;
        }
        let due_wake = self
            .wake_at
            .is_some_and(|w| self.started.elapsed().as_secs_f64() >= w);
        if (self.animating || due_wake)
            && (!self.match_device_fps || self.last_dial_draw.elapsed() >= self.target_frame_interval())
        {
            self.render_dial(ctx);
            self.last_dial_draw = Instant::now();
        }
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

    fn import_tarball_dialog(&mut self) {
        let Some(archive) = rfd::FileDialog::new()
            .set_title("Import Theme Archive (.tar.gz)")
            .add_filter("Theme Archive", &["tar.gz", "tgz", "gz"])
            .pick_file()
        else {
            return;
        };
        match bootstrap::import_tarball(&self.workspace, &archive) {
            Ok(id) => {
                self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                self.selected = id.clone();
                self.page = AppPage::Studio;
                self.load_selected();
                self.set_toast(format!("Imported '{id}' into workspace"));
            }
            Err(err) => self.set_toast(err),
        }
    }

    fn run_validation(&mut self) {
        let dir = self.selected_dir();
        let id = self.selected.clone();
        self.check_report = Some(validate_theme(&dir, &id));
    }

    fn spawn_ssh_job(
        &mut self,
        busy_msg: String,
        job: impl FnOnce(SshConfig) -> Result<String, String> + Send + 'static,
    ) {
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

    fn refresh_catalog(&mut self) {
        let shared = self.catalog.clone();
        {
            let mut st = shared.lock().unwrap();
            if st.loading {
                return;
            }
            st.loading = true;
            st.error = None;
        }
        std::thread::spawn(move || match catalog::fetch_index() {
            Ok(themes) => {
                let preview_jobs: Vec<(String, String)> =
                    themes.iter().map(|t| (t.id.clone(), t.preview.clone())).collect();
                {
                    let mut st = shared.lock().unwrap();
                    st.themes = themes;
                    st.fetched = true;
                    st.loading = false;
                }
                for (id, url) in preview_jobs {
                    if let Ok(rgba) = catalog::fetch_preview_rgba(&url) {
                        shared.lock().unwrap().pending_thumbs.insert(id, rgba);
                    }
                }
            }
            Err(err) => {
                let mut st = shared.lock().unwrap();
                st.loading = false;
                st.fetched = true;
                st.error = Some(err);
            }
        });
    }

    fn start_catalog_download(&mut self, entry: CatalogTheme, open_after: bool, remix_after: bool) {
        let shared = self.catalog.clone();
        let dest_root = self.cache_themes.clone();
        {
            let mut st = shared.lock().unwrap();
            if st.downloading_id.is_some() {
                return;
            }
            st.downloading_id = Some(entry.id.clone());
            st.download_done = None;
        }
        std::thread::spawn(move || {
            let id = entry.id.clone();
            let result = catalog::download_theme(&entry, &dest_root).map(|_| ());
            let mut st = shared.lock().unwrap();
            st.downloading_id = None;
            st.download_done = Some(DownloadOutcome { id, open_after, remix_after, result });
        });
    }

    fn poll_catalog_events(&mut self, ctx: &egui::Context) {
        let (thumbs, done) = {
            let mut st = self.catalog.lock().unwrap();
            let thumbs: Vec<_> = st.pending_thumbs.drain().collect();
            let done = st.download_done.take();
            (thumbs, done)
        };
        for (id, (w, h, rgba)) in thumbs {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            let tex = ctx.load_texture(format!("catalog-thumb-{id}"), img, egui::TextureOptions::LINEAR);
            self.catalog_thumbs.insert(id, tex);
        }
        if let Some(outcome) = done {
            match outcome.result {
                Ok(()) => {
                    self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                    if outcome.remix_after {
                        self.open_new_modal(Some(outcome.id));
                    } else if outcome.open_after {
                        self.selected = outcome.id.clone();
                        self.load_selected();
                        self.page = AppPage::Studio;
                        self.set_toast(format!("Previewing '{}'", outcome.id));
                    } else {
                        if self.selected == outcome.id {
                            self.load_selected();
                        }
                        self.set_toast(format!("Cached '{}'", outcome.id));
                    }
                }
                Err(err) => self.set_toast(err),
            }
        }
    }

    fn draw_new_theme_modal(&mut self, ctx: &egui::Context) {
        if !self.modal.open {
            return;
        }
        let title = match &self.modal.base_id {
            Some(base) => format!("Remix '{base}'"),
            None => "Create New Theme".to_string(),
        };
        let mut keep_open = true;
        let mut create_action: Option<bool> = None; // Some(copy_prompt)

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(380.0)
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Destination: {}/themes/", self.workspace.display()))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    field_label(ui, "Theme ID");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.modal.name_input)
                            .hint_text("e.g. braun-amber")
                            .desired_width(240.0),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        create_action = Some(true);
                    }
                });

                if let Some(ref base) = self.modal.base_id {
                    ui.label(
                        RichText::new(format!("Copies '{base}' as your starting point."))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                }

                if let Some(ref err) = self.modal.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(11.5).color(SEMANTIC_RED));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Create & Copy AI Prompt").clicked() {
                        create_action = Some(true);
                    }
                    if outline_button(ui, "Create Only").clicked() {
                        create_action = Some(false);
                    }
                });
            });

        if !keep_open {
            self.modal.open = false;
        }

        if let Some(copy_prompt) = create_action {
            let base_dir = self
                .modal
                .base_id
                .as_ref()
                .and_then(|id| self.items.iter().find(|x| &x.id == id))
                .map(|e| e.dir.clone());
            match bootstrap::scaffold_theme(&self.workspace, &self.modal.name_input, base_dir.as_deref()) {
                Ok((new_id, _)) => {
                    self.modal.open = false;
                    self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                    self.selected = new_id.clone();
                    self.page = AppPage::Studio;
                    self.load_selected();
                    if copy_prompt {
                        ctx.copy_text(self.build_ai_prompt(Some(&new_id)));
                        self.set_toast(format!("Created '{new_id}' & copied AI prompt to clipboard"));
                    } else {
                        self.set_toast(format!("Created '{new_id}' in workspace"));
                    }
                }
                Err(err) => {
                    self.modal.error = Some(err);
                }
            }
        }
    }

    fn draw_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(entry) = self.confirm_delete.clone() else {
            return;
        };
        let mut keep_open = true;
        let mut confirmed = false;

        egui::Window::new(format!("Delete '{}'?", entry.id))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(360.0)
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("This removes the theme folder from your workspace on disk:")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(entry.dir.to_string_lossy()).size(11.0).color(TEXT_MUTED));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, "Delete Permanently").clicked() {
                        confirmed = true;
                    }
                    if outline_button(ui, "Cancel").clicked() {
                        self.confirm_delete = None;
                    }
                });
            });

        if !keep_open {
            self.confirm_delete = None;
        }
        if confirmed {
            self.confirm_delete = None;
            let parent = entry.dir.parent().unwrap_or(&self.ws_themes);
            match catalog::remove_local_theme(parent, &entry.id) {
                Ok(()) => {
                    self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                    if self.selected == entry.id {
                        self.selected = self
                            .items
                            .iter()
                            .find(|x| x.id == "solstice")
                            .or_else(|| self.items.first())
                            .map(|x| x.id.clone())
                            .unwrap_or_default();
                        self.load_selected();
                    }
                    self.set_toast(format!("Deleted '{}'", entry.id));
                }
                Err(err) => self.set_toast(err),
            }
        }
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

        shadcn_card(ui, "Validation & Export", |ui| {
            ui.horizontal_wrapped(|ui| {
                if outline_button(ui, "Check 12 Scenes").clicked() {
                    self.run_validation();
                }
                if outline_button(ui, "Save PNG…").clicked() {
                    self.save_current_png();
                }
                if outline_button(ui, "2×2 Grid…").clicked() {
                    self.save_showcase_grid();
                }
                if outline_button(ui, "Export .tar.gz…").clicked() {
                    self.save_tarball();
                }
            });
            match &self.check_report {
                None => {}
                Some(Ok(r)) => {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "PASS · {}/{} scenes (320/480px) · load {:.1} ms · avg {:.1} ms / max {:.1} ms",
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

        shadcn_card(ui, "Workspace Folder", |ui| {
            ui.label(
                RichText::new(self.workspace.to_string_lossy())
                    .size(11.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(4.0);
            let mut pick_ws = false;
            ui.horizontal(|ui| {
                if outline_button(ui, "Open Workspace").clicked() {
                    open_folder(&self.workspace);
                }
                if outline_button(ui, "Switch Folder…").clicked() {
                    pick_ws = true;
                }
            });
            if pick_ws {
                if let Some(chosen) = rfd::FileDialog::new().set_title("Choose Theme Workspace Folder").pick_folder() {
                    self.switch_workspace(chosen);
                }
            }
        });
    }

    fn draw_studio_page(&mut self, ui: &mut egui::Ui, catalog_themes: &[CatalogTheme]) {
        egui::Panel::right("inspector")
            .resizable(false)
            .default_size(396.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(16, 14)),
            )
            .show(ui, |ui| {
                let active_entry = self.selected_entry().cloned();
                let active_origin = active_entry
                    .as_ref()
                    .map(|e| self.entry_origin(e, catalog_themes))
                    .unwrap_or(ThemeOrigin::Remix);
                let is_remix = active_origin == ThemeOrigin::Remix;
                let can_delete = active_entry.as_ref().is_some_and(|e| e.in_workspace) && self.items.len() > 1;

                // Unified Theme selector + Origin badge + prominent Remix / Delete button.
                ui.horizontal(|ui| {
                    let reserve = if !is_remix {
                        196.0
                    } else if can_delete {
                        148.0
                    } else {
                        82.0
                    };
                    let before = self.selected.clone();
                    egui::ComboBox::from_id_salt("theme_picker")
                        .width((ui.available_width() - reserve).max(110.0))
                        .selected_text(&self.selected)
                        .show_ui(ui, |ui| {
                            ui.set_min_width(225.0);
                            for item in &self.items {
                                let o = self.entry_origin(item, catalog_themes);
                                let is_sel = self.selected == item.id;
                                let row_w = ui.available_width().max(225.0);
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 26.0), egui::Sense::click());
                                let painter = ui.painter();
                                if is_sel {
                                    painter.rect_filled(rect, CornerRadius::same(5), BG_ACTIVE);
                                } else if resp.hovered() {
                                    painter.rect_filled(rect, CornerRadius::same(5), BG_HOVER);
                                }
                                let text_col = if is_sel || resp.hovered() { TEXT_PRIMARY } else { TEXT_SECONDARY };
                                painter.text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &item.id,
                                    egui::FontId::proportional(12.0),
                                    text_col,
                                );
                                let (bg, fg, border) = origin_colors(o);
                                let badge_galley = painter.layout_no_wrap(
                                    o.label().to_string(),
                                    egui::FontId::proportional(10.0),
                                    fg,
                                );
                                let badge_w = badge_galley.size().x + 14.0;
                                let badge_h = 18.0;
                                let badge_rect = egui::Rect::from_center_size(
                                    egui::pos2(rect.right() - 8.0 - badge_w * 0.5, rect.center().y),
                                    Vec2::new(badge_w, badge_h),
                                );
                                painter.rect_filled(badge_rect, CornerRadius::same(9), bg);
                                painter.rect_stroke(
                                    badge_rect,
                                    CornerRadius::same(9),
                                    Stroke::new(1.0, border),
                                    egui::StrokeKind::Inside,
                                );
                                painter.galley(
                                    egui::pos2(
                                        badge_rect.center().x - badge_galley.size().x * 0.5,
                                        badge_rect.center().y - badge_galley.size().y * 0.5,
                                    ),
                                    badge_galley,
                                    fg,
                                );
                                if resp.clicked() {
                                    self.selected = item.id.clone();
                                    ui.close();
                                }
                            }
                        });
                    if self.selected != before {
                        self.load_selected();
                        self.publish_live_state(catalog_themes);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !is_remix {
                            if primary_button(ui, "Remix Theme")
                                .on_hover_text("Fork into your workspace to customize or edit with AI")
                                .clicked()
                            {
                                let cur = self.selected.clone();
                                self.open_new_modal(Some(cur));
                            }
                        } else if can_delete
                            && danger_button(ui, "Delete")
                                .on_hover_text("Delete this remix from your workspace")
                                .clicked()
                        {
                            self.confirm_delete = active_entry.clone();
                        }
                        origin_badge(ui, active_origin);
                    });
                });

                ui.add_space(8.0);

                // Global bar: °F/°C · Display Generation · Thermostat FPS Match.
                ui.horizontal(|ui| {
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

                    let gen_label = if self.sim.dial_px == DIAL_480 {
                        "Gen 3 (480px)"
                    } else {
                        "Gen 1/2/E (320px)"
                    };
                    egui::ComboBox::from_id_salt("dial_gen_picker")
                        .width(134.0)
                        .selected_text(gen_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.sim.dial_px, DIAL_480, "Gen 3 (480px)");
                            ui.selectable_value(&mut self.sim.dial_px, DIAL_320, "Gen 1 / 2 / E (320px)");
                        });

                    let fps_hz = if self.sim.dial_px <= DIAL_320 { 30 } else { 60 };
                    let fps_lbl = if self.match_device_fps {
                        format!("Match Nest · {fps_hz} FPS")
                    } else {
                        "Host FPS (Unlocked)".to_string()
                    };
                    if chip_button(ui, self.match_device_fps, &fps_lbl)
                        .on_hover_text(
                            "Paces dial rendering to match real Nest hardware (60 FPS GPU on Gen 3, 30 FPS CPU on Gen 1/2/E)",
                        )
                        .clicked()
                    {
                        self.match_device_fps = !self.match_device_fps;
                        self.force_dial_render = true;
                    }
                });

                ui.add_space(10.0);

                // Clean 3-tab bar: General · System · Advanced.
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
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::symmetric(24, 16)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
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
                                    let (budget_ms, target_fps, gen_label) = if self.sim.dial_px <= DIAL_320 {
                                        (33.3_f32, 30, "Gen 1/2/E CPU")
                                    } else {
                                        (16.7_f32, 60, "Gen 3 GPU")
                                    };
                                    let (ms_col, budget_txt, budget_bg, budget_fg, budget_border) =
                                        if self.smooth_frame_ms <= budget_ms * 0.55 {
                                            (SEMANTIC_GREEN, "OK", BADGE_REMIX_BG, BADGE_REMIX_FG, BADGE_REMIX_BORDER)
                                        } else if self.smooth_frame_ms <= budget_ms {
                                            (
                                                SEMANTIC_AMBER,
                                                "Heavy",
                                                BADGE_COMMUNITY_BG,
                                                SEMANTIC_AMBER,
                                                BADGE_COMMUNITY_BORDER,
                                            )
                                        } else {
                                            (
                                                SEMANTIC_RED,
                                                "Over budget",
                                                SEMANTIC_RED_BG,
                                                SEMANTIC_RED,
                                                SEMANTIC_RED_BORDER,
                                            )
                                        };
                                    let budget_tip = format!(
                                        "Host software render: {:.1} ms vs {} target budget ({:.1} ms / {} FPS).\nCache static/glow layers with gfx:layer() and avoid per-frame font resizing on ARMv7.",
                                        self.smooth_frame_ms, gen_label, budget_ms, target_fps
                                    );
                                    ui.label(
                                        RichText::new(format!("{:.1} ms", self.smooth_frame_ms))
                                            .size(11.5)
                                            .color(ms_col),
                                    )
                                    .on_hover_text(&budget_tip);
                                    egui::Frame::new()
                                        .fill(budget_bg)
                                        .stroke(Stroke::new(1.0, budget_border))
                                        .corner_radius(CornerRadius::same(99))
                                        .inner_margin(Margin::symmetric(6, 1))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(budget_txt).size(9.5).strong().color(budget_fg));
                                        })
                                        .response
                                        .on_hover_text(&budget_tip);
                                    ui.label(RichText::new("·").color(BORDER_STRONG));
                                    let gen_badge = if self.sim.dial_px == DIAL_480 {
                                        if self.match_device_fps { "Gen 3 · 480px · 60 FPS" } else { "Gen 3 · 480px" }
                                    } else if self.match_device_fps {
                                        "Gen 1/2/E · 320px · 30 FPS"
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

                    ui.add_space(16.0);

                    let display_px = DIAL_480 as f32;
                    let bezel_pad = 20.0;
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

                    ui.add_space(14.0);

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
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_catalog_card(
        &self,
        ui: &mut egui::Ui,
        entry: &CatalogTheme,
        downloading_id: Option<&str>,
        to_open: &mut Option<String>,
        to_download: &mut Option<(CatalogTheme, bool, bool)>,
        to_remix_local: &mut Option<String>,
        to_remove: &mut Option<String>,
    ) {
        let in_cache = self.cache_themes.join(&entry.id).join("theme.lua").is_file();
        let in_ws = self.ws_themes.join(&entry.id).join("theme.lua").is_file();
        let is_available = in_cache || in_ws;
        let is_active = self.selected == entry.id;
        let is_busy = downloading_id.is_some();
        let origin = entry.origin();

        const CARD_INNER_H: f32 = 142.0;

        egui::Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, if is_active { CF_ORANGE } else { BORDER }))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(14, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(CARD_INNER_H);
                ui.horizontal(|ui| {
                    let (thumb_slot, _) = ui.allocate_exact_size(Vec2::new(84.0, CARD_INNER_H), egui::Sense::hover());
                    let rect = egui::Rect::from_center_size(thumb_slot.center(), Vec2::splat(84.0));
                    let c = rect.center();
                    ui.painter().circle_filled(c, 42.0, BG_CANVAS);
                    if let Some(tex) = self.catalog_thumbs.get(&entry.id) {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().circle_filled(c, 40.0, BG_MUTED);
                    }
                    ui.painter().circle_stroke(c, 41.5, Stroke::new(1.0, BORDER_STRONG));

                    ui.add_space(12.0);
                    let right_w = ui.available_width().max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, CARD_INNER_H),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_max_height(CARD_INNER_H);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&entry.name).size(14.0).strong().color(TEXT_PRIMARY));
                                ui.label(RichText::new(format!("v{}", entry.version)).size(11.0).color(TEXT_MUTED));
                                origin_badge(ui, origin);
                                if is_available {
                                    ui.label(RichText::new("● Ready").size(10.5).color(SEMANTIC_GREEN));
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.label(RichText::new("by").size(11.0).color(TEXT_MUTED));
                                if let Some(author_url) = entry.author_url() {
                                    ui.add(egui::Hyperlink::from_label_and_url(
                                        RichText::new(&entry.author.name).size(11.0).color(BADGE_OFFICIAL_FG),
                                        &author_url,
                                    ))
                                    .on_hover_text(author_url);
                                } else {
                                    ui.label(RichText::new(&entry.author.name).size(11.0).color(TEXT_MUTED));
                                }
                                ui.label(RichText::new(format!("· {}", entry.license)).size(11.0).color(TEXT_MUTED));
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new(&entry.description).size(11.5).color(TEXT_SECONDARY));

                            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if is_available {
                                        if primary_button(ui, if is_active { "View in Studio" } else { "Preview" }).clicked() {
                                            *to_open = Some(entry.id.clone());
                                        }
                                        if outline_button(ui, "Remix…")
                                            .on_hover_text("Copy into your workspace as an editable Remix")
                                            .clicked()
                                        {
                                            *to_remix_local = Some(entry.id.clone());
                                        }
                                    } else {
                                        ui.add_enabled_ui(!is_busy, |ui| {
                                            let is_this = downloading_id == Some(entry.id.as_str());
                                            let label = if is_this { "Fetching…" } else { "Preview" };
                                            if primary_button(ui, label)
                                                .on_hover_text("Download to cache and preview live in Studio")
                                                .clicked()
                                            {
                                                *to_download = Some((entry.clone(), true, false));
                                            }
                                            if outline_button(ui, "Remix…")
                                                .on_hover_text("Download and fork into your workspace as a Remix")
                                                .clicked()
                                            {
                                                *to_download = Some((entry.clone(), false, true));
                                            }
                                        });
                                    }
                                    let source_url = entry.source_url();
                                    if subtle_button(ui, "Source ↗")
                                        .on_hover_text(format!("Open theme source on GitHub\n{source_url}"))
                                        .clicked()
                                    {
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(source_url));
                                    }
                                    if is_available && in_cache && !in_ws && self.items.len() > 1 {
                                        ui.add_enabled_ui(!is_busy, |ui| {
                                            if subtle_button(ui, "Uncache").clicked() {
                                                *to_remove = Some(entry.id.clone());
                                            }
                                        });
                                    }
                                });
                            });
                        },
                    );
                });
            });
    }

    fn draw_catalog_page(&mut self, ui: &mut egui::Ui) {
        let (loading, error, themes, downloading_id) = {
            let st = self.catalog.lock().unwrap();
            (st.loading, st.error.clone(), st.themes.clone(), st.downloading_id.clone())
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(Margin::symmetric(24, 18)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Theme Catalog").size(18.0).strong().color(TEXT_PRIMARY));
                        ui.label(
                            RichText::new(
                                "Preview official & community themes cleanly from cache, deploy over SSH, or Remix into your workspace",
                            )
                            .size(11.5)
                            .color(TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.catalog_search)
                                .hint_text("Search themes, authors…")
                                .desired_width(230.0),
                        );
                    });
                });

                ui.add_space(12.0);

                let is_ready = |id: &str| {
                    self.cache_themes.join(id).join("theme.lua").is_file()
                        || self.ws_themes.join(id).join("theme.lua").is_file()
                };
                let total_count = themes.len();
                let official_count = themes.iter().filter(|t| t.origin() == ThemeOrigin::Official).count();
                let community_count = themes.iter().filter(|t| t.origin() == ThemeOrigin::Community).count();
                let ready_count = themes.iter().filter(|t| is_ready(&t.id)).count();

                ui.horizontal(|ui| {
                    for (filter, label) in [
                        (CatalogFilter::All, format!("All ({total_count})")),
                        (CatalogFilter::Official, format!("Official ({official_count})")),
                        (CatalogFilter::Community, format!("Community ({community_count})")),
                        (CatalogFilter::Cached, format!("Ready ({ready_count})")),
                    ] {
                        if chip_button(ui, self.catalog_filter == filter, &label).clicked() {
                            self.catalog_filter = filter;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(ref dl) = downloading_id {
                            ui.label(RichText::new(format!("Downloading '{dl}'…")).size(11.5).color(CF_ORANGE));
                        } else if loading {
                            ui.label(RichText::new("Syncing catalog…").size(11.5).color(TEXT_MUTED));
                        } else if let Some((msg, at)) = &self.toast {
                            if at.elapsed() < Duration::from_secs(5) {
                                ui.label(RichText::new(msg).size(11.5).color(CF_ORANGE));
                            }
                        }
                    });
                });

                ui.add_space(12.0);

                if let Some(err) = error {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, SEMANTIC_RED))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(err).size(12.0).color(SEMANTIC_RED));
                        });
                    ui.add_space(10.0);
                }

                let query = self.catalog_search.trim().to_ascii_lowercase();
                let filtered: Vec<&CatalogTheme> = themes
                    .iter()
                    .filter(|entry| match self.catalog_filter {
                        CatalogFilter::All => true,
                        CatalogFilter::Official => entry.origin() == ThemeOrigin::Official,
                        CatalogFilter::Community => entry.origin() == ThemeOrigin::Community,
                        CatalogFilter::Cached => is_ready(&entry.id),
                    })
                    .filter(|entry| {
                        if query.is_empty() {
                            return true;
                        }
                        let hay = format!("{} {} {} {}", entry.id, entry.name, entry.author.name, entry.description)
                            .to_ascii_lowercase();
                        hay.contains(&query)
                    })
                    .collect();

                let mut to_open: Option<String> = None;
                let mut to_download: Option<(CatalogTheme, bool, bool)> = None;
                let mut to_remix_local: Option<String> = None;
                let mut to_remove: Option<String> = None;

                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    if filtered.is_empty() && !loading {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("No themes match this filter.").size(13.0).color(TEXT_MUTED));
                        });
                    } else {
                        for pair in filtered.chunks(2) {
                            ui.columns(2, |cols| {
                                self.draw_catalog_card(
                                    &mut cols[0],
                                    pair[0],
                                    downloading_id.as_deref(),
                                    &mut to_open,
                                    &mut to_download,
                                    &mut to_remix_local,
                                    &mut to_remove,
                                );
                                if let Some(second) = pair.get(1) {
                                    self.draw_catalog_card(
                                        &mut cols[1],
                                        second,
                                        downloading_id.as_deref(),
                                        &mut to_open,
                                        &mut to_download,
                                        &mut to_remix_local,
                                        &mut to_remove,
                                    );
                                }
                            });
                            ui.add_space(10.0);
                        }
                    }
                });

                if let Some(id) = to_open {
                    self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                    self.selected = id;
                    self.load_selected();
                    self.page = AppPage::Studio;
                }
                if let Some((entry, open_after, remix_after)) = to_download {
                    self.start_catalog_download(entry, open_after, remix_after);
                }
                if let Some(base_id) = to_remix_local {
                    self.open_new_modal(Some(base_id));
                }
                if let Some(id) = to_remove {
                    match catalog::remove_local_theme(&self.cache_themes, &id) {
                        Ok(()) => {
                            self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                            if self.selected == id {
                                self.selected = self.items.first().map(|x| x.id.clone()).unwrap_or_default();
                                self.load_selected();
                            }
                            self.set_toast(format!("Removed cached copy of '{id}'"));
                        }
                        Err(err) => self.set_toast(err),
                    }
                }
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

        // Handle startup `--screenshot` or live `ctl --screenshot`.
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
            if let Some(out_path) = self.screenshot_out.take() {
                let _ = save_png(&out_path, &bytes, w, h);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if let Some(out_path) = self.ctl_screenshot_out.take() {
                let _ = save_png(&out_path, &bytes, w, h);
                self.ctl_screenshot_requested = false;
            }
        } else if self.screenshot_out.is_some() && !self.screenshot_requested && self.frames_drawn >= 12 {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        } else if self.ctl_screenshot_out.is_some() && !self.ctl_screenshot_requested {
            self.ctl_screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }

        let (catalog_themes, catalog_loading, catalog_busy) = {
            let st = self.catalog.lock().unwrap();
            let busy = st.loading || st.downloading_id.is_some() || !st.pending_thumbs.is_empty();
            (st.themes.clone(), st.loading, busy)
        };

        // Drain any live AI `ctl` commands queued by the background watcher thread immediately.
        let queued_cmds: Vec<CtlCommand> = self.pending_ctl.lock().unwrap().drain(..).collect();
        for cmd in queued_cmds {
            self.apply_ctl_command(cmd, &catalog_themes);
        }

        // Hot-reload poll every 250ms.
        if self.last_watch.elapsed() >= Duration::from_millis(250) {
            self.last_watch = Instant::now();
            self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
            let stamp = self.current_stamp();
            if stamp != self.last_stamp {
                self.load_selected();
                self.publish_live_state(&catalog_themes);
            }
            if let Some(cmd) = ipc::poll_command(&self.workspace) {
                self.apply_ctl_command(cmd, &catalog_themes);
            }
        }

        // Keyboard shortcut: R to reload active theme (ignored while typing).
        if !ctx.egui_wants_keyboard_input() {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::R) {
                    self.load_selected();
                }
            });
        }

        let sim_before = self.sim.clone();
        self.poll_catalog_events(&ctx);
        if self.page == AppPage::Studio {
            self.maybe_render_dial(&ctx);
        }

        // Top App Navigation Bar (Studio | Catalog + `+ New Theme`).
        egui::Panel::top("navbar")
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(16, 9)),
            )
            .show(ui, |ui| {
                ui.set_min_height(26.0);
                ui.set_max_height(26.0);
                ui.horizontal_centered(|ui| {
                    egui::Frame::new()
                        .fill(BG_MUTED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::same(2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if segment_button(ui, self.page == AppPage::Studio, "  Studio  ").clicked() {
                                    self.page = AppPage::Studio;
                                }
                                let cat_label = if catalog_themes.is_empty() {
                                    "  Catalog  ".to_string()
                                } else {
                                    format!("  Catalog ({})  ", catalog_themes.len())
                                };
                                if segment_button(ui, self.page == AppPage::Catalog, &cat_label).clicked() {
                                    self.page = AppPage::Catalog;
                                }
                            });
                        });

                    self.ctl_activity.retain(|(_, at)| at.elapsed() < Duration::from_secs(8));
                    if !self.ctl_activity.is_empty() {
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let total = self.ctl_activity.len();
                        // Reserve room for the right-side action buttons so pills never crowd or wrap the bar.
                        let right_reserve = 260.0;
                        for (idx, (summary, at)) in self.ctl_activity.iter().enumerate() {
                            if ui.available_width() < right_reserve + 90.0 {
                                break;
                            }
                            let is_latest = idx + 1 == total;
                            let age = at.elapsed().as_secs_f32();
                            let fade = ((8.0 - age) / 1.2).clamp(0.0, 1.0);
                            let alpha = (fade * if is_latest { 255.0 } else { 185.0 }) as u8;
                            let bg = Color32::from_rgba_unmultiplied(
                                BADGE_COMMUNITY_BG.r(),
                                BADGE_COMMUNITY_BG.g(),
                                BADGE_COMMUNITY_BG.b(),
                                alpha,
                            );
                            let border = Color32::from_rgba_unmultiplied(
                                BADGE_COMMUNITY_BORDER.r(),
                                BADGE_COMMUNITY_BORDER.g(),
                                BADGE_COMMUNITY_BORDER.b(),
                                alpha,
                            );
                            let fg = Color32::from_rgba_unmultiplied(
                                BADGE_COMMUNITY_FG.r(),
                                BADGE_COMMUNITY_FG.g(),
                                BADGE_COMMUNITY_FG.b(),
                                alpha,
                            );
                            egui::Frame::new()
                                .fill(bg)
                                .stroke(Stroke::new(1.0, border))
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if is_latest {
                                            let pulse = 0.5 + 0.5 * (age * 5.0).sin().abs();
                                            let dot_a = (pulse * fade * 255.0) as u8;
                                            let (drect, _) =
                                                ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                                            ui.painter().circle_filled(
                                                drect.center(),
                                                2.8,
                                                Color32::from_rgba_unmultiplied(243, 128, 32, dot_a),
                                            );
                                        }
                                        let label = if idx == 0 {
                                            format!("AI · {summary}")
                                        } else {
                                            summary.clone()
                                        };
                                        ui.label(RichText::new(label).size(10.5).strong().color(fg));
                                    });
                                })
                                .response
                                .on_hover_text("Live AI action received via `unfr0zen-theme-studio ctl`");
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match self.page {
                            AppPage::Studio => {
                                if outline_button(ui, "Folder").on_hover_text("Open active theme folder").clicked() {
                                    open_folder(&self.selected_dir());
                                }
                                if outline_button(ui, "Reload").on_hover_text("Force reload (R)").clicked() {
                                    self.items = discover_all_themes(&self.ws_themes, &self.cache_themes);
                                    self.load_selected();
                                }
                            }
                            AppPage::Catalog => {
                                ui.add_enabled_ui(!catalog_loading, |ui| {
                                    if outline_button(ui, "Refresh").clicked() {
                                        self.refresh_catalog();
                                    }
                                });
                                if outline_button(ui, "Import .tar.gz…")
                                    .on_hover_text("Import a shared theme archive into your workspace")
                                    .clicked()
                                {
                                    self.import_tarball_dialog();
                                }
                            }
                        }
                        if primary_button(ui, "+ New Theme").clicked() {
                            self.open_new_modal(None);
                        }
                    });
                });
            });

        match self.page {
            AppPage::Studio => self.draw_studio_page(ui, &catalog_themes),
            AppPage::Catalog => self.draw_catalog_page(ui),
        }

        self.draw_new_theme_modal(&ctx);
        self.draw_delete_modal(&ctx);

        if self.sim != sim_before {
            self.force_dial_render = true;
            ctx.request_repaint();
        }

        if (self.page == AppPage::Studio && self.animating)
            || catalog_busy
            || !self.ctl_activity.is_empty()
            || self.ctl_screenshot_out.is_some()
            || matches!(*self.deploy_status.lock().unwrap(), AsyncStatus::Busy(_))
        {
            if self.match_device_fps {
                let target = self.target_frame_interval();
                let left = target.saturating_sub(self.last_dial_draw.elapsed()).max(Duration::from_millis(1));
                ctx.request_repaint_after(left);
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        } else if self.page == AppPage::Studio {
            if let Some(wake) = self.wake_at {
                let left = (wake - self.started.elapsed().as_secs_f64()).clamp(0.05, 0.25);
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}
