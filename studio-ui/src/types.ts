export interface SavedDevice {
  id: string;
  name: string;
  host: string;
  port: number;
}

export interface LatestRelease {
  tag: string;
  url: string;
  published_at: string;
}

export interface InstalledThemeInfo {
  version: string | null;
  hash: string;
}

export interface ThemeItem {
  id: string;
  origin: "Official" | "Community" | "Remix" | string;
  in_workspace: boolean;
  in_cache: boolean;
  version: string | null;
  hash: string;
  dirty?: boolean;
}

export interface CatalogItem {
  id: string;
  name: string;
  version: string;
  author_name: string;
  author_url: string | null;
  source_url: string;
  license: string;
  description: string;
  preview: string;
  origin: "Official" | "Community" | "Remix" | string;
  is_available: boolean;
  in_cache: boolean;
  in_workspace: boolean;
  local_version: string | null;
  local_hash: string | null;
  dirty?: boolean;
}

export interface SimState {
  dial_px: number;
  unit_f: boolean;
  mode: string;
  hvac: string;
  current_c: number;
  target_c: number;
  low_c: number;
  high_c: number;
  humidity: number;
  show_humidity: boolean;
  eco: boolean;
  leaf_on: boolean;
  fan_on: boolean;
  locked: boolean;
  time_to_target: number;
  outdoor_c: number;
  outdoor_humidity: number;
  show_outdoor: boolean;
  condition: string;
  live_clock: boolean;
  manual_hour: number;
  manual_minute: number;
  range_mode: number;
  safety_low_enabled: boolean;
  safety_high_enabled: boolean;
  safety_active: boolean;
  preconditioning: boolean;
  sunblock: boolean;
  aux: boolean;
  emergency: boolean;
  missing_indoor: boolean;
  stage: number;
}

export interface Telemetry {
  unit: string;
  mode: string;
  hvac: string;
  current_c: number | null;
  target_c: number | null;
  low_c: number | null;
  high_c: number | null;
  humidity: number | null;
  outdoor_c: number | null;
  outdoor_humidity: number | null;
  weather_condition: string | null;
  battery_v: number | null;
  nest_firmware: string | null;
  leaf_on: boolean;
  fan_on: boolean;
  eco: boolean;
  locked: boolean;
  time_to_target: number | null;
}

export interface DeviceSnapshot {
  fetched_epoch_ms: number;
  host: string;
  version: string;
  model: string;
  kernel: string;
  uptime_secs: number | null;
  mem_total_mb: number | null;
  mem_avail_mb: number | null;
  disk_scratch: string;
  scratch_verified: string;
  nestlocal_pid: string | null;
  active_theme: string;
  matter_status: string;
  zigbee_status: string;
  schedule_status: string;
  screen_brightness: string;
  screen_timeout: string;
  supply_alive: string;
  installed_themes: string[];
  installed_theme_info?: Record<string, InstalledThemeInfo>;
  telemetry: Telemetry;
  recent_logs: string[];
}

export interface InitState {
  version: string;
  workspace: string;
  selected: string;
  themes: ThemeItem[];
  sim: SimState;
  conditions: string[];
  ssh_host: string;
  ssh_port: number;
  cached_snapshot: DeviceSnapshot | null;
  error: string | null;
  reload_count: number;
}

export interface CheckResult {
  theme_id: string;
  scene_count: number;
  load_ms: number;
  avg_ms: number;
  max_ms: number;
  warnings: string[];
}

export interface CtlEvent {
  summary: string;
  page: string | null;
  theme: string | null;
  sim: SimState;
  themes: ThemeItem[];
  reload_count: number;
  error: string | null;
}

export interface DeviceEvent {
  state: "connected" | "connecting" | "waiting" | "sleeping" | "error" | "disconnected";
  secs_left: number | null;
  message: string | null;
  snapshot: DeviceSnapshot | null;
}

export function originBadgeClass(origin: string): string {
  switch (origin) {
    case "Official":
      return "bg-blue-950/80 text-blue-400 border-blue-800/70";
    case "Community":
      return "bg-orange-950/80 text-orange-300 border-orange-800/70";
    default:
      return "bg-emerald-950/80 text-emerald-400 border-emerald-800/70";
  }
}

export function cToShown(c: number, unitF: boolean): number {
  return unitF ? Math.round(c * 1.8 + 32) : Math.round(c * 2) / 2;
}

export function shownToC(shown: number, unitF: boolean): number {
  return unitF ? (shown - 32) / 1.8 : shown;
}

export function formatTemp(c: number | null, unitF: boolean): string {
  if (c === null || Number.isNaN(c)) return "—";
  return unitF ? `${Math.round(c * 1.8 + 32)}°F` : `${c.toFixed(1)}°C`;
}

const WEATHER_LABELS: Record<string, string> = {
  sunny: "Sunny",
  "clear-night": "Clear Night",
  partlycloudy: "Partly Cloudy",
  cloudy: "Cloudy",
  fog: "Fog",
  rainy: "Rainy",
  pouring: "Pouring",
  lightning: "Lightning",
  "lightning-rainy": "Lightning & Rain",
  snowy: "Snowy",
  "snowy-rainy": "Snow & Rain",
  hail: "Hail",
  windy: "Windy",
  "windy-variant": "Windy (Cloudy)",
  exceptional: "Exceptional",
};

export function formatWeatherCondition(raw: string | null | undefined): string {
  if (!raw) return "No weather";
  const key = raw.trim().toLowerCase();
  if (WEATHER_LABELS[key]) return WEATHER_LABELS[key];
  return key
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((w) => w[0].toUpperCase() + w.slice(1))
    .join(" ");
}

/** Returns > 0 if `a > b`, < 0 if `a < b`, 0 if equal. */
export function compareSemver(a: string | null | undefined, b: string | null | undefined): number {
  if (!a || !b) return 0;
  const pa = a.trim().replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  const pb = b.trim().replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  const len = Math.max(pa.length, pb.length, 3);
  for (let i = 0; i < len; i++) {
    const da = pa[i] ?? 0;
    const db = pb[i] ?? 0;
    if (da !== db) return da - db;
  }
  return 0;
}

export type ThemeUpdateStatus =
  | { kind: "none" }
  | { kind: "uptodate" }
  | { kind: "version"; from: string; to: string }
  | { kind: "modified" };

export function getThemeUpdateStatus(
  id: string,
  localHash: string | null | undefined,
  latestVersion: string | null | undefined,
  snapshot: DeviceSnapshot | null
): ThemeUpdateStatus {
  if (!snapshot || !snapshot.installed_themes.includes(id)) {
    return { kind: "none" };
  }
  const onDevice = snapshot.installed_theme_info?.[id];
  if (!onDevice) return { kind: "none" };
  if (latestVersion && onDevice.version && compareSemver(latestVersion, onDevice.version) > 0) {
    return { kind: "version", from: onDevice.version, to: latestVersion };
  }
  if (localHash && onDevice.hash && localHash !== onDevice.hash) {
    return { kind: "modified" };
  }
  return { kind: "uptodate" };
}
