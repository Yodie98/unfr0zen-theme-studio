//! Stock `unfr0zen` thermostat, clock, and weather simulation state for unfr0zen Theme Studio.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use chrono::{Datelike, Local, Timelike};
use serde_json::json;

use crate::engine::soft::Renderer;
use crate::engine::theme::{Clock, Nest, Theme, ThermostatView, Ui};

pub const DIAL_480: u32 = 480;
pub const DIAL_320: u32 = 320;

/// All 15 Home Assistant weather conditions documented in `unfr0zen`, plus `none`.
pub const CONDITIONS: &[&str] = &[
    "sunny",
    "clear-night",
    "partlycloudy",
    "cloudy",
    "fog",
    "rainy",
    "pouring",
    "lightning",
    "lightning-rainy",
    "snowy",
    "snowy-rainy",
    "hail",
    "windy",
    "windy-variant",
    "exceptional",
    "none",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ScenePreset {
    pub id: &'static str,
    pub label: &'static str,
}

pub const SCENE_PRESETS: &[ScenePreset] = &[
    ScenePreset { id: "heating", label: "Heating" },
    ScenePreset { id: "heat-idle", label: "Heat Idle" },
    ScenePreset { id: "cooling", label: "Cooling" },
    ScenePreset { id: "heat-cool", label: "Heat · Cool" },
    ScenePreset { id: "eco", label: "Eco" },
    ScenePreset { id: "off", label: "System Off" },
    ScenePreset { id: "rainy-night", label: "Rainy Night" },
    ScenePreset { id: "snowy-day", label: "Snowy Day" },
    ScenePreset { id: "storm", label: "Thunderstorm" },
    ScenePreset { id: "locked", label: "PIN Locked" },
    ScenePreset { id: "missing", label: "No Weather / Humidity" },
];

#[derive(Clone, PartialEq)]
pub struct SimState {
    pub dial_px: u32,
    pub unit_f: bool,
    pub mode: String,
    pub hvac: &'static str,
    pub target_c: f32,
    pub low_c: f32,
    pub high_c: f32,
    pub current_c: f32,
    pub humidity: f32,
    pub show_humidity: bool,

    // Eco & Safety limits (Celsius)
    pub eco_low_c: f32,
    pub eco_low_enabled: bool,
    pub eco_high_c: f32,
    pub eco_high_enabled: bool,
    pub safety_low_c: f32,
    pub safety_low_enabled: bool,
    pub safety_high_c: f32,
    pub safety_high_enabled: bool,
    pub safety_active: bool,

    // Equipment & flags
    pub can_heat: bool,
    pub can_cool: bool,
    pub leaf_on: bool,
    pub fan_on: bool,
    pub stage: u8,
    pub alt: u8,
    pub aux: bool,
    pub emergency: bool,
    pub sunblock: bool,
    pub early_on: bool,
    pub locked: bool,
    pub time_to_target: u32,
    pub range_mode: u8, // 0=none, 1=low, 2=high, 3=low+edit, 4=high+edit

    // Clock & Weather
    pub twelve_hour: bool,
    pub live_clock: bool,
    pub manual_hour: u8,
    pub manual_minute: u8,
    pub outdoor_c: f32,
    pub outdoor_humidity: u8,
    pub condition: String,
    pub show_forecast: bool,
}

impl Default for SimState {
    fn default() -> Self {
        Self {
            dial_px: DIAL_480,
            unit_f: true,
            mode: "heat".into(),
            hvac: "heating",
            target_c: 21.5,
            low_c: 19.5,
            high_c: 24.0,
            current_c: 20.5,
            humidity: 42.0,
            show_humidity: true,
            eco_low_c: 14.44,
            eco_low_enabled: true,
            eco_high_c: 26.67,
            eco_high_enabled: true,
            safety_low_c: 4.44,
            safety_low_enabled: true,
            safety_high_c: 35.0,
            safety_high_enabled: false,
            safety_active: false,
            can_heat: true,
            can_cool: true,
            leaf_on: false,
            fan_on: false,
            stage: 1,
            alt: 0,
            aux: false,
            emergency: false,
            sunblock: false,
            early_on: false,
            locked: false,
            time_to_target: 18,
            range_mode: 0,
            twelve_hour: true,
            live_clock: true,
            manual_hour: 14,
            manual_minute: 30,
            outdoor_c: 11.0,
            outdoor_humidity: 62,
            condition: "partlycloudy".into(),
            show_forecast: true,
        }
    }
}

fn stock_weather_image(condition: &str, day: bool) -> Option<&'static str> {
    if condition == "none" {
        return None;
    }
    Some(match (condition, day) {
        ("sunny" | "clear-night", true) => "unit:Weather_ClearDay.png",
        ("sunny" | "clear-night", false) => "unit:Weather_ClearNight.png",
        ("partlycloudy", true) => "unit:Weather_PartlyCloudyDay.png",
        ("partlycloudy", false) => "unit:Weather_PartlyCloudyNight.png",
        ("cloudy" | "fog" | "windy" | "windy-variant", _) => "unit:Weather_Cloudy.png",
        ("rainy" | "pouring" | "lightning" | "lightning-rainy", _) => "unit:Weather_Rain.png",
        ("snowy" | "snowy-rainy" | "hail", _) => "unit:Weather_Snow.png",
        _ => "unit:Weather_Default.png",
    })
}

