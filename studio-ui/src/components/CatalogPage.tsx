import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink, Eye, Rocket, Search, Sparkles, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CatalogItem, originBadgeClass } from "@/types";

interface Props {
  items: CatalogItem[];
  loading: boolean;
  error: string | null;
  selectedId: string;
  downloadingId: string | null;
  onPreview: (item: CatalogItem) => void;
  onRemix: (item: CatalogItem) => void;
  onDeploy: (item: CatalogItem) => void;
  onUncache: (id: string) => void;
}

export function CatalogPage({
  items,
  loading,
  error,
  selectedId,
  downloadingId,
  onPreview,
  onRemix,
  onDeploy,
  onUncache,
}: Props) {
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState("all");

  const officialCount = items.filter((t) => t.origin === "Official").length;
  const communityCount = items.filter((t) => t.origin === "Community").length;
  const readyCount = items.filter((t) => t.is_available).length;

  const q = search.trim().toLowerCase();
  const filtered = items.filter((item) => {
    if (filter === "official" && item.origin !== "Official") return false;
    if (filter === "community" && item.origin !== "Community") return false;
    if (filter === "ready" && !item.is_available) return false;
    if (!q) return true;
    return `${item.id} ${item.name} ${item.author_name} ${item.description}`.toLowerCase().includes(q);
  });

  return (
    <div className="flex-1 flex flex-col min-h-0 p-6 pb-0 max-w-6xl w-full mx-auto">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h1 className="text-xl font-semibold tracking-tight">Theme Catalog</h1>
          <p className="text-xs text-muted-foreground mt-0.5">
            Preview official & community themes cleanly from cache, deploy over SSH, or Remix into your workspace.
          </p>
        </div>
        <div className="relative w-64">
          <Search className="size-3.5 absolute left-2.5 top-2.5 text-muted-foreground" />
          <Input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search themes, authors…"
            className="h-8 pl-8 text-xs bg-card"
          />
        </div>
      </div>

      <div className="mt-4 flex items-center justify-between gap-4">
        <Tabs value={filter} onValueChange={setFilter}>
          <TabsList className="h-8">
            <TabsTrigger value="all" className="text-xs h-7">
              All ({items.length})
            </TabsTrigger>
            <TabsTrigger value="official" className="text-xs h-7">
              Official ({officialCount})
            </TabsTrigger>
            <TabsTrigger value="community" className="text-xs h-7">
              Community ({communityCount})
            </TabsTrigger>
            <TabsTrigger value="ready" className="text-xs h-7">
              Ready ({readyCount})
            </TabsTrigger>
          </TabsList>
        </Tabs>

        {loading && <span className="text-xs text-muted-foreground">Syncing catalog…</span>}
        {downloadingId && <span className="text-xs text-primary">Downloading &apos;{downloadingId}&apos;…</span>}
      </div>

      {error && (
        <Card className="mt-3 border-destructive/60 bg-destructive/10">
          <CardContent className="p-3 text-xs text-red-400">{error}</CardContent>
        </Card>
      )}

      <ScrollArea className="flex-1 min-h-0 mt-3 pb-4 pr-2">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 pb-6">
          {filtered.map((item) => {
            const isActive = selectedId === item.id;
            const isBusy = downloadingId !== null;
            const isThis = downloadingId === item.id;
            return (
              <Card
                key={item.id}
                className={`py-3.5 gap-0 transition-colors ${
                  isActive ? "border-primary/80" : "hover:border-zinc-700"
                }`}
              >
                <CardContent className="flex gap-3.5 h-full">
                  <div className="shrink-0 flex items-center">
                    <div className="size-16 rounded-full overflow-hidden border border-border bg-background">
                      <img
                        src={item.preview}
                        alt={item.name}
                        className="size-full object-cover"
                        loading="lazy"
                      />
                    </div>
                  </div>
                  <div className="flex-1 flex flex-col justify-between min-w-0">
                    <div>
                      <div className="flex items-center flex-wrap gap-1.5">
                        <span className="text-sm font-semibold leading-tight">{item.name}</span>
                        <span className="text-[11px] text-muted-foreground">v{item.version}</span>
                        <Badge variant="outline" className={`text-[10px] px-1.5 py-0 ${originBadgeClass(item.origin)}`}>
                          {item.origin}
                        </Badge>
                        {item.is_available && (
                          <span className="text-[11px] text-emerald-400 font-medium">● Ready</span>
                        )}
                      </div>
                      <div className="text-[11px] text-muted-foreground mt-0.5 flex items-center gap-1 flex-wrap">
                        <span>by</span>
                        {item.author_url ? (
                          <button
                            type="button"
                            className="text-primary hover:underline cursor-pointer"
                            onClick={() => invoke("open_external_url", { url: item.author_url })}
                          >
                            {item.author_name}
                          </button>
                        ) : (
                          <span>{item.author_name}</span>
                        )}
                        <span>· {item.license}</span>
                      </div>
                      <p className="text-xs text-muted-foreground mt-1 line-clamp-2">{item.description}</p>
                    </div>

                    <div className="mt-2.5 flex items-center flex-wrap gap-1.5">
                      <Button
                        size="sm"
                        className="h-7 px-2.5 text-xs"
                        disabled={isBusy}
                        onClick={() => onPreview(item)}
                      >
                        <Eye className="size-3 mr-1" />
                        {isThis ? "Fetching…" : isActive ? "View in Studio" : "Preview"}
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        className="h-7 px-2.5 text-xs"
                        disabled={isBusy}
                        onClick={() => onRemix(item)}
                      >
                        <Sparkles className="size-3 mr-1" />
                        Remix…
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        className="h-7 px-2.5 text-xs"
                        disabled={isBusy}
                        onClick={() => onDeploy(item)}
                      >
                        <Rocket className="size-3 mr-1" />
                        Deploy
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        className="h-7 px-2 text-xs text-muted-foreground"
                        onClick={() => invoke("open_external_url", { url: item.source_url })}
                      >
                        Source
                        <ExternalLink className="size-3 ml-1" />
                      </Button>
                      {item.is_available && (
                        <Button
                          size="sm"
                          variant="ghost"
                          className="h-7 px-2 text-xs text-muted-foreground hover:text-red-400 ml-auto"
                          title="Unload / remove local copy"
                          disabled={isBusy}
                          onClick={() => onUncache(item.id)}
                        >
                          <Trash2 className="size-3" />
                        </Button>
                      )}
                    </div>
                  </div>
                </CardContent>
              </Card>
            );
          })}
        </div>
      </ScrollArea>
    </div>
  );
}
