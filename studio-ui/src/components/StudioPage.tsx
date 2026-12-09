import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUpCircle,
  Check,
  CheckCircle2,
  ChevronDown,
  Copy,
  Download,
  FolderOpen,
  Gauge,
  Grid2x2,
  Image as ImageIcon,
  Minus,
  Plus,
  Rocket,
  RotateCcw,
  Save,
  Sparkles,
  Trash2,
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
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  cToShown,
  CheckResult,
  DeviceSnapshot,
  formatWeatherCondition,
  getThemeUpdateStatus,
  InitState,
  originBadgeClass,
  shownToC,
  SimState,
  ThemeItem,
} from "@/types";

interface Props {
  workspace: string;
  themes: ThemeItem[];
  selected: string;
  sim: SimState;
  conditions: string[];
  error: string | null;
  reloadCount: number;
  sshHost: string;
  sshPort: number;
  sshPassword: string;
  onSshChange: (host: string, port: number, password: string) => void;
  onSelectTheme: (id: string) => void;
  onSimChange: (next: SimState) => void;
  onOpenRemix: (baseId: string) => void;
  onRequestDelete: (item: ThemeItem) => void;
  onOpenDeviceTab: () => void;
  deviceSnapshot: DeviceSnapshot | null;
  onInitState: (st: InitState) => void;
  onToast: (msg: string) => void;
}