impl SimState {
    pub fn to_shown(&self, c: f32) -> f32 {
        if self.unit_f {
            (c * 1.8 + 32.0).round()
        } else {
            (c * 2.0).round() / 2.0
        }
    }

    pub fn to_shown_exact(&self, c: f32) -> f32 {
        if self.unit_f { c * 1.8 + 32.0 } else { c }
    }

    #[allow(clippy::wrong_self_convention)]
    pub fn from_shown(&self, shown: f32) -> f32 {
        if self.unit_f { (shown - 32.0) / 1.8 } else { shown }
    }

    pub fn step_c(&self) -> f32 {
        if self.unit_f { 5.0 / 9.0 } else { 0.5 }
    }

    pub fn unit_suffix(&self) -> &'static str {
        if self.unit_f { "°F" } else { "°C" }
    }

    pub fn apply_preset(&mut self, id: &str) {
        self.locked = false;
        self.safety_active = false;
        self.show_humidity = true;
        self.show_forecast = true;
        match id {
            "heating" => {
                self.mode = "heat".into();
                self.hvac = "heating";
                self.target_c = 22.0;
                self.current_c = 20.0;
                self.condition = "partlycloudy".into();
                self.outdoor_c = 9.5;
            }
            "heat-idle" => {
                self.mode = "heat".into();
                self.hvac = "idle";
                self.target_c = 21.0;
                self.current_c = 21.0;
                self.condition = "sunny".into();
                self.outdoor_c = 14.0;
            }
            "cooling" => {
                self.mode = "cool".into();
                self.hvac = "cooling";
                self.target_c = 21.5;
                self.current_c = 24.0;
                self.condition = "sunny".into();
                self.outdoor_c = 31.0;
            }
            "heat-cool" => {
                self.mode = "heat-cool".into();
                self.hvac = "idle";
                self.low_c = 19.5;
                self.high_c = 24.0;
                self.current_c = 21.0;
                self.condition = "cloudy".into();
                self.outdoor_c = 12.0;
            }
            "eco" => {
                self.mode = "eco".into();
                self.hvac = "idle";
                self.current_c = 20.5;
                self.condition = "partlycloudy".into();
            }
            "off" => {
                self.mode = "off".into();
                self.hvac = "idle";
                self.current_c = 20.0;
                self.condition = "fog".into();
                self.outdoor_c = 6.0;
            }
            "rainy-night" => {
                self.mode = "heat".into();
                self.hvac = "heating";
                self.live_clock = false;
                self.manual_hour = 22;
                self.manual_minute = 15;
                self.condition = "rainy".into();
                self.outdoor_c = 6.0;
            }
            "snowy-day" => {
                self.mode = "heat".into();
                self.hvac = "heating";
                self.live_clock = false;
                self.manual_hour = 10;
                self.manual_minute = 30;
                self.condition = "snowy".into();
                self.outdoor_c = -3.0;
            }
            "storm" => {
                self.mode = "heat".into();
                self.hvac = "idle";
                self.live_clock = false;
                self.manual_hour = 17;
                self.manual_minute = 0;
                self.condition = "lightning-rainy".into();
                self.outdoor_c = 18.0;
            }
            "locked" => {
                self.mode = "heat".into();
                self.hvac = "idle";
                self.locked = true;
            }
            "missing" => {
                self.mode = "heat".into();
                self.hvac = "idle";
                self.show_humidity = false;
                self.condition = "none".into();
                self.show_forecast = false;
            }
            _ => {}
        }
        self.sanitize();
    }

    /// Keeps `hvac`, `range_mode`, and `low/high` consistent with the chosen mode & wiring.
    pub fn sanitize(&mut self) {
        match self.mode.as_str() {
            "off" => self.hvac = "idle",
            "heat" if self.hvac == "cooling" => self.hvac = "idle",
            "cool" if self.hvac == "heating" => self.hvac = "idle",
            _ => {}
        }
        if !self.can_heat && self.hvac == "heating" {
            self.hvac = "idle";
        }
        if !self.can_cool && self.hvac == "cooling" {
            self.hvac = "idle";
        }
        if self.mode != "heat-cool" {
            self.range_mode = 0;
        }
        if self.high_c < self.low_c + 1.5 {
            self.high_c = (self.low_c + 1.5).min(32.0);
        }
    }

    pub fn build_ui(
        &self,
        now: f64,
        design: f32,
        nudge: f32,
        changed_screen: f64,
        changed_target: f64,
        turned_target: f64,
    ) -> Ui {
        let local = Local::now();
        let (hour, minute, second, weekday) = if self.live_clock {
            (
                local.hour() as u8,
                local.minute() as u8,
                local.second() as u8,
                local.weekday().num_days_from_sunday() as u8,
            )
        } else {
            (self.manual_hour, self.manual_minute, 0, 6)
        };
        let utc_offset = local.offset().local_minus_utc();
        let epoch = if self.live_clock {
            local.timestamp()
        } else {
            let base = local.date_naive().and_hms_opt(hour as u32, minute as u32, 0).unwrap();
            base.and_utc().timestamp() - i64::from(utc_offset)
        };
        let day_start = epoch - i64::from(hour) * 3600 - i64::from(minute) * 60 - i64::from(second);
        let sunrise = day_start + 6 * 3600 + 48 * 60;
        let sunset = day_start + 18 * 3600 + 52 * 60;
        let is_day = epoch >= sunrise && epoch < sunset;

        let weather_json = if self.condition == "none" {
            json!({})
        } else {
            let mut w = json!({
                "temp_c": (self.outdoor_c * 10.0).round() / 10.0,
                "humidity": self.outdoor_humidity,
                "condition": self.condition,
                "icon": self.condition,
                "sunrise": sunrise,
                "sunset": sunset,
            });
            if self.show_forecast {
                w["forecast"] = json!({
                    "hourly": (1..=6).map(|h| json!({
                        "hour": (u32::from(hour) + h) % 24,
                        "time": epoch + i64::from(h) * 3600,
                        "temp_c": ((self.outdoor_c + h as f32 * 0.5) * 10.0).round() / 10.0,
                        "humidity": self.outdoor_humidity,
                    })).collect::<Vec<_>>(),
                    "daily": [{
                        "date": epoch,
                        "temp_high_c": ((self.outdoor_c + 4.5) * 10.0).round() / 10.0,
                        "temp_low_c": ((self.outdoor_c - 5.0) * 10.0).round() / 10.0,
                        "humidity": self.outdoor_humidity,
                    }],
                });
            }
            w
        };

        let unit = if self.unit_f { "F" } else { "C" };
        let (range, range_editing) = if self.mode == "heat-cool" {
            match self.range_mode {
                1 => (Some("low"), false),
                2 => (Some("high"), false),
                3 => (Some("low"), true),
                4 => (Some("high"), true),
                _ => (None, false),
            }
        } else {
            (None, false)
        };

        let state_obj = json!({
            "mode": if self.mode == "heat-cool" { "heat_cool" } else { self.mode.as_str() },
            "action": self.hvac,
            "target": self.target_c,
            "current_temperature": self.current_c,
            "current_humidity": if self.show_humidity { json!(self.humidity) } else { json!(null) },
            "fan_mode": if self.fan_on { "on" } else { "auto" },
            "eco_mode": if self.mode == "eco" { "manual-eco" } else { "schedule" },
            "away_temperature_low": self.eco_low_c,
            "away_temperature_high": self.eco_high_c,
            "away_temperature_low_enabled": self.eco_low_enabled,
            "away_temperature_high_enabled": self.eco_high_enabled,
        });

        let data = Rc::new(json!({
            "dev": {
                "temperature_scale": unit,
                "current_humidity": if self.show_humidity { json!(self.humidity) } else { json!(null) },
                "temperature_lock": self.locked,
                "sunlight_correction_active": self.sunblock,
                "preconditioning_active": self.early_on,
                "hvac_safety_shutoff_active": self.safety_active,
                "leaf": self.leaf_on,
                "eco": { "mode": if self.mode == "eco" { "manual-eco" } else { "schedule" } },
                "away_temperature_low": self.eco_low_c,
                "away_temperature_high": self.eco_high_c,
                "away_temperature_low_enabled": self.eco_low_enabled,
                "away_temperature_high_enabled": self.eco_high_enabled,
                "lower_safety_temp": self.safety_low_c,
                "lower_safety_temp_enabled": self.safety_low_enabled,
                "upper_safety_temp": self.safety_high_c,
                "upper_safety_temp_enabled": self.safety_high_enabled,
            },
            "shared": {
                "target_temperature_type": match self.mode.as_str() {
                    "heat-cool" => "range",
                    "eco" => "heat",
                    other => other,
                },
                "target_temperature": self.target_c,
                "target_temperature_low": self.low_c,
                "target_temperature_high": self.high_c,
                "current_temperature": self.current_c,
                "hvac_heater_state": self.hvac == "heating",
                "hvac_ac_state": self.hvac == "cooling",
                "hvac_fan_state": self.fan_on,
                "can_heat": self.can_heat,
                "can_cool": self.can_cool,
            },
            "state": state_obj,
            "weather": weather_json,
        }));

        let preconditioning = if self.early_on {
            Some(if self.mode == "cool" || self.hvac == "cooling" { "cool" } else { "heat" })
        } else {
            None
        };

        Ui {
            now,
            screen: "home",
            design,
            dial_px: self.dial_px as f32,
            thermostat: ThermostatView {
                target: self.to_shown(self.target_c),
                current: self.to_shown_exact(self.current_c),
                min: if self.unit_f { 48.2 } else { 9.0 },
                max: if self.unit_f { 89.6 } else { 32.0 },
                unit,
                mode: self.mode.clone(),
                hvac: self.hvac,
                stage: self.stage,
                aux: self.aux,
                emergency: self.emergency,
                alt: self.alt,
                preconditioning,
                safety: self.safety_active,
                leaf_on: self.leaf_on || self.mode == "eco",
                nudge,
                sunblock: self.sunblock,
                outdoor: if self.condition == "none" { None } else { Some(self.to_shown_exact(self.outdoor_c)) },
                weather_image: stock_weather_image(&self.condition, is_day),
                online: true,
                time_to_target: (self.time_to_target > 0 && self.hvac != "idle").then_some(self.time_to_target),
                low: self.to_shown(self.low_c),
                high: self.to_shown(self.high_c),
                humidity: self.show_humidity.then_some(self.humidity),
                can_heat: self.can_heat,
                can_cool: self.can_cool,
                range,
                range_editing,
                eco: self.mode == "eco",
                farsight: "target_temp",
                ..Default::default()
            },
            fan_on: self.fan_on,
            clock: Clock {
                weekday,
                hour,
                minute,
                second,
                epoch,
                utc_offset,
                twelve_hour: self.twelve_hour,
                weekday_date: None,
                weekday_day: None,
            },
            changed_screen,
            changed_target,
            turned_target,
            nest: Nest(data),
        }
    }
}

