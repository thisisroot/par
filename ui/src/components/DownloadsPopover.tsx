import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import {
  Archive,
  Download,
  File,
  FileCode,
  FileImage,
  FileMusic,
  FileText,
  FileVideo,
  FolderOpen,
  Pause,
  Play,
  RotateCw,
  X
} from "lucide-solid";
import type { DownloadItem } from "../../../protocol";
import {
  cancelDownload,
  listDownloads,
  listenDownloadsUpdated,
  openDownloadFile,
  openDownloadsFolder,
  pauseDownload,
  resumeDownload,
  retryDownload,
  revealDownloadFile
} from "../lib/bridge";
import { ParMark } from "./ParMark";

export interface DownloadButtonStatus {
  activeCount: number;
  progress: number | null; // 0..1 when known, null when unknown size
  unreadDone: boolean;
  unreadFailed: boolean;
}

export function computeDownloadButtonStatus(
  items: DownloadItem[],
  unreadDone: boolean,
  unreadFailed: boolean
): DownloadButtonStatus {
  const active = items.filter((i) => i.state === "active");
  if (active.length === 0) {
    return { activeCount: 0, progress: null, unreadDone, unreadFailed };
  }
  let knownTotal = 0;
  let knownReceived = 0;
  let anyUnknown = false;
  for (const a of active) {
    if (a.totalBytes && a.totalBytes > 0) {
      knownTotal += a.totalBytes;
      knownReceived += Math.min(a.receivedBytes, a.totalBytes);
    } else {
      anyUnknown = true;
    }
  }
  const progress = !anyUnknown && knownTotal > 0 ? Math.min(1, knownReceived / knownTotal) : null;
  return { activeCount: active.length, progress, unreadDone, unreadFailed };
}

export function DownloadButtonIcon(props: { status: DownloadButtonStatus; size?: number }) {
  const iconSize = () => props.size ?? 16;
  const r = 11;
  const circ = 2 * Math.PI * r;
  const dashOffset = () => {
    const p = props.status.progress;
    if (p === null) return circ * 0.72;
    return circ * (1 - Math.max(0.06, p));
  };
  return (
    <span class="relative inline-flex items-center justify-center w-6 h-6">
      <Show when={props.status.activeCount > 0}>
        <svg
          class={`absolute inset-0 w-6 h-6 -rotate-90 ${props.status.progress === null ? "animate-spin" : ""}`}
          style={props.status.progress === null ? { "animation-duration": "2.4s" } : undefined}
          viewBox="0 0 26 26"
          aria-hidden="true"
        >
          <circle
            cx="13"
            cy="13"
            r={r}
            fill="none"
            stroke="var(--par-border)"
            stroke-width="2"
          />
          <circle
            cx="13"
            cy="13"
            r={r}
            fill="none"
            stroke="var(--par-ice)"
            stroke-width="2"
            stroke-linecap="round"
            stroke-dasharray={`${circ}`}
            stroke-dashoffset={`${dashOffset()}`}
          />
        </svg>
      </Show>
      <Download size={iconSize()} stroke-width={1.7} />
      <Show when={props.status.activeCount === 0 && (props.status.unreadFailed || props.status.unreadDone)}>
        <span
          class="absolute right-0.5 top-0.5 h-2 w-2 rounded-full"
          style={{
            background: props.status.unreadFailed ? "var(--par-bad)" : "var(--par-ice)",
            "box-shadow": "0 0 0 1.5px var(--par-ink-1)"
          }}
          aria-hidden="true"
        />
      </Show>
    </span>
  );
}

function fmtSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function fmtAgo(ms: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return "just now";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins} min ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs} h ago`;
  const days = Math.floor(hrs / 24);
  return `${days} d ago`;
}

/** Shortens a long filename in the middle while keeping the extension visible. */
function shortenMiddle(name: string, maxLen = 30): string {
  if (name.length <= maxLen) return name;
  const dot = name.lastIndexOf(".");
  const ext = dot > 0 && name.length - dot <= 8 ? name.slice(dot) : "";
  const stem = ext ? name.slice(0, dot) : name;
  const keep = Math.max(6, maxLen - ext.length - 1);
  const head = Math.ceil(keep * 0.65);
  const tail = Math.max(2, keep - head);
  return `${stem.slice(0, head)}…${stem.slice(-tail)}${ext}`;
}

function FileTypeIcon(props: { name: string }) {
  const lower = () => props.name.toLowerCase();
  if (/\.(png|jpe?g|gif|webp|svg|avif|bmp|ico)$/.test(lower())) return <FileImage size={16} />;
  if (/\.(mp4|mkv|webm|mov|avi)$/.test(lower())) return <FileVideo size={16} />;
  if (/\.(mp3|wav|ogg|flac|m4a|opus)$/.test(lower())) return <FileMusic size={16} />;
  if (/\.(zip|7z|rar|tar|gz|xz)$/.test(lower())) return <Archive size={16} />;
  if (/\.(exe|msi|bat|cmd|ps1|js|ts|py|sh|jar)$/.test(lower())) return <FileCode size={16} />;
  if (/\.(pdf|docx?|xlsx?|pptx?|txt|md|csv)$/.test(lower())) return <FileText size={16} />;
  return <File size={16} />;
}

interface DownloadsMenuProps {
  onClose: (reason: string) => void;
  onSeeAll: () => void;
}

export function DownloadsMenu(props: DownloadsMenuProps) {
  const [items, setItems] = createSignal<DownloadItem[]>([]);
  const [confirmItem, setConfirmItem] = createSignal<DownloadItem | null>(null);
  const [actionError, setActionError] = createSignal<string | null>(null);
  const [focusIdx, setFocusIdx] = createSignal(0);
  let listRef: HTMLDivElement | undefined;

  onMount(() => {
    void listDownloads().then(setItems);
    let unlisten: (() => void) | undefined;
    void listenDownloadsUpdated(setItems).then((fn) => {
      unlisten = fn;
    });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (confirmItem()) {
          setConfirmItem(null);
          return;
        }
        props.onClose("escape");
        return;
      }
      const list = visibleItems();
      if (list.length === 0) return;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        const next = Math.min(list.length - 1, focusIdx() + 1);
        setFocusIdx(next);
        listRef?.querySelectorAll<HTMLElement>("[data-dl-row]")[next]?.focus();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        const next = Math.max(0, focusIdx() - 1);
        setFocusIdx(next);
        listRef?.querySelectorAll<HTMLElement>("[data-dl-row]")[next]?.focus();
      } else if (e.key === "Home") {
        e.preventDefault();
        setFocusIdx(0);
        listRef?.querySelectorAll<HTMLElement>("[data-dl-row]")[0]?.focus();
      } else if (e.key === "End") {
        e.preventDefault();
        const last = list.length - 1;
        setFocusIdx(last);
        listRef?.querySelectorAll<HTMLElement>("[data-dl-row]")[last]?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      unlisten?.();
      window.removeEventListener("keydown", onKey);
    });
  });

  // Active/paused first, then newest; up to 6 rows, active ones never hidden
  const visibleItems = createMemo(() => {
    const all = items();
    const active = all
      .filter((i) => i.state === "active" || i.state === "paused")
      .sort((a, b) => b.startedMs - a.startedMs);
    const rest = all
      .filter((i) => i.state !== "active" && i.state !== "paused")
      .sort((a, b) => b.startedMs - a.startedMs);
    const remainingSlots = Math.max(0, 6 - active.length);
    return [...active, ...rest.slice(0, remainingSlots)];
  });

  const handleOpen = async (item: DownloadItem) => {
    if (item.state !== "completed" || item.fileExists === false) return;
    setActionError(null);
    try {
      await openDownloadFile(item.id, false);
      props.onClose("select");
    } catch (err) {
      const msg = String(err);
      if (msg.includes("DANGEROUS_CONFIRM_REQUIRED")) {
        setConfirmItem(item);
      } else {
        setActionError(msg);
      }
    }
  };

  const confirmOpenNow = async () => {
    const target = confirmItem();
    setConfirmItem(null);
    if (!target) return;
    try {
      await openDownloadFile(target.id, true);
      props.onClose("select");
    } catch (err) {
      setActionError(String(err));
    }
  };

  const statusLine = (item: DownloadItem): string => {
    if (item.state === "active") {
      return item.totalBytes
        ? `${fmtSize(item.receivedBytes)} of ${fmtSize(item.totalBytes)}`
        : `${fmtSize(item.receivedBytes)} downloaded`;
    }
    if (item.state === "paused") {
      return item.totalBytes
        ? `Paused · ${fmtSize(item.receivedBytes)} of ${fmtSize(item.totalBytes)}`
        : `Paused · ${fmtSize(item.receivedBytes)}`;
    }
    if (item.state === "completed") {
      if (item.fileExists === false) return "Moved or deleted";
      const sizeStr = fmtSize(item.totalBytes ?? item.receivedBytes);
      const when = item.finishedMs ? fmtAgo(item.finishedMs) : fmtAgo(item.startedMs);
      return `${sizeStr}, ${when}`;
    }
    if (item.state === "cancelled") return "Cancelled";
    return item.error || "Failed: download interrupted";
  };

  return (
    <div
      class="flex h-full w-full flex-col overflow-hidden text-par-text-1"
      role="dialog"
      aria-label="Downloads"
    >
      {/* Header */}
      <div class="flex items-center justify-between border-b border-[var(--par-border)] px-3.5 py-2.5">
        <span class="text-[13px] font-semibold text-par-text-1">Downloads</span>
        <button
          type="button"
          class="rounded-lg p-1.5 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
          title="Open downloads folder"
          aria-label="Open downloads folder"
          onClick={() => void openDownloadsFolder()}
        >
          <FolderOpen size={15} />
        </button>
      </div>

      {/* Inline executable confirmation bar */}
      <Show when={confirmItem()}>
        {(target) => (
          <div class="border-b border-[var(--par-border)] bg-amber-500/15 px-3.5 py-2.5 text-xs space-y-2">
            <div class="font-medium text-par-text-1">Open app or script?</div>
            <div class="text-par-text-2 leading-snug" dir="auto">
              "{shortenMiddle(target().fileName, 36)}" can run on your PC. Only open files you trust.
            </div>
            <div class="flex items-center gap-2">
              <button
                type="button"
                class="rounded-lg bg-[var(--par-accent)] px-2.5 py-1 text-xs font-medium text-[var(--par-on-accent)]"
                onClick={() => void confirmOpenNow()}
              >
                Open anyway
              </button>
              <button
                type="button"
                class="rounded-lg border border-[var(--par-border)] px-2.5 py-1 text-xs text-par-text-2 hover:bg-white/10"
                onClick={() => setConfirmItem(null)}
              >
                Cancel
              </button>
            </div>
          </div>
        )}
      </Show>

      <Show when={actionError()}>
        {(err) => (
          <div class="border-b border-[var(--par-border)] bg-rose-500/15 px-3.5 py-1.5 text-xs text-[var(--par-bad)]">
            {err()}
          </div>
        )}
      </Show>

      {/* Rows */}
      <div ref={listRef} class="par-scroll flex-1 overflow-y-auto px-2 py-1.5">
        <Show
          when={visibleItems().length > 0}
          fallback={
            <div class="flex flex-col items-center justify-center gap-2.5 py-12 text-center">
              <ParMark size={28} />
              <div class="text-xs text-par-text-3">Nothing downloaded yet</div>
            </div>
          }
        >
          <For each={visibleItems()}>
            {(item, idx) => {
              const missing = () => item.state === "completed" && item.fileExists === false;
              const isFailed = () => item.state === "failed" || item.state === "interrupted" || item.state === "cancelled";
              const isActiveOrPaused = () => item.state === "active" || item.state === "paused";
              const pct = () =>
                item.totalBytes && item.totalBytes > 0
                  ? Math.min(100, Math.round((item.receivedBytes / item.totalBytes) * 100))
                  : null;
              return (
                <div
                  data-dl-row
                  tabIndex={0}
                  class={`group flex h-[56px] items-center gap-2.5 rounded-xl px-2 transition hover:bg-white/[0.06] focus-visible:bg-white/[0.08] ${
                    missing() ? "opacity-55" : ""
                  }`}
                  onFocus={() => setFocusIdx(idx())}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && item.state === "completed" && !missing()) {
                      e.preventDefault();
                      void handleOpen(item);
                    }
                  }}
                >
                  <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[var(--par-glass-2)] text-par-text-2">
                    <FileTypeIcon name={item.fileName} />
                  </div>
                  <div class="min-w-0 flex-1">
                    <button
                      type="button"
                      class="block max-w-full truncate text-left text-xs font-medium text-par-text-1 hover:underline disabled:no-underline"
                      disabled={item.state !== "completed" || missing()}
                      title={item.fileName}
                      onClick={() => void handleOpen(item)}
                      dir="auto"
                    >
                      {shortenMiddle(item.fileName, 28)}
                    </button>
                    <Show when={isActiveOrPaused()}>
                      <div class="my-1 h-1 w-full overflow-hidden rounded-full bg-white/10">
                        <div
                          class="h-full rounded-full bg-[var(--par-accent)] transition-all"
                          style={{ width: pct() !== null ? `${pct()}%` : "38%" }}
                        />
                      </div>
                    </Show>
                    <div
                      class={`truncate text-xs leading-tight ${
                        isFailed() ? "text-[var(--par-bad)]" : "text-par-text-3"
                      }`}
                    >
                      {statusLine(item)}
                    </div>
                  </div>
                  <div class="flex items-center gap-0.5 shrink-0 opacity-80 group-hover:opacity-100">
                    <Show when={item.state === "active"}>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                        title="Pause"
                        aria-label="Pause"
                        onClick={() => void pauseDownload(item.id)}
                      >
                        <Pause size={13} />
                      </button>
                    </Show>
                    <Show when={item.state === "paused"}>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                        title="Resume"
                        aria-label="Resume"
                        onClick={() => void resumeDownload(item.id)}
                      >
                        <Play size={13} />
                      </button>
                    </Show>
                    <Show when={isActiveOrPaused()}>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-par-text-2 hover:bg-rose-500/20 hover:text-[var(--par-bad)]"
                        title="Cancel"
                        aria-label="Cancel"
                        onClick={() => void cancelDownload(item.id)}
                      >
                        <X size={13} />
                      </button>
                    </Show>
                    <Show when={item.state === "completed" && !missing()}>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                        title="Show in folder"
                        aria-label="Show in folder"
                        onClick={() => void revealDownloadFile(item.id)}
                      >
                        <FolderOpen size={13} />
                      </button>
                    </Show>
                    <Show when={isFailed()}>
                      <button
                        type="button"
                        class="rounded-md p-1.5 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                        title="Retry"
                        aria-label="Retry"
                        onClick={() => void retryDownload(item.id)}
                      >
                        <RotateCw size={13} />
                      </button>
                    </Show>
                  </div>
                </div>
              );
            }}
          </For>
        </Show>
      </div>

      {/* Footer */}
      <button
        type="button"
        class="flex h-10 w-full shrink-0 items-center justify-center border-t border-[var(--par-border)] text-xs font-medium text-par-text-1 hover:bg-white/[0.06]"
        onClick={() => props.onSeeAll()}
      >
        See all downloads
      </button>
    </div>
  );
}
