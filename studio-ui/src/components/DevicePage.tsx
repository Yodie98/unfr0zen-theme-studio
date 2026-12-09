import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  Archive,
  ArrowUpCircle,
  ArrowUpRight,
  BatteryCharging,
  ChevronDown,
  ClipboardCopy,
  Clock,
  Cpu,
  Droplets,
  Flame,
  HardDrive,
  Palette,
  Plus,
  Radio,
  RefreshCw,
  RotateCcw,
  Search,
  Settings2,
  Snowflake,
  Thermometer,
  Trash2,
  Wifi,
} from "lucide-react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Separator } from "@/components/ui/separator";
import { Table, TableBody, TableCell, TableRow } from "@/components/ui/table";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  CatalogItem,
  DeviceSnapshot,
  formatTemp,
  formatWeatherCondition,
  getThemeUpdateStatus,
  LatestRelease,
  SavedDevice,
  ThemeItem,
} from "@/types";

interface Props {
  host: string;
  port: number;
  password: string;
  onSshChange: (host: string, port: number, password: string) => void;
  connState: "connected" | "connecting" | "waiting" | "sleeping" | "error" | "disconnected";
  secsLeft: number | null;
  statusMsg: string | null;
  snapshot: DeviceSnapshot | null;
  onSnapshot: (snap: DeviceSnapshot | null) => void;
  localThemes: ThemeItem[];
  catalogItems: CatalogItem[];
  addTrigger: number;
  onToast: (msg: string) => void;
}

function formatAge(epochMs: number): string {
  const secs = Math.max(0, Math.floor((Date.now() - epochMs) / 1000));
  if (secs < 15) return "just now";
  if (secs < 60) return `${secs}s ago`;
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  return `${Math.floor(secs / 3600)}h ago`;
}

