import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Copy, FileText, FolderOpen, Pause, Play, RotateCw, Search, Settings, Trash2, X } from "lucide-solid";
import type { DownloadItem } from "../../../protocol";
import {
  cancelDownload,
  clearFinishedDownloads,
  listDownloads,
  listenDownloadsUpdated,
  openDownloadFile,
  openDownloadsFolder,
  pauseDownload,
  removeDownload,
  resumeDownload,
  retryDownload,
  revealDownloadFile
} from "../lib/bridge";
import { ConfirmDialog } from "./ui/Controls";
import { ParMark } from "./ParMark";

interface DownloadsPageProps {
  downloadFolder: string;
  onOpenSettings: () => void;
  onCopyLink: (url: string) => void;
}

type CategoryFilter = "all" | "active" | "images" | "video" | "audio" | "documents" | "archives" | "apps" | "other";

function categoryOf(name: string): Exclude<CategoryFilter, "all" | "active"> {
  const lower = name.toLowerCase();
  if (/\.(png|jpe?g|gif|webp|svg|avif|bmp|ico)$/.test(lower)) return "images";
  if (/\.(mp4|mkv|webm|mov|avi)$/.test(lower)) return "video";
  if (/\.(mp3|wav|ogg|flac|m4a|opus)$/.test(lower)) return "audio";
  if (/\.(pdf|docx?|xlsx?|pptx?|txt|md|csv)$/.test(lower)) return "documents";
  if (/\.(zip|7z|rar|tar|gz|xz)$/.test(lower)) return "archives";
  if (/\.(exe|msi|bat|cmd|ps1|lnk|apk|dmg)$/.test(lower)) return "apps";
  return "other";
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function DownloadsPage(props: DownloadsPageProps) {
  const [items, setItems] = createSignal<DownloadItem[]>([]);
  const [query, setQuery] = createSignal("");
  const [category, setCategory] = createSignal<CategoryFilter>("all");
  const [confirmOpen, setConfirmOpen] = createSignal<DownloadItem | null>(null);

  onMount(() => {
    void listDownloads().then(setItems);
    let unlisten: (() => void) | undefined;
    void listenDownloadsUpdated(setItems).then((fn) => {
      unlisten = fn;
    });
    onCleanup(() => unlisten?.());
  });

  const filtered = createMemo(() => {
    const q = query().trim().toLowerCase();
    const cat = category();
    return items()
      .filter((item) => {
        if (cat === "active" && item.state !== "active" && item.state !== "paused") return false;
        if (cat !== "all" && cat !== "active" && categoryOf(item.fileName) !== cat) return false;
        if (!q) return true;
        return (
          item.fileName.toLowerCase().includes(q) ||
          item.site.toLowerCase().includes(q) ||
          item.url.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => b.startedMs - a.startedMs);
  });

  const handleOpenItem = async (item: DownloadItem) => {
    if (item.state !== "completed" || item.fileExists === false) return;
    try {
      await openDownloadFile(item.id, false);
    } catch (err) {
      if (String(err).includes("DANGEROUS_CONFIRM_REQUIRED")) {
        setConfirmOpen(item);
      }
    }
  };

  return (
    <div class="mx-auto flex h-full w-full max-w-[920px] flex-col gap-4 overflow-y-auto px-6 py-6">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 class="text-xl font-semibold text-par-text-1">Downloads</h1>
          <p class="text-xs text-par-text-3">{props.downloadFolder || "Default Windows Downloads folder"}</p>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="flex items-center gap-1.5 rounded-xl border border-[var(--par-border)] bg-white/5 px-3 py-1.5 text-xs text-par-text-1 hover:bg-white/10"
            onClick={() => void openDownloadsFolder()}
          >
            <FolderOpen size={14} /> Open folder
          </button>
          <button
            type="button"
            class="rounded-xl border border-[var(--par-border)] bg-white/5 px-3 py-1.5 text-xs text-par-text-2 hover:bg-white/10"
            onClick={() => void clearFinishedDownloads().then(setItems)}
          >
            Clear finished
          </button>
          <button
            type="button"
            class="rounded-xl border border-[var(--par-border)] bg-white/5 p-1.5 text-par-text-2 hover:bg-white/10"
            onClick={props.onOpenSettings}
            title="Download settings"
          >
            <Settings size={14} />
          </button>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <div class="flex flex-1 min-w-[200px] items-center gap-2 rounded-xl border border-[var(--par-border)] bg-[var(--par-surface-1)] px-3 py-1.5">
          <Search size={14} class="text-par-text-3" />
          <input
            class="flex-1 bg-transparent text-xs text-par-text-1 outline-none placeholder:text-par-text-3"
            placeholder="Search downloads..."
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            dir="auto"
          />
        </div>
        <div class="flex flex-wrap gap-1">
          <For each={["all", "active", "images", "video", "audio", "documents", "archives", "apps", "other"] as const}>
            {(cat) => (
              <button
                type="button"
                class={`rounded-full px-2.5 py-1 text-xs capitalize ${
                  category() === cat
                    ? "bg-[var(--par-accent)] font-medium text-[var(--par-on-accent)]"
                    : "bg-white/5 text-par-text-2 hover:bg-white/10"
                }`}
                onClick={() => setCategory(cat)}
              >
                {cat}
              </button>
            )}
          </For>
        </div>
      </div>

      <div class="flex-1 space-y-2">
        <Show
          when={filtered().length > 0}
          fallback={
            <div class="flex flex-col items-center justify-center gap-3 py-20 text-center">
              <ParMark size={40} />
              <p class="text-sm text-par-text-2">Nothing downloaded yet</p>
              <p class="text-xs text-par-text-3">Files you download in Par will appear here and in the toolbar menu.</p>
            </div>
          }
        >
          <For each={filtered()}>
            {(item) => (
              <div class="flex items-center justify-between gap-3 rounded-2xl border border-[var(--par-border)] bg-[var(--par-surface-1)]/80 px-4 py-3">
                <div class="flex min-w-0 flex-1 items-center gap-3">
                  <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-white/10 text-par-text-2">
                    <FileText size={16} />
                  </div>
                  <div class="min-w-0 flex-1">
                    <button
                      type="button"
                      class="block max-w-full truncate text-left text-xs font-medium text-par-text-1 hover:underline"
                      onClick={() => handleOpenItem(item)}
                      dir="auto"
                    >
                      {item.fileName}
                    </button>
                    <div class="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-par-text-3">
                      <span>
                        {item.state === "active" || item.state === "paused"
                          ? `${formatBytes(item.receivedBytes)}${item.totalBytes ? ` / ${formatBytes(item.totalBytes)}` : ""}`
                          : item.totalBytes
                            ? formatBytes(item.totalBytes)
                            : formatBytes(item.receivedBytes)}
                      </span>
                      <span>·</span>
                      <span class="truncate max-w-[240px]">{item.site || item.url}</span>
                      <span>·</span>
                      <span class="capitalize">{item.state}</span>
                      <Show when={item.error}>
                        <span class="text-[var(--par-bad)]">· {item.error}</span>
                      </Show>
                    </div>
                    <Show when={(item.state === "active" || item.state === "paused") && item.totalBytes && item.totalBytes > 0}>
                      <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                        <div
                          class="h-full rounded-full bg-[var(--par-accent)] transition-all"
                          style={{
                            width: `${Math.min(100, Math.round((item.receivedBytes / (item.totalBytes || 1)) * 100))}%`
                          }}
                        />
                      </div>
                    </Show>
                  </div>
                </div>
                <div class="flex items-center gap-1 shrink-0">
                  <Show when={item.state === "active"}>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                      title="Pause"
                      onClick={() => void pauseDownload(item.id)}
                    >
                      <Pause size={14} />
                    </button>
                  </Show>
                  <Show when={item.state === "paused"}>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                      title="Resume"
                      onClick={() => void resumeDownload(item.id)}
                    >
                      <Play size={14} />
                    </button>
                  </Show>
                  <Show when={item.state === "active" || item.state === "paused"}>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-par-text-3 hover:bg-rose-500/20 hover:text-[var(--par-bad)]"
                      title="Cancel"
                      onClick={() => void cancelDownload(item.id)}
                    >
                      <X size={14} />
                    </button>
                  </Show>
                  <Show when={item.state === "completed" && item.fileExists !== false}>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                      title="Show in folder"
                      onClick={() => void revealDownloadFile(item.id)}
                    >
                      <FolderOpen size={14} />
                    </button>
                  </Show>
                  <Show when={item.state === "failed" || item.state === "interrupted" || item.state === "cancelled"}>
                    <button
                      type="button"
                      class="rounded-lg p-1.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                      title="Retry"
                      onClick={() => void retryDownload(item.id)}
                    >
                      <RotateCw size={14} />
                    </button>
                  </Show>
                  <button
                    type="button"
                    class="rounded-lg p-1.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                    title="Copy link"
                    onClick={() => props.onCopyLink(item.url)}
                  >
                    <Copy size={14} />
                  </button>
                  <button
                    type="button"
                    class="rounded-lg p-1.5 text-par-text-3 hover:bg-rose-500/20 hover:text-[var(--par-bad)]"
                    title="Remove from list"
                    onClick={() => void removeDownload(item.id).then(setItems)}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </div>
            )}
          </For>
        </Show>
      </div>

      <ConfirmDialog
        open={Boolean(confirmOpen())}
        title="Open app or script?"
        description={`"${confirmOpen()?.fileName ?? ""}" is an executable or script file. Only open files from sources you trust.`}
        confirmLabel="Open anyway"
        onCancel={() => setConfirmOpen(null)}
        onConfirm={() => {
          const target = confirmOpen();
          setConfirmOpen(null);
          if (target) void openDownloadFile(target.id, true);
        }}
      />
    </div>
  );
}
