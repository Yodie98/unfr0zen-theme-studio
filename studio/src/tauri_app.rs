//! Tauri v2 backend bridging the Rust `nestlocal-theme` renderer, catalog, SSH deployer,
//! Device dashboard inspector, and live AI `ctl` IPC to the React + shadcn/ui frontend.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::bootstrap;
use crate::catalog::{self, CatalogTheme, ThemeOrigin};
use crate::deploy::{self, SshConfig};
use crate::device::{self, DeviceSnapshot, LatestRelease, SavedDevice};
use crate::engine::soft::Renderer;
use crate::engine::theme::Theme;
use crate::ipc::{self, CtlCommand, LiveState};
use crate::sim::{
    circular_rgba, export_showcase_grid, save_png, validate_theme, SimState, CONDITIONS, DIAL_320, DIAL_480,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeItemDto {
    pub id: String,
    pub origin: String,
    pub in_workspace: bool,
    pub in_cache: bool,
    pub version: Option<String>,
    pub hash: String,
    pub dirty: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogItemDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author_name: String,
    pub author_url: Option<String>,
    pub source_url: String,
    pub license: String,
    pub description: String,
    pub preview: String,
    pub origin: String,
    pub is_available: bool,
    pub in_cache: bool,
    pub in_workspace: bool,
    pub local_version: Option<String>,
    pub local_hash: Option<String>,
    pub dirty: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimDto {
    pub dial_px: u32,
    pub unit_f: bool,
    pub mode: String,
    pub hvac: String,
    pub current_c: f32,
    pub target_c: f32,
    pub low_c: f32,
    pub high_c: f32,
    pub humidity: f32,
    pub show_humidity: bool,
    pub eco: bool,
    pub leaf_on: bool,
    pub fan_on: bool,
    pub locked: bool,
    pub time_to_target: u32,
    pub outdoor_c: f32,
    pub outdoor_humidity: f32,
    pub show_outdoor: bool,
    pub condition: String,
    pub live_clock: bool,
    pub manual_hour: u8,
    pub manual_minute: u8,
    pub range_mode: u8,
    pub safety_low_enabled: bool,
    pub safety_high_enabled: bool,
    pub safety_active: bool,
    pub preconditioning: bool,
    pub sunblock: bool,
    pub aux: bool,
    pub emergency: bool,
    pub missing_indoor: bool,
    pub stage: u8,
}

impl From<&SimState> for SimDto {
    fn from(s: &SimState) -> Self {
        Self {
            dial_px: s.dial_px,
            unit_f: s.unit_f,
            mode: s.mode.clone(),
            hvac: s.hvac.to_string(),
            current_c: s.current_c,
            target_c: s.target_c,
            low_c: s.low_c,
            high_c: s.high_c,
            humidity: s.humidity,
            show_humidity: s.show_humidity,
            eco: s.mode == "eco",
            leaf_on: s.leaf_on,
            fan_on: s.fan_on,
            locked: s.locked,
            time_to_target: s.time_to_target,
            outdoor_c: s.outdoor_c,
            outdoor_humidity: s.outdoor_humidity as f32,
            show_outdoor: s.show_forecast,
            condition: s.condition.clone(),
            live_clock: s.live_clock,
            manual_hour: s.manual_hour,
            manual_minute: s.manual_minute,
            range_mode: s.range_mode,
            safety_low_enabled: s.safety_low_enabled,
            safety_high_enabled: s.safety_high_enabled,
            safety_active: s.safety_active,
            preconditioning: s.early_on,
            sunblock: s.sunblock,
            aux: s.aux,
            emergency: s.emergency,
            missing_indoor: false,
            stage: s.stage,
        }
    }
}

impl SimDto {
    fn apply_to(&self, s: &mut SimState) {
        s.dial_px = if self.dial_px <= DIAL_320 { DIAL_320 } else { DIAL_480 };
        s.unit_f = self.unit_f;
        s.mode = if self.eco && self.mode != "eco" {
            "eco".into()
        } else {
            self.mode.clone()
        };
        s.hvac = match self.hvac.as_str() {
            "heating" => "heating",
            "cooling" => "cooling",
            _ => "idle",
        };
        s.current_c = self.current_c;
        s.target_c = self.target_c;
        s.low_c = self.low_c;
        s.high_c = self.high_c;
        if s.mode == "eco" {
            s.eco_low_c = self.low_c;
            s.eco_high_c = self.high_c;
        }
        s.humidity = self.humidity;
        s.show_humidity = self.show_humidity;
        s.leaf_on = self.leaf_on;
        s.fan_on = self.fan_on;
        s.locked = self.locked;
        s.time_to_target = self.time_to_target;
        s.outdoor_c = self.outdoor_c;
        s.outdoor_humidity = self.outdoor_humidity.clamp(0.0, 100.0) as u8;
        if self.show_outdoor {
            s.show_forecast = true;
            s.condition = if self.condition.is_empty() || self.condition == "none" {
                "partlycloudy".into()
            } else {
                self.condition.clone()
            };
        } else {
            s.show_forecast = false;
            s.condition = "none".into();
        }
        s.live_clock = self.live_clock;
        s.manual_hour = self.manual_hour % 24;
        s.manual_minute = self.manual_minute % 60;
        s.range_mode = self.range_mode;
        s.safety_low_enabled = self.safety_low_enabled;
        s.safety_high_enabled = self.safety_high_enabled;
        s.safety_active = self.safety_active;
        s.early_on = self.preconditioning;
        s.sunblock = self.sunblock;
        s.aux = self.aux;
        s.emergency = self.emergency;
        s.stage = self.stage.clamp(1, 3);
        s.sanitize();
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct InitStateDto {
    pub version: String,
    pub workspace: String,
    pub selected: String,
    pub themes: Vec<ThemeItemDto>,
    pub sim: SimDto,
    pub conditions: Vec<String>,
    pub ssh_host: String,
    pub ssh_port: u16,
    pub cached_snapshot: Option<DeviceSnapshot>,
    pub error: Option<String>,
    pub reload_count: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckResultDto {
    pub theme_id: String,
    pub scene_count: usize,
    pub load_ms: f32,
    pub avg_ms: f32,
    pub max_ms: f32,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CtlEventDto {
    pub summary: String,
    pub page: Option<String>,
    pub theme: Option<String>,
    pub sim: SimDto,
    pub themes: Vec<ThemeItemDto>,
    pub reload_count: u32,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeviceEventDto {
    pub state: String, // "connected" | "connecting" | "waiting" | "sleeping" | "error" | "disconnected"
    pub secs_left: Option<u64>,
    pub message: Option<String>,
    pub snapshot: Option<DeviceSnapshot>,
}

enum RenderReq {
    Load {
        dir: PathBuf,
        px: u32,
        reply: mpsc::Sender<Result<(), String>>,
    },
    Render {
        sim: SimState,
        now: f64,
        changed_screen: f64,
        changed_target: f64,
        turned_target: f64,
        reply: mpsc::Sender<RenderResp>,
    },
}

struct RenderResp {
    px: u32,
    animating: bool,
    error: Option<String>,
    frame_ms: f32,
    rgba: Vec<u8>,
}

/// Dedicated single-threaded render worker owning `!Send` `Theme` (Lua) and `Renderer` (FreeType/Rc).
fn spawn_render_worker() -> mpsc::Sender<RenderReq> {
    let (tx, rx) = mpsc::channel::<RenderReq>();
    std::thread::spawn(move || {
        let mut theme: Option<Theme> = None;
        let mut renderer: Option<Renderer> = None;
        let mut renderer_px: u32 = 0;

        while let Ok(req) = rx.recv() {
            match req {
                RenderReq::Load { dir, px, reply } => {
                    let res = match Theme::load(&dir) {
                        Ok(t) => {
                            if renderer.is_none() || renderer_px != px {
                                renderer = Renderer::new(px, px).ok();
                                renderer_px = px;
                            }
                            let font_res = renderer
                                .as_mut()
                                .map_or(Ok(()), |r| r.use_fonts(&t.fonts));
                            theme = Some(t);
                            font_res
                        }
                        Err(e) => {
                            theme = None;
                            Err(e)
                        }
                    };
                    let _ = reply.send(res);
                }
                RenderReq::Render {
                    mut sim,
                    now,
                    changed_screen,
                    changed_target,
                    turned_target,
                    reply,
                } => {
                    sim.sanitize();
                    let px = sim.dial_px;
                    if renderer.is_none() || renderer_px != px {
                        renderer = Renderer::new(px, px).ok();
                        renderer_px = px;
                        if let (Some(ref mut r), Some(ref t)) = (&mut renderer, &theme) {
                            let _ = r.use_fonts(&t.fonts);
                        }
                    }
                    let design = theme.as_ref().map_or(480.0, |t| t.design);
                    let ui = sim.build_ui(now, design, 0.0, changed_screen, changed_target, turned_target);
                    let t0 = Instant::now();
                    let (animating, error, rgba) =
                        if let (Some(ref t), Some(ref mut r)) = (&theme, &mut renderer) {
                            r.begin(px as f32, design);
                            let mut painter = r.painter(&t.dir);
                            match t.draw(&mut painter, &ui) {
                                Ok(anim) => (anim, None, circular_rgba(r.pixmap.data(), px, false)),
                                Err(e) => (false, Some(e), vec![0u8; (px * px * 4) as usize]),
                            }
                        } else {
                            (false, None, vec![0u8; (px * px * 4) as usize])
                        };
                    let frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    let _ = reply.send(RenderResp {
                        px,
                        animating,
                        error,
                        frame_ms,
                        rgba,
                    });
                }
            }
        }
    });
    tx
}

struct StudioCore {
    workspace: PathBuf,
    ws_themes: PathBuf,
    cache_root: PathBuf,
    cache_themes: PathBuf,
    selected: String,
    sim: SimState,
    render_tx: mpsc::Sender<RenderReq>,
    error: Option<String>,
    started: Instant,
    changed_screen: f64,
    changed_target: f64,
    turned_target: f64,
    reload_count: u32,
    last_stamp: Option<SystemTime>,
    smooth_frame_ms: f32,
    animating: bool,
    last_ctl_seq: u64,
    catalog_themes: Vec<CatalogTheme>,
    ssh: SshConfig,
}

struct AppState {
    core: Arc<Mutex<StudioCore>>,
    wake_cancel: Arc<Mutex<Arc<AtomicBool>>>,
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

impl StudioCore {
    fn discover_themes(&self) -> Vec<ThemeItemDto> {
        let mut map: BTreeMap<String, (bool, bool)> = BTreeMap::new();
        for (dir, is_ws) in [(&self.cache_themes, false), (&self.ws_themes, true)] {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.join("theme.lua").is_file() {
                        if let Some(id) = p.file_name().and_then(|s| s.to_str()) {
                            if id != "common" {
                                let e = map.entry(id.to_string()).or_insert((false, false));
                                if is_ws {
                                    e.0 = true;
                                } else {
                                    e.1 = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        map.into_iter()
            .map(|(id, (in_ws, in_cache))| {
                let origin = if in_ws {
                    let c = catalog::classify_local_theme(&id, &self.catalog_themes);
                    if c == ThemeOrigin::Official || c == ThemeOrigin::Community {
                        c
                    } else {
                        ThemeOrigin::Remix
                    }
                } else {
                    catalog::classify_local_theme(&id, &self.catalog_themes)
                };
                let dir = if in_ws {
                    self.ws_themes.join(&id)
                } else {
                    self.cache_themes.join(&id)
                };
                let fp = device::compute_local_theme_fingerprint(&dir);
                let mut saved_hashes = device::load_saved_hashes(&self.cache_root);
                let dirty = if origin == ThemeOrigin::Remix {
                    if let Some(prev) = saved_hashes.get(&id) {
                        prev != &fp.hash
                    } else {
                        saved_hashes.insert(id.clone(), fp.hash.clone());
                        device::save_saved_hashes(&self.cache_root, &saved_hashes);
                        device::save_theme_checkpoint(&self.cache_root, &id, &dir);
                        false
                    }
                } else {
                    false
                };
                ThemeItemDto {
                    id,
                    origin: origin.label().to_string(),
                    in_workspace: in_ws,
                    in_cache,
                    version: fp.version,
                    hash: fp.hash,
                    dirty,
                }
            })
            .collect()
    }

    fn theme_dir(&self, id: &str) -> PathBuf {
        let ws = self.ws_themes.join(id);
        if ws.join("theme.lua").is_file() {
            return ws;
        }
        let cached = self.cache_themes.join(id);
        if cached.join("theme.lua").is_file() {
            return cached;
        }
        ws
    }

    fn load_selected(&mut self) {
        let dir = self.theme_dir(&self.selected);
        self.last_stamp = dir_stamp(&dir);
        self.reload_count += 1;
        let (tx, rx) = mpsc::channel();
        let _ = self.render_tx.send(RenderReq::Load {
            dir,
            px: self.sim.dial_px,
            reply: tx,
        });
        match rx.recv() {
            Ok(Ok(())) => {
                self.error = None;
                self.changed_screen = self.started.elapsed().as_secs_f64();
            }
            Ok(Err(e)) => {
                self.error = Some(e);
            }
            Err(_) => {
                self.error = Some("Render worker unavailable".into());
            }
        }
        self.publish_live_state("studio");
    }

    fn render_frame(&mut self) -> (u32, bool, bool, f32, Vec<u8>) {
        self.sim.sanitize();
        let now = self.started.elapsed().as_secs_f64();
        let (tx, rx) = mpsc::channel();
        let _ = self.render_tx.send(RenderReq::Render {
            sim: self.sim.clone(),
            now,
            changed_screen: self.changed_screen,
            changed_target: self.changed_target,
            turned_target: self.turned_target,
            reply: tx,
        });
        if let Ok(resp) = rx.recv() {
            self.animating = resp.animating;
            if resp.error.is_some() {
                self.error = resp.error;
            } else if self.error.is_some() && resp.px > 0 {
                // Keep load error if theme failed to load; clear draw error on success.
            }
            self.smooth_frame_ms = if self.smooth_frame_ms <= 0.01 {
                resp.frame_ms
            } else {
                self.smooth_frame_ms * 0.8 + resp.frame_ms * 0.2
            };
            (resp.px, resp.animating, self.error.is_some(), self.smooth_frame_ms, resp.rgba)
        } else {
            let px = self.sim.dial_px;
            (px, false, true, 0.0, vec![0u8; (px * px * 4) as usize])
        }
    }

    fn step_ring(&mut self, delta: f32) {
        let now = self.started.elapsed().as_secs_f64();
        self.turned_target = now;
        self.changed_target = now;
        if self.sim.locked || self.sim.mode == "off" {
            return;
        }
        let step = self.sim.step_c() * delta;
        if self.sim.mode == "heat-cool" || self.sim.mode == "eco" {
            if self.sim.range_mode == 2 {
                self.sim.high_c = (self.sim.high_c + step).clamp(self.sim.low_c + 1.5, 32.0);
            } else {
                self.sim.low_c = (self.sim.low_c + step).clamp(9.0, self.sim.high_c - 1.5);
            }
        } else {
            self.sim.target_c = (self.sim.target_c + step).clamp(9.0, 32.0);
        }
        self.sim.sanitize();
    }

    fn publish_live_state(&self, page: &str) {
        let origin = catalog::classify_local_theme(&self.selected, &self.catalog_themes)
            .label()
            .to_string();
        let st = LiveState {
            last_seq: self.last_ctl_seq,
            updated_epoch_ms: ipc::now_epoch_ms(),
            workspace: self.workspace.to_string_lossy().to_string(),
            page: page.to_string(),
            theme: self.selected.clone(),
            origin,
            mode: self.sim.mode.clone(),
            hvac: self.sim.hvac.to_string(),
            unit: if self.sim.unit_f { "F".into() } else { "C".into() },
            dial_px: self.sim.dial_px,
            condition: self.sim.condition.clone(),
            animating: self.animating,
            frame_ms: (self.smooth_frame_ms * 100.0).round() / 100.0,
            reload_count: self.reload_count,
            error: self.error.clone(),
        };
        ipc::write_state(&self.workspace, &st);
    }

    fn apply_ctl(&mut self, cmd: CtlCommand) -> CtlEventDto {
        self.last_ctl_seq = cmd.seq;
        let mut actions = Vec::new();
        let mut page_out = None;
        let mut theme_out = None;

        if let Some(ref p) = cmd.page {
            page_out = Some(p.to_ascii_lowercase());
            if p.eq_ignore_ascii_case("catalog") {
                actions.push("Catalog".into());
            } else if p.eq_ignore_ascii_case("device") {
                actions.push("Device".into());
            }
        }
        if let Some(ref want) = cmd.theme {
            let themes = self.discover_themes();
            if themes.iter().any(|t| &t.id == want) {
                self.selected = want.clone();
                self.load_selected();
                theme_out = Some(want.clone());
                page_out = Some("studio".into());
                actions.push(format!("theme {want}"));
            }
        } else if cmd.reload {
            self.load_selected();
            actions.push("reload".into());
        }
        if let Some(ref preset) = cmd.preset {
            self.sim.apply_preset(preset);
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
        if let Some(ref shot) = cmd.screenshot {
            let (px, _, _, _, rgba) = self.render_frame();
            let _ = save_png(Path::new(shot), &rgba, px, px);
            actions.push("screenshot".into());
        }
        let page_str = page_out.as_deref().unwrap_or("studio");
        self.publish_live_state(page_str);

        CtlEventDto {
            summary: actions.join(" · "),
            page: page_out,
            theme: theme_out,
            sim: SimDto::from(&self.sim),
            themes: self.discover_themes(),
            reload_count: self.reload_count,
            error: self.error.clone(),
        }
    }
}

fn open_path(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path).spawn();
}

fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[tauri::command]
fn get_init_state(state: State<'_, AppState>) -> InitStateDto {
    let core = state.core.lock().unwrap();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    }
}

#[tauri::command]
fn render_dial_frame(state: State<'_, AppState>, sim: SimDto, ring_delta: f32) -> tauri::ipc::Response {
    let mut core = state.core.lock().unwrap();
    sim.apply_to(&mut core.sim);
    if ring_delta != 0.0 {
        let now = core.started.elapsed().as_secs_f64();
        core.turned_target = now;
        core.changed_target = now;
    }
    let (px, animating, has_error, frame_ms, rgba) = core.render_frame();
    let mut out = Vec::with_capacity(16 + rgba.len());
    out.extend_from_slice(&px.to_le_bytes());
    out.push(u8::from(animating));
    out.push(u8::from(has_error));
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&frame_ms.to_le_bytes());
    out.extend_from_slice(&core.reload_count.to_le_bytes());
    out.extend_from_slice(&rgba);
    tauri::ipc::Response::new(out)
}

#[tauri::command]
fn get_render_error(state: State<'_, AppState>) -> Option<String> {
    state.core.lock().unwrap().error.clone()
}

#[tauri::command]
fn select_theme(state: State<'_, AppState>, id: String) -> InitStateDto {
    let mut core = state.core.lock().unwrap();
    core.selected = id;
    core.load_selected();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    }
}

#[tauri::command]
fn reload_theme(state: State<'_, AppState>) -> InitStateDto {
    let mut core = state.core.lock().unwrap();
    core.load_selected();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    }
}

#[tauri::command]
fn create_theme(state: State<'_, AppState>, raw_id: String, from_id: Option<String>) -> Result<InitStateDto, String> {
    let mut core = state.core.lock().unwrap();
    let base = from_id.map(|id| core.theme_dir(&id));
    let (clean_id, _) = bootstrap::scaffold_theme(&core.workspace, &raw_id, base.as_deref())?;
    core.selected = clean_id;
    core.load_selected();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
fn delete_theme(state: State<'_, AppState>, id: String) -> Result<InitStateDto, String> {
    let mut core = state.core.lock().unwrap();
    let mut removed = false;
    if core.ws_themes.join(&id).is_dir() {
        catalog::remove_local_theme(&core.ws_themes, &id)?;
        removed = true;
    }
    if core.cache_themes.join(&id).is_dir() {
        catalog::remove_local_theme(&core.cache_themes, &id)?;
        removed = true;
    }
    if !removed {
        return Err(format!("Theme '{id}' is not installed locally"));
    }
    let themes = core.discover_themes();
    if core.selected == id {
        core.selected = themes.first().map(|t| t.id.clone()).unwrap_or_default();
        core.load_selected();
    }
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes,
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
fn build_ai_prompt(state: State<'_, AppState>, id: String) -> String {
    let core = state.core.lock().unwrap();
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "unfr0zen-theme-studio".into());
    let ws = core.workspace.to_string_lossy();
    let theme_dir = core.theme_dir(&id);
    format!(
        "Read \"{ws}/AGENTS.md\" to learn the unfr0zen theme API and live Studio CLI. \
         unfr0zen Theme Studio is open on workspace \"{ws}\" (CLI binary: \"{exe}\"). \
         Inspect the files in \"{}/\", ensure the live Studio window is showing it via \
         `\"{exe}\" ctl --workspace \"{ws}\" --theme {id}`, and briefly tell me what is currently in the theme \
         before asking what I'd like to build or change. As we iterate, verify with \
         `\"{exe}\" check {id} --workspace \"{ws}\"` and \
         `\"{exe}\" grid {id} \"{ws}/previews/{id}-showcase.png\" --workspace \"{ws}\"`.",
        theme_dir.display()
    )
}

#[tauri::command]
fn check_theme_cmd(state: State<'_, AppState>, id: String) -> Result<CheckResultDto, String> {
    let dir = state.core.lock().unwrap().theme_dir(&id);
    let r = validate_theme(&dir, &id)?;
    Ok(CheckResultDto {
        theme_id: r.theme_id,
        scene_count: r.scene_count,
        load_ms: r.load_ms,
        avg_ms: r.avg_ms,
        max_ms: r.max_ms,
        warnings: r.warnings,
    })
}

#[tauri::command]
fn save_png_cmd(state: State<'_, AppState>, sim: SimDto) -> Result<String, String> {
    let mut core = state.core.lock().unwrap();
    sim.apply_to(&mut core.sim);
    let id = core.selected.clone();
    let (px, _, _, _, rgba) = core.render_frame();
    drop(core);
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(format!("{id}.png"))
        .add_filter("PNG", &["png"])
        .save_file()
    else {
        return Ok("Cancelled".into());
    };
    save_png(&path, &rgba, px, px)?;
    Ok(format!("Saved {}", path.display()))
}

#[tauri::command]
fn save_grid_cmd(state: State<'_, AppState>, sim: SimDto) -> Result<String, String> {
    let mut core = state.core.lock().unwrap();
    sim.apply_to(&mut core.sim);
    let id = core.selected.clone();
    let dir = core.theme_dir(&id);
    let sim_clone = core.sim.clone();
    drop(core);
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(format!("{id}-showcase.png"))
        .add_filter("PNG", &["png"])
        .save_file()
    else {
        return Ok("Cancelled".into());
    };
    export_showcase_grid(&dir, &sim_clone, &path)?;
    Ok(format!("Saved {}", path.display()))
}

#[tauri::command]
fn export_tarball_cmd(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let dir = state.core.lock().unwrap().theme_dir(&id);
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(format!("{id}.tar.gz"))
        .add_filter("Tarball", &["gz", "tgz"])
        .save_file()
    else {
        return Ok("Cancelled".into());
    };
    deploy::export_tarball(&dir, &id, &path)?;
    Ok(format!("Exported {}", path.display()))
}

#[tauri::command]
fn import_tarball_cmd(state: State<'_, AppState>) -> Result<InitStateDto, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Theme Archive", &["gz", "tgz", "tar"])
        .pick_file()
    else {
        return Err("Cancelled".into());
    };
    let mut core = state.core.lock().unwrap();
    let id = bootstrap::import_tarball(&core.workspace, &path)?;
    core.selected = id;
    core.load_selected();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
fn open_theme_folder(state: State<'_, AppState>, id: String) {
    let dir = state.core.lock().unwrap().theme_dir(&id);
    open_path(&dir);
}

#[tauri::command]
fn open_workspace_folder(state: State<'_, AppState>) {
    let ws = state.core.lock().unwrap().workspace.clone();
    open_path(&ws);
}

#[tauri::command]
fn open_external_url(url: String) {
    if url.starts_with("https://") || url.starts_with("http://") {
        open_browser(&url);
    }
}

#[tauri::command]
async fn fetch_catalog_cmd(state: State<'_, AppState>) -> Result<Vec<CatalogItemDto>, String> {
    let themes = tauri::async_runtime::spawn_blocking(catalog::fetch_index)
        .await
        .map_err(|e| e.to_string())??;
    let mut core = state.core.lock().unwrap();
    core.catalog_themes = themes.clone();
    let ws_themes = core.ws_themes.clone();
    let cache_themes = core.cache_themes.clone();
    drop(core);

    Ok(themes
        .into_iter()
        .map(|t| {
            let in_cache = cache_themes.join(&t.id).join("theme.lua").is_file();
            let in_ws = ws_themes.join(&t.id).join("theme.lua").is_file();
            let fp = if in_ws {
                Some(device::compute_local_theme_fingerprint(&ws_themes.join(&t.id)))
            } else if in_cache {
                Some(device::compute_local_theme_fingerprint(&cache_themes.join(&t.id)))
            } else {
                None
            };
            CatalogItemDto {
                author_url: t.author_url(),
                source_url: t.source_url(),
                origin: t.origin().label().to_string(),
                id: t.id,
                name: t.name,
                version: t.version,
                author_name: t.author.name,
                license: t.license,
                description: t.description,
                preview: t.preview,
                is_available: in_cache || in_ws,
                in_cache,
                in_workspace: in_ws,
                local_version: fp.as_ref().and_then(|f| f.version.clone()),
                local_hash: fp.map(|f| f.hash),
                dirty: false,
            }
        })
        .collect())
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3f) as usize] as char } else { '=' });
    }
    out
}

fn render_remix_thumbnail_data_uri(dir: &Path) -> String {
    let Ok(theme) = Theme::load(dir) else {
        return String::new();
    };
    let sim = SimState {
        dial_px: 128,
        mode: "heat".to_string(),
        hvac: "heating",
        ..SimState::default()
    };
    let ui = sim.build_ui(1.0, theme.design, 0.0, 0.0, -10.0, -10.0);
    let Ok(mut renderer) = Renderer::new(128, 128) else {
        return String::new();
    };
    let Ok(rgba) = crate::sim::render_to_rgba(&theme, &mut renderer, &ui, 128) else {
        return String::new();
    };
    let Some(img) = image::RgbaImage::from_raw(128, 128, rgba) else {
        return String::new();
    };
    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    if image::DynamicImage::ImageRgba8(img)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .is_err()
    {
        return String::new();
    }
    format!("data:image/png;base64,{}", b64_encode(&png_bytes))
}

#[tauri::command]
async fn list_local_remixes_cmd(state: State<'_, AppState>) -> Result<Vec<CatalogItemDto>, String> {
    let (ws_themes, catalog_themes, cache_root) = {
        let core = state.core.lock().unwrap();
        (core.ws_themes.clone(), core.catalog_themes.clone(), core.cache_root.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let saved_hashes = device::load_saved_hashes(&cache_root);
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&ws_themes) else {
            return out;
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if name == "common" || name.starts_with('.') {
                    return None;
                }
                if e.path().join("theme.lua").is_file() {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        ids.sort();
        for id in ids {
            let origin = catalog::classify_local_theme(&id, &catalog_themes);
            if origin != ThemeOrigin::Remix {
                continue;
            }
            let dir = ws_themes.join(&id);
            let fp = device::compute_local_theme_fingerprint(&dir);
            let meta: serde_json::Value = std::fs::read_to_string(dir.join("metadata.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(serde_json::Value::Null);
            let name = meta
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| id.clone());
            let version = fp.version.clone().unwrap_or_else(|| "0.1.0".into());
            let author_name = meta
                .get("author")
                .and_then(|v| v.as_str().or_else(|| v.get("name").and_then(|n| n.as_str())))
                .filter(|s| !s.is_empty())
                .unwrap_or("Local workspace")
                .to_string();
            let license = meta
                .get("license")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Local only")
                .to_string();
            let description = meta
                .get("description")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Custom remix stored in your local Studio workspace.")
                .to_string();
            let preview = render_remix_thumbnail_data_uri(&dir);
            let dirty = saved_hashes.get(&id).is_some_and(|prev| prev != &fp.hash);
            out.push(CatalogItemDto {
                id,
                name,
                version,
                author_name,
                author_url: None,
                source_url: String::new(),
                license,
                description,
                preview,
                origin: "Remix".to_string(),
                is_available: true,
                in_cache: false,
                in_workspace: true,
                local_version: fp.version,
                local_hash: Some(fp.hash),
                dirty,
            });
        }
        out
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_theme_version_cmd(state: State<'_, AppState>, id: String, version: String) -> Result<InitStateDto, String> {
    let core = state.core.lock().unwrap();
    let dir = core.ws_themes.join(&id);
    if !dir.join("theme.lua").is_file() {
        return Err(format!("Remix '{id}' not found in workspace"));
    }
    let _new_ver = device::set_local_theme_version(&dir, &id, &version)?;
    let fp = device::compute_local_theme_fingerprint(&dir);
    let mut saved_hashes = device::load_saved_hashes(&core.cache_root);
    saved_hashes.insert(id.clone(), fp.hash);
    device::save_saved_hashes(&core.cache_root, &saved_hashes);
    device::save_theme_checkpoint(&core.cache_root, &id, &dir);
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
fn revert_theme_cmd(state: State<'_, AppState>, id: String) -> Result<InitStateDto, String> {
    let mut core = state.core.lock().unwrap();
    let dir = core.ws_themes.join(&id);
    if !dir.join("theme.lua").is_file() {
        return Err(format!("Remix '{id}' not found in workspace"));
    }
    device::revert_theme_checkpoint(&core.cache_root, &id, &dir)?;
    let fp = device::compute_local_theme_fingerprint(&dir);
    let mut saved_hashes = device::load_saved_hashes(&core.cache_root);
    saved_hashes.insert(id.clone(), fp.hash);
    device::save_saved_hashes(&core.cache_root, &saved_hashes);
    if core.selected == id {
        core.load_selected();
    }
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
async fn device_update_theme_cmd(
    state: State<'_, AppState>,
    id: String,
    host: String,
    port: u16,
    password: String,
    activate: Option<bool>,
) -> Result<DeviceSnapshot, String> {
    let should_activate = activate.unwrap_or(false);
    let (ws_themes, cache_themes, cache_root, catalog_entry, is_ws) = {
        let mut core = state.core.lock().unwrap();
        core.ssh.host = host.clone();
        core.ssh.port = if port == 0 { 22 } else { port };
        core.ssh.password = if password.is_empty() { "unfr0zen".into() } else { password.clone() };
        device::save_profile(&core.cache_root, &core.ssh);
        let is_ws = core.ws_themes.join(&id).join("theme.lua").is_file();
        let entry = core.catalog_themes.iter().find(|t| t.id == id).cloned();
        (core.ws_themes.clone(), core.cache_themes.clone(), core.cache_root.clone(), entry, is_ws)
    };
    let cfg = SshConfig {
        host,
        port: if port == 0 { 22 } else { port },
        password: if password.is_empty() { "unfr0zen".into() } else { password },
    };
    tauri::async_runtime::spawn_blocking(move || {
        let dir = if is_ws {
            ws_themes.join(&id)
        } else if let Some(entry) = catalog_entry {
            catalog::download_theme(&entry, &cache_themes)?;
            cache_themes.join(&id)
        } else {
            cache_themes.join(&id)
        };
        if !dir.join("theme.lua").is_file() {
            return Err(format!("Theme '{id}' not found locally or in catalog"));
        }
        deploy::deploy_theme_with_options(&cfg, &dir, &id, should_activate)?;
        let snap = device::fetch_snapshot(&cfg)?;
        device::save_snapshot(&cache_root, &snap);
        Ok(snap)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_catalog_theme_cmd(state: State<'_, AppState>, id: String) -> Result<InitStateDto, String> {
    let (entry, cache_themes) = {
        let core = state.core.lock().unwrap();
        let entry = core
            .catalog_themes
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or_else(|| format!("Theme '{id}' not found in catalog"))?;
        (entry, core.cache_themes.clone())
    };
    tauri::async_runtime::spawn_blocking(move || catalog::download_theme(&entry, &cache_themes))
        .await
        .map_err(|e| e.to_string())??;

    let mut core = state.core.lock().unwrap();
    core.selected = id;
    core.load_selected();
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes: core.discover_themes(),
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

#[tauri::command]
fn uncache_catalog_theme_cmd(state: State<'_, AppState>, id: String) -> Result<InitStateDto, String> {
    let mut core = state.core.lock().unwrap();
    let mut removed = false;
    if core.cache_themes.join(&id).is_dir() {
        catalog::remove_local_theme(&core.cache_themes, &id)?;
        removed = true;
    }
    if core.ws_themes.join(&id).is_dir() {
        catalog::remove_local_theme(&core.ws_themes, &id)?;
        removed = true;
    }
    if !removed {
        return Err(format!("Theme '{id}' is not downloaded locally"));
    }
    let themes = core.discover_themes();
    if core.selected == id {
        core.selected = themes.first().map(|t| t.id.clone()).unwrap_or_default();
        core.load_selected();
    }
    let cached_snapshot = device::load_snapshot(&core.cache_root);
    Ok(InitStateDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        workspace: core.workspace.to_string_lossy().to_string(),
        selected: core.selected.clone(),
        themes,
        sim: SimDto::from(&core.sim),
        conditions: CONDITIONS.iter().map(|s| (*s).to_string()).collect(),
        ssh_host: core.ssh.host.clone(),
        ssh_port: core.ssh.port,
        cached_snapshot,
        error: core.error.clone(),
        reload_count: core.reload_count,
    })
}

fn make_ssh_cfg(state: &State<'_, AppState>, host: String, port: u16, password: String) -> (SshConfig, PathBuf) {
    let mut core = state.core.lock().unwrap();
    core.ssh.host = host;
    core.ssh.port = if port == 0 { 22 } else { port };
    if !password.is_empty() {
        core.ssh.password = password;
    }
    device::save_profile(&core.cache_root, &core.ssh);
    (core.ssh.clone(), core.cache_root.clone())
}

#[tauri::command]
async fn probe_device_cmd(host: String, port: u16) -> bool {
    let cfg = SshConfig {
        host,
        port: if port == 0 { 22 } else { port },
        password: String::new(),
    };
    tauri::async_runtime::spawn_blocking(move || deploy::tcp_probe(&cfg, Duration::from_millis(1200)))
        .await
        .unwrap_or(false)
}

#[tauri::command]
async fn deploy_theme_cmd(
    state: State<'_, AppState>,
    id: String,
    host: String,
    port: u16,
    password: String,
) -> Result<String, String> {
    let (cfg, _) = make_ssh_cfg(&state, host, port, password);
    let dir = state.core.lock().unwrap().theme_dir(&id);
    tauri::async_runtime::spawn_blocking(move || deploy::deploy_theme(&cfg, &dir, &id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn deploy_catalog_theme_cmd(
    state: State<'_, AppState>,
    id: String,
    host: String,
    port: u16,
    password: String,
) -> Result<String, String> {
    let (cfg, _) = make_ssh_cfg(&state, host, port, password);
    let (existing_dir, entry_opt, cache_themes) = {
        let core = state.core.lock().unwrap();
        let dir = core.theme_dir(&id);
        let has = dir.join("theme.lua").is_file();
        let entry = core.catalog_themes.iter().find(|t| t.id == id).cloned();
        (has.then_some(dir), entry, core.cache_themes.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let dir = match existing_dir {
            Some(d) => d,
            None => {
                let entry = entry_opt.ok_or_else(|| format!("Theme '{id}' not found in catalog"))?;
                catalog::download_theme(&entry, &cache_themes)?
            }
        };
        deploy::deploy_theme(&cfg, &dir, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_devices_cmd(state: State<'_, AppState>) -> Vec<SavedDevice> {
    let core = state.core.lock().unwrap();
    device::load_devices(&core.cache_root)
}

#[tauri::command]
fn save_devices_cmd(state: State<'_, AppState>, devices: Vec<SavedDevice>) {
    let core = state.core.lock().unwrap();
    device::save_devices(&core.cache_root, &devices);
}

#[tauri::command]
fn load_device_snapshot_cmd(state: State<'_, AppState>, device_id: String) -> Option<DeviceSnapshot> {
    let core = state.core.lock().unwrap();
    device::load_device_snapshot(&core.cache_root, &device_id)
}

#[tauri::command]
async fn fetch_latest_unfr0zen_release_cmd() -> Result<LatestRelease, String> {
    tauri::async_runtime::spawn_blocking(device::fetch_latest_unfr0zen_release)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn device_backup_config_cmd(
    state: State<'_, AppState>,
    device_name: String,
    host: String,
    port: u16,
    password: String,
) -> Result<String, String> {
    let (cfg, _) = make_ssh_cfg(&state, host, port, password);
    let ws = state.core.lock().unwrap().workspace.clone();
    tauri::async_runtime::spawn_blocking(move || device::backup_config(&cfg, &ws, &device_name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn device_support_report_cmd(snapshot: DeviceSnapshot) -> String {
    device::format_support_report(&snapshot)
}

#[tauri::command]
async fn refresh_device_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: u16,
    password: String,
) -> Result<DeviceSnapshot, String> {
    let (cfg, cache_root) = make_ssh_cfg(&state, host, port, password);
    let _ = app.emit(
        "device:status",
        DeviceEventDto {
            state: "connecting".into(),
            secs_left: None,
            message: None,
            snapshot: None,
        },
    );
    let res = tauri::async_runtime::spawn_blocking(move || device::fetch_snapshot(&cfg))
        .await
        .map_err(|e| e.to_string())?;
    match res {
        Ok(snap) => {
            device::save_snapshot(&cache_root, &snap);
            let _ = app.emit(
                "device:status",
                DeviceEventDto {
                    state: "connected".into(),
                    secs_left: None,
                    message: None,
                    snapshot: Some(snap.clone()),
                },
            );
            Ok(snap)
        }
        Err(err) => {
            let st = if device::is_likely_sleeping_error(&err) {
                "sleeping"
            } else {
                "error"
            };
            let _ = app.emit(
                "device:status",
                DeviceEventDto {
                    state: st.into(),
                    secs_left: None,
                    message: Some(err.clone()),
                    snapshot: None,
                },
            );
            Err(err)
        }
    }
}

#[tauri::command]
fn start_wait_for_wake_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: u16,
    password: String,
) {
    let (cfg, cache_root) = make_ssh_cfg(&state, host, port, password);
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = state.wake_cancel.lock().unwrap();
        guard.store(true, Ordering::SeqCst);
        *guard = cancel.clone();
    }
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !cancel.load(Ordering::SeqCst) && Instant::now() < deadline {
            let secs_left = deadline.saturating_duration_since(Instant::now()).as_secs();
            let _ = app.emit(
                "device:status",
                DeviceEventDto {
                    state: "waiting".into(),
                    secs_left: Some(secs_left),
                    message: None,
                    snapshot: None,
                },
            );
            if deploy::tcp_probe(&cfg, Duration::from_millis(1200)) {
                let _ = app.emit(
                    "device:status",
                    DeviceEventDto {
                        state: "connecting".into(),
                        secs_left: None,
                        message: None,
                        snapshot: None,
                    },
                );
                match device::fetch_snapshot(&cfg) {
                    Ok(snap) => {
                        device::save_snapshot(&cache_root, &snap);
                        let _ = app.emit(
                            "device:status",
                            DeviceEventDto {
                                state: "connected".into(),
                                secs_left: None,
                                message: None,
                                snapshot: Some(snap),
                            },
                        );
                    }
                    Err(err) => {
                        let _ = app.emit(
                            "device:status",
                            DeviceEventDto {
                                state: "error".into(),
                                secs_left: None,
                                message: Some(err),
                                snapshot: None,
                            },
                        );
                    }
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(700));
        }
        if !cancel.load(Ordering::SeqCst) {
            let _ = app.emit(
                "device:status",
                DeviceEventDto {
                    state: "sleeping".into(),
                    secs_left: None,
                    message: Some("Timed out after 60s — wake the Nest dial and try again".into()),
                    snapshot: None,
                },
            );
        }
    });
}

#[tauri::command]
fn cancel_wait_for_wake_cmd(app: AppHandle, state: State<'_, AppState>) {
    state.wake_cancel.lock().unwrap().store(true, Ordering::SeqCst);
    let _ = app.emit(
        "device:status",
        DeviceEventDto {
            state: "sleeping".into(),
            secs_left: None,
            message: Some("Wake wait cancelled".into()),
            snapshot: None,
        },
    );
}

#[tauri::command]
async fn device_activate_theme_cmd(
    state: State<'_, AppState>,
    theme_id: String,
    host: String,
    port: u16,
    password: String,
) -> Result<DeviceSnapshot, String> {
    let (cfg, cache_root) = make_ssh_cfg(&state, host, port, password);
    let snap = tauri::async_runtime::spawn_blocking(move || {
        deploy::activate_theme(&cfg, &theme_id)?;
        std::thread::sleep(Duration::from_millis(400));
        device::fetch_snapshot(&cfg)
    })
    .await
    .map_err(|e| e.to_string())??;
    device::save_snapshot(&cache_root, &snap);
    Ok(snap)
}

#[tauri::command]
async fn device_delete_theme_cmd(
    state: State<'_, AppState>,
    theme_id: String,
    host: String,
    port: u16,
    password: String,
) -> Result<DeviceSnapshot, String> {
    let (cfg, cache_root) = make_ssh_cfg(&state, host, port, password);
    let snap = tauri::async_runtime::spawn_blocking(move || {
        deploy::remove_remote_theme(&cfg, &theme_id)?;
        device::fetch_snapshot(&cfg)
    })
    .await
    .map_err(|e| e.to_string())??;
    device::save_snapshot(&cache_root, &snap);
    Ok(snap)
}

#[tauri::command]
async fn device_restart_nestlocal_cmd(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    password: String,
) -> Result<DeviceSnapshot, String> {
    let (cfg, cache_root) = make_ssh_cfg(&state, host, port, password);
    let snap = tauri::async_runtime::spawn_blocking(move || {
        deploy::restart_nestlocal(&cfg)?;
        std::thread::sleep(Duration::from_millis(1200));
        device::fetch_snapshot(&cfg)
    })
    .await
    .map_err(|e| e.to_string())??;
    device::save_snapshot(&cache_root, &snap);
    Ok(snap)
}

pub fn run(workspace: PathBuf, ws_themes: PathBuf, cache_themes: PathBuf, initial: Option<String>) {
    let cache_root = bootstrap::resolve_catalog_cache_dir();
    let mut ssh = SshConfig::default();
    if ssh.host.trim().is_empty() {
        if let Some(saved) = device::load_profile(&cache_root) {
            ssh.host = saved.host;
            if saved.port > 0 {
                ssh.port = saved.port;
            }
        }
    }

    let mut core = StudioCore {
        workspace: workspace.clone(),
        ws_themes,
        cache_root,
        cache_themes,
        selected: String::new(),
        sim: SimState::default(),
        render_tx: spawn_render_worker(),
        error: None,
        started: Instant::now(),
        changed_screen: 0.0,
        changed_target: 0.0,
        turned_target: -100.0,
        reload_count: 0,
        last_stamp: None,
        smooth_frame_ms: 0.0,
        animating: false,
        last_ctl_seq: 0,
        catalog_themes: Vec::new(),
        ssh,
    };

    let themes = core.discover_themes();
    core.selected = initial
        .filter(|w| themes.iter().any(|t| &t.id == w))
        .or_else(|| themes.iter().find(|t| t.id == "solstice").map(|t| t.id.clone()))
        .or_else(|| themes.first().map(|t| t.id.clone()))
        .unwrap_or_default();
    core.load_selected();

    let core_arc = Arc::new(Mutex::new(core));
    let app_state = AppState {
        core: core_arc.clone(),
        wake_cancel: Arc::new(Mutex::new(Arc::new(AtomicBool::new(false)))),
    };

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let core_bg = core_arc.clone();
            let ws_bg = workspace.clone();
            std::thread::spawn(move || {
                let mut tick = 0u32;
                loop {
                    std::thread::sleep(Duration::from_millis(50));
                    tick = tick.wrapping_add(1);
                    if let Some(cmd) = ipc::poll_command(&ws_bg) {
                        let ev = {
                            let mut c = core_bg.lock().unwrap();
                            c.apply_ctl(cmd)
                        };
                        let _ = handle.emit("studio:ctl", ev);
                    }
                    if tick.is_multiple_of(5) {
                        let reloaded = {
                            let mut c = core_bg.lock().unwrap();
                            let dir = c.theme_dir(&c.selected);
                            let stamp = dir_stamp(&dir);
                            if stamp != c.last_stamp {
                                c.load_selected();
                                Some((c.reload_count, c.error.clone(), c.discover_themes()))
                            } else {
                                None
                            }
                        };
                        if let Some((count, err, themes)) = reloaded {
                            let _ = handle.emit(
                                "studio:reloaded",
                                serde_json::json!({ "reload_count": count, "error": err, "themes": themes }),
                            );
                        }
                    }
                }
            });
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_init_state,
            render_dial_frame,
            get_render_error,
            select_theme,
            reload_theme,
            create_theme,
            delete_theme,
            build_ai_prompt,
            check_theme_cmd,
            save_png_cmd,
            save_grid_cmd,
            export_tarball_cmd,
            import_tarball_cmd,
            open_theme_folder,
            open_workspace_folder,
            open_external_url,
            fetch_catalog_cmd,
            list_local_remixes_cmd,
            set_theme_version_cmd,
            revert_theme_cmd,
            download_catalog_theme_cmd,
            uncache_catalog_theme_cmd,
            probe_device_cmd,
            deploy_theme_cmd,
            deploy_catalog_theme_cmd,
            device_update_theme_cmd,
            list_devices_cmd,
            save_devices_cmd,
            load_device_snapshot_cmd,
            fetch_latest_unfr0zen_release_cmd,
            device_backup_config_cmd,
            device_support_report_cmd,
            refresh_device_cmd,
            start_wait_for_wake_cmd,
            cancel_wait_for_wake_cmd,
            device_activate_theme_cmd,
            device_delete_theme_cmd,
            device_restart_nestlocal_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error running unfr0zen Theme Studio");
}