/// Converts premultiplied tiny-skia RGBA bytes into circularly clipped RGBA.
pub fn circular_rgba(src: &[u8], dial_px: u32, premultiplied_out: bool) -> Vec<u8> {
    let mut rgba = src.to_vec();
    let half = dial_px as f32 * 0.5;
    let r = half - 1.0;
    for y in 0..dial_px {
        for x in 0..dial_px {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * dial_px + x) * 4) as usize;
            if !premultiplied_out {
                let a = rgba[idx + 3] as f32;
                if a > 0.0 && a < 255.0 {
                    let inv = 255.0 / a;
                    rgba[idx] = (rgba[idx] as f32 * inv).min(255.0) as u8;
                    rgba[idx + 1] = (rgba[idx + 1] as f32 * inv).min(255.0) as u8;
                    rgba[idx + 2] = (rgba[idx + 2] as f32 * inv).min(255.0) as u8;
                }
            }
            if dist > r {
                let cov = (r + 1.0 - dist).clamp(0.0, 1.0);
                if premultiplied_out {
                    rgba[idx] = (rgba[idx] as f32 * cov) as u8;
                    rgba[idx + 1] = (rgba[idx + 1] as f32 * cov) as u8;
                    rgba[idx + 2] = (rgba[idx + 2] as f32 * cov) as u8;
                }
                rgba[idx + 3] = (rgba[idx + 3] as f32 * cov) as u8;
            }
        }
    }
    rgba
}