function formatUptime(secs: number | null): string {
  if (secs === null) return "—";
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (d > 0) return `${d}d ${h}h ${m}m`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function normalizeVer(v: string): string {
  return v.trim().replace(/^unfr0zen\s+/i, "").replace(/^v/i, "");
}

function normalizeHost(h: string): string {
  return h.trim().toLowerCase().replace(/^root@/, "");
}

export function DevicePage({
  host,
  port,
  password,
  onSshChange,
  connState,
  secsLeft,
  statusMsg,
  snapshot,
  onSnapshot,
  localThemes,
  catalogItems,
  addTrigger,
  onToast,
}: Props) {
  const [devices, setDevices] = useState<SavedDevice[]>([]);
  const [activeDeviceId, setActiveDeviceId] = useState<string>("");
  const [addOpen, setAddOpen] = useState(false);
  const [addName, setAddName] = useState("");
  const [addHost, setAddHost] = useState("");
  const [addUser, setAddUser] = useState("root");
  const [addPass, setAddPass] = useState("unfr0zen");
  const [addPort, setAddPort] = useState("22");
  const [addCredsOpen, setAddCredsOpen] = useState(false);
  const [addError, setAddError] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [editName, setEditName] = useState("");
  const [editHost, setEditHost] = useState("");
  const [editPort, setEditPort] = useState("22");
  const [editPass, setEditPass] = useState("");
  const [removeTarget, setRemoveTarget] = useState<SavedDevice | null>(null);

  const [latestRelease, setLatestRelease] = useState<LatestRelease | null>(null);
  const [logsOpen, setLogsOpen] = useState(false);
  const [logFilter, setLogFilter] = useState<"all" | "mqtt" | "theme" | "wake" | "error">("all");
  const [logSearch, setLogSearch] = useState("");
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [, setAgeTick] = useState(0);

  useEffect(() => {
    const id = window.setInterval(() => setAgeTick((n) => n + 1), 15_000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    if (addTrigger > 0) {
      openAddDialog();
    }
  }, [addTrigger]);

  useEffect(() => {
    invoke<SavedDevice[]>("list_devices_cmd").then((raw) => {
      // Deduplicate any legacy entries by normalized host:port
      const seen = new Set<string>();
      const unique: SavedDevice[] = [];
      for (const d of raw) {
        const key = `${normalizeHost(d.host)}:${d.port || 22}`;
        if (!seen.has(key)) {
          seen.add(key);
          unique.push(d);
        }
      }
      if (unique.length !== raw.length) {
        invoke("save_devices_cmd", { devices: unique });
      }
      setDevices(unique);
      const match = unique.find((d) => normalizeHost(d.host) === normalizeHost(host));
      if (match) {
        setActiveDeviceId(match.id);
      } else if (unique.length > 0) {
        setActiveDeviceId(unique[0].id);
        onSshChange(unique[0].host, unique[0].port, password);
      }
    });
    invoke<LatestRelease>("fetch_latest_unfr0zen_release_cmd")
      .then(setLatestRelease)
      .catch(() => {});
  }, []);

  const isConnecting = connState === "connecting";
  const isWaiting = connState === "waiting";
  const activeDevice = devices.find((d) => d.id === activeDeviceId) ?? null;
  const effectiveHost = activeDevice?.host ?? host;
  const effectivePort = activeDevice?.port ?? port;
  const hasHost = effectiveHost.trim().length > 0;

  const handleSelectDevice = async (dev: SavedDevice) => {
    setActiveDeviceId(dev.id);
    onSshChange(dev.host, dev.port, password);
    const cached = await invoke<DeviceSnapshot | null>("load_device_snapshot_cmd", { deviceId: dev.id });
    onSnapshot(cached);
  };

  const openAddDialog = () => {
    setAddName("");
    setAddHost("");
    setAddUser("root");
    setAddPass("unfr0zen");
    setAddPort("22");
    setAddCredsOpen(false);
    setAddError(null);
    setAddOpen(true);
  };

  const handleAddDevice = async () => {
    const cleanName = addName.trim();
    const rawHost = addHost.trim();
    const cleanUser = addUser.trim() || "root";
    const cleanPort = Number(addPort) || 22;

    if (!cleanName) {
      setAddError("Enter a name (e.g. Living Room)");
      return;
    }
    if (!rawHost || /\s/.test(rawHost)) {
      setAddError("Enter a valid IP address or hostname");
      return;
    }
    const cleanHost = rawHost.includes("@") || cleanUser === "root" ? rawHost : `${cleanUser}@${rawHost}`;

    const normNewHost = normalizeHost(cleanHost);
    const existingByHost = devices.find(
      (d) => normalizeHost(d.host) === normNewHost && (d.port || 22) === cleanPort
    );
    if (existingByHost) {
      setAddError(`This thermostat (${rawHost}) is already saved as '${existingByHost.name}'.`);
      return;
    }
    const existingByName = devices.find((d) => d.name.trim().toLowerCase() === cleanName.toLowerCase());
    if (existingByName) {
      setAddError(`A thermostat named '${existingByName.name}' already exists.`);
      return;
    }

    const id =
      cleanName
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-|-$/g, "") || `dev-${Date.now()}`;
    const created: SavedDevice = { id, name: cleanName, host: cleanHost, port: cleanPort };
    const next = [...devices, created];
    setDevices(next);
    setActiveDeviceId(id);
    onSshChange(cleanHost, cleanPort, addPass);
    onSnapshot(null);
    setAddOpen(false);
    await invoke("save_devices_cmd", { devices: next });
    onToast(`Added '${cleanName}' (${cleanHost})`);
  };

  const handleConfirmRemove = async () => {
    if (!removeTarget) return;
    const next = devices.filter((d) => d.id !== removeTarget.id);
    setDevices(next);
    await invoke("save_devices_cmd", { devices: next });
    if (activeDeviceId === removeTarget.id) {
      const fallback = next[0] ?? null;
      setActiveDeviceId(fallback?.id ?? "");
      onSshChange(fallback?.host ?? "", fallback?.port ?? 22, password);
      if (fallback) {
        const cached = await invoke<DeviceSnapshot | null>("load_device_snapshot_cmd", { deviceId: fallback.id });
        onSnapshot(cached);
      } else {
        onSnapshot(null);
      }
    }
    onToast(`Removed '${removeTarget.name}'`);
    setRemoveTarget(null);
  };

  const handleRefresh = async () => {
    try {
      const snap = await invoke<DeviceSnapshot>("refresh_device_cmd", {
        host: effectiveHost,
        port: effectivePort,
        password,
      });
      onSnapshot(snap);
    } catch {
      // handled via device:status event
    }
  };

  const handleWait = () => {
    invoke("start_wait_for_wake_cmd", { host: effectiveHost, port: effectivePort, password });
  };

  const handleCancelWait = () => {
    invoke("cancel_wait_for_wake_cmd");
  };

  const handleBackup = async () => {
    setBusyAction("Backing up config…");
    try {
      const msg = await invoke<string>("device_backup_config_cmd", {
        deviceName: activeDevice?.name ?? effectiveHost,
        host: effectiveHost,
        port: effectivePort,
        password,
      });
      onToast(msg);
    } catch (e) {
      onToast(`Backup failed: ${e}`);
    } finally {
      setBusyAction(null);
    }
  };

  const handleCopySupport = async () => {
    if (!snapshot) return;
    const report = await invoke<string>("device_support_report_cmd", { snapshot });
    await navigator.clipboard.writeText(report);
    onToast("Copied redacted diagnostic report");
  };

  const runAction = async (label: string, fn: () => Promise<DeviceSnapshot>) => {
    setBusyAction(label);
    try {
      const snap = await fn();
      onSnapshot(snap);
      onToast(label);
    } catch (e) {
      onToast(`Error: ${e}`);
    } finally {
      setBusyAction(null);
    }
  };

  const statusHoverText = (() => {
    switch (connState) {
      case "connected":
        return `Connected · ${snapshot ? formatAge(snapshot.fetched_epoch_ms) : "live"}`;
      case "connecting":
        return "Connecting over SSH…";
      case "waiting":
        return `Waiting for thermostat to wake… ${secsLeft ?? 60}s left`;
      case "sleeping":
        return `Sleeping · last seen ${snapshot ? formatAge(snapshot.fetched_epoch_ms) : "cached"}`;
      case "error":
        return statusMsg ? `Error: ${statusMsg}` : "Connection error";
      default:
        return "Not connected yet — click Refresh or Wait for Wake";
    }
  })();

  const unitF = !snapshot?.telemetry.unit?.toUpperCase().startsWith("C");
  const t = snapshot?.telemetry;
  const targetStr =
    t && t.low_c !== null && t.high_c !== null && (t.mode === "heat-cool" || t.mode === "eco")
      ? `${formatTemp(t.low_c, unitF)} – ${formatTemp(t.high_c, unitF)}`
      : formatTemp(t?.target_c ?? null, unitF);

  const timeoutSecs = snapshot?.screen_timeout
    ? (() => {
        const n = Number(snapshot.screen_timeout);
        return Number.isFinite(n) && n > 1000 ? `${Math.round(n / 1000)}s` : snapshot.screen_timeout;
      })()
    : "—";

  const hasOtaUpdate = Boolean(
    snapshot &&
      latestRelease &&
      normalizeVer(snapshot.version) !== "" &&
      normalizeVer(snapshot.version) !== "unknown" &&
      normalizeVer(snapshot.version) !== normalizeVer(latestRelease.tag)
  );

  const filteredLogs = (snapshot?.recent_logs ?? []).filter((line) => {
    const low = line.toLowerCase();
    if (logFilter === "mqtt" && !low.includes("mqtt")) return false;
    if (logFilter === "theme" && !low.includes("theme")) return false;
    if (logFilter === "wake" && !low.includes("wake")) return false;
    if (logFilter === "error" && !low.includes("err") && !low.includes("warn") && !low.includes("fail")) return false;
    if (logSearch.trim() && !low.includes(logSearch.trim().toLowerCase())) return false;
    return true;
  });

  const openSettingsDialog = () => {
    setEditName(activeDevice?.name ?? "Primary Thermostat");
    setEditHost(effectiveHost);
    setEditPort(String(effectivePort));
    setEditPass(password);
    setSettingsOpen(true);
  };

  const handleSaveSettings = async () => {
    const cleanName = editName.trim() || "Thermostat";
    const cleanHost = editHost.trim();
    const cleanPort = Number(editPort) || 22;
    if (!cleanHost) return;
    if (activeDevice) {
      const next = devices.map((d) =>
        d.id === activeDevice.id ? { ...d, name: cleanName, host: cleanHost, port: cleanPort } : d
      );
      setDevices(next);
      await invoke("save_devices_cmd", { devices: next });
    }
    onSshChange(cleanHost, cleanPort, editPass);
    setSettingsOpen(false);
    onToast("Saved thermostat settings");
  };

  return (
    <div className="flex-1 flex flex-col min-h-0 px-6 pt-4 pb-0 max-w-6xl w-full mx-auto">
      {/* Consolidated Single-Row Device Header */}
      {devices.length === 0 && !hasHost ? (
        <div className="flex-1 flex items-center justify-center">
          <Card className="max-w-md w-full py-6">
            <CardHeader className="text-center">
              <CardTitle className="text-base">No thermostats added yet</CardTitle>
              <CardDescription className="text-xs">
                Add a Nest thermostat running unfr0zen by IP address (defaults to <code className="font-mono">root</code>{" "}
                / <code className="font-mono">unfr0zen</code> on port 22).
              </CardDescription>
            </CardHeader>
            <CardContent className="flex justify-center pt-1">
              <Button size="sm" onClick={openAddDialog}>
                <Plus className="size-3.5 mr-1.5" />
                Add Thermostat
              </Button>
            </CardContent>
          </Card>
        </div>
      ) : (
        <>
          <div className="flex items-center justify-between gap-3 flex-wrap pb-3 border-b border-border/80">
            {/* Left: Thermostat Tabs with colored status dot + hover tooltip */}
            <div className="flex items-center gap-2 flex-wrap">
              {devices.length > 0 && (
                <div className="inline-flex items-center rounded-lg bg-muted p-0.5 gap-0.5">
                  {devices.map((dev) => {
                    const isActive = dev.id === activeDeviceId;
                    const dotColor = !isActive
                      ? "bg-zinc-600"
                      : connState === "connected"
                        ? "bg-emerald-400"
                        : connState === "waiting" || connState === "connecting"
                          ? "bg-primary animate-pulse"
                          : connState === "sleeping"
                            ? "bg-amber-400"
                            : connState === "error"
                              ? "bg-red-400"
                              : "bg-zinc-500";
                    return (
                      <Tooltip key={dev.id}>
                        <TooltipTrigger asChild>
                          <button
                            type="button"
                            onClick={() => handleSelectDevice(dev)}
                            className={`inline-flex items-center gap-2 rounded-md px-3 h-7 text-xs font-medium transition-colors cursor-pointer ${
                              isActive
                                ? "bg-background text-foreground shadow-xs"
                                : "text-muted-foreground hover:text-foreground"
                            }`}
                          >
                            <span className={`size-2 rounded-full ${dotColor}`} />
                            <span>{dev.name}</span>
                            <span className="text-[10.5px] text-muted-foreground font-mono">{dev.host}</span>
                          </button>
                        </TooltipTrigger>
                        <TooltipContent>
                          {isActive ? statusHoverText : `Switch to ${dev.name} (${dev.host})`}
                        </TooltipContent>
                      </Tooltip>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Right: Last Refresh + Actions for Active Thermostat */}
            <div className="flex items-center gap-1.5">
              {snapshot && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className="hidden sm:inline-flex items-center gap-1 text-[11px] text-muted-foreground mr-1.5 tabular-nums cursor-default">
                      <Clock className="size-3 opacity-75" />
                      Updated {formatAge(snapshot.fetched_epoch_ms)}
                    </span>
                  </TooltipTrigger>
                  <TooltipContent>
                    Last refreshed {new Date(snapshot.fetched_epoch_ms).toLocaleString()}
                  </TooltipContent>
                </Tooltip>
              )}
              <Button
                size="sm"
                className="h-7 text-xs"
                disabled={!hasHost || isConnecting || Boolean(busyAction)}
                onClick={handleRefresh}
              >
                <RefreshCw className={`size-3 mr-1.5 ${isConnecting ? "animate-spin" : ""}`} />
                {isConnecting ? "Connecting…" : "Refresh"}
              </Button>

              {isWaiting ? (
                <Button size="sm" variant="destructive" className="h-7 text-xs" onClick={handleCancelWait}>
                  Stop Waiting
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="outline"
                  className="h-7 text-xs"
                  disabled={!hasHost || isConnecting || Boolean(busyAction)}
                  onClick={handleWait}
                >
                  <Wifi className="size-3 mr-1.5" />
                  Wait for Wake
                </Button>
              )}

              <Button
                size="icon"
                variant="outline"
                className="size-7"
                title="Thermostat SSH settings"
                onClick={openSettingsDialog}
              >
                <Settings2 className="size-3.5" />
              </Button>
            </div>
          </div>

          {(busyAction || (statusMsg && connState === "error")) && (
            <div className="pt-2">
              {busyAction && <p className="text-xs text-primary">{busyAction}</p>}
              {statusMsg && connState === "error" && <p className="text-xs text-red-400">{statusMsg}</p>}
            </div>
          )}

          {/* Scrollable Dashboard Content */}
          <ScrollArea className="flex-1 min-h-0 mt-3 pr-2">
            {!snapshot ? (
              <div className="py-16 text-center space-y-1.5">
                <p className="text-sm text-muted-foreground">
                  Click <span className="text-foreground font-medium">Refresh</span> (or{" "}
                  <span className="text-foreground font-medium">Wait for Wake</span>) to fetch this thermostat&apos;s
                  live telemetry and specs.
                </p>
                <p className="text-xs text-muted-foreground/75">
                  Snapshots are cached per thermostat so stats remain visible when Wi-Fi sleeps.
                </p>
              </div>
            ) : (
              <div className="space-y-3 pb-6">
                {/* 4-Card KPI Stat Row */}
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
                  <Card className="py-3 gap-1.5">
                    <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-0">
                      <CardTitle className="text-xs font-medium text-muted-foreground">Indoor</CardTitle>
                      <Thermometer className="size-3.5 text-muted-foreground" />
                    </CardHeader>
                    <CardContent>
                      <div className="text-2xl font-bold tracking-tight tabular-nums">
                        {formatTemp(t?.current_c ?? null, unitF)}
                      </div>
                      <p className="text-[11px] text-muted-foreground mt-0.5 flex items-center gap-1.5">
                        <span>Active sensor</span>
                        {t?.battery_v !== null && t?.battery_v !== undefined && (
                          <span className="text-emerald-400 inline-flex items-center gap-0.5">
                            · <BatteryCharging className="size-3" />
                            {t.battery_v.toFixed(2)}V
                          </span>
                        )}
                      </p>
                    </CardContent>
                  </Card>

                  <Card className="py-3 gap-1.5">
                    <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-0">
                      <CardTitle className="text-xs font-medium text-muted-foreground">Target</CardTitle>
                      {t?.hvac === "heating" ? (
                        <Flame className="size-3.5 text-orange-400" />
                      ) : t?.hvac === "cooling" ? (
                        <Snowflake className="size-3.5 text-blue-400" />
                      ) : (
                        <Activity className="size-3.5 text-muted-foreground" />
                      )}
                    </CardHeader>
                    <CardContent>
                      <div
                        className={`text-2xl font-bold tracking-tight tabular-nums ${
                          t?.hvac === "heating"
                            ? "text-orange-400"
                            : t?.hvac === "cooling"
                              ? "text-blue-400"
                              : "text-foreground"
                        }`}
                      >
                        {targetStr}
                      </div>
                      <p className="text-[11px] text-muted-foreground mt-0.5 capitalize">
                        {t?.mode || "—"} · {t?.hvac || "idle"}
                        {t?.time_to_target && t.time_to_target > 0 ? ` · ${Math.round(t.time_to_target / 60)}m` : ""}
                      </p>
                    </CardContent>
                  </Card>

                  <Card className="py-3 gap-1.5">
                    <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-0">
                      <CardTitle className="text-xs font-medium text-muted-foreground">Humidity</CardTitle>
                      <Droplets className="size-3.5 text-blue-400" />
                    </CardHeader>
                    <CardContent>
                      <div className="text-2xl font-bold tracking-tight tabular-nums">
                        {t?.humidity !== null && t?.humidity !== undefined ? `${Math.round(t.humidity)}%` : "—"}
                      </div>
                      <p className="text-[11px] text-muted-foreground mt-0.5">
                        Indoor RH{t?.leaf_on ? " · Leaf active" : ""}
                      </p>
                    </CardContent>
                  </Card>

                  <Card className="py-3 gap-1.5">
                    <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-0">
                      <CardTitle className="text-xs font-medium text-muted-foreground">Outdoor</CardTitle>
                      <Activity className="size-3.5 text-muted-foreground" />
                    </CardHeader>
                    <CardContent>
                      <div className="text-2xl font-bold tracking-tight tabular-nums">
                        {formatTemp(t?.outdoor_c ?? null, unitF)}
                      </div>
                      <p className="text-[11px] text-muted-foreground mt-0.5 truncate">
                        {formatWeatherCondition(t?.weather_condition)}
                        {t?.outdoor_humidity !== null && t?.outdoor_humidity !== undefined
                          ? ` · ${Math.round(t.outdoor_humidity)}%`
                          : ""}
                      </p>
                    </CardContent>
                  </Card>
                </div>

                {/* Equal-Height System + Services Row */}
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  <Card className="flex flex-col">
                    <CardHeader className="flex flex-row items-center justify-between space-y-0">
                      <div className="flex items-center gap-2">
                        <Cpu className="size-3.5 text-muted-foreground" />
                        <CardTitle className="text-xs font-semibold">System & Hardware</CardTitle>
                      </div>
                      {latestRelease &&
                        (hasOtaUpdate ? (
                          <Button
                            size="sm"
                            variant="outline"
                            className="h-6 px-2 text-[10.5px] border-primary/60 text-primary"
                            onClick={() => invoke("open_external_url", { url: latestRelease.url })}
                          >
                            Update {latestRelease.tag}
                            <ArrowUpRight className="size-3 ml-0.5" />
                          </Button>
                        ) : (
                          <Badge
                            variant="outline"
                            className="bg-emerald-950/70 text-emerald-400 border-emerald-800/60 text-[10px]"
                          >
                            Latest ({latestRelease.tag})
                          </Badge>
                        ))}
                    </CardHeader>
                    <CardContent className="flex-1">
                      <Table>
                        <TableBody className="text-xs">
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">unfr0zen</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right font-medium text-primary">
                              {snapshot.version}
                            </TableCell>
                          </TableRow>
                          {t?.nest_firmware && (
                            <TableRow>
                              <TableCell className="py-1.5 pl-0 text-muted-foreground">Nest firmware</TableCell>
                              <TableCell className="py-1.5 pr-0 text-right font-medium">{t.nest_firmware}</TableCell>
                            </TableRow>
                          )}
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Model</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right font-medium">{snapshot.model}</TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Kernel</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right text-muted-foreground">
                              {snapshot.kernel}
                            </TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Uptime</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right tabular-nums">
                              {formatUptime(snapshot.uptime_secs)}
                            </TableCell>
                          </TableRow>
                          {snapshot.mem_total_mb !== null && snapshot.mem_avail_mb !== null && (
                            <TableRow>
                              <TableCell className="py-1.5 pl-0 text-muted-foreground">Memory free</TableCell>
                              <TableCell className="py-1.5 pr-0 text-right tabular-nums text-muted-foreground">
                                {snapshot.mem_avail_mb} / {snapshot.mem_total_mb} MB
                              </TableCell>
                            </TableRow>
                          )}
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Scratch disk</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right tabular-nums text-muted-foreground">
                              {snapshot.disk_scratch}
                            </TableCell>
                          </TableRow>
                          {snapshot.scratch_verified && (
                            <TableRow className="border-0">
                              <TableCell className="py-1.5 pl-0 text-muted-foreground">Integrity</TableCell>
                              <TableCell className="py-1.5 pr-0 text-right font-medium text-emerald-400">
                                {snapshot.scratch_verified}
                              </TableCell>
                            </TableRow>
                          )}
                        </TableBody>
                      </Table>
                    </CardContent>
                  </Card>

                  <Card className="flex flex-col">
                    <CardHeader className="flex flex-row items-center gap-2 space-y-0">
                      <Radio className="size-3.5 text-muted-foreground" />
                      <CardTitle className="text-xs font-semibold">Services & Maintenance</CardTitle>
                    </CardHeader>
                    <CardContent className="flex-1 flex flex-col justify-between">
                      <Table>
                        <TableBody className="text-xs">
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">nestlocal</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right">
                              {snapshot.nestlocal_pid ? (
                                <span className="text-emerald-400 font-medium">
                                  Running · PID {snapshot.nestlocal_pid}
                                </span>
                              ) : (
                                <span className="text-red-400 font-medium">Stopped</span>
                              )}
                            </TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Active theme</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right font-medium text-primary">
                              {snapshot.active_theme}
                            </TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Matter</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right text-muted-foreground">
                              {snapshot.matter_status}
                            </TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Zigbee</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right text-muted-foreground">
                              {snapshot.zigbee_status}
                            </TableCell>
                          </TableRow>
                          <TableRow>
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Display</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right text-muted-foreground">
                              {snapshot.screen_brightness} · timeout {timeoutSecs}
                            </TableCell>
                          </TableRow>
                          <TableRow className="border-0">
                            <TableCell className="py-1.5 pl-0 text-muted-foreground">Power supply</TableCell>
                            <TableCell className="py-1.5 pr-0 text-right text-emerald-400 font-medium">
                              {snapshot.supply_alive}
                            </TableCell>
                          </TableRow>
                        </TableBody>
                      </Table>

                      <div className="pt-2.5 mt-2 border-t border-border flex flex-wrap justify-end gap-1.5">
                        <Button size="sm" variant="outline" className="h-7 text-xs" onClick={handleCopySupport}>
                          <ClipboardCopy className="size-3 mr-1" />
                          Copy Report
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          className="h-7 text-xs"
                          disabled={!hasHost || Boolean(busyAction) || isConnecting}
                          onClick={handleBackup}
                        >
                          <Archive className="size-3 mr-1" />
                          Backup Config
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          className="h-7 text-xs"
                          disabled={!hasHost || Boolean(busyAction) || isConnecting}
                          onClick={() =>
                            runAction("Restarted nestlocal", () =>
                              invoke<DeviceSnapshot>("device_restart_nestlocal_cmd", {
                                host: effectiveHost,
                                port: effectivePort,
                                password,
                              })
                            )
                          }
                        >
                          <RotateCcw className="size-3 mr-1" />
                          Restart
                        </Button>
                      </div>
                    </CardContent>
                  </Card>
                </div>

                {/* Installed Themes Card */}
                <Card>
                  <CardHeader className="flex flex-row items-center justify-between space-y-0">
                    <div className="flex items-center gap-2">
                      <Palette className="size-3.5 text-muted-foreground" />
                      <CardTitle className="text-xs font-semibold">
                        Installed Themes ({snapshot.installed_themes.length + 1})
                      </CardTitle>
                    </div>
                    <CardDescription className="text-[11px] font-mono">
                      /media/scratch/.unfr0zen/themes
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                    {["stock", ...snapshot.installed_themes].map((id) => {
                      const isStock = id === "stock";
                      const isCur = snapshot.active_theme.toLowerCase() === id.toLowerCase();
                      const onDevice = !isStock ? snapshot.installed_theme_info?.[id] : undefined;
                      const localTheme = !isStock ? localThemes.find((t) => t.id === id) : undefined;
                      const catalogItem = !isStock ? catalogItems.find((c) => c.id === id) : undefined;
                      const updateStatus = !isStock
                        ? getThemeUpdateStatus(
                            id,
                            localTheme?.hash ?? catalogItem?.local_hash,
                            catalogItem?.version ?? localTheme?.version,
                            snapshot
                          )
                        : { kind: "none" as const };
                      const canUpdate = updateStatus.kind === "version" || updateStatus.kind === "modified";
                      return (
                        <div
                          key={id}
                          className={`flex items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-xs ${
                            isCur ? "border-primary/80 bg-primary/5" : "border-border bg-secondary/40"
                          }`}
                        >
                          <div className="flex items-center gap-1.5 min-w-0">
                            <span className="font-medium truncate">{isStock ? "Stock (default)" : id}</span>
                            {onDevice?.version && (
                              <span className="text-[10.5px] text-muted-foreground shrink-0">
                                v{onDevice.version}
                              </span>
                            )}
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            {canUpdate && (
                              <Tooltip>
                                <TooltipTrigger asChild>
                                  <Button
                                    size="sm"
                                    className="h-6 px-2 text-[11px]"
                                    disabled={Boolean(busyAction) || isConnecting}
                                    onClick={() =>
                                      runAction(`Updated '${id}' on thermostat`, () =>
                                        invoke<DeviceSnapshot>("device_update_theme_cmd", {
                                          id,
                                          host: effectiveHost,
                                          port: effectivePort,
                                          password,
                                        })
                                      )
                                    }
                                  >
                                    <ArrowUpCircle className="size-3 mr-1" />
                                    {updateStatus.kind === "version" ? `v${updateStatus.to}` : "Update"}
                                  </Button>
                                </TooltipTrigger>
                                <TooltipContent>
                                  {updateStatus.kind === "version"
                                    ? `Update from v${updateStatus.from} to v${updateStatus.to}`
                                    : "Local changes differ from thermostat — click to update"}
                                </TooltipContent>
                              </Tooltip>
                            )}
                            {isCur ? (
                              <Badge
                                variant="outline"
                                className="bg-emerald-950/80 text-emerald-400 border-emerald-800/70 text-[10px]"
                              >
                                ● Active
                              </Badge>
                            ) : (
                              <Button
                                size="sm"
                                variant="outline"
                                className="h-6 px-2 text-[11px]"
                                disabled={Boolean(busyAction) || isConnecting}
                                onClick={() =>
                                  runAction(`Activated '${id}'`, () =>
                                    invoke<DeviceSnapshot>("device_activate_theme_cmd", {
                                      themeId: id,
                                      host: effectiveHost,
                                      port: effectivePort,
                                      password,
                                    })
                                  )
                                }
                              >
                                Activate
                              </Button>
                            )}
                            {!isStock && (
                              <Button
                                size="icon"
                                variant="ghost"
                                className="size-6 text-muted-foreground hover:text-red-400"
                                title={
                                  isCur
                                    ? `Delete '${id}' from thermostat (switches back to Stock first)`
                                    : `Delete '${id}' from thermostat`
                                }
                                disabled={Boolean(busyAction) || isConnecting}
                                onClick={() =>
                                  runAction(`Deleted '${id}'`, () =>
                                    invoke<DeviceSnapshot>("device_delete_theme_cmd", {
                                      themeId: id,
                                      host: effectiveHost,
                                      port: effectivePort,
                                      password,
                                    })
                                  )
                                }
                              >
                                <Trash2 className="size-3" />
                              </Button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </CardContent>
                </Card>

                {/* Filterable Collapsible Redacted Log Console */}
                {snapshot.recent_logs.length > 0 && (
                  <Collapsible open={logsOpen} onOpenChange={setLogsOpen}>
                    <Card className="py-2.5 gap-2">
                      <CollapsibleTrigger className="w-full px-4 flex items-center justify-between text-xs font-semibold">
                        <div className="flex items-center gap-2">
                          <HardDrive className="size-3.5 text-muted-foreground" />
                          <span>
                            nestlocal.log ({filteredLogs.length} / {snapshot.recent_logs.length} lines, redacted)
                          </span>
                        </div>
                        <ChevronDown className={`size-3.5 transition-transform ${logsOpen ? "rotate-180" : ""}`} />
                      </CollapsibleTrigger>
                      <CollapsibleContent>
                        <Separator />
                        <div className="px-4 pt-2.5 flex items-center justify-between gap-2 flex-wrap">
                          <div className="flex items-center gap-1">
                            {(["all", "mqtt", "theme", "wake", "error"] as const).map((f) => (
                              <Button
                                key={f}
                                size="sm"
                                variant={logFilter === f ? "default" : "outline"}
                                className="h-6 px-2 text-[11px] capitalize"
                                onClick={() => setLogFilter(f)}
                              >
                                {f}
                              </Button>
                            ))}
                          </div>
                          <div className="relative w-48">
                            <Search className="size-3 absolute left-2 top-2 text-muted-foreground" />
                            <Input
                              value={logSearch}
                              onChange={(e) => setLogSearch(e.target.value)}
                              placeholder="Filter logs…"
                              className="h-6 pl-6 text-[11px] bg-background"
                            />
                          </div>
                        </div>
                        <ScrollArea className="h-48 px-4 pt-2">
                          <pre className="text-[11px] font-mono text-muted-foreground leading-relaxed whitespace-pre-wrap">
                            {filteredLogs.length > 0 ? filteredLogs.join("\n") : "No matching log lines."}
                          </pre>
                        </ScrollArea>
                      </CollapsibleContent>
                    </Card>
                  </Collapsible>
                )}
              </div>
            )}
          </ScrollArea>
        </>
      )}

      {/* Add Thermostat Dialog */}
      <Dialog open={addOpen} onOpenChange={setAddOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Add Thermostat</DialogTitle>
            <DialogDescription>
              Save a Nest thermostat running unfr0zen. Uses default SSH credentials (root / unfr0zen) unless overridden.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3 py-2">
            <div className="space-y-1.5">
              <Label htmlFor="dev-name" className="text-xs">
                Name
              </Label>
              <Input
                id="dev-name"
                value={addName}
                onChange={(e) => {
                  setAddName(e.target.value);
                  setAddError(null);
                }}
                placeholder="Living Room"
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="dev-host" className="text-xs">
                IP Address / Hostname
              </Label>
              <Input
                id="dev-host"
                value={addHost}
                onChange={(e) => {
                  setAddHost(e.target.value);
                  setAddError(null);
                }}
                placeholder="192.168.1.50"
                onKeyDown={(e) => e.key === "Enter" && handleAddDevice()}
              />
            </div>

            <Collapsible open={addCredsOpen} onOpenChange={setAddCredsOpen}>
              <CollapsibleTrigger className="flex items-center gap-1 text-[11px] text-muted-foreground hover:text-foreground">
                <ChevronDown className={`size-3 transition-transform ${addCredsOpen ? "rotate-180" : ""}`} />
                Custom SSH credentials (default: {addUser || "root"} / {addPass ? "••••••" : "SSH key"} · port {addPort || "22"})
              </CollapsibleTrigger>
              <CollapsibleContent className="pt-2.5 space-y-2.5">
                <div className="flex gap-2">
                  <div className="space-y-1 flex-1">
                    <Label htmlFor="dev-user" className="text-[11px] text-muted-foreground">
                      Username
                    </Label>
                    <Input
                      id="dev-user"
                      value={addUser}
                      onChange={(e) => setAddUser(e.target.value)}
                      placeholder="root"
                      className="h-8 text-xs"
                    />
                  </div>
                  <div className="space-y-1 w-24">
                    <Label htmlFor="dev-port" className="text-[11px] text-muted-foreground">
                      Port
                    </Label>
                    <Input
                      id="dev-port"
                      value={addPort}
                      onChange={(e) => setAddPort(e.target.value)}
                      placeholder="22"
                      className="h-8 text-xs"
                    />
                  </div>
                </div>
                <div className="space-y-1">
                  <Label htmlFor="dev-pass" className="text-[11px] text-muted-foreground">
                    Password (blank = SSH key)
                  </Label>
                  <Input
                    id="dev-pass"
                    type="password"
                    value={addPass}
                    onChange={(e) => setAddPass(e.target.value)}
                    placeholder="unfr0zen"
                    className="h-8 text-xs"
                  />
                </div>
              </CollapsibleContent>
            </Collapsible>
            {addError && <p className="text-xs text-red-400">{addError}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setAddOpen(false)}>
              Cancel
            </Button>
            <Button onClick={handleAddDevice}>Add Thermostat</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Thermostat Settings Dialog */}
      <Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Thermostat Settings</DialogTitle>
            <DialogDescription>Edit name, IP, port, or SSH password for this thermostat.</DialogDescription>
          </DialogHeader>
          <div className="space-y-3 py-2">
            <div className="space-y-1.5">
              <Label htmlFor="edit-name" className="text-xs">
                Name
              </Label>
              <Input id="edit-name" value={editName} onChange={(e) => setEditName(e.target.value)} />
            </div>
            <div className="flex gap-2">
              <div className="space-y-1.5 flex-1">
                <Label htmlFor="edit-host" className="text-xs">
                  IP Address / Hostname
                </Label>
                <Input id="edit-host" value={editHost} onChange={(e) => setEditHost(e.target.value)} />
              </div>
              <div className="space-y-1.5 w-24">
                <Label htmlFor="edit-port" className="text-xs">
                  Port
                </Label>
                <Input id="edit-port" value={editPort} onChange={(e) => setEditPort(e.target.value)} />
              </div>
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="edit-pass" className="text-xs">
                SSH Password (default: unfr0zen · blank = SSH key)
              </Label>
              <Input
                id="edit-pass"
                type="password"
                value={editPass}
                onChange={(e) => setEditPass(e.target.value)}
                placeholder="unfr0zen"
              />
            </div>
          </div>
          <DialogFooter className="flex items-center justify-between sm:justify-between">
            {activeDevice ? (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => {
                  setSettingsOpen(false);
                  setRemoveTarget(activeDevice);
                }}
              >
                <Trash2 className="size-3.5 mr-1" />
                Remove
              </Button>
            ) : (
              <div />
            )}
            <div className="flex gap-2">
              <Button variant="outline" onClick={() => setSettingsOpen(false)}>
                Cancel
              </Button>
              <Button onClick={handleSaveSettings}>Save</Button>
            </div>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Remove Thermostat Confirm */}
      <AlertDialog open={Boolean(removeTarget)} onOpenChange={(open) => !open && setRemoveTarget(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Remove &apos;{removeTarget?.name}&apos;?</AlertDialogTitle>
            <AlertDialogDescription>
              This removes the saved thermostat from Studio. Nothing on the thermostat itself is changed.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
              onClick={handleConfirmRemove}
            >
              Remove
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
