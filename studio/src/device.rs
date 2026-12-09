//! Live thermostat inspection, local snapshot caching, and sleep-aware wake detection over SSH.

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::deploy::{self, SshConfig};

const PROFILE_FILE: &str = "device-profile.json";
const DEVICES_FILE: &str = "devices.json";
const SNAPSHOT_FILE: &str = "device-snapshot.json";
const SAVED_HASHES_FILE: &str = "saved-hashes.json";

pub fn load_saved_hashes(cache_root: &Path) -> HashMap<String, String> {
    std::fs::read(cache_root.join(SAVED_HASHES_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_saved_hashes(cache_root: &Path, map: &HashMap<String, String>) {
    let _ = std::fs::create_dir_all(cache_root);
    if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = std::fs::write(cache_root.join(SAVED_HASHES_FILE), bytes);
    }
}

fn copy_theme_code_files(src: &Path, dst: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_fingerprint_files(src, src, 1, &mut files);
    for rel in files {
        let clean = rel.trim_start_matches("./");
        let from = src.join(clean);
        let to = dst.join(clean);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&from, &to).map_err(|e| format!("Copy {} failed: {e}", from.display()))?;
    }
    Ok(())
}

/// Saves a lightweight checkpoint of a Remix's `.lua` + `metadata.json` files in Studio's OS cache.
pub fn save_theme_checkpoint(cache_root: &Path, id: &str, theme_dir: &Path) {
    let cp = cache_root.join("checkpoints").join(id);
    let _ = std::fs::remove_dir_all(&cp);
    if std::fs::create_dir_all(&cp).is_ok() {
        let _ = copy_theme_code_files(theme_dir, &cp);
    }
}

/// Restores a Remix's `.lua` + `metadata.json` files from its last saved checkpoint.
pub fn revert_theme_checkpoint(cache_root: &Path, id: &str, theme_dir: &Path) -> Result<(), String> {
    let cp = cache_root.join("checkpoints").join(id);
    if !cp.join("theme.lua").is_file() {
        return Err(format!("No saved checkpoint found for '{id}'"));
    }
    copy_theme_code_files(&cp, theme_dir)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedDevice {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LatestRelease {
    pub tag: String,
    pub url: String,
    pub published_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedDeviceProfile {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Telemetry {
    pub unit: String,
    pub mode: String,
    pub hvac: String,
    pub current_c: Option<f64>,
    pub target_c: Option<f64>,
    pub low_c: Option<f64>,
    pub high_c: Option<f64>,
    pub humidity: Option<f64>,
    pub outdoor_c: Option<f64>,
    pub outdoor_humidity: Option<f64>,
    pub weather_condition: Option<String>,
    pub battery_v: Option<f64>,
    pub nest_firmware: Option<String>,
    pub leaf_on: bool,
    pub fan_on: bool,
    pub eco: bool,
    pub locked: bool,
    pub time_to_target: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InstalledThemeInfo {
    pub version: Option<String>,
    pub hash: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub fetched_epoch_ms: u64,
    pub host: String,
    pub version: String,
    pub model: String,
    pub kernel: String,
    pub uptime_secs: Option<u64>,
    pub mem_total_mb: Option<u64>,
    pub mem_avail_mb: Option<u64>,
    pub disk_scratch: String,
    pub scratch_verified: String,
    pub nestlocal_pid: Option<String>,
    pub active_theme: String,
    pub matter_status: String,
    pub zigbee_status: String,
    pub schedule_status: String,
    pub screen_brightness: String,
    pub screen_timeout: String,
    pub supply_alive: String,
    pub installed_themes: Vec<String>,
    #[serde(default)]
    pub installed_theme_info: HashMap<String, InstalledThemeInfo>,
    pub telemetry: Telemetry,
    pub recent_logs: Vec<String>,
}

impl DeviceSnapshot {
    pub fn format_temp(&self, c: f64) -> String {
        if self.telemetry.unit.eq_ignore_ascii_case("C") {
            format!("{c:.1}°C")
        } else {
            let f = c * 1.8 + 32.0;
            format!("{f:.0}°F")
        }
    }

    pub fn format_uptime(&self) -> String {
        let Some(secs) = self.uptime_secs else {
            return "—".into();
        };
        let days = secs / 86400;
        let hours = (secs % 86400) / 3600;
        let mins = (secs % 3600) / 60;
        if days > 0 {
            format!("{days}d {hours}h {mins}m")
        } else if hours > 0 {
            format!("{hours}h {mins}m")
        } else {
            format!("{mins}m")
        }
    }

    pub fn age_label(&self) -> String {
        let now = now_epoch_ms();
        let secs = now.saturating_sub(self.fetched_epoch_ms) / 1000;
        if secs < 15 {
            "just now".into()
        } else if secs < 60 {
            format!("{secs}s ago")
        } else if secs < 3600 {
            format!("{}m ago", secs / 60)
        } else {
            format!("{}h ago", secs / 3600)
        }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn load_profile(cache_root: &Path) -> Option<SavedDeviceProfile> {
    let bytes = std::fs::read(cache_root.join(PROFILE_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_profile(cache_root: &Path, cfg: &SshConfig) {
    let _ = std::fs::create_dir_all(cache_root);
    let profile = SavedDeviceProfile {
        host: cfg.host.trim().to_string(),
        port: cfg.port,
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&profile) {
        let _ = std::fs::write(cache_root.join(PROFILE_FILE), bytes);
    }
}

pub fn load_snapshot(cache_root: &Path) -> Option<DeviceSnapshot> {
    let bytes = std::fs::read(cache_root.join(SNAPSHOT_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_snapshot(cache_root: &Path, snap: &DeviceSnapshot) {
    let _ = std::fs::create_dir_all(cache_root);
    if let Ok(bytes) = serde_json::to_vec_pretty(snap) {
        let _ = std::fs::write(cache_root.join(SNAPSHOT_FILE), bytes);
    }
}

/// Single-shot batched SSH probe: grabs firmware, hardware, services, themes,
/// live `/var/run/unfr0zen/theme.native.json` telemetry, and redacted log tail in ~1s.
pub fn fetch_snapshot(cfg: &SshConfig) -> Result<DeviceSnapshot, String> {
    // Always prefix markers with `\n` because several Nest files (device-tree/model,
    // theme.status, matter.status, etc.) do not end with a trailing newline.
    let remote = r#"
printf '\n===SEC:VERSION===\n'; cat /etc/unfr0zen/version 2>/dev/null || true
printf '\n===SEC:MODEL===\n'; tr -d '\0' < /proc/device-tree/model 2>/dev/null || uname -m
printf '\n===SEC:KERNEL===\n'; uname -sr 2>/dev/null || true
printf '\n===SEC:UPTIME===\n'; cat /proc/uptime 2>/dev/null || true
printf '\n===SEC:MEMINFO===\n'; grep -E '^(MemTotal|MemFree|MemAvailable|Buffers|Cached):' /proc/meminfo 2>/dev/null || true
printf '\n===SEC:DISK===\n'; df -h /media/scratch 2>/dev/null | tail -n 1 || true
printf '\n===SEC:PID===\n'; p=$(cat /var/run/nestlocal.pid 2>/dev/null || true); if [ -n "$p" ] && [ -d "/proc/$p" ]; then echo "$p"; fi
printf '\n===SEC:THEME===\n'; cat /var/run/unfr0zen/theme.status 2>/dev/null || cat /media/data/nestlocal.theme 2>/dev/null || true
printf '\n===SEC:MATTER===\n'; cat /var/run/unfr0zen/matter.status 2>/dev/null || true
printf '\n===SEC:ZIGBEE===\n'; cat /var/run/unfr0zen/zigbee.status 2>/dev/null || true
printf '\n===SEC:SCHED===\n'; cat /var/run/unfr0zen/schedule.status 2>/dev/null || true
printf '\n===SEC:BRIGHT===\n'; cat /var/run/unfr0zen/screen.brightness 2>/dev/null || true
printf '\n===SEC:TIMEOUT===\n'; cat /var/run/unfr0zen/screen.timeout 2>/dev/null || true
printf '\n===SEC:SUPPLY===\n'; if [ -f /var/run/unfr0zen/supply-alive ]; then echo "Online"; else echo "Unknown"; fi
printf '\n===SEC:THEMES===\n'; for d in /media/scratch/.unfr0zen/themes/*; do [ -f "$d/theme.lua" ] && basename "$d"; done 2>/dev/null || true
printf '\n===SEC:THEME_META===\n'; for d in /media/scratch/.unfr0zen/themes/*; do [ -f "$d/theme.lua" ] || continue; id=$(basename "$d"); [ "$id" = "common" ] && continue; ver=""; if [ -f "$d/metadata.json" ]; then ver=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$d/metadata.json" | head -n 1); fi; h=$( (cd "$d" && find . -maxdepth 3 -type f \( -name '*.lua' -o -name 'metadata.json' \) | LC_ALL=C sort | while IFS= read -r f; do sha256sum "$f"; done) 2>/dev/null | sha256sum | cut -d' ' -f1 ); printf '%s\t%s\t%s\n' "$id" "$ver" "$h"; done 2>/dev/null || true
printf '\n===SEC:SCRATCH===\n'; grep 'scratch:' /media/data/nestlocal.log 2>/dev/null | tail -n 1 || true
printf '\n===SEC:NATIVE===\n'; cat /var/run/unfr0zen/theme.native.json 2>/dev/null || true
printf '\n===SEC:LOGS===\n'; tail -n 60 /media/data/nestlocal.log 2>/dev/null | grep -viE 'pass|token|secret|key|auth' || true
printf '\n'
"#;
    let raw = deploy::run_ssh(cfg, remote)?;
    let sections = parse_sections(&raw);

    let sec = |name: &str| sections.get(name).map(|s| s.trim().to_string()).unwrap_or_default();

    let uptime_secs = sec("UPTIME")
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|v| v as u64);

    let (mem_total_mb, mem_avail_mb) = parse_meminfo(&sec("MEMINFO"));

    let mut installed_themes: Vec<String> = sec("THEMES")
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "common")
        .map(ToString::to_string)
        .collect();
    installed_themes.sort();

    let mut installed_theme_info: HashMap<String, InstalledThemeInfo> = HashMap::new();
    for line in sec("THEME_META").lines() {
        let mut cols = line.split('\t');
        let Some(id) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let ver = cols
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let hash = cols.next().map(str::trim).unwrap_or("").to_string();
        installed_theme_info.insert(id.to_string(), InstalledThemeInfo { version: ver, hash });
    }

    let scratch_verified = sec("SCRATCH")
        .split("scratch:")
        .nth(1)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let pid_str = sec("PID");
    let nestlocal_pid = (!pid_str.is_empty()).then_some(pid_str);

    let telemetry = parse_native_json(&sec("NATIVE"));

    let recent_logs = sec("LOGS")
        .lines()
        .map(|l| l.trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect();

    Ok(DeviceSnapshot {
        fetched_epoch_ms: now_epoch_ms(),
        host: cfg.host_only().unwrap_or_else(|_| cfg.host.clone()),
        version: fallback(&sec("VERSION"), "unknown"),
        model: fallback(&sec("MODEL"), "unknown"),
        kernel: fallback(&sec("KERNEL"), "—"),
        uptime_secs,
        mem_total_mb,
        mem_avail_mb,
        disk_scratch: format_df_line(&sec("DISK")),
        scratch_verified,
        nestlocal_pid,
        active_theme: fallback(&sec("THEME"), "Stock"),
        matter_status: fallback(&sec("MATTER"), "—"),
        zigbee_status: fallback(&sec("ZIGBEE"), "—"),
        schedule_status: fallback(&sec("SCHED"), "—"),
        screen_brightness: fallback(&sec("BRIGHT"), "—"),
        screen_timeout: fallback(&sec("TIMEOUT"), "—"),
        supply_alive: fallback(&sec("SUPPLY"), "—"),
        installed_themes,
        installed_theme_info,
        telemetry,
        recent_logs,
    })
}

fn fallback(s: &str, default: &str) -> String {
    if s.is_empty() { default.into() } else { s.to_string() }
}

fn parse_sections(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current: Option<String> = None;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("===SEC:") {
            if let Some(name) = rest.strip_suffix("===") {
                current = Some(name.to_string());
                map.entry(name.to_string()).or_insert_with(String::new);
                continue;
            }
        }
        if let Some(ref key) = current {
            if let Some(buf) = map.get_mut(key) {
                buf.push_str(line);
                buf.push('\n');
            }
        }
    }
    map
}

fn parse_meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let mut total_kb = None;
    let mut avail_kb = None;
    let mut free_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => total_kb = Some(val),
            "MemAvailable:" => avail_kb = Some(val),
            "MemFree:" => free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            _ => {}
        }
    }
    let avail = avail_kb.or_else(|| {
        let sum = free_kb + buffers_kb + cached_kb;
        (sum > 0).then_some(sum)
    });
    (total_kb.map(|k| k / 1024), avail.map(|k| k / 1024))
}

fn format_df_line(line: &str) -> String {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() >= 5 {
        format!("{} / {} ({})", parts[2], parts[1], parts[4])
    } else if line.is_empty() {
        "—".into()
    } else {
        line.to_string()
    }
}

fn parse_native_json(text: &str) -> Telemetry {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Telemetry::default();
    };
    // unfr0zen's theme.native.json schema: { theme, picked, dev, shared, state, weather }
    let state = root.get("state").unwrap_or(&Value::Null);
    let dev = root.get("dev").unwrap_or(&Value::Null);
    let shared = root.get("shared").unwrap_or(&Value::Null);
    let weather = root.get("weather").unwrap_or(&Value::Null);

    let f64_any = |vals: &[Option<&Value>]| -> Option<f64> {
        vals.iter()
            .flatten()
            .find_map(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok())))
    };
    let str_any = |vals: &[Option<&Value>]| -> Option<String> {
        vals.iter()
            .flatten()
            .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(ToString::to_string))
    };
    let bool_any = |vals: &[Option<&Value>]| -> bool {
        vals.iter().flatten().any(|v| {
            v.as_bool()
                .unwrap_or_else(|| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("true") || s == "on" || s == "1"))
        })
    };

    let unit = str_any(&[
        state.get("temperature_scale"),
        dev.get("temperature_scale"),
        state.get("unit"),
    ])
    .unwrap_or_else(|| "F".into());

    let raw_mode = str_any(&[
        state.get("mode"),
        shared.get("target_temperature_type"),
    ])
    .unwrap_or_else(|| "—".into());
    let mode = match raw_mode.as_str() {
        "range" | "heat_cool" => "heat-cool".into(),
        other => other.to_string(),
    };

    let hvac = str_any(&[state.get("action"), state.get("hvac")]).unwrap_or_else(|| {
        if bool_any(&[shared.get("hvac_heater_state")]) {
            "heating".into()
        } else if bool_any(&[shared.get("hvac_ac_state")]) {
            "cooling".into()
        } else {
            "idle".into()
        }
    });

    let current_c = f64_any(&[
        state.get("current_temperature"),
        shared.get("current_temperature"),
        dev.get("current_temperature"),
    ]);
    let target_c = f64_any(&[
        state.get("target_temperature"),
        shared.get("target_temperature"),
    ]);
    let low_c = f64_any(&[
        state.get("target_temperature_low"),
        shared.get("target_temperature_low"),
    ]);
    let high_c = f64_any(&[
        state.get("target_temperature_high"),
        shared.get("target_temperature_high"),
    ]);
    let humidity = f64_any(&[
        state.get("current_humidity"),
        dev.get("current_humidity"),
    ]);
    let weather_current = weather.get("current");
    let outdoor_c = f64_any(&[
        weather.get("temp_c"),
        weather_current.and_then(|c| c.get("temp_c")),
        weather.get("outdoor_temperature"),
        weather.get("temperature"),
        weather.get("temp"),
        state.get("outdoor_temperature"),
    ]);
    let outdoor_humidity = f64_any(&[
        weather.get("outdoor_humidity"),
        weather.get("humidity"),
        weather_current.and_then(|c| c.get("humidity")),
        state.get("outdoor_humidity"),
    ]);
    let weather_condition = str_any(&[
        weather.get("condition"),
        weather.get("icon"),
        weather_current.and_then(|c| c.get("condition")),
        weather.get("weather_condition"),
        state.get("weather_condition"),
    ]);
    let battery_v = f64_any(&[dev.get("battery_level"), state.get("battery_level")]);
    let nest_firmware = str_any(&[dev.get("current_version"), state.get("software_version")]);
    let leaf_on = bool_any(&[state.get("leaf"), dev.get("leaf")]);
    let fan_on = bool_any(&[state.get("fan"), shared.get("hvac_fan_state")]);
    let eco = str_any(&[state.get("eco"), dev.get("eco_mode")])
        .is_some_and(|s| s != "schedule" && s != "off" && !s.is_empty())
        || bool_any(&[state.get("eco")]);
    let locked = bool_any(&[dev.get("temperature_lock"), state.get("temperature_lock")]);
    let time_to_target = state
        .get("time_to_target")
        .or_else(|| dev.get("time_to_target"))
        .and_then(Value::as_u64);

    Telemetry {
        unit,
        mode,
        hvac,
        current_c,
        target_c,
        low_c,
        high_c,
        humidity,
        outdoor_c,
        outdoor_humidity,
        weather_condition,
        battery_v,
        nest_firmware,
        leaf_on,
        fan_on,
        eco,
        locked,
        time_to_target,
    }
}

/// Classifies an SSH error as likely Wi-Fi sleep / unreachable vs auth error.
pub fn is_likely_sleeping_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("timed out")
        || lower.contains("no route to host")
        || lower.contains("connection refused")
        || lower.contains("network is unreachable")
        || lower.contains("host is down")
}

pub fn load_devices(cache_root: &Path) -> Vec<SavedDevice> {
    if let Ok(bytes) = std::fs::read(cache_root.join(DEVICES_FILE)) {
        if let Ok(list) = serde_json::from_slice::<Vec<SavedDevice>>(&bytes) {
            if !list.is_empty() {
                return list;
            }
        }
    }
    if let Some(legacy) = load_profile(cache_root) {
        if !legacy.host.trim().is_empty() {
            return vec![SavedDevice {
                id: "primary".into(),
                name: "Primary Thermostat".into(),
                host: legacy.host,
                port: if legacy.port == 0 { 22 } else { legacy.port },
            }];
        }
    }
    Vec::new()
}

pub fn save_devices(cache_root: &Path, devices: &[SavedDevice]) {
    let _ = std::fs::create_dir_all(cache_root);
    if let Ok(bytes) = serde_json::to_vec_pretty(devices) {
        let _ = std::fs::write(cache_root.join(DEVICES_FILE), bytes);
    }
}

pub fn load_device_snapshot(cache_root: &Path, device_id: &str) -> Option<DeviceSnapshot> {
    let safe_id: String = device_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        return load_snapshot(cache_root);
    }
    let path = cache_root.join("snapshots").join(format!("{safe_id}.json"));
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(snap) = serde_json::from_slice(&bytes) {
            return Some(snap);
        }
    }
    if safe_id == "primary" {
        return load_snapshot(cache_root);
    }
    None
}

pub fn save_device_snapshot(cache_root: &Path, device_id: &str, snap: &DeviceSnapshot) {
    save_snapshot(cache_root, snap);
    let safe_id: String = device_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        return;
    }
    let dir = cache_root.join("snapshots");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(bytes) = serde_json::to_vec_pretty(snap) {
        let _ = std::fs::write(dir.join(format!("{safe_id}.json")), bytes);
    }
}

/// Checks GitHub for the latest official `unfr0zen/unfr0zen` release.
pub fn fetch_latest_unfr0zen_release() -> Result<LatestRelease, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .user_agent(concat!("unfr0zen-studio/", env!("CARGO_PKG_VERSION")))
        .build();
    let resp = agent
        .get("https://api.github.com/repos/unfr0zen/unfr0zen/releases/latest")
        .call()
        .map_err(|e| format!("Failed to check unfr0zen releases: {e}"))?;
    let val: Value = resp.into_json().map_err(|e| format!("Invalid release JSON: {e}"))?;
    let tag = val
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("Missing tag_name in release response")?
        .to_string();
    let url = val
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/unfr0zen/unfr0zen/releases/latest")
        .to_string();
    let published_at = val
        .get("published_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(10)
        .collect();
    Ok(LatestRelease { tag, url, published_at })
}

/// Safely backs up thermostat config & state files into `<workspace>/backups/<name>-<timestamp>/`.
pub fn backup_config(cfg: &SshConfig, workspace: &Path, device_name: &str) -> Result<String, String> {
    let slug: String = device_name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let slug = if slug.is_empty() { "thermostat".into() } else { slug };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let dest = workspace.join("backups").join(format!("{slug}-{stamp}"));
    std::fs::create_dir_all(&dest).map_err(|e| format!("Failed to create backup dir: {e}"))?;

    let remote = r#"
for f in /media/data/nestlocal.json /media/data/nestlocal.theme /etc/nestlocal/options /etc/unfr0zen/version; do
  if [ -f "$f" ]; then
    printf '\n===FILE:%s===\n' "$(basename "$f")"
    cat "$f"
  fi
done
printf '\n'
"#;
    let raw = deploy::run_ssh(cfg, remote)?;
    let mut saved = 0usize;
    let mut cur_file: Option<String> = None;
    let mut buf = String::new();
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("===FILE:") {
            if let Some(name) = rest.strip_suffix("===") {
                if let Some(prev) = cur_file.take() {
                    let _ = std::fs::write(dest.join(prev), buf.trim_end());
                    saved += 1;
                }
                buf.clear();
                cur_file = Some(name.to_string());
                continue;
            }
        }
        if cur_file.is_some() {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if let Some(prev) = cur_file.take() {
        let _ = std::fs::write(dest.join(prev), buf.trim_end());
        saved += 1;
    }
    if saved == 0 {
        return Err("No config files were returned from thermostat".into());
    }
    Ok(format!("Backed up {saved} files to {}", dest.display()))
}

/// Builds a redacted Markdown diagnostic report safe to paste into GitHub issues or Discord.
pub fn format_support_report(snap: &DeviceSnapshot) -> String {
    let fw = snap.telemetry.nest_firmware.as_deref().unwrap_or("unknown");
    let mem = match (snap.mem_avail_mb, snap.mem_total_mb) {
        (Some(a), Some(t)) => format!("{a} / {t} MB free"),
        _ => "—".into(),
    };
    let pid = snap.nestlocal_pid.as_deref().unwrap_or("stopped");
    let tail: Vec<&str> = snap.recent_logs.iter().rev().take(15).map(String::as_str).collect();
    let tail_ordered: Vec<&str> = tail.into_iter().rev().collect();
    format!(
        "### unfr0zen Diagnostic Report\n\
         - **unfr0zen:** {}\n\
         - **Model:** {}\n\
         - **Nest firmware:** {}\n\
         - **Kernel:** {}\n\
         - **Uptime:** {}\n\
         - **Memory:** {}\n\
         - **Scratch:** {} ({})\n\
         - **nestlocal PID:** {}\n\
         - **Active theme:** {}\n\
         - **Matter / Zigbee:** {} / {}\n\
         - **Installed themes:** {}\n\n\
         ```text\n{}\n```",
        snap.version,
        snap.model,
        fw,
        snap.kernel,
        snap.format_uptime(),
        mem,
        snap.disk_scratch,
        if snap.scratch_verified.is_empty() { "—" } else { &snap.scratch_verified },
        pid,
        snap.active_theme,
        snap.matter_status,
        snap.zigbee_status,
        snap.installed_themes.join(", "),
        tail_ordered.join("\n")
    )
}

fn collect_fingerprint_files(root: &Path, cur: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(cur) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fingerprint_files(root, &path, depth + 1, out);
        } else if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".lua") || name == "metadata.json" {
                if let Ok(rel) = path.strip_prefix(root) {
                    let unix = rel.to_string_lossy().replace('\\', "/");
                    out.push(format!("./{unix}"));
                }
            }
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Computes the exact same `version` + `sha256` fingerprint as the thermostat SSH probe.
pub fn compute_local_theme_fingerprint(dir: &Path) -> InstalledThemeInfo {
    let version = std::fs::read_to_string(dir.join("metadata.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("version").and_then(Value::as_str).map(ToString::to_string));

    let mut files = Vec::new();
    collect_fingerprint_files(dir, dir, 1, &mut files);
    files.sort();

    let mut outer = Sha256::new();
    for rel in &files {
        let path = dir.join(rel.trim_start_matches("./"));
        if let Ok(bytes) = std::fs::read(&path) {
            let line = format!("{}  {}\n", sha256_hex(&bytes), rel);
            outer.update(line.as_bytes());
        }
    }
    let digest = outer.finalize();
    let mut hash = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hash, "{b:02x}");
    }
    InstalledThemeInfo { version, hash }
}

/// Sets `version` in `metadata.json` to an explicit semver string (e.g. `"0.1.0"`),
/// creating minimal metadata if absent.
pub fn set_local_theme_version(dir: &Path, id: &str, raw_version: &str) -> Result<String, String> {
    let cleaned = raw_version.trim().trim_start_matches('v').trim_start_matches('V');
    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return Err("Version must be in X.Y.Z format (e.g. 0.1.0)".into());
    }
    let meta_path = dir.join("metadata.json");
    let mut root: Value = if let Ok(raw) = std::fs::read_to_string(&meta_path) {
        serde_json::from_str(&raw).map_err(|e| format!("Invalid metadata.json: {e}"))?
    } else {
        let title = id
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        serde_json::json!({
            "schema": 1,
            "id": id,
            "name": if title.is_empty() { id.to_string() } else { title },
            "version": cleaned,
            "api": 1,
            "author": "Local",
            "license": "MIT",
            "description": "Local custom remix theme."
        })
    };

    if let Some(obj) = root.as_object_mut() {
        obj.insert("version".to_string(), Value::String(cleaned.to_string()));
    }
    let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    std::fs::write(&meta_path, format!("{pretty}\n"))
        .map_err(|e| format!("Failed to write {}: {e}", meta_path.display()))?;
    Ok(cleaned.to_string())
}