/// Renders one theme frame to a circular straight-RGBA PNG buffer.
pub fn render_to_rgba(theme: &Theme, renderer: &mut Renderer, ui: &Ui, dial_px: u32) -> Result<Vec<u8>, String> {
    renderer.begin(dial_px as f32, theme.design);
    let mut painter = renderer.painter(&theme.dir);
    theme.draw(&mut painter, ui)?;
    Ok(circular_rgba(renderer.pixmap.data(), dial_px, false))
}

pub fn save_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    image::save_buffer(path, rgba, width, height, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

/// Renders a 2x2 showcase PNG (Heating, Cooling, Eco, Heat-Cool + rain) at 480px.
pub fn export_showcase_grid(dir: &Path, base_sim: &SimState, out: &Path) -> Result<(), String> {
    let theme = Theme::load(dir)?;
    let mut renderer = Renderer::new(DIAL_480, DIAL_480).map_err(|e| e.to_string())?;
    renderer.use_fonts(&theme.fonts)?;

    let scenes: [(&str, &str, &str, f32, f32); 4] = [
        ("heat", "heating", "partlycloudy", 21.5, 20.5),
        ("cool", "cooling", "sunny", 21.5, 23.0),
        ("eco", "idle", "clear-night", 21.5, 21.0),
        ("heat-cool", "idle", "rainy", 21.5, 21.0),
    ];

    let mut tiles = Vec::with_capacity(4);
    for (mode, hvac, cond, target_c, current_c) in scenes {
        let mut s = base_sim.clone();
        s.dial_px = DIAL_480;
        s.mode = mode.into();
        s.hvac = hvac;
        s.target_c = target_c;
        s.current_c = current_c;
        s.safety_active = false;
        s.aux = false;
        s.emergency = false;
        s.sunblock = false;
        s.early_on = false;
        s.locked = false;
        s.range_mode = 0;
        s.live_clock = false;
        s.manual_hour = 14;
        s.manual_minute = 30;
        s.condition = cond.into();
        s.sanitize();
        let ui = s.build_ui(2.4, theme.design, 0.0, 0.0, 0.0, -100.0);
        tiles.push(render_to_rgba(&theme, &mut renderer, &ui, DIAL_480)?);
    }

    let pad = 36u32;
    let gw = DIAL_480 * 2 + pad * 3;
    let gh = DIAL_480 * 2 + pad * 3;
    let mut canvas = vec![0u8; (gw * gh * 4) as usize];
    for px in canvas.as_chunks_mut::<4>().0 {
        *px = [9, 9, 11, 255];
    }
    let offsets = [
        (pad, pad),
        (DIAL_480 + pad * 2, pad),
        (pad, DIAL_480 + pad * 2),
        (DIAL_480 + pad * 2, DIAL_480 + pad * 2),
    ];
    for (tile, (ox, oy)) in tiles.iter().zip(offsets) {
        for y in 0..DIAL_480 {
            for x in 0..DIAL_480 {
                let si = ((y * DIAL_480 + x) * 4) as usize;
                let a = tile[si + 3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let di = (((oy + y) * gw + (ox + x)) * 4) as usize;
                let inv = 1.0 - a;
                canvas[di] = (tile[si] as f32 * a + canvas[di] as f32 * inv).round() as u8;
                canvas[di + 1] = (tile[si + 1] as f32 * a + canvas[di + 1] as f32 * inv).round() as u8;
                canvas[di + 2] = (tile[si + 2] as f32 * a + canvas[di + 2] as f32 * inv).round() as u8;
                canvas[di + 3] = 255;
            }
        }
    }
    save_png(out, &canvas, gw, gh)
}

#[derive(Clone, Debug)]
pub struct CheckReport {
    pub theme_id: String,
    pub scene_count: usize,
    pub load_ms: f32,
    pub avg_ms: f32,
    pub max_ms: f32,
    pub warnings: Vec<String>,
}

/// Validates a theme folder against stock `unfr0zen` rules and renders 12 scenes at both 480px and 320px.
pub fn validate_theme(dir: &Path, theme_id: &str) -> Result<CheckReport, String> {
    if theme_id.is_empty()
        || theme_id.len() > 64
        || !theme_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!("invalid theme folder id '{theme_id}' (ASCII letters, digits, '-' and '_' only, <= 64 chars)"));
    }
    let manifest = dir.join("theme.lua");
    if !manifest.is_file() {
        return Err(format!("theme.lua not found in {}", dir.display()));
    }
    let meta = std::fs::metadata(&manifest).map_err(|e| e.to_string())?;
    if meta.len() > (256 << 10) {
        return Err(format!("theme.lua is {} bytes (limit is 256 KiB)", meta.len()));
    }

    let mut warnings = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") && name != "metadata.json" {
                warnings.push(format!("'{name}' is not allowed in the official unfr0zen/themes catalog"));
            }
        }
    }

    let load_start = Instant::now();
    let theme = Theme::load(dir)?;
    let load_ms = load_start.elapsed().as_secs_f32() * 1000.0;

    type SceneCase = (&'static str, fn(&mut SimState), f64);
    let cases: [SceneCase; 12] = [
        ("heat-heating-F", |s| { s.unit_f = true; s.apply_preset("heating"); }, -100.0),
        ("heat-heating-C", |s| { s.unit_f = false; s.apply_preset("heating"); }, -100.0),
        ("cool-cooling-F", |s| { s.unit_f = true; s.apply_preset("cooling"); }, -100.0),
        ("heat-cool-pick", |s| { s.apply_preset("heat-cool"); s.range_mode = 3; }, 0.7),
        ("eco-F", |s| { s.unit_f = true; s.apply_preset("eco"); }, -100.0),
        ("eco-C", |s| { s.unit_f = false; s.apply_preset("eco"); s.hvac = "heating"; }, -100.0),
        ("off-safety", |s| { s.apply_preset("off"); s.safety_low_enabled = true; }, -100.0),
        ("rainy-night", |s| { s.apply_preset("rainy-night"); }, -100.0),
        ("snowy-day", |s| { s.apply_preset("snowy-day"); }, -100.0),
        ("storm", |s| { s.apply_preset("storm"); }, -100.0),
        ("locked-turning", |s| { s.apply_preset("locked"); }, 0.4),
        ("missing-data", |s| { s.apply_preset("missing"); }, -100.0),
    ];

    let mut max_ms = 0.0f32;
    let mut sum_ms = 0.0f32;
    let mut total_frames = 0usize;

    for dial_px in [DIAL_480, DIAL_320] {
        let mut renderer = Renderer::new(dial_px, dial_px).map_err(|e| e.to_string())?;
        renderer.use_fonts(&theme.fonts)?;
        for (label, setup, turned) in cases {
            let mut s = SimState { dial_px, ..SimState::default() };
            setup(&mut s);
            s.sanitize();
            let ui = s.build_ui(2.4, theme.design, if turned > 0.0 { 0.35 } else { 0.0 }, 0.0, 0.0, turned);
            let t0 = Instant::now();
            renderer.begin(dial_px as f32, theme.design);
            let mut painter = renderer.painter(&theme.dir);
            theme.draw(&mut painter, &ui).map_err(|e| format!("scene '{label}' @ {dial_px}px failed: {e}"))?;
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            max_ms = max_ms.max(ms);
            sum_ms += ms;
            total_frames += 1;
        }
    }

    Ok(CheckReport {
        theme_id: theme_id.to_string(),
        scene_count: cases.len(),
        load_ms,
        avg_ms: sum_ms / total_frames.max(1) as f32,
        max_ms,
        warnings,
    })
}