export function StudioPage({
  workspace,
  themes,
  selected,
  sim,
  conditions,
  error,
  reloadCount,
  sshHost,
  sshPort,
  sshPassword,
  onSshChange,
  onSelectTheme,
  onSimChange,
  onOpenRemix,
  onRequestDelete,
  onOpenDeviceTab,
  deviceSnapshot,
  onInitState,
  onToast,
}: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const simRef = useRef(sim);
  simRef.current = sim;

  const [matchDeviceFps, setMatchDeviceFps] = useState(true);
  const [animating, setAnimating] = useState(false);
  const [frameMs, setFrameMs] = useState(0);
  const [renderError, setRenderError] = useState<string | null>(error);
  const [liveReloadCount, setLiveReloadCount] = useState(reloadCount);
  const [checkResult, setCheckResult] = useState<CheckResult | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [deployMsg, setDeployMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [deploying, setDeploying] = useState(false);
  const [credsOpen, setCredsOpen] = useState(false);
  const [wiringOpen, setWiringOpen] = useState(false);
  const [autoLeaf, setAutoLeaf] = useState(true);
  const [leafHeatC, setLeafHeatC] = useState(18.5); // ~65°F
  const [leafCoolC, setLeafCoolC] = useState(26.0); // ~79°F

  const pendingRingRef = useRef(0);
  const inFlightRef = useRef(false);

  useEffect(() => {
    setRenderError(error);
  }, [error]);

  useEffect(() => {
    setLiveReloadCount(reloadCount);
  }, [reloadCount]);

  // Live 60 FPS / 30 FPS binary RGBA frame pump from Rust tiny-skia renderer.
  useEffect(() => {
    let alive = true;
    let rafId = 0;
    let lastDraw = 0;

    const tick = async (ts: number) => {
      if (!alive) return;
      const targetInterval = matchDeviceFps ? (simRef.current.dial_px <= 320 ? 33.33 : 16.67) : 16.67;
      if (!inFlightRef.current && ts - lastDraw >= targetInterval - 1.5) {
        inFlightRef.current = true;
        lastDraw = ts;
        const ringDelta = pendingRingRef.current;
        pendingRingRef.current = 0;
        try {
          const buf = await invoke<ArrayBuffer>("render_dial_frame", {
            sim: simRef.current,
            ringDelta,
          });
          if (!alive) return;
          const view = new DataView(buf);
          const px = view.getUint32(0, true);
          const isAnim = view.getUint8(4) !== 0;
          const hasErr = view.getUint8(5) !== 0;
          const ms = view.getFloat32(8, true);
          const rCount = view.getUint32(12, true);
          const rgba = new Uint8ClampedArray(buf, 16, px * px * 4);

          setAnimating(isAnim);
          setFrameMs(ms);
          setLiveReloadCount(rCount);

          if (hasErr) {
            const errText = await invoke<string | null>("get_render_error");
            setRenderError(errText);
          } else {
            setRenderError(null);
          }

          const canvas = canvasRef.current;
          if (canvas) {
            if (canvas.width !== px || canvas.height !== px) {
              canvas.width = px;
              canvas.height = px;
            }
            const ctx = canvas.getContext("2d");
            if (ctx) {
              ctx.putImageData(new ImageData(rgba, px, px), 0, 0);
            }
          }
        } catch {
          // ignore transient frame error
        } finally {
          inFlightRef.current = false;
        }
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => {
      alive = false;
      cancelAnimationFrame(rafId);
    };
  }, [matchDeviceFps, selected]);

  const activeItem = themes.find((t) => t.id === selected);
  const isRemix = activeItem?.origin === "Remix";
  const isDirty = Boolean(activeItem?.dirty);
  const canDelete = Boolean(activeItem?.in_workspace && themes.length > 1);
  const updateStatus = getThemeUpdateStatus(selected, activeItem?.hash, activeItem?.version, deviceSnapshot);
  const needsUpdate = updateStatus.kind === "version" || updateStatus.kind === "modified";
  const isDeployed = updateStatus.kind === "uptodate";

  const currentVersion = activeItem?.version ?? "0.1.0";
  const parseSemver = (v: string) => {
    const parts = v.trim().replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
    return [parts[0] ?? 0, parts[1] ?? 1, parts[2] ?? 0] as const;
  };
  const nextPatch = (v: string) => {
    const [maj, min, pat] = parseSemver(v);
    return `${maj}.${min}.${pat + 1}`;
  };
  const nextMinor = (v: string) => {
    const [maj, min] = parseSemver(v);
    return `${maj}.${min + 1}.0`;
  };
  const nextMajor = (v: string) => {
    const [maj] = parseSemver(v);
    return `${maj + 1}.0.0`;
  };

  const [saveDialogOpen, setSaveDialogOpen] = useState(false);
  const [revertDialogOpen, setRevertDialogOpen] = useState(false);
  const [versionInput, setVersionInput] = useState(() => nextPatch(currentVersion));
  const [versionErr, setVersionErr] = useState<string | null>(null);

  const openSaveDialog = () => {
    setVersionInput(nextPatch(currentVersion));
    setVersionErr(null);
    setSaveDialogOpen(true);
  };

  const handleSaveVersion = async () => {
    setVersionErr(null);
    try {
      const st = await invoke<InitState>("set_theme_version_cmd", { id: selected, version: versionInput });
      onInitState(st);
      const updated = st.themes.find((t) => t.id === selected);
      setSaveDialogOpen(false);
      onToast(`Saved '${selected}' as v${updated?.version ?? versionInput}`);
    } catch (e) {
      setVersionErr(String(e));
    }
  };

  const handleRevertTheme = async () => {
    try {
      const st = await invoke<InitState>("revert_theme_cmd", { id: selected });
      onInitState(st);
      setRevertDialogOpen(false);
      onToast(`Reverted '${selected}' to v${currentVersion}`);
    } catch (e) {
      setRevertDialogOpen(false);
      onToast(String(e));
    }
  };

  const budgetMs = sim.dial_px <= 320 ? 33.3 : 16.7;
  const targetFps = sim.dial_px <= 320 ? 30 : 60;
  const budgetStatus =
    frameMs <= budgetMs * 0.55
      ? { label: "OK", cls: "bg-emerald-950/90 text-emerald-400 border-emerald-800/70" }
      : frameMs <= budgetMs
        ? { label: "Heavy", cls: "bg-amber-950/90 text-amber-400 border-amber-800/70" }
        : { label: "Over budget", cls: "bg-red-950/90 text-red-400 border-red-800/70" };

  const computeLeaf = (s: SimState, heatThresh = leafHeatC, coolThresh = leafCoolC): boolean => {
    if (s.mode === "off") return false;
    if (s.mode === "eco" || s.eco) return true;
    if (s.mode === "heat") return s.target_c <= heatThresh + 0.05;
    if (s.mode === "cool") return s.target_c >= coolThresh - 0.05;
    if (s.mode === "heat-cool") return s.low_c <= heatThresh + 0.05 && s.high_c >= coolThresh - 0.05;
    return false;
  };

  const patchSim = (partial: Partial<SimState>, explicitLeaf = false) => {
    const next = { ...sim, ...partial };
    if (autoLeaf && !explicitLeaf) {
      next.leaf_on = computeLeaf(next);
    }
    onSimChange(next);
  };

  const applyModeHvac = (mode: string, hvac: string) => {
    if (mode === "heat") {
      if (hvac === "heating") {
        patchSim({ mode: "heat", eco: false, hvac: "heating", current_c: 20.0, target_c: 21.7, time_to_target: 18 });
      } else {
        patchSim({ mode: "heat", eco: false, hvac: "idle", current_c: 21.7, target_c: 21.1, time_to_target: 0 });
      }
    } else if (mode === "cool") {
      if (hvac === "cooling") {
        patchSim({ mode: "cool", eco: false, hvac: "cooling", current_c: 24.4, target_c: 22.2, time_to_target: 20 });
      } else {
        patchSim({ mode: "cool", eco: false, hvac: "idle", current_c: 22.2, target_c: 22.8, time_to_target: 0 });
      }
    } else if (mode === "heat-cool") {
      if (hvac === "heating") {
        patchSim({ mode: "heat-cool", eco: false, hvac: "heating", current_c: 18.9, low_c: 20.0, high_c: 23.9, time_to_target: 15 });
      } else if (hvac === "cooling") {
        patchSim({ mode: "heat-cool", eco: false, hvac: "cooling", current_c: 25.0, low_c: 20.0, high_c: 23.9, time_to_target: 15 });
      } else {
        patchSim({ mode: "heat-cool", eco: false, hvac: "idle", current_c: 21.7, low_c: 20.0, high_c: 23.9, time_to_target: 0 });
      }
    } else if (mode === "eco") {
      if (hvac === "heating") {
        patchSim({ mode: "eco", eco: true, hvac: "heating", current_c: 15.6, low_c: 16.7, high_c: 25.6, time_to_target: 15 });
      } else if (hvac === "cooling") {
        patchSim({ mode: "eco", eco: true, hvac: "cooling", current_c: 26.7, low_c: 16.7, high_c: 25.6, time_to_target: 15 });
      } else {
        patchSim({ mode: "eco", eco: true, hvac: "idle", current_c: 21.1, low_c: 16.7, high_c: 25.6, time_to_target: 0 });
      }
    } else {
      patchSim({ mode: "off", eco: false, hvac: "idle", current_c: 21.1, time_to_target: 0 });
    }
  };

  const stepRing = (delta: number) => {
    pendingRingRef.current += delta;
    if (sim.locked || sim.mode === "off") return;
    const step = sim.unit_f ? 5 / 9 : 0.5;
    if (sim.mode === "heat-cool" || sim.mode === "eco") {
      if (sim.range_mode === 2) {
        patchSim({ high_c: Math.min(32, Math.max(sim.low_c + 1.5, sim.high_c + step * delta)) });
      } else {
        patchSim({ low_c: Math.max(9, Math.min(sim.high_c - 1.5, sim.low_c + step * delta)) });
      }
    } else {
      patchSim({ target_c: Math.min(32, Math.max(9, sim.target_c + step * delta)) });
    }
  };

  const handleCheck = async () => {
    setCheckError(null);
    setCheckResult(null);
    try {
      const res = await invoke<CheckResult>("check_theme_cmd", { id: selected });
      setCheckResult(res);
    } catch (e) {
      setCheckError(String(e));
    }
  };

  const handleDeploy = async () => {
    setDeploying(true);
    setDeployMsg({ ok: true, text: `Deploying '${selected}'…` });
    try {
      const msg = await invoke<string>("deploy_theme_cmd", {
        id: selected,
        host: sshHost,
        port: sshPort,
        password: sshPassword,
      });
      setDeployMsg({ ok: true, text: msg });
    } catch (e) {
      setDeployMsg({ ok: false, text: String(e) });
    } finally {
      setDeploying(false);
    }
  };

  const copyPrompt = async () => {
    const prompt = await invoke<string>("build_ai_prompt", { id: selected });
    await navigator.clipboard.writeText(prompt);
    onToast("Copied AI prompt to clipboard");
  };

  const minShown = sim.unit_f ? 48 : 9;
  const maxShown = sim.unit_f ? 90 : 32;
  const stepShown = sim.unit_f ? 1 : 0.5;
  const unitSuffix = sim.unit_f ? "°F" : "°C";

  return (
    <div className="flex flex-1 min-h-0 overflow-hidden">
      {/* Left Dial Stage */}
      <div className="flex-1 flex flex-col items-center justify-center bg-background relative p-6 select-none">
        {/* Live Status & Budget Pill */}
        <div className="mb-5 flex items-center gap-2.5 rounded-full border border-border bg-card px-4 py-1.5 text-xs shadow-sm">
          <span
            className={`size-2 rounded-full ${
              renderError ? "bg-red-500" : animating ? "bg-emerald-500" : "bg-muted-foreground"
            }`}
          />
          <span className="font-medium text-foreground">
            {renderError ? "Error" : animating ? "Animating" : "Idle"}
          </span>
          <span className="text-border">·</span>
          <Tooltip>
            <TooltipTrigger asChild>
              <div className="flex items-center gap-1.5 cursor-default">
                <span className="tabular-nums text-muted-foreground">{frameMs.toFixed(1)} ms</span>
                <Badge variant="outline" className={`px-1.5 py-0 text-[10px] ${budgetStatus.cls}`}>
                  {budgetStatus.label}
                </Badge>
              </div>
            </TooltipTrigger>
            <TooltipContent>
              Host render time vs {sim.dial_px <= 320 ? "Gen 1/2/E CPU" : "Gen 3 GPU"} target ({budgetMs} ms /{" "}
              {targetFps} FPS)
            </TooltipContent>
          </Tooltip>
          <span className="text-border">·</span>
          <span className="text-muted-foreground">
            {sim.dial_px <= 320 ? "Gen 1/2/E · 320px" : "Gen 3 · 480px"}
            {matchDeviceFps ? ` · ${targetFps} FPS` : ""}
          </span>
          <span className="text-border">·</span>
          <span className="text-muted-foreground/70">#{liveReloadCount}</span>
        </div>

        {/* Circular Nest Bezel */}
        <div
          className="relative rounded-full p-5 shadow-2xl"
          style={{
            background: "radial-gradient(circle at 35% 25%, #2e2e34 0%, #141418 65%, #0b0b0d 100%)",
            boxShadow: "0 24px 64px rgba(0,0,0,0.75), inset 0 1px 1px rgba(255,255,255,0.12)",
          }}
          onWheel={(e) => {
            e.preventDefault();
            stepRing(e.deltaY < 0 ? 1 : -1);
          }}
        >
          <div className="rounded-full overflow-hidden ring-2 ring-zinc-700/70 bg-black size-[min(440px,58vh)] flex items-center justify-center">
            <canvas
              ref={canvasRef}
              width={480}
              height={480}
              className="size-full rounded-full"
            />
          </div>
        </div>

        {/* Ring Controls */}
        <div className="mt-5 flex items-center gap-2 rounded-lg border border-border bg-card px-2.5 py-1.5">
          <Button variant="ghost" size="icon" className="size-7" onClick={() => stepRing(-1)}>
            <Minus className="size-3.5" />
          </Button>
          <span className="px-2 text-xs text-muted-foreground font-medium">Ring</span>
          <Button variant="ghost" size="icon" className="size-7" onClick={() => stepRing(1)}>
            <Plus className="size-3.5" />
          </Button>
        </div>

        {renderError && (
          <Card className="mt-4 max-w-lg border-destructive/60 bg-destructive/10">
            <CardContent className="p-3 text-xs font-mono text-red-300 whitespace-pre-wrap">{renderError}</CardContent>
          </Card>
        )}
      </div>

      {/* Right Inspector Panel */}
      <aside className="w-[376px] shrink-0 border-l border-border bg-[#0c0c0e] flex flex-col min-h-0">
        {/* Theme Selector + Origin + Remix / Delete */}
        <div className="px-3.5 py-3 border-b border-border space-y-2.5">
          <div className="flex items-center gap-2">
            <Select value={selected} onValueChange={onSelectTheme}>
              <SelectTrigger className="flex-1 min-w-0 h-9 bg-card">
                <SelectValue placeholder="Select theme" />
              </SelectTrigger>
              <SelectContent>
                {themes.map((t) => (
                  <SelectItem
                    key={t.id}
                    value={t.id}
                    className="[&>span:last-child]:flex [&>span:last-child]:flex-1 [&>span:last-child]:min-w-0"
                  >
                    <div className="flex items-center justify-between gap-2 w-full min-w-0">
                      <span className="truncate">{t.id}</span>
                      <div className="flex items-center gap-1 shrink-0">
                        {t.dirty && (
                          <Badge
                            variant="outline"
                            className="text-[10px] px-1.5 py-0 bg-amber-950/70 text-amber-300 border-amber-800/70"
                          >
                            Unsaved
                          </Badge>
                        )}
                        <Badge
                          variant="outline"
                          className={`text-[10px] px-1.5 py-0 ${originBadgeClass(t.origin)}`}
                        >
                          {t.origin}
                        </Badge>
                      </div>
                    </div>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>

            {!isRemix ? (
              <>
                <Button size="sm" className="shrink-0" onClick={() => onOpenRemix(selected)}>
                  <Sparkles className="size-3.5 mr-1" />
                  Remix
                </Button>
                {activeItem && themes.length > 1 && (
                  <Button
                    size="icon"
                    variant="ghost"
                    className="size-8 shrink-0 text-muted-foreground hover:text-red-400"
                    title="Unload / remove local copy"
                    onClick={() => onRequestDelete(activeItem)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                )}
              </>
            ) : (
              <>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <Button size="icon" className="size-8 shrink-0" onClick={copyPrompt}>
                      <Sparkles className="size-4" />
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent>Copy AI prompt to edit this theme</TooltipContent>
                </Tooltip>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className="inline-flex">
                      <Button
                        size="icon"
                        variant={isDirty ? "default" : "outline"}
                        className="size-8 shrink-0"
                        disabled={!isDirty}
                        onClick={openSaveDialog}
                      >
                        <Save className="size-3.5" />
                      </Button>
                    </span>
                  </TooltipTrigger>
                  <TooltipContent>
                    {isDirty
                      ? `Unsaved changes — save new version (current v${currentVersion})`
                      : `No unsaved changes (v${currentVersion})`}
                  </TooltipContent>
                </Tooltip>
                {isDirty && (
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        size="icon"
                        variant="outline"
                        className="size-8 shrink-0 text-amber-300 border-amber-800/70 hover:bg-amber-950/50 hover:text-amber-200"
                        onClick={() => setRevertDialogOpen(true)}
                      >
                        <RotateCcw className="size-3.5" />
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent>Revert unsaved changes to v{currentVersion}</TooltipContent>
                  </Tooltip>
                )}
                {canDelete && activeItem && (
                  <Button
                    size="icon"
                    variant="destructive"
                    className="size-8 shrink-0"
                    title="Delete this remix"
                    onClick={() => onRequestDelete(activeItem)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                )}
              </>
            )}
          </div>

          {/* Global Viewport Bar: °F/°C · Generation · Match Nest FPS */}
          <div className="flex items-center gap-2">
            <Tabs
              value={sim.unit_f ? "F" : "C"}
              onValueChange={(v) => patchSim({ unit_f: v === "F" })}
              className="shrink-0"
            >
              <TabsList className="h-8 p-0.5">
                <TabsTrigger value="F" className="h-7 px-2.5 text-xs">
                  °F
                </TabsTrigger>
                <TabsTrigger value="C" className="h-7 px-2.5 text-xs">
                  °C
                </TabsTrigger>
              </TabsList>
            </Tabs>

            <Select
              value={String(sim.dial_px)}
              onValueChange={(v) => patchSim({ dial_px: Number(v) })}
            >
              <SelectTrigger className="h-8 text-xs flex-1 bg-card">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="480">Gen 3 (480px)</SelectItem>
                <SelectItem value="320">Gen 1 / 2 / E (320px)</SelectItem>
              </SelectContent>
            </Select>

            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  size="sm"
                  variant={matchDeviceFps ? "default" : "outline"}
                  className="h-8 px-2.5 text-xs shrink-0"
                  onClick={() => setMatchDeviceFps((v) => !v)}
                >
                  <Gauge className="size-3.5 mr-1" />
                  {targetFps} FPS
                </Button>
              </TooltipTrigger>
              <TooltipContent>Match Nest hardware refresh rate (60 FPS Gen 3 / 30 FPS Gen 1/2/E)</TooltipContent>
            </Tooltip>
          </div>
        </div>

        {/* 3-Tab Inspector */}
        <Tabs defaultValue="general" className="flex-1 flex flex-col min-h-0">
          <div className="px-3.5 pt-2.5">
            <TabsList className="grid w-full grid-cols-3 h-8">
              <TabsTrigger value="general" className="text-xs">
                General
              </TabsTrigger>
              <TabsTrigger value="system" className="text-xs">
                System
              </TabsTrigger>
              <TabsTrigger value="advanced" className="text-xs">
                Advanced
              </TabsTrigger>
            </TabsList>
          </div>

          <ScrollArea className="flex-1 min-h-0 px-3.5 py-2.5">
            {/* GENERAL TAB */}
            <TabsContent value="general" className="mt-0 space-y-2.5">
              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Mode & Activity</CardTitle>
                </CardHeader>
                <CardContent className="space-y-2.5">
                  <div className="space-y-1.5">
                    <Label className="text-[11px] text-muted-foreground">Mode</Label>
                    <div className="grid grid-cols-5 gap-1.5">
                      {[
                        ["heat", "Heat"],
                        ["cool", "Cool"],
                        ["heat-cool", "H·C"],
                        ["eco", "Eco"],
                        ["off", "Off"],
                      ].map(([id, lbl]) => (
                        <Button
                          key={id}
                          size="sm"
                          variant={sim.mode === id ? "default" : "outline"}
                          className="h-7 px-1 text-[11px]"
                          onClick={() => {
                            const defaultHvac = id === "heat" ? "heating" : id === "cool" ? "cooling" : "idle";
                            applyModeHvac(id, defaultHvac);
                          }}
                        >
                          {lbl}
                        </Button>
                      ))}
                    </div>
                  </div>
                  <div className="space-y-1.5">
                    <Label className="text-[11px] text-muted-foreground">HVAC State</Label>
                    <div className="grid grid-cols-3 gap-1.5">
                      {[
                        ["idle", "Idle"],
                        ["heating", "Heating"],
                        ["cooling", "Cooling"],
                      ].map(([id, lbl]) => {
                        const disabled =
                          (id === "heating" && (sim.mode === "cool" || sim.mode === "off")) ||
                          (id === "cooling" && (sim.mode === "heat" || sim.mode === "off"));
                        return (
                          <Button
                            key={id}
                            size="sm"
                            disabled={disabled}
                            variant={sim.hvac === id ? "default" : "outline"}
                            className="h-7 text-[11px]"
                            onClick={() => applyModeHvac(sim.mode, id)}
                          >
                            {lbl}
                          </Button>
                        );
                      })}
                    </div>
                  </div>
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Temperatures</CardTitle>
                </CardHeader>
                <CardContent className="space-y-3">
                  {sim.mode === "heat-cool" || sim.mode === "eco" ? (
                    <>
                      <div className="space-y-1.5">
                        <div className="flex justify-between text-xs">
                          <span className="text-muted-foreground">Heat To (Low)</span>
                          <span className="font-medium tabular-nums">
                            {cToShown(sim.low_c, sim.unit_f)}
                            {unitSuffix}
                          </span>
                        </div>
                        <Slider
                          min={minShown}
                          max={maxShown}
                          step={stepShown}
                          value={[cToShown(sim.low_c, sim.unit_f)]}
                          onValueChange={([v]) => patchSim({ low_c: shownToC(v, sim.unit_f) })}
                        />
                      </div>
                      <div className="space-y-1.5">
                        <div className="flex justify-between text-xs">
                          <span className="text-muted-foreground">Cool To (High)</span>
                          <span className="font-medium tabular-nums">
                            {cToShown(sim.high_c, sim.unit_f)}
                            {unitSuffix}
                          </span>
                        </div>
                        <Slider
                          min={minShown}
                          max={maxShown}
                          step={stepShown}
                          value={[cToShown(sim.high_c, sim.unit_f)]}
                          onValueChange={([v]) => patchSim({ high_c: shownToC(v, sim.unit_f) })}
                        />
                      </div>
                    </>
                  ) : (
                    <div className="space-y-1.5">
                      <div className="flex justify-between text-xs">
                        <span className="text-muted-foreground">Target</span>
                        <span className="font-medium tabular-nums">
                          {cToShown(sim.target_c, sim.unit_f)}
                          {unitSuffix}
                        </span>
                      </div>
                      <Slider
                        min={minShown}
                        max={maxShown}
                        step={stepShown}
                        value={[cToShown(sim.target_c, sim.unit_f)]}
                        onValueChange={([v]) => patchSim({ target_c: shownToC(v, sim.unit_f) })}
                      />
                    </div>
                  )}

                  <div className="space-y-1.5">
                    <div className="flex justify-between text-xs">
                      <span className="text-muted-foreground">Indoor</span>
                      <span className="font-medium tabular-nums">
                        {cToShown(sim.current_c, sim.unit_f)}
                        {unitSuffix}
                      </span>
                    </div>
                    <Slider
                      min={minShown}
                      max={maxShown}
                      step={stepShown}
                      value={[cToShown(sim.current_c, sim.unit_f)]}
                      onValueChange={([v]) => patchSim({ current_c: shownToC(v, sim.unit_f) })}
                    />
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-xs">
                      <div className="flex items-center gap-2">
                        <Switch
                          checked={sim.show_humidity}
                          onCheckedChange={(v) => patchSim({ show_humidity: v })}
                        />
                        <span className="text-muted-foreground">Humidity</span>
                      </div>
                      <span className="font-medium tabular-nums">{Math.round(sim.humidity)}%</span>
                    </div>
                    <Slider
                      disabled={!sim.show_humidity}
                      min={10}
                      max={95}
                      step={1}
                      value={[sim.humidity]}
                      onValueChange={([v]) => patchSim({ humidity: v })}
                    />
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex justify-between text-xs">
                      <span className="text-muted-foreground">Time to target</span>
                      <span className="font-medium tabular-nums">
                        {sim.time_to_target > 0 ? `${sim.time_to_target}m` : "Off"}
                      </span>
                    </div>
                    <Slider
                      disabled={sim.hvac === "idle"}
                      min={0}
                      max={120}
                      step={1}
                      value={[sim.time_to_target]}
                      onValueChange={([v]) => patchSim({ time_to_target: v })}
                    />
                  </div>
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Weather</CardTitle>
                </CardHeader>
                <CardContent className="space-y-2.5">
                  <Select
                    disabled={!sim.show_outdoor}
                    value={sim.condition}
                    onValueChange={(v) => patchSim({ condition: v })}
                  >
                    <SelectTrigger className="h-8 text-xs">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {conditions.map((c) => (
                        <SelectItem key={c} value={c}>
                          {formatWeatherCondition(c)}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                  <div className="space-y-1.5">
                    <div className="flex justify-between text-xs">
                      <span className="text-muted-foreground">Outdoor Temp</span>
                      <span className="font-medium tabular-nums">
                        {cToShown(sim.outdoor_c, sim.unit_f)}
                        {unitSuffix}
                      </span>
                    </div>
                    <Slider
                      disabled={!sim.show_outdoor}
                      min={sim.unit_f ? -10 : -23}
                      max={sim.unit_f ? 115 : 46}
                      step={stepShown}
                      value={[cToShown(sim.outdoor_c, sim.unit_f)]}
                      onValueChange={([v]) => patchSim({ outdoor_c: shownToC(v, sim.unit_f) })}
                    />
                  </div>
                </CardContent>
              </Card>
            </TabsContent>

            {/* SYSTEM TAB */}
            <TabsContent value="system" className="mt-0 space-y-2.5">
              <Card>
                <CardHeader className="flex flex-row items-center justify-between space-y-0">
                  <CardTitle className="text-xs font-semibold">Clock</CardTitle>
                  <div className="flex items-center gap-2 text-xs text-muted-foreground">
                    <span>Live</span>
                    <Switch checked={sim.live_clock} onCheckedChange={(v) => patchSim({ live_clock: v })} />
                  </div>
                </CardHeader>
                {!sim.live_clock && (
                  <CardContent className="space-y-2.5">
                    <div className="space-y-1">
                      <div className="flex justify-between text-xs">
                        <span className="text-muted-foreground">Hour</span>
                        <span className="tabular-nums">{String(sim.manual_hour).padStart(2, "0")}:00</span>
                      </div>
                      <Slider
                        min={0}
                        max={23}
                        step={1}
                        value={[sim.manual_hour]}
                        onValueChange={([v]) => patchSim({ manual_hour: v })}
                      />
                    </div>
                    <div className="space-y-1">
                      <div className="flex justify-between text-xs">
                        <span className="text-muted-foreground">Minute</span>
                        <span className="tabular-nums">:{String(sim.manual_minute).padStart(2, "0")}</span>
                      </div>
                      <Slider
                        min={0}
                        max={59}
                        step={1}
                        value={[sim.manual_minute]}
                        onValueChange={([v]) => patchSim({ manual_minute: v })}
                      />
                    </div>
                  </CardContent>
                )}
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Status Flags</CardTitle>
                </CardHeader>
                <CardContent className="grid grid-cols-2 gap-2 text-xs">
                  {(
                    [
                      [
                        "leaf_on",
                        "Nest Leaf",
                        "Green energy-saving indicator shown whenever your target temperature is efficient (even in normal Heat or Cool mode).",
                      ],
                      [
                        "fan_on",
                        "Fan running",
                        "HVAC circulation fan is running independently of active heating or cooling.",
                      ],
                      [
                        "eco",
                        "Eco mode",
                        "Away / energy-saving operating mode holding wider Eco temperature bounds instead of your regular setpoint.",
                      ],
                      [
                        "locked",
                        "PIN Locked",
                        "Thermostat is locked with a PIN, restricting manual temperature changes on the dial.",
                      ],
                      [
                        "preconditioning",
                        "Early-On",
                        "Preheating or precooling early so the home reaches your scheduled target temperature on time.",
                      ],
                      [
                        "sunblock",
                        "Sunblock",
                        "Nest detected direct sunlight on the thermostat and is compensating its temperature reading.",
                      ],
                      [
                        "aux",
                        "Aux heat",
                        "Backup furnace or electric heat strips assisting a heat pump during very cold weather.",
                      ],
                      [
                        "emergency",
                        "Emergency heat",
                        "Heat-pump override: disables the outdoor heat pump and runs only the backup heat source.",
                      ],
                      [
                        "safety_active",
                        "Safety active",
                        "Freeze or extreme-heat protection forced HVAC on even while the thermostat is set to Off or Eco.",
                      ],
                    ] as const
                  ).map(([key, label, desc]) => (
                    <div key={key} className="flex items-center justify-between gap-2">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="text-muted-foreground underline decoration-dotted decoration-border underline-offset-4 cursor-help">
                            {label}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent side="left" className="max-w-[230px] leading-snug">
                          {desc}
                        </TooltipContent>
                      </Tooltip>
                      <Switch
                        checked={Boolean(sim[key])}
                        onCheckedChange={(v) => patchSim({ [key]: v } as Partial<SimState>, key === "leaf_on")}
                      />
                    </div>
                  ))}
                  <div className="flex items-center justify-between gap-2">
                    <Tooltip>
                      <TooltipTrigger asChild>
                        <span className="text-muted-foreground underline decoration-dotted decoration-border underline-offset-4 cursor-help">
                          Missing weather
                        </span>
                      </TooltipTrigger>
                      <TooltipContent side="left" className="max-w-[230px] leading-snug">
                        Simulates unavailable outdoor weather/forecast data to verify graceful theme fallback.
                      </TooltipContent>
                    </Tooltip>
                    <Switch
                      checked={!sim.show_outdoor}
                      onCheckedChange={(v) => patchSim({ show_outdoor: !v })}
                    />
                  </div>
                </CardContent>
              </Card>

              <Card>
                <CardHeader className="flex flex-row items-center justify-between space-y-0">
                  <CardTitle className="text-xs font-semibold">Auto Leaf Thresholds</CardTitle>
                  <Switch
                    checked={autoLeaf}
                    onCheckedChange={(v) => {
                      setAutoLeaf(v);
                      if (v) {
                        onSimChange({ ...sim, leaf_on: computeLeaf(sim) });
                      }
                    }}
                  />
                </CardHeader>
                <CardContent className="space-y-2.5">
                  <div className="space-y-1">
                    <div className="flex justify-between text-xs">
                      <span className="text-muted-foreground">Heat Leaf (≤)</span>
                      <span className="font-medium tabular-nums">
                        {cToShown(leafHeatC, sim.unit_f)}
                        {unitSuffix}
                      </span>
                    </div>
                    <Slider
                      disabled={!autoLeaf}
                      min={sim.unit_f ? 50 : 10}
                      max={sim.unit_f ? 74 : 23}
                      step={stepShown}
                      value={[cToShown(leafHeatC, sim.unit_f)]}
                      onValueChange={([v]) => {
                        const c = shownToC(v, sim.unit_f);
                        setLeafHeatC(c);
                        if (autoLeaf) {
                          onSimChange({ ...sim, leaf_on: computeLeaf(sim, c, leafCoolC) });
                        }
                      }}
                    />
                  </div>
                  <div className="space-y-1">
                    <div className="flex justify-between text-xs">
                      <span className="text-muted-foreground">Cool Leaf (≥)</span>
                      <span className="font-medium tabular-nums">
                        {cToShown(leafCoolC, sim.unit_f)}
                        {unitSuffix}
                      </span>
                    </div>
                    <Slider
                      disabled={!autoLeaf}
                      min={sim.unit_f ? 70 : 21}
                      max={sim.unit_f ? 88 : 31}
                      step={stepShown}
                      value={[cToShown(leafCoolC, sim.unit_f)]}
                      onValueChange={([v]) => {
                        const c = shownToC(v, sim.unit_f);
                        setLeafCoolC(c);
                        if (autoLeaf) {
                          onSimChange({ ...sim, leaf_on: computeLeaf(sim, leafHeatC, c) });
                        }
                      }}
                    />
                  </div>
                </CardContent>
              </Card>

              <Collapsible open={wiringOpen} onOpenChange={setWiringOpen}>
                <Card className="py-2.5 gap-2">
                  <CollapsibleTrigger className="w-full px-4 flex items-center justify-between text-xs font-semibold">
                    <span>Multi-Stage & Range</span>
                    <ChevronDown className={`size-3.5 transition-transform ${wiringOpen ? "rotate-180" : ""}`} />
                  </CollapsibleTrigger>
                  <CollapsibleContent>
                    <CardContent className="pt-1 space-y-2">
                      <div className="flex items-center justify-between">
                        <Label className="text-xs text-muted-foreground">Stage</Label>
                        <div className="flex gap-1.5">
                          {[1, 2, 3].map((s) => (
                            <Button
                              key={s}
                              size="sm"
                              variant={sim.stage === s ? "default" : "outline"}
                              className="h-7 w-8 text-xs"
                              onClick={() => patchSim({ stage: s })}
                            >
                              {s}
                            </Button>
                          ))}
                        </div>
                      </div>
                    </CardContent>
                  </CollapsibleContent>
                </Card>
              </Collapsible>
            </TabsContent>

            {/* ADVANCED TAB */}
            <TabsContent value="advanced" className="mt-0 space-y-2.5">
              <Card>
                <CardHeader className="flex flex-row items-center justify-between space-y-0">
                  <CardTitle className="text-xs font-semibold">Thermostat Deploy (SSH)</CardTitle>
                  <Button variant="ghost" size="sm" className="h-6 px-2 text-[11px]" onClick={onOpenDeviceTab}>
                    Device Tab →
                  </Button>
                </CardHeader>
                <CardContent className="space-y-2">
                  <div className="flex items-center gap-2">
                    <Input
                      value={sshHost}
                      onChange={(e) => onSshChange(e.target.value, sshPort, sshPassword)}
                      placeholder="192.168.1.50"
                      className="h-8 text-xs flex-1"
                    />
                    <Button
                      size="sm"
                      variant={needsUpdate ? "default" : isDeployed ? "outline" : "default"}
                      className={`h-8 text-xs ${
                        isDeployed ? "border-emerald-800/70 text-emerald-400 hover:text-emerald-300" : ""
                      }`}
                      disabled={!sshHost.trim() || deploying}
                      onClick={handleDeploy}
                    >
                      {needsUpdate ? (
                        <>
                          <ArrowUpCircle className="size-3.5 mr-1" />
                          {deploying ? "Updating…" : "Update"}
                        </>
                      ) : isDeployed ? (
                        <>
                          <Check className="size-3.5 mr-1" />
                          {deploying ? "Deploying…" : "Deployed"}
                        </>
                      ) : (
                        <>
                          <Rocket className="size-3.5 mr-1" />
                          {deploying ? "Deploying…" : "Deploy"}
                        </>
                      )}
                    </Button>
                  </div>
                  {needsUpdate && (
                    <p className="text-[11px] text-primary">
                      {updateStatus.kind === "version"
                        ? `Thermostat has v${updateStatus.from} — local is v${updateStatus.to}`
                        : "Local changes differ from the copy installed on your thermostat"}
                    </p>
                  )}

                  <Collapsible open={credsOpen} onOpenChange={setCredsOpen}>
                    <CollapsibleTrigger className="flex items-center gap-1 text-[11px] text-muted-foreground hover:text-foreground">
                      <ChevronDown className={`size-3 transition-transform ${credsOpen ? "rotate-180" : ""}`} />
                      Credentials (default: root / unfr0zen · port {sshPort})
                    </CollapsibleTrigger>
                    <CollapsibleContent className="pt-2 flex gap-2">
                      <Input
                        value={String(sshPort)}
                        onChange={(e) => onSshChange(sshHost, Number(e.target.value) || 22, sshPassword)}
                        className="h-8 w-20 text-xs"
                        placeholder="22"
                      />
                      <Input
                        type="password"
                        value={sshPassword}
                        onChange={(e) => onSshChange(sshHost, sshPort, e.target.value)}
                        className="h-8 flex-1 text-xs"
                        placeholder="unfr0zen"
                      />
                    </CollapsibleContent>
                  </Collapsible>

                  {deployMsg && (
                    <p className={`text-xs ${deployMsg.ok ? "text-emerald-400" : "text-red-400"}`}>{deployMsg.text}</p>
                  )}
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Validation & Export</CardTitle>
                </CardHeader>
                <CardContent className="space-y-2">
                  <div className="grid grid-cols-2 gap-2">
                    <Button variant="outline" size="sm" className="h-8 text-xs" onClick={handleCheck}>
                      <CheckCircle2 className="size-3.5 mr-1.5" />
                      Check 12 Scenes
                    </Button>
                    <Button variant="outline" size="sm" className="h-8 text-xs" onClick={copyPrompt}>
                      <Copy className="size-3.5 mr-1.5" />
                      Copy AI Prompt
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-8 text-xs"
                      onClick={() => invoke<string>("save_png_cmd", { sim }).then(onToast)}
                    >
                      <ImageIcon className="size-3.5 mr-1.5" />
                      Save PNG…
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-8 text-xs"
                      onClick={() => invoke<string>("save_grid_cmd", { sim }).then(onToast)}
                    >
                      <Grid2x2 className="size-3.5 mr-1.5" />
                      2×2 Grid…
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-8 text-xs col-span-2"
                      onClick={() => invoke<string>("export_tarball_cmd", { id: selected }).then(onToast)}
                    >
                      <Download className="size-3.5 mr-1.5" />
                      Export .tar.gz…
                    </Button>
                  </div>
                  {checkResult && (
                    <p className="text-xs text-emerald-400">
                      PASS · {checkResult.scene_count}/{checkResult.scene_count} scenes (320/480px) · avg{" "}
                      {checkResult.avg_ms.toFixed(1)} ms / max {checkResult.max_ms.toFixed(1)} ms
                    </p>
                  )}
                  {checkError && <p className="text-xs text-red-400">FAIL: {checkError}</p>}
                </CardContent>
              </Card>

              <Card>
                <CardHeader>
                  <CardTitle className="text-xs font-semibold">Workspace</CardTitle>
                </CardHeader>
                <CardContent className="space-y-2">
                  <p className="text-[11px] font-mono text-muted-foreground break-all">{workspace}</p>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-8 text-xs"
                    onClick={() => invoke("open_workspace_folder")}
                  >
                    <FolderOpen className="size-3.5 mr-1.5" />
                    Open Workspace Folder
                  </Button>
                </CardContent>
              </Card>
            </TabsContent>
          </ScrollArea>
        </Tabs>
      </aside>

      {/* Save Remix Version Dialog */}
      <Dialog open={saveDialogOpen} onOpenChange={setSaveDialogOpen}>
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>Save Version — {selected}</DialogTitle>
            <DialogDescription>
              Current version is <span className="font-mono text-foreground">v{currentVersion}</span>. Choose a bump or
              enter any version manually.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3 py-1">
            <div className="flex items-center gap-1.5">
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="flex-1 h-7 text-xs"
                onClick={() => setVersionInput(nextPatch(currentVersion))}
              >
                Patch ({nextPatch(currentVersion)})
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="flex-1 h-7 text-xs"
                onClick={() => setVersionInput(nextMinor(currentVersion))}
              >
                Minor ({nextMinor(currentVersion)})
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="flex-1 h-7 text-xs"
                onClick={() => setVersionInput(nextMajor(currentVersion))}
              >
                Major ({nextMajor(currentVersion)})
              </Button>
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="save-version-input" className="text-xs">
                Version (X.Y.Z)
              </Label>
              <Input
                id="save-version-input"
                value={versionInput}
                onChange={(e) => setVersionInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && versionInput.trim()) handleSaveVersion();
                }}
                className="h-9 text-xs font-mono"
                placeholder={nextPatch(currentVersion)}
              />
            </div>
            {versionErr && <p className="text-xs text-red-400">{versionErr}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setSaveDialogOpen(false)}>
              Cancel
            </Button>
            <Button disabled={!versionInput.trim()} onClick={handleSaveVersion}>
              <Save className="size-3.5 mr-1.5" />
              Save v{versionInput.trim().replace(/^v/i, "") || currentVersion}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Revert Unsaved Changes Confirmation */}
      <AlertDialog open={revertDialogOpen} onOpenChange={setRevertDialogOpen}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Revert &apos;{selected}&apos; to v{currentVersion}?</AlertDialogTitle>
            <AlertDialogDescription>
              This discards all unsaved edits to this theme&apos;s Lua files and restores your last saved checkpoint
              (v{currentVersion}).
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              className="bg-amber-600 text-white hover:bg-amber-500"
              onClick={handleRevertTheme}
            >
              Revert to v{currentVersion}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
