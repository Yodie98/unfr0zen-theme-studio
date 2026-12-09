import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUpCircle, Check, ExternalLink, FolderOpen, Plus, RefreshCw, Rocket, Upload, Wifi } from "lucide-react";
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
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { CatalogPage } from "@/components/CatalogPage";
import { DevicePage } from "@/components/DevicePage";
import { StudioPage } from "@/components/StudioPage";
import {
  CatalogItem,
  CtlEvent,
  DeviceEvent,
  DeviceSnapshot,
  getThemeUpdateStatus,
  InitState,
  SavedDevice,
  SimState,
  ThemeItem,
} from "@/types";

interface AiPill {
  id: number;
  text: string;
  at: number;
}

export default function App() {
  const [page, setPage] = useState<"studio" | "catalog" | "device">("studio");
  const [init, setInit] = useState<InitState | null>(null);
  const [sim, setSim] = useState<SimState | null>(null);
  const [themes, setThemes] = useState<ThemeItem[]>([]);
  const [selected, setSelected] = useState("");
  const [renderError, setRenderError] = useState<string | null>(null);
  const [reloadCount, setReloadCount] = useState(0);

  // Catalog + local remixes state
  const [catalog, setCatalog] = useState<CatalogItem[]>([]);
  const [remixes, setRemixes] = useState<CatalogItem[]>([]);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [downloadingId, setDownloadingId] = useState<string | null>(null);

  // Catalog Deploy modal state
  const [deployTarget, setDeployTarget] = useState<CatalogItem | null>(null);
  const [deployDevices, setDeployDevices] = useState<SavedDevice[]>([]);
  const [deployDeviceId, setDeployDeviceId] = useState<string>("");
  const [deployProbe, setDeployProbe] = useState<"idle" | "checking" | "online" | "offline">("idle");
  const [deployActivate, setDeployActivate] = useState(true);
  const [deployRunning, setDeployRunning] = useState(false);
  const [deployErr, setDeployErr] = useState<string | null>(null);

  // Catalog Update All modal state
  const [updateAllItems, setUpdateAllItems] = useState<CatalogItem[] | null>(null);
  const [updateAllProgress, setUpdateAllProgress] = useState<Record<string, "pending" | "updating" | "done" | string>>(
    {}
  );
  const [updateAllRunning, setUpdateAllRunning] = useState(false);

  // Shared SSH + Device state
  const [sshHost, setSshHost] = useState("");
  const [sshPort, setSshPort] = useState(22);
  const [sshPassword, setSshPassword] = useState("unfr0zen");
  const [deviceConn, setDeviceConn] = useState<DeviceEvent["state"]>("disconnected");
  const [deviceSecs, setDeviceSecs] = useState<number | null>(null);
  const [deviceMsg, setDeviceMsg] = useState<string | null>(null);
  const [deviceSnap, setDeviceSnap] = useState<DeviceSnapshot | null>(null);

  // Live chained AI activity pills
  const [aiPills, setAiPills] = useState<AiPill[]>([]);

  // Modals + toast
  const [newModalOpen, setNewModalOpen] = useState(false);
  const [newName, setNewName] = useState("");
  const [remixBase, setRemixBase] = useState<string | null>(null);
  const [newError, setNewError] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<ThemeItem | null>(null);
  const [addDeviceTrigger, setAddDeviceTrigger] = useState(0);
  const [toast, setToast] = useState<string | null>(null);

  const showToast = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3500);
  };

  const applyInitState = (st: InitState) => {
    setInit(st);
    setThemes(st.themes);
    setSelected(st.selected);
    setSim(st.sim);
    setRenderError(st.error);
    setReloadCount(st.reload_count);
    if (st.ssh_host) setSshHost(st.ssh_host);
    if (st.ssh_port) setSshPort(st.ssh_port);
    if (st.cached_snapshot) {
      setDeviceSnap(st.cached_snapshot);
      setDeviceConn("sleeping");
    }
  };

  const refreshRemixes = async () => {
    try {
      const local = await invoke<CatalogItem[]>("list_local_remixes_cmd");
      setRemixes(local);
    } catch {
      // ignore if workspace unavailable
    }
  };

  const refreshCatalog = async () => {
    setCatalogLoading(true);
    setCatalogError(null);
    try {
      const [items, local] = await Promise.all([
        invoke<CatalogItem[]>("fetch_catalog_cmd"),
        invoke<CatalogItem[]>("list_local_remixes_cmd").catch(() => [] as CatalogItem[]),
      ]);
      setCatalog(items);
      setRemixes(local);
    } catch (e) {
      setCatalogError(String(e));
    } finally {
      setCatalogLoading(false);
    }
  };

  useEffect(() => {
    invoke<InitState>("get_init_state").then(applyInitState);
    refreshCatalog();

    const unCtl = listen<CtlEvent>("studio:ctl", (ev) => {
      const p = ev.payload;
      setThemes(p.themes);
      setSim(p.sim);
      setReloadCount(p.reload_count);
      setRenderError(p.error);
      if (p.theme) setSelected(p.theme);
      if (p.page === "catalog" || p.page === "studio" || p.page === "device") {
        setPage(p.page);
      }
      if (p.summary) {
        const now = Date.now();
        setAiPills((prev) => [...prev.filter((x) => now - x.at < 8000), { id: now, text: p.summary, at: now }].slice(-6));
      }
    });

    const unReload = listen<{ reload_count: number; error: string | null; themes?: ThemeItem[] }>(
      "studio:reloaded",
      (ev) => {
        setReloadCount(ev.payload.reload_count);
        setRenderError(ev.payload.error);
        if (ev.payload.themes) setThemes(ev.payload.themes);
        refreshRemixes();
      }
    );

    const unDev = listen<DeviceEvent>("device:status", (ev) => {
      setDeviceConn(ev.payload.state);
      setDeviceSecs(ev.payload.secs_left);
      setDeviceMsg(ev.payload.message);
      if (ev.payload.snapshot) setDeviceSnap(ev.payload.snapshot);
    });

    const timer = setInterval(() => {
      const now = Date.now();
      setAiPills((prev) => prev.filter((x) => now - x.at < 8000));
    }, 500);

    return () => {
      clearInterval(timer);
      unCtl.then((f) => f());
      unReload.then((f) => f());
      unDev.then((f) => f());
    };
  }, []);

  const openNewModal = (baseId: string | null) => {
    setRemixBase(baseId);
    setNewName(baseId ? `${baseId}-remix` : "");
    setNewError(null);
    setNewModalOpen(true);
  };

  const handleCreate = async () => {
    setNewError(null);
    try {
      const st = await invoke<InitState>("create_theme", {
        rawId: newName,
        fromId: remixBase,
      });
      setThemes(st.themes);
      setSelected(st.selected);
      setRenderError(st.error);
      setReloadCount(st.reload_count);
      setNewModalOpen(false);
      setPage("studio");
      refreshRemixes();
      const prompt = await invoke<string>("build_ai_prompt", { id: st.selected });
      await navigator.clipboard.writeText(prompt);
      showToast(`Created '${st.selected}' & copied AI prompt`);
    } catch (e) {
      setNewError(String(e));
    }
  };

  const handleDeleteConfirm = async () => {
    if (!deleteTarget) return;
    try {
      const st = await invoke<InitState>("delete_theme", { id: deleteTarget.id });
      setThemes(st.themes);
      setSelected(st.selected);
      setRenderError(st.error);
      refreshRemixes();
      showToast(`Deleted remix '${deleteTarget.id}'`);
    } catch (e) {
      showToast(String(e));
    } finally {
      setDeleteTarget(null);
    }
  };

  const handleCatalogPreview = async (item: CatalogItem) => {
    if (item.is_available) {
      const st = await invoke<InitState>("select_theme", { id: item.id });
      setThemes(st.themes);
      setSelected(st.selected);
      setPage("studio");
      return;
    }
    setDownloadingId(item.id);
    try {
      const st = await invoke<InitState>("download_catalog_theme_cmd", { id: item.id });
      setThemes(st.themes);
      setSelected(st.selected);
      setPage("studio");
      refreshCatalog();
    } catch (e) {
      showToast(String(e));
    } finally {
      setDownloadingId(null);
    }
  };

  const handleCatalogRemix = async (item: CatalogItem) => {
    if (!item.is_available) {
      setDownloadingId(item.id);
      try {
        await invoke<InitState>("download_catalog_theme_cmd", { id: item.id });
        refreshCatalog();
      } catch (e) {
        showToast(String(e));
        setDownloadingId(null);
        return;
      }
      setDownloadingId(null);
    }
    openNewModal(item.id);
  };

  const probeThermostat = async (dev: SavedDevice | undefined) => {
    if (!dev) {
      setDeployProbe("offline");
      return;
    }
    setDeployProbe("checking");
    setDeployErr(null);
    const ok = await invoke<boolean>("probe_device_cmd", { host: dev.host, port: dev.port || 22 });
    setDeployProbe(ok ? "online" : "offline");
  };

  const openCatalogDeployModal = async (item: CatalogItem) => {
    const st = getThemeUpdateStatus(item.id, item.local_hash, item.version, deviceSnap);
    const isUpdate = st.kind === "version" || st.kind === "modified";
    setDeployTarget(item);
    setDeployActivate(!isUpdate);
    setDeployErr(null);
    setDeployRunning(false);
    const list = await invoke<SavedDevice[]>("list_devices_cmd");
    setDeployDevices(list);
    const preferred = list.find((d) => d.host === sshHost) ?? list[0];
    setDeployDeviceId(preferred?.id ?? "");
    if (preferred) {
      probeThermostat(preferred);
    } else {
      setDeployProbe("offline");
    }
  };

  const handleConfirmCatalogDeploy = async () => {
    const dev = deployDevices.find((d) => d.id === deployDeviceId);
    if (!deployTarget || !dev || deployProbe !== "online") return;
    setDeployRunning(true);
    setDeployErr(null);
    try {
      const snap = await invoke<DeviceSnapshot>("device_update_theme_cmd", {
        id: deployTarget.id,
        host: dev.host,
        port: dev.port || 22,
        password: sshPassword,
        activate: deployActivate,
      });
      setDeviceSnap(snap);
      setDeviceConn("connected");
      setDeployTarget(null);
      showToast(
        deployActivate
          ? `Deployed & activated '${deployTarget.name}' on ${dev.name}`
          : `Updated '${deployTarget.name}' on ${dev.name}`
      );
      refreshCatalog();
    } catch (e) {
      setDeployErr(String(e));
      setDeployProbe("offline");
    } finally {
      setDeployRunning(false);
    }
  };

  const openUpdateAllModal = async (itemsToUpdate: CatalogItem[]) => {
    setUpdateAllItems(itemsToUpdate);
    setUpdateAllProgress(Object.fromEntries(itemsToUpdate.map((i) => [i.id, "pending"])));
    setUpdateAllRunning(false);
    setDeployErr(null);
    const list = await invoke<SavedDevice[]>("list_devices_cmd");
    setDeployDevices(list);
    const preferred = list.find((d) => d.host === sshHost) ?? list[0];
    setDeployDeviceId(preferred?.id ?? "");
    if (preferred) {
      probeThermostat(preferred);
    } else {
      setDeployProbe("offline");
    }
  };

  const handleConfirmUpdateAll = async () => {
    const dev = deployDevices.find((d) => d.id === deployDeviceId);
    if (!updateAllItems || !dev || deployProbe !== "online") return;
    setUpdateAllRunning(true);
    setDeployErr(null);
    let latestSnap: DeviceSnapshot | null = null;
    let updatedCount = 0;
    for (const item of updateAllItems) {
      setUpdateAllProgress((p) => ({ ...p, [item.id]: "updating" }));
      try {
        latestSnap = await invoke<DeviceSnapshot>("device_update_theme_cmd", {
          id: item.id,
          host: dev.host,
          port: dev.port || 22,
          password: sshPassword,
          activate: false,
        });
        setUpdateAllProgress((p) => ({ ...p, [item.id]: "done" }));
        updatedCount += 1;
      } catch (e) {
        setUpdateAllProgress((p) => ({ ...p, [item.id]: String(e) }));
        setDeployErr(`Failed updating '${item.name}': ${e}`);
      }
    }
    if (latestSnap) {
      setDeviceSnap(latestSnap);
      setDeviceConn("connected");
    }
    setUpdateAllRunning(false);
    refreshCatalog();
    if (updatedCount === updateAllItems.length) {
      setUpdateAllItems(null);
      showToast(`Updated ${updatedCount} theme${updatedCount === 1 ? "" : "s"} on ${dev.name}`);
    }
  };

  const handleCatalogUncache = async (id: string) => {
    try {
      const st = await invoke<InitState>("uncache_catalog_theme_cmd", { id });
      setThemes(st.themes);
      setSelected(st.selected);
      refreshCatalog();
      showToast(`Removed cached copy of '${id}'`);
    } catch (e) {
      showToast(String(e));
    }
  };

  const handleImport = async () => {
    try {
      const st = await invoke<InitState>("import_tarball_cmd");
      setThemes(st.themes);
      setSelected(st.selected);
      setPage("studio");
      showToast(`Imported '${st.selected}'`);
    } catch (e) {
      if (String(e) !== "Cancelled") showToast(String(e));
    }
  };

  if (!init || !sim) {
    return (
      <div className="h-screen w-screen flex items-center justify-center bg-background text-xs text-muted-foreground">
        Loading unfr0zen Theme Studio…
      </div>
    );
  }

  return (
    <div className="h-screen w-screen flex flex-col bg-background text-foreground overflow-hidden">
      {/* Top Navbar */}
      <header className="h-11 shrink-0 border-b border-border bg-[#0c0c0e] px-3.5 flex items-center justify-between gap-3">
        <div className="flex items-center gap-3 min-w-0">
          {/* Single-click segmented page switcher */}
          <div className="inline-flex h-8 items-center rounded-lg bg-muted p-0.5 text-muted-foreground">
            {(
              [
                ["studio", "Studio"],
                [
                  "catalog",
                  catalog.length + remixes.length > 0 ? `Catalog (${catalog.length + remixes.length})` : "Catalog",
                ],
                ["device", "Device"],
              ] as const
            ).map(([id, label]) => {
              const active = page === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setPage(id)}
                  className={`inline-flex items-center justify-center gap-1.5 rounded-md px-3 h-7 text-xs font-medium transition-colors cursor-pointer ${
                    active
                      ? "bg-background text-foreground shadow-xs"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  <span>{label}</span>
                  {id === "device" && deviceConn === "connected" && (
                    <span className="size-1.5 rounded-full bg-emerald-400" />
                  )}
                  {id === "device" && deviceConn === "waiting" && (
                    <span className="size-1.5 rounded-full bg-primary animate-pulse" />
                  )}
                </button>
              );
            })}
          </div>

          {/* Chained Live AI Activity Pills */}
          {aiPills.length > 0 && (
            <div className="flex items-center gap-1.5 overflow-hidden">
              {aiPills.map((pill, idx) => {
                const isLatest = idx === aiPills.length - 1;
                return (
                  <Badge
                    key={pill.id}
                    variant="outline"
                    className={`text-[10.5px] py-0.5 px-2.5 gap-1.5 shrink-0 transition-opacity ${
                      isLatest
                        ? "bg-blue-950/90 text-blue-300 border-blue-800/80"
                        : "bg-blue-950/40 text-blue-300/70 border-blue-900/50"
                    }`}
                  >
                    {isLatest && <span className="size-1.5 rounded-full bg-primary animate-pulse" />}
                    {idx === 0 ? `AI · ${pill.text}` : pill.text}
                  </Badge>
                );
              })}
            </div>
          )}

          {toast && <span className="text-xs text-primary truncate">{toast}</span>}
        </div>

        <div className="flex items-center gap-2 shrink-0">
          {page === "device" ? (
            <Button size="sm" className="h-8 text-xs" onClick={() => setAddDeviceTrigger((n) => n + 1)}>
              <Plus className="size-3.5 mr-1" />
              Add Thermostat
            </Button>
          ) : (
            <Button size="sm" className="h-8 text-xs" onClick={() => openNewModal(null)}>
              <Plus className="size-3.5 mr-1" />
              New Theme
            </Button>
          )}
          {page === "studio" && (
            <>
              <Button
                size="sm"
                variant="outline"
                className="h-8 text-xs"
                onClick={() => invoke<InitState>("reload_theme").then(applyInitState)}
              >
                <RefreshCw className="size-3.5 mr-1" />
                Reload
              </Button>
              <Button
                size="sm"
                variant="outline"
                className="h-8 text-xs"
                onClick={() => invoke("open_theme_folder", { id: selected })}
              >
                <FolderOpen className="size-3.5 mr-1" />
                Folder
              </Button>
            </>
          )}
          {page === "catalog" && (
            <>
              <Button size="sm" variant="outline" className="h-8 text-xs" onClick={handleImport}>
                <Upload className="size-3.5 mr-1" />
                Import .tar.gz…
              </Button>
              <Button
                size="sm"
                variant="outline"
                className="h-8 text-xs"
                disabled={catalogLoading}
                onClick={refreshCatalog}
              >
                <RefreshCw className={`size-3.5 mr-1 ${catalogLoading ? "animate-spin" : ""}`} />
                Refresh
              </Button>
            </>
          )}
        </div>
      </header>

      {/* Active Page */}
      {page === "studio" && (
        <StudioPage
          workspace={init.workspace}
          themes={themes}
          selected={selected}
          sim={sim}
          conditions={init.conditions}
          error={renderError}
          reloadCount={reloadCount}
          sshHost={sshHost}
          sshPort={sshPort}
          sshPassword={sshPassword}
          onSshChange={(h, p, pw) => {
            setSshHost(h);
            setSshPort(p);
            setSshPassword(pw);
          }}
          onSelectTheme={(id) => invoke<InitState>("select_theme", { id }).then(applyInitState)}
          onSimChange={setSim}
          onOpenRemix={(baseId) => openNewModal(baseId)}
          onRequestDelete={setDeleteTarget}
          onOpenDeviceTab={() => setPage("device")}
          deviceSnapshot={deviceSnap}
          onInitState={(st) => {
            applyInitState(st);
            refreshRemixes();
          }}
          onToast={showToast}
        />
      )}

      {page === "catalog" && (
        <CatalogPage
          items={catalog}
          remixes={remixes}
          deviceSnapshot={deviceSnap}
          loading={catalogLoading}
          error={catalogError}
          selectedId={selected}
          downloadingId={downloadingId}
          onPreview={handleCatalogPreview}
          onRemix={handleCatalogRemix}
          onCopyPrompt={async (id) => {
            const prompt = await invoke<string>("build_ai_prompt", { id });
            await navigator.clipboard.writeText(prompt);
            showToast(`Copied AI prompt for '${id}'`);
          }}
          onDeploy={openCatalogDeployModal}
          onUpdateAll={openUpdateAllModal}
          onUncache={handleCatalogUncache}
          onDeleteRemix={(id) => {
            const found = themes.find((t) => t.id === id);
            if (found) setDeleteTarget(found);
          }}
        />
      )}

      {page === "device" && (
        <DevicePage
          host={sshHost}
          port={sshPort}
          password={sshPassword}
          onSshChange={(h, p, pw) => {
            setSshHost(h);
            setSshPort(p);
            setSshPassword(pw);
          }}
          connState={deviceConn}
          secsLeft={deviceSecs}
          statusMsg={deviceMsg}
          snapshot={deviceSnap}
          onSnapshot={setDeviceSnap}
          localThemes={themes}
          catalogItems={catalog}
          addTrigger={addDeviceTrigger}
          onToast={showToast}
        />
      )}

      {/* New / Remix Theme Dialog */}
      <Dialog open={newModalOpen} onOpenChange={setNewModalOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>{remixBase ? `Remix '${remixBase}'` : "New Theme"}</DialogTitle>
            <DialogDescription>
              {remixBase
                ? `Creates an editable Remix in your workspace based on '${remixBase}' and copies an AI handoff prompt.`
                : "Creates a clean blank theme in your workspace and copies an AI handoff prompt."}
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2 py-2">
            <Label htmlFor="theme-id" className="text-xs">
              Theme ID (lowercase letters, numbers, hyphens)
            </Label>
            <Input
              id="theme-id"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="my-dial"
              onKeyDown={(e) => {
                if (e.key === "Enter" && newName.trim()) handleCreate();
              }}
            />
            {newError && <p className="text-xs text-red-400">{newError}</p>}
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setNewModalOpen(false)}>
              Cancel
            </Button>
            <Button disabled={!newName.trim()} onClick={handleCreate}>
              Create & Copy AI Prompt
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Catalog Deploy to Thermostat Dialog */}
      <Dialog open={Boolean(deployTarget)} onOpenChange={(open) => !open && !deployRunning && setDeployTarget(null)}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {(() => {
                if (!deployTarget) return "Deploy";
                const st = getThemeUpdateStatus(
                  deployTarget.id,
                  deployTarget.local_hash,
                  deployTarget.version,
                  deviceSnap
                );
                return st.kind === "version" || st.kind === "modified"
                  ? `Update '${deployTarget.name}'`
                  : `Deploy '${deployTarget.name}'`;
              })()}
            </DialogTitle>
            <DialogDescription>
              Select a thermostat and verify it is awake before deploying over SSH.
            </DialogDescription>
          </DialogHeader>

          {deployDevices.length === 0 ? (
            <div className="py-3 space-y-3">
              <p className="text-xs text-muted-foreground">
                No thermostats saved yet. Add one on the Device tab first.
              </p>
              <Button
                size="sm"
                onClick={() => {
                  setDeployTarget(null);
                  setPage("device");
                  setAddDeviceTrigger((n) => n + 1);
                }}
              >
                <Plus className="size-3.5 mr-1.5" />
                Add Thermostat
              </Button>
            </div>
          ) : (
            <div className="space-y-3 py-2">
              <div className="space-y-1.5">
                <Label className="text-xs">Target Thermostat</Label>
                <Select
                  value={deployDeviceId}
                  onValueChange={(id) => {
                    setDeployDeviceId(id);
                    const dev = deployDevices.find((d) => d.id === id);
                    probeThermostat(dev);
                  }}
                >
                  <SelectTrigger className="h-9 text-xs">
                    <SelectValue placeholder="Select thermostat" />
                  </SelectTrigger>
                  <SelectContent>
                    {deployDevices.map((d) => (
                      <SelectItem key={d.id} value={d.id}>
                        {d.name} ({d.host})
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>

              <div className="flex items-center justify-between rounded-md border border-border bg-secondary/40 px-3 py-2 text-xs">
                <div className="flex items-center gap-2">
                  {deployProbe === "checking" && (
                    <>
                      <RefreshCw className="size-3.5 animate-spin text-primary" />
                      <span className="text-muted-foreground">Checking thermostat reachability…</span>
                    </>
                  )}
                  {deployProbe === "online" && (
                    <>
                      <span className="size-2 rounded-full bg-emerald-400" />
                      <span className="text-emerald-400 font-medium">Online — ready to deploy</span>
                    </>
                  )}
                  {deployProbe === "offline" && (
                    <>
                      <span className="size-2 rounded-full bg-amber-400" />
                      <span className="text-amber-400">Sleeping or unreachable — wake the dial</span>
                    </>
                  )}
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  className="h-6 px-2 text-[11px]"
                  disabled={deployProbe === "checking" || deployRunning}
                  onClick={() => probeThermostat(deployDevices.find((d) => d.id === deployDeviceId))}
                >
                  <Wifi className="size-3 mr-1" />
                  Recheck
                </Button>
              </div>

              <label className="flex items-center justify-between rounded-md border border-border bg-secondary/20 px-3 py-2 text-xs cursor-pointer">
                <span className="text-muted-foreground">Activate on thermostat after upload</span>
                <Switch checked={deployActivate} onCheckedChange={setDeployActivate} disabled={deployRunning} />
              </label>

              {deployErr && <p className="text-xs text-red-400">{deployErr}</p>}
            </div>
          )}

          <DialogFooter>
            <Button variant="outline" disabled={deployRunning} onClick={() => setDeployTarget(null)}>
              Cancel
            </Button>
            <Button
              disabled={deployDevices.length === 0 || deployProbe !== "online" || deployRunning}
              onClick={handleConfirmCatalogDeploy}
            >
              {(() => {
                const st = deployTarget
                  ? getThemeUpdateStatus(deployTarget.id, deployTarget.local_hash, deployTarget.version, deviceSnap)
                  : { kind: "none" as const };
                const isUpdate = st.kind === "version" || st.kind === "modified";
                return isUpdate ? (
                  <>
                    <ArrowUpCircle className="size-3.5 mr-1.5" />
                    {deployRunning
                      ? "Updating…"
                      : deployActivate
                      ? "Update & Activate"
                      : "Update"}
                  </>
                ) : (
                  <>
                    <Rocket className="size-3.5 mr-1.5" />
                    {deployRunning
                      ? "Deploying…"
                      : deployActivate
                      ? "Deploy & Activate"
                      : "Deploy"}
                  </>
                );
              })()}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Update All Themes Dialog */}
      <Dialog
        open={Boolean(updateAllItems)}
        onOpenChange={(open) => !open && !updateAllRunning && setUpdateAllItems(null)}
      >
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>Update All Themes ({updateAllItems?.length ?? 0})</DialogTitle>
            <DialogDescription>
              Updates each theme in place on your thermostat without changing your active dial.
            </DialogDescription>
          </DialogHeader>

          {deployDevices.length === 0 ? (
            <div className="py-3 space-y-3">
              <p className="text-xs text-muted-foreground">
                No thermostats saved yet. Add one on the Device tab first.
              </p>
            </div>
          ) : (
            <div className="space-y-3 py-1">
              <div className="flex items-center gap-2">
                <Select
                  value={deployDeviceId}
                  disabled={updateAllRunning}
                  onValueChange={(id) => {
                    setDeployDeviceId(id);
                    probeThermostat(deployDevices.find((d) => d.id === id));
                  }}
                >
                  <SelectTrigger className="h-8 text-xs flex-1">
                    <SelectValue placeholder="Select thermostat" />
                  </SelectTrigger>
                  <SelectContent>
                    {deployDevices.map((d) => (
                      <SelectItem key={d.id} value={d.id}>
                        {d.name} ({d.host})
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  size="sm"
                  variant="outline"
                  className="h-8 px-2.5 text-xs shrink-0"
                  disabled={deployProbe === "checking" || updateAllRunning}
                  onClick={() => probeThermostat(deployDevices.find((d) => d.id === deployDeviceId))}
                >
                  <Wifi className="size-3 mr-1" />
                  {deployProbe === "checking"
                    ? "Checking…"
                    : deployProbe === "online"
                    ? "Online"
                    : "Recheck"}
                </Button>
              </div>

              <div className="max-h-64 overflow-y-auto space-y-2 pr-1">
                {(updateAllItems ?? []).map((item) => {
                  const st = getThemeUpdateStatus(item.id, item.local_hash, item.version, deviceSnap);
                  const prog = updateAllProgress[item.id] ?? "pending";
                  const isRemix = item.origin === "Remix";
                  const notesUrl = item.source_url
                    ? item.source_url.replace("/tree/", "/commits/")
                    : "";
                  return (
                    <div
                      key={item.id}
                      className="flex items-center justify-between gap-3 rounded-md border border-border bg-secondary/30 px-3 py-2 text-xs"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <div className="size-8 rounded-full overflow-hidden border border-border bg-background shrink-0">
                          {item.preview && (
                            <img src={item.preview} alt={item.name} className="size-full object-cover" />
                          )}
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="font-medium truncate">{item.name}</span>
                            <span className="text-[11px] text-primary font-mono shrink-0">
                              {st.kind === "version"
                                ? `v${st.from} → v${st.to}`
                                : "Local changes"}
                            </span>
                          </div>
                          <div className="flex items-center gap-2 mt-0.5 text-[11px] text-muted-foreground">
                            {isRemix ? (
                              <button
                                type="button"
                                className="text-primary hover:underline inline-flex items-center gap-0.5 cursor-pointer"
                                onClick={() => invoke("open_theme_folder", { id: item.id })}
                              >
                                Local folder
                                <FolderOpen className="size-2.5 ml-0.5" />
                              </button>
                            ) : (
                              notesUrl && (
                                <button
                                  type="button"
                                  className="text-primary hover:underline inline-flex items-center gap-0.5 cursor-pointer"
                                  onClick={() => invoke("open_external_url", { url: notesUrl })}
                                >
                                  Update notes
                                  <ExternalLink className="size-2.5 ml-0.5" />
                                </button>
                              )
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="shrink-0 text-[11px]">
                        {prog === "updating" && <RefreshCw className="size-3.5 animate-spin text-primary" />}
                        {prog === "done" && <Check className="size-3.5 text-emerald-400" />}
                        {prog === "pending" && <span className="text-muted-foreground">Queued</span>}
                        {prog !== "pending" && prog !== "updating" && prog !== "done" && (
                          <span className="text-red-400">Failed</span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>

              {deployProbe === "offline" && (
                <p className="text-xs text-amber-400">Thermostat is sleeping or unreachable — wake the dial first.</p>
              )}
              {deployErr && <p className="text-xs text-red-400">{deployErr}</p>}
            </div>
          )}

          <DialogFooter>
            <Button variant="outline" disabled={updateAllRunning} onClick={() => setUpdateAllItems(null)}>
              Cancel
            </Button>
            <Button
              disabled={deployDevices.length === 0 || deployProbe !== "online" || updateAllRunning}
              onClick={handleConfirmUpdateAll}
            >
              <ArrowUpCircle className="size-3.5 mr-1.5" />
              {updateAllRunning ? "Updating…" : `Update All (${updateAllItems?.length ?? 0})`}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Delete Remix AlertDialog */}
      <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete remix &apos;{deleteTarget?.id}&apos;?</AlertDialogTitle>
            <AlertDialogDescription>
              This permanently deletes the theme folder from your workspace. This action cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
              onClick={handleDeleteConfirm}
            >
              Delete
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
