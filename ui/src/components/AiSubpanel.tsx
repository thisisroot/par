import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { ArrowUp, AtSign, Check, ChevronDown, Copy, Eye, FileText, Paperclip, Square, Star, Trash2, X } from "lucide-solid";
import type { AiModelEntry, AiProviderKind, AiProviderStatus, TabInfo } from "../../../protocol";
import { listAiModels, type FileContextInput, type TabContextInput } from "../lib/bridge";
import { createModelPickerController, formatModelDisplay } from "../lib/modelPicker";
import { providerState } from "../lib/providers";
import { MarkdownView } from "./MarkdownView";
import { ParMark } from "./ParMark";
import { ProviderGlyph } from "./ProviderGlyph";
import { SiteTile } from "./SiteTile";

export interface ChatMessage {
  id: number;
  role: "user" | "assistant" | "error";
  provider?: AiProviderKind;
  text: string;
}

export interface ActStepItem {
  label: string;
  status: "running" | "done" | "error";
}

export interface ActTaskUiState {
  taskId: string;
  tabId: string;
  status: "running" | "paused" | "your_turn" | "ask_approval" | "ask_choice" | "done" | "stopped" | "error";
  steps: ActStepItem[];
  pausedReason?: string;
  pausedMessage?: string;
  yourTurnMessage?: string;
  yourTurnQuestionId?: string;
  approval?: { questionId?: string; verb: string; reason: string; siteUrl: string; values?: string[] };
  choice?: { questionId?: string; question: string; options: string[] };
  endSummary?: string;
}

function displayHost(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    return u.hostname || rawUrl;
  } catch {
    return rawUrl;
  }
}

interface AiSubpanelProps {
  phase: "open" | "closing";
  workspaceId: string;
  providers: AiProviderStatus[];
  selectedProvider: AiProviderKind;
  activeReqProvider?: AiProviderKind;
  defaultProviderVersion?: number;
  activeTab: TabInfo | undefined;
  tabs: TabInfo[];
  messages: ChatMessage[];
  busySince: number | null;
  streamingMsgId: number | null;
  seconds: number;
  quickPrompts: string[];
  defaultAttachPage: "always" | "ask" | "never";
  tellOpenTabs: boolean;
  letParAct: boolean;
  actConsented: boolean;
  actTask: ActTaskUiState | null;
  onConsentActWorkspace: () => Promise<void>;
  onActApproval: (taskId: string, approved: boolean, questionId?: string) => Promise<void>;
  onActYourTurn: (taskId: string, action: "continue" | "stop", questionId?: string) => Promise<void>;
  onActChoice: (taskId: string, choice: string, questionId?: string) => Promise<void>;
  onActPause: (taskId: string) => Promise<void>;
  onActResume: (taskId: string) => Promise<void>;
  onActStop: (taskId: string) => Promise<void>;
  onToggleTellOpenTabs: (next: boolean) => void;
  onOpenLink: (url: string) => void;
  onSend: (
    prompt: string,
    tabs: TabContextInput[],
    files: FileContextInput[],
    tellTabs: boolean,
    model?: string,
    effort?: string,
    provider?: AiProviderKind
  ) => Promise<void>;
  onStop: () => Promise<void>;
  onClearMessages: () => void;
  onSelectProvider: (id: AiProviderKind) => void;
  onClose: () => void;
  prefillText?: { seq: number; text: string } | null;
  onHeaderContextMenu?: (e: MouseEvent) => void;
  onMessageContextMenu?: (
    e: MouseEvent,
    msg: ChatMessage,
    extra: { codeText?: string; linkHref?: string; onEdit: () => void; onRetry: () => void }
  ) => void;
}

const MAX_FILE_READ_BYTES = 65_536;
const MAX_FILE_CHARS = 16_000;
const BLOCKED_EXTENSIONS = new Set([
  "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff", "avif",
  "mp3", "mp4", "wav", "ogg", "webm", "mov", "avi", "mkv", "flac",
  "zip", "7z", "rar", "tar", "gz", "bz2", "xz",
  "exe", "dll", "msi", "bin", "so", "dylib",
  "doc", "docx", "xls", "xlsx", "ppt", "pptx", "woff", "woff2", "ttf", "otf"
]);

function isUnsupportedFile(file: File): boolean {
  const ext = file.name.includes(".") ? file.name.split(".").pop()?.toLowerCase() ?? "" : "";
  if (BLOCKED_EXTENSIONS.has(ext)) return true;
  if (file.type) {
    if (
      file.type.startsWith("image/") ||
      file.type.startsWith("audio/") ||
      file.type.startsWith("video/") ||
      file.type === "application/pdf" ||
      file.type === "application/zip" ||
      file.type === "application/octet-stream"
    ) {
      return true;
    }
  }
  return false;
}

export function AiSubpanel(props: AiSubpanelProps) {
  const [input, setInput] = createSignal("");
  const [attachTab, setAttachTab] = createSignal(props.defaultAttachPage !== "never");
  const [extraTabIds, setExtraTabIds] = createSignal<string[]>([]);
  const [files, setFiles] = createSignal<FileContextInput[]>([]);
  const [fileNotice, setFileNotice] = createSignal<string | null>(null);
  const [dragging, setDragging] = createSignal(false);
  const [pickingTabs, setPickingTabs] = createSignal(false);
  const [showingCtx, setShowingCtx] = createSignal(false);
  const [copiedId, setCopiedId] = createSignal<number | null>(null);
  const [picking, setPicking] = createSignal(false);
  const [models, setModels] = createSignal<AiModelEntry[]>([]);
  const [modelSearch, setModelSearch] = createSignal("");
  const [selectedModel, setSelectedModel] = createSignal<AiModelEntry | null>(null);
  const [selectedEffort, setSelectedEffort] = createSignal<string>("");
  const [favorites, setFavorites] = createSignal<string[]>(
    (() => {
      try {
        return JSON.parse(localStorage.getItem("par.favoriteModels") || "[]");
      } catch {
        return [];
      }
    })()
  );

  const pickerCtrl = createModelPickerController(typeof localStorage !== "undefined" ? localStorage : undefined);
  const derivedProvider = createMemo<AiProviderKind>(
    () => selectedModel()?.provider ?? props.selectedProvider
  );

  onMount(() => {
    void listAiModels(false).then((list) => {
      setModels(list);
      const res = pickerCtrl.initOrRestoreWorkspace(list, props.workspaceId, props.selectedProvider);
      setSelectedModel(res.model);
      setSelectedEffort(res.effort);
    });
  });

  // Restore workspace's remembered model when switching workspaces (never mutates global Settings)
  createEffect(() => {
    const wsId = props.workspaceId;
    const list = models();
    if (list.length === 0) return;
    const res = pickerCtrl.initOrRestoreWorkspace(list, wsId, props.selectedProvider);
    setSelectedModel(res.model);
    setSelectedEffort(res.effort);
  });

  // React ONLY to genuine external provider changes (e.g., from Settings)
  let lastSeenVer = props.defaultProviderVersion ?? 0;
  createEffect(() => {
    const prov = props.selectedProvider;
    const ver = props.defaultProviderVersion ?? 0;
    const list = models();
    if (list.length === 0) return;
    const force = ver !== lastSeenVer;
    lastSeenVer = ver;
    const res = pickerCtrl.onExternalProviderPropChange(prov, list, props.workspaceId, force);
    if (res.changed) {
      setSelectedModel(res.model);
      setSelectedEffort(res.effort);
    }
  });

  const toggleFav = (id: string) => {
    const next = favorites().includes(id)
      ? favorites().filter((x) => x !== id)
      : [id, ...favorites()];
    setFavorites(next);
    try {
      localStorage.setItem("par.favoriteModels", JSON.stringify(next));
    } catch {}
  };

  const effortLabel = (lvl: string) =>
    lvl === "xhigh" ? "Extra" : lvl.charAt(0).toUpperCase() + lvl.slice(1);

  const filteredModels = createMemo(() => {
    const q = modelSearch().trim().toLowerCase();
    return models().filter((m) => {
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) ||
        m.maker.toLowerCase().includes(q) ||
        m.slug.toLowerCase().includes(q)
      );
    });
  });

  const groupedModels = createMemo(() => {
    const favSet = new Set(favorites());
    const all = filteredModels();
    const favList = all.filter((m) => favSet.has(m.id));
    const map = new Map<string, AiModelEntry[]>();
    if (favList.length > 0) {
      map.set("Favorites", favList);
    }
    for (const m of all) {
      if (favSet.has(m.id)) continue;
      const list = map.get(m.maker) ?? [];
      list.push(m);
      map.set(m.maker, list);
    }
    return Array.from(map.entries());
  });

  let chatRef!: HTMLDivElement;
  let inputRef!: HTMLTextAreaElement;
  let pickerRef!: HTMLButtonElement;
  let fileInputRef!: HTMLInputElement;
  let popRef: HTMLDivElement | undefined;
  let tabPopRef: HTMLDivElement | undefined;

  const nameOf = (id?: AiProviderKind) => props.providers.find((p) => p.id === id)?.name ?? "Par AI";

  const activeWebTab = createMemo(() =>
    props.activeTab && props.activeTab.kind === "web" ? props.activeTab : undefined
  );

  const otherTabs = createMemo(() =>
    props.tabs.filter((t) => t.kind === "web" && t.id !== props.activeTab?.id)
  );

  const attachedExtraTabs = createMemo(() =>
    props.tabs.filter((t) => extraTabIds().includes(t.id) && t.id !== props.activeTab?.id)
  );

  const contextSummary = createMemo(() => {
    const parts: string[] = [];
    if (attachTab() && activeWebTab()) parts.push("this page");
    if (attachedExtraTabs().length > 0) parts.push(`${attachedExtraTabs().length} extra tab${attachedExtraTabs().length > 1 ? "s" : ""}`);
    if (files().length > 0) parts.push(`${files().length} file${files().length > 1 ? "s" : ""}`);
    if (props.tellOpenTabs && props.tabs.length > 0) parts.push(`${props.tabs.length} tab title${props.tabs.length > 1 ? "s" : ""}`);
    return parts.length > 0 ? `Sees: ${parts.join(" · ")}` : "Sees: conversation only";
  });

  onMount(() => {
    inputRef.focus({ preventScroll: true });
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (picking() && !popRef?.contains(t) && !pickerRef.contains(t)) setPicking(false);
      if (pickingTabs() && !tabPopRef?.contains(t)) setPickingTabs(false);
    };
    document.addEventListener("pointerdown", outside);
    onCleanup(() => document.removeEventListener("pointerdown", outside));
  });

  createEffect(() => {
    props.messages.length;
    const last = props.messages[props.messages.length - 1];
    last?.text.length;
    props.busySince;
    const smooth = document.documentElement.dataset.motion === "full";
    requestAnimationFrame(() => chatRef.scrollTo({ top: chatRef.scrollHeight, behavior: smooth ? "smooth" : "auto" }));
  });

  createEffect(() => {
    if (picking()) queueMicrotask(() => popRef?.querySelector<HTMLElement>("[aria-checked=true]")?.focus());
  });

  createEffect(() => {
    const pre = props.prefillText;
    if (!pre || !pre.text) return;
    setInput((cur) => (cur.trim() ? `${cur.trim()}\n\n> ${pre.text}` : `> ${pre.text}\n\n`));
    queueMicrotask(() => inputRef?.focus());
  });

  const ingestFiles = async (list: FileList | null) => {
    if (!list || list.length === 0) return;
    setFileNotice(null);
    const added: FileContextInput[] = [];
    const rejected: string[] = [];
    const clippedNames: string[] = [];

    for (const file of Array.from(list).slice(0, 5)) {
      if (isUnsupportedFile(file)) {
        rejected.push(file.name);
        continue;
      }
      try {
        const slicedBlob = file.size > MAX_FILE_READ_BYTES ? file.slice(0, MAX_FILE_READ_BYTES) : file;
        const raw = await slicedBlob.text();
        if (raw.includes("\u0000")) {
          rejected.push(file.name);
          continue;
        }
        const wasClipped = file.size > MAX_FILE_READ_BYTES || raw.length > MAX_FILE_CHARS;
        const content = raw.slice(0, MAX_FILE_CHARS);
        if (wasClipped) clippedNames.push(file.name);
        added.push({ name: file.name, content, clipped: wasClipped });
      } catch {
        rejected.push(file.name);
      }
    }

    if (added.length > 0) setFiles((prev) => [...prev, ...added]);
    const notices: string[] = [];
    if (rejected.length > 0) notices.push(`Skipped unsupported binary file(s): ${rejected.join(", ")} (text/code only).`);
    if (clippedNames.length > 0) notices.push(`Clipped to 16,000 chars: ${clippedNames.join(", ")}.`);
    if (notices.length > 0) setFileNotice(notices.join(" "));
  };

  const [pendingConsentPrompt, setPendingConsentPrompt] = createSignal<string | null>(null);
  const [nonActingNotice, setNonActingNotice] = createSignal<string | null>(null);
  const [stepsExpanded, setStepsExpanded] = createSignal(false);

  const looksLikeActionRequest = (text: string): boolean => {
    const low = text.trim().toLowerCase();
    // Ordinary questions ("how do I sign in?", "what is this page?") are NOT action requests
    if (/^(how\s+do\s+i|how\s+to|what\s+is|why\s+does|explain|summarize)\b/.test(low)) return false;
    return /\b(sign\s*in|log\s*in|login|click|press|fill|type|enter|search\s+for|find\s+me|book|reserve|scroll|open\s+the|go\s+to|navigate|clean\s+.*sheet|google\s+sheet|google\s+drive|submit|post|delete|select|choose)\b/.test(low);
  };

  const isTaskActive = () => {
    const t = props.actTask;
    return !!t && (t.status === "running" || t.status === "paused" || t.status === "your_turn" || t.status === "ask_approval" || t.status === "ask_choice");
  };

  const dispatchSend = async (prompt: string) => {
    const tabContexts: TabContextInput[] = [];
    const cur = activeWebTab();
    if (attachTab() && cur) {
      tabContexts.push({ id: cur.id, title: cur.title, url: cur.url });
    }
    for (const t of attachedExtraTabs()) {
      tabContexts.push({ id: t.id, title: t.title, url: t.url });
    }
    const fileContexts = [...files()];

    setInput("");
    setFiles([]);
    setFileNotice(null);
    setNonActingNotice(null);
    await props.onSend(
      prompt,
      tabContexts,
      fileContexts,
      props.tellOpenTabs,
      selectedModel()?.slug,
      selectedEffort() || undefined,
      derivedProvider()
    );
  };

  const send = async (text = input()) => {
    const prompt = text.trim();
    if (!prompt || props.busySince) return;

    const wantsAct = Boolean(activeWebTab()) && looksLikeActionRequest(prompt);
    if (wantsAct && derivedProvider() !== "claude") {
      setNonActingNotice(prompt);
      setInput("");
      return;
    }
    if (wantsAct && derivedProvider() === "claude" && props.letParAct && !props.actConsented) {
      setPendingConsentPrompt(prompt);
      setInput("");
      return;
    }
    await dispatchSend(prompt);
  };

  const switchToClaudeAndRetry = async () => {
    const claudeModel = models().find((m) => m.provider === "claude" && m.isDefault) ?? models().find((m) => m.provider === "claude");
    if (claudeModel) {
      const res = pickerCtrl.pickModel(claudeModel, props.workspaceId);
      setSelectedModel(res.model);
      setSelectedEffort(res.effort);
    } else {
      props.onSelectProvider("claude");
    }
    const retryPrompt = nonActingNotice();
    setNonActingNotice(null);
    if (retryPrompt) {
      if (props.letParAct && !props.actConsented) {
        setPendingConsentPrompt(retryPrompt);
      } else {
        await dispatchSend(retryPrompt);
      }
    }
  };

  const copy = async (msg: ChatMessage) => {
    try {
      await navigator.clipboard.writeText(msg.text);
      setCopiedId(msg.id);
      setTimeout(() => setCopiedId((cur) => (cur === msg.id ? null : cur)), 1400);
    } catch {
      // keep Copy icon on failure
    }
  };

  const pickerKeys = (e: KeyboardEvent) => {
    const items = [...(popRef?.querySelectorAll<HTMLElement>("button") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown") items[(at + 1) % items.length]?.focus();
    else if (e.key === "ArrowUp") items[(at - 1 + items.length) % items.length]?.focus();
    else if (e.key === "Escape") {
      setPicking(false);
      pickerRef.focus();
    } else return;
    e.preventDefault();
  };

  const toggleExtraTab = (id: string) => {
    setExtraTabIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <aside
      class="wing"
      data-phase={props.phase}
      aria-label="Par AI"
      inert={props.phase === "closing"}
      onKeyDown={(e) => {
        if (e.key === "Escape" && isTaskActive() && props.actTask) {
          e.preventDefault();
          void props.onActStop(props.actTask.taskId);
        }
      }}
    >
      <div class="feather a" />
      <div class="feather b" />
      <div class="panel rim">
        <div
          class="panel-head"
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            props.onHeaderContextMenu?.(e);
          }}
        >
          <button
            ref={pickerRef}
            type="button"
            class="provider glass rim hov press"
            aria-haspopup="menu"
            aria-expanded={picking()}
            onClick={() => setPicking((v) => !v)}
          >
            <ProviderGlyph id={derivedProvider()} />
            <span class="truncate max-w-[140px]">
              {selectedModel() ? formatModelDisplay(selectedModel()!).label : nameOf(derivedProvider())}
            </span>
            <Show when={selectedEffort()}>
              <span class="text-xs text-par-text-3 font-normal">{effortLabel(selectedEffort())}</span>
            </Show>
            <ChevronDown size={14} class="chev" />
          </button>
          <div class="flex items-center gap-1">
            <Show when={props.messages.length > 0 && !props.busySince}>
              <button
                type="button"
                class="icon-btn hov press"
                onClick={props.onClearMessages}
                title="Clear conversation"
                aria-label="Clear conversation"
              >
                <Trash2 size={14} stroke-width={1.7} />
              </button>
            </Show>
            <button type="button" class="icon-btn hov press" onClick={props.onClose} title="Close (Ctrl+I)" aria-label="Close Par AI">
              <X size={16} stroke-width={1.7} />
            </button>
          </div>
        </div>

        <Show when={picking()}>
          <div class="pop rim w-[340px] max-w-[calc(100%-24px)] overflow-x-hidden" role="menu" ref={popRef} onKeyDown={pickerKeys}>
            <Show when={models().length > 0}>
              <div class="px-2 pt-1.5 pb-1">
                <input
                  class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-surface-2)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                  placeholder="Search models..."
                  value={modelSearch()}
                  onInput={(e) => setModelSearch(e.currentTarget.value)}
                />
              </div>
              <div class="par-scroll max-h-[260px] overflow-y-auto overflow-x-hidden px-1">
                <For each={groupedModels()}>
                  {([maker, list]) => (
                    <div class="mb-1.5">
                      <div class="px-2 py-1 text-xs font-semibold uppercase tracking-wider text-par-text-3">
                        {maker}
                      </div>
                      <For each={list}>
                        {(m) => {
                          const disp = formatModelDisplay(m);
                          return (
                          <div class="flex min-w-0 items-center gap-1">
                            <button
                              type="button"
                              class="opt hov press min-w-0 flex-1 text-left"
                              role="menuitemradio"
                              aria-checked={selectedModel()?.id === m.id}
                              onClick={() => {
                                const res = pickerCtrl.pickModel(m, props.workspaceId);
                                setSelectedModel(res.model);
                                setSelectedEffort(res.effort);
                                setPicking(false);
                                inputRef.focus();
                              }}
                            >
                              <ProviderGlyph id={m.provider} />
                              <span class="flex-1 min-w-0">
                                <span class="flex items-center gap-1.5 min-w-0">
                                  <span class="text-xs font-medium leading-tight truncate">{disp.label}</span>
                                  <Show when={disp.isDefault}>
                                    <span class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium bg-[var(--par-glass-2)] text-par-text-3">
                                      Default
                                    </span>
                                  </Show>
                                  <Show when={m.provider === "claude"}>
                                    <span class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium bg-amber-500/20 text-amber-500 dark:text-amber-300">
                                      Can act
                                    </span>
                                  </Show>
                                </span>
                                <Show when={disp.sub}>
                                  <span class="sub block truncate">{disp.sub}</span>
                                </Show>
                              </span>
                              <Show when={selectedModel()?.id === m.id}>
                                <Check size={14} class="text-par-ice shrink-0" />
                              </Show>
                            </button>
                            <button
                              type="button"
                              class="shrink-0 p-1.5 text-par-text-3 hover:text-amber-300"
                              onClick={(e) => {
                                e.stopPropagation();
                                toggleFav(m.id);
                              }}
                              title="Favorite model"
                            >
                              <Star size={12} class={favorites().includes(m.id) ? "fill-amber-300 text-amber-300" : ""} />
                            </button>
                          </div>
                          );
                        }}
                      </For>
                    </div>
                  )}
                </For>
              </div>
              <Show when={(selectedModel()?.effortLevels.length ?? 0) > 0}>
                <div
                  class="mt-1 border-t border-[var(--par-border)] px-2.5 py-2"
                  title="Higher effort thinks longer and uses more of your plan."
                >
                  <div class="mb-1 text-xs font-medium text-par-text-3">Effort</div>
                  <div class="flex flex-wrap gap-1">
                    <For each={selectedModel()!.effortLevels}>
                      {(lvl) => (
                        <button
                          type="button"
                          class={`rounded-md px-2.5 py-1 text-xs ${
                            selectedEffort() === lvl
                              ? "bg-[var(--par-accent)] font-medium text-[var(--par-on-accent)]"
                              : "bg-white/5 text-par-text-2 hover:bg-white/10"
                          }`}
                          onClick={() => {
                            setSelectedEffort(lvl);
                            const mid = selectedModel()?.id;
                            if (mid) localStorage.setItem(`par.effort.${mid}`, lvl);
                          }}
                        >
                          {effortLabel(lvl)}
                        </button>
                      )}
                    </For>
                  </div>
                </div>
              </Show>
            </Show>

            <Show when={models().length === 0}>
              <div class="px-3 py-3 text-xs text-par-text-3">
                No models found yet. Connect an AI tool or API key in Settings.
              </div>
            </Show>
          </div>
        </Show>

        <div
          class="chat par-scroll"
          data-task-active={isTaskActive() ? "true" : undefined}
          ref={chatRef}
          role="log"
        >
          <Show
            when={props.messages.length > 0}
            fallback={
              <div class="empty">
                <div class="flex justify-center"><ParMark size={44} tone="dawn" unfold /></div>
                <h2 class="rise font-display text-[19px] font-medium mt-4 mb-4" style={{ "--i": 2 }}>What are you looking for?</h2>
                <Show when={activeWebTab()}>
                  <div class="grid gap-2">
                    <For each={props.quickPrompts}>
                      {(s, i) => (
                        <div class="rise" style={{ "--i": 3 + i() }}>
                          <button type="button" class="ask glass rim hov press" onClick={() => void send(s)}>
                            <span>{s}</span>
                          </button>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
              </div>
            }
          >
            <For each={props.messages}>
              {(msg, msgIdx) => (
                <>
                  {/* Render compact steps block ABOVE the final assistant answer */}
                  <Show
                    when={
                      props.actTask &&
                      props.actTask.steps.length > 0 &&
                      msg.role !== "user" &&
                      msgIdx() === props.messages.length - 1
                    }
                  >
                    {(_) => {
                      const task = () => props.actTask!;
                      const doneSteps = () => task().steps.filter((s) => s.status !== "running");
                      const runningStep = () => task().steps.find((s) => s.status === "running");
                      const waitingForUser = () =>
                        task().status === "ask_approval" ||
                        task().status === "your_turn" ||
                        task().status === "ask_choice";
                      return (
                        <div class="rounded-xl border border-[var(--par-border)] bg-[var(--par-surface-2)] px-3 py-2 text-[13px] text-par-text-1">
                          <div class="flex items-center justify-between gap-2">
                            <div class="flex items-center gap-2 min-w-0">
                              <Show
                                when={waitingForUser()}
                                fallback={
                                  <Show
                                    when={runningStep()}
                                    fallback={<Check size={14} class="text-par-ok shrink-0" />}
                                  >
                                    <span class="inline-block h-3 w-3 shrink-0 rounded-full border-2 border-amber-400 border-t-transparent animate-spin" />
                                  </Show>
                                }
                              >
                                <span class="inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-amber-400" />
                              </Show>
                              <span class="truncate font-medium">
                                {waitingForUser()
                                  ? "Waiting for you"
                                  : runningStep()?.label ?? `${doneSteps().length} ${doneSteps().length === 1 ? "step" : "steps"} done`}
                              </span>
                            </div>
                            <Show when={doneSteps().length > 0}>
                              <button
                                type="button"
                                class="shrink-0 text-[13px] text-par-text-3 hover:text-par-text-1"
                                onClick={() => setStepsExpanded((v) => !v)}
                              >
                                {stepsExpanded()
                                  ? "Hide"
                                  : runningStep()
                                    ? `${doneSteps().length} done`
                                    : "Show"}
                              </button>
                            </Show>
                          </div>
                          <Show when={stepsExpanded() && doneSteps().length > 0}>
                            <ul class="mt-1.5 space-y-1 border-t border-[var(--par-border)] pt-1.5 text-[13px] text-par-text-2">
                              <For each={doneSteps()}>
                                {(st) => (
                                  <li class="flex items-center gap-1.5">
                                    <span class={st.status === "error" ? "text-[var(--par-bad)]" : "text-par-ok"}>
                                      {st.status === "error" ? "×" : "✓"}
                                    </span>
                                    <span class="truncate">{st.label}</span>
                                  </li>
                                )}
                              </For>
                            </ul>
                          </Show>
                        </div>
                      );
                    }}
                  </Show>
                  <div
                    class="msg rim relative"
                    data-role={msg.role}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      const target = e.target as HTMLElement;
                      const codeEl = target.closest("pre, code");
                      const linkEl = target.closest("a[href]") as HTMLAnchorElement | null;
                      const codeText = codeEl?.textContent?.trim() || undefined;
                      const linkHref = linkEl?.getAttribute("href") || undefined;
                      const onEdit = () => {
                        setInput(msg.text);
                        inputRef?.focus();
                      };
                      const onRetry = () => {
                        const list = props.messages;
                        let prevUser = "";
                        for (let i = msgIdx() - 1; i >= 0; i--) {
                          if (list[i].role === "user") {
                            prevUser = list[i].text;
                            break;
                          }
                        }
                        if (prevUser) void send(prevUser);
                      };
                      props.onMessageContextMenu?.(e, msg, { codeText, linkHref, onEdit, onRetry });
                    }}
                  >
                    <Show
                      when={msg.role === "assistant"}
                      fallback={<div class="txt" dir="auto">{msg.text}</div>}
                    >
                      <MarkdownView
                        text={msg.text}
                        streaming={props.streamingMsgId === msg.id}
                        onOpenLink={props.onOpenLink}
                      />
                    </Show>
                    <Show when={msg.role !== "user"}>
                      <div class="foot">
                        <span>{msg.role === "error" ? `${nameOf(msg.provider)} could not answer` : nameOf(msg.provider)}</span>
                        <button type="button" class="icon-btn sm hov press" onClick={() => void copy(msg)} title="Copy original text" aria-label={copiedId() === msg.id ? "Copied" : "Copy"}>
                          <span class="morph" data-on={copiedId() === msg.id ? "" : undefined}>
                            <Copy size={13} />
                            <Check size={14} class="text-par-ok" stroke-width={2.4} />
                          </span>
                        </button>
                      </div>
                    </Show>
                  </div>
                </>
              )}
            </For>
          </Show>
          {/* First-use per-workspace consent card */}
          <Show when={pendingConsentPrompt()}>
            {(pending) => (
              <div class="rounded-xl border border-amber-500/35 bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 shadow-sm" role="dialog" aria-label="Let Par act on pages">
                <div class="flex items-center gap-2 font-semibold mb-1.5">
                  <ParMark size={15} tone="dawn" />
                  <span>Let Par act on pages</span>
                </div>
                <p class="text-par-text-2 leading-relaxed mb-2.5">
                  Par can click and type on pages when you ask. It asks before anything that sends, buys or deletes. What it reads on the page goes to Claude.
                </p>
                <div class="flex items-center gap-2">
                  <button
                    type="button"
                    class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[13px] font-medium text-[var(--par-on-accent)] press"
                    onClick={async () => {
                      const p = pending();
                      setPendingConsentPrompt(null);
                      await props.onConsentActWorkspace();
                      await dispatchSend(p);
                    }}
                  >
                    Turn on
                  </button>
                  <button
                    type="button"
                    class="rounded-lg border border-[var(--par-border)] bg-[var(--par-glass-1)] px-3 py-1.5 text-[13px] font-medium text-par-text-1 press"
                    onClick={async () => {
                      const p = pending();
                      setPendingConsentPrompt(null);
                      await dispatchSend(p);
                    }}
                  >
                    Not now
                  </button>
                </div>
              </div>
            )}
          </Show>

          {/* Non-acting model notice */}
          <Show when={nonActingNotice()}>
            <div class="rounded-xl border border-[var(--par-border)] bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 shadow-sm" role="status">
              <p class="text-par-text-2 leading-relaxed mb-2">
                This model can only read and answer. Claude can do this for you.
              </p>
              <div class="flex items-center gap-2">
                <button
                  type="button"
                  class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[13px] font-medium text-[var(--par-on-accent)] press"
                  onClick={() => void switchToClaudeAndRetry()}
                >
                  Switch to Claude
                </button>
                <button
                  type="button"
                  class="rounded-lg border border-[var(--par-border)] bg-[var(--par-glass-1)] px-3 py-1.5 text-[13px] font-medium text-par-text-1 press"
                  onClick={() => {
                    const p = nonActingNotice();
                    setNonActingNotice(null);
                    if (p) void dispatchSend(p);
                  }}
                >
                  Ask anyway
                </button>
              </div>
            </div>
          </Show>

          {/* Compact steps block while task is running before assistant message appears */}
          <Show
            when={
              props.actTask &&
              props.actTask.steps.length > 0 &&
              (props.messages.length === 0 || props.messages[props.messages.length - 1]?.role === "user")
            }
          >
            {(_) => {
              const task = () => props.actTask!;
              const doneSteps = () => task().steps.filter((s) => s.status !== "running");
              const runningStep = () => task().steps.find((s) => s.status === "running");
              const waitingForUser = () =>
                task().status === "ask_approval" ||
                task().status === "your_turn" ||
                task().status === "ask_choice";
              return (
                <div class="rounded-xl border border-[var(--par-border)] bg-[var(--par-surface-2)] px-3 py-2 text-[13px] text-par-text-1">
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-2 min-w-0">
                      <Show
                        when={waitingForUser()}
                        fallback={
                          <Show
                            when={runningStep()}
                            fallback={<Check size={14} class="text-par-ok shrink-0" />}
                          >
                            <span class="inline-block h-3 w-3 shrink-0 rounded-full border-2 border-amber-400 border-t-transparent animate-spin" />
                          </Show>
                        }
                      >
                        <span class="inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-amber-400" />
                      </Show>
                      <span class="truncate font-medium">
                        {waitingForUser()
                          ? "Waiting for you"
                          : runningStep()?.label ?? `${doneSteps().length} ${doneSteps().length === 1 ? "step" : "steps"} done`}
                      </span>
                    </div>
                    <Show when={doneSteps().length > 0}>
                      <button
                        type="button"
                        class="shrink-0 text-[13px] text-par-text-3 hover:text-par-text-1"
                        onClick={() => setStepsExpanded((v) => !v)}
                      >
                        {stepsExpanded()
                          ? "Hide"
                          : runningStep()
                            ? `${doneSteps().length} done`
                            : "Show"}
                      </button>
                    </Show>
                  </div>
                  <Show when={stepsExpanded() && doneSteps().length > 0}>
                    <ul class="mt-1.5 space-y-1 border-t border-[var(--par-border)] pt-1.5 text-[13px] text-par-text-2">
                      <For each={doneSteps()}>
                        {(st) => (
                          <li class="flex items-center gap-1.5">
                            <span class={st.status === "error" ? "text-[var(--par-bad)]" : "text-par-ok"}>
                              {st.status === "error" ? "×" : "✓"}
                            </span>
                            <span class="truncate">{st.label}</span>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                </div>
              );
            }}
          </Show>

          {/* Your turn card */}
          <Show when={props.actTask?.status === "your_turn" && props.actTask}>
            {(task) => {
              const rawMsg = () =>
                task().yourTurnMessage ||
                "Type your email and password in the page. Press Continue when you're done.";
              const needsPrivacyNote = () => !/can'?t see what you type/i.test(rawMsg());
              return (
                <div class="rounded-xl border border-amber-500/45 bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 shadow-sm" role="dialog" aria-label="Your turn">
                  <div class="flex items-center gap-2 font-semibold mb-1.5">
                    <ParMark size={15} tone="dawn" />
                    <span>Your turn</span>
                  </div>
                  <p class="text-par-text-2 leading-relaxed mb-2.5">
                    {rawMsg()}
                    <Show when={needsPrivacyNote()}>{" I can't see what you type."}</Show>
                  </p>
                  <div class="flex items-center gap-2">
                    <button
                      type="button"
                      class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[13px] font-medium text-[var(--par-on-accent)] press"
                      onClick={() => void props.onActYourTurn(task().taskId, "continue", task().yourTurnQuestionId)}
                    >
                      Continue
                    </button>
                    <button
                      type="button"
                      class="rounded-lg border border-[var(--par-border)] bg-[var(--par-glass-1)] px-3 py-1.5 text-[13px] font-medium text-par-text-1 press"
                      onClick={() => void props.onActYourTurn(task().taskId, "stop", task().yourTurnQuestionId)}
                    >
                      Stop
                    </button>
                  </div>
                </div>
              );
            }}
          </Show>

          {/* Ask card (approval — never focused by default, real verb, host-only site) */}
          <Show when={props.actTask?.status === "ask_approval" && props.actTask?.approval}>
            {(appr) => (
              <div class="rounded-xl border border-amber-500/45 bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 shadow-sm" role="dialog" aria-label="Confirm action">
                <div class="font-semibold mb-1">Confirm before continuing</div>
                <p class="text-par-text-2 leading-relaxed mb-1.5 whitespace-pre-line">{appr().reason}</p>
                <div class="mb-2.5 rounded-lg bg-[var(--par-glass-1)] px-2.5 py-1.5 text-[13px] text-par-text-2 break-words">
                  <div><span class="font-medium text-par-text-1">Site:</span> {displayHost(appr().siteUrl)}</div>
                  <Show when={(appr().values?.length ?? 0) > 0}>
                    <div class="mt-1"><span class="font-medium text-par-text-1">Values:</span> {appr().values!.join(", ")}</div>
                  </Show>
                </div>
                <div class="flex items-center gap-2">
                  <button
                    type="button"
                    class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[13px] font-medium text-[var(--par-on-accent)] press"
                    onClick={() => void props.onActApproval(props.actTask!.taskId, true, appr().questionId)}
                  >
                    {appr().verb}
                  </button>
                  <button
                    type="button"
                    class="rounded-lg border border-[var(--par-border)] bg-[var(--par-glass-1)] px-3 py-1.5 text-[13px] font-medium text-par-text-1 press"
                    onClick={() => void props.onActApproval(props.actTask!.taskId, false, appr().questionId)}
                  >
                    Don't
                  </button>
                </div>
              </div>
            )}
          </Show>

          {/* Choice card (ask_user, e.g. sign-in options) */}
          <Show when={props.actTask?.status === "ask_choice" && props.actTask?.choice}>
            {(ch) => (
              <div class="rounded-xl border border-[var(--par-border)] bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 shadow-sm" role="dialog" aria-label="Choose an option">
                <div class="font-semibold mb-2">{ch().question}</div>
                <div class="flex flex-wrap gap-1.5">
                  <For each={ch().options}>
                    {(opt) => (
                      <button
                        type="button"
                        class="rounded-lg bg-[var(--par-accent)] px-3 py-1.5 text-[13px] font-medium text-[var(--par-on-accent)] press"
                        onClick={() => void props.onActChoice(props.actTask!.taskId, opt, ch().questionId)}
                      >
                        {opt}
                      </button>
                    )}
                  </For>
                  <button
                    type="button"
                    class="rounded-lg border border-[var(--par-border)] bg-[var(--par-glass-1)] px-3 py-1.5 text-[13px] font-medium text-par-text-1 press"
                    onClick={() => void props.onActStop(props.actTask!.taskId)}
                  >
                    Cancel
                  </button>
                </div>
              </div>
            )}
          </Show>

          <Show when={props.busySince && !isTaskActive()}>
            <div class="think glass rim" role="status">
              <span class="ray" />
              <ParMark size={18} tone="dawn" />
              <span>{nameOf(props.activeReqProvider ?? props.selectedProvider)} is working</span>
              <time aria-hidden="true">{props.seconds}s</time>
            </div>
          </Show>
        </div>

        <form
          class="composer glass-float rim"
          data-drag={dragging() ? "true" : undefined}
          style={{ position: "absolute" }}
          onDragOver={(e) => {
            e.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragging(false);
            void ingestFiles(e.dataTransfer?.files ?? null);
          }}
          onSubmit={(e) => {
            e.preventDefault();
            if (props.busySince) void props.onStop();
            else void send();
          }}
        >
          {/* Working / Paused bar right over the message box */}
          <Show when={isTaskActive() && props.actTask}>
            {(task) => (
              <div
                class="mx-2 mt-2 mb-1 flex items-center justify-between gap-2 rounded-lg border border-amber-500/40 bg-[var(--par-surface-2)] px-2.5 py-1.5 text-[13px] text-par-text-1"
                role="status"
              >
                <div class="flex items-center gap-2 min-w-0">
                  <ParMark size={15} tone="dawn" />
                  <span class="truncate font-medium">
                    {task().status === "paused"
                      ? (task().pausedMessage || "Paused, you're using the page.")
                      : "Par is working on this page"}
                  </span>
                </div>
                <div class="flex items-center gap-1.5 shrink-0">
                  <Show
                    when={task().status === "paused"}
                    fallback={
                      <button
                        type="button"
                        class="rounded-md border border-[var(--par-border)] bg-[var(--par-glass-1)] px-2 py-0.5 text-[11px] font-medium text-par-text-1 press"
                        onClick={() => void props.onActPause(task().taskId)}
                      >
                        Pause
                      </button>
                    }
                  >
                    <button
                      type="button"
                      class="rounded-md bg-[var(--par-accent)] px-2 py-0.5 text-[11px] font-medium text-[var(--par-on-accent)] press"
                      onClick={() => void props.onActResume(task().taskId)}
                    >
                      Continue
                    </button>
                  </Show>
                  <button
                    type="button"
                    class="rounded-md border border-[var(--par-border)] bg-[var(--par-glass-1)] px-2 py-0.5 text-[11px] font-medium text-[var(--par-bad)] press"
                    onClick={() => void props.onActStop(task().taskId)}
                  >
                    Stop
                  </button>
                </div>
              </div>
            )}
          </Show>

          <div class="ctx-line">
            <button type="button" onClick={() => setShowingCtx((v) => !v)} aria-expanded={showingCtx()}>
              <Eye size={12} />
              <span>{contextSummary()}</span>
            </button>
          </div>

          <Show when={showingCtx()}>
            <div class="mx-2 mb-1 grid gap-1.5 rounded-par-sm bg-par-glass-1 p-2 text-[12px]">
              <Show when={activeWebTab()}>
                {(tab) => (
                  <label class="flex items-center justify-between gap-2 cursor-pointer">
                    <span class="truncate">Active page: {tab().title}</span>
                    <input type="checkbox" checked={attachTab()} onChange={(e) => setAttachTab(e.currentTarget.checked)} />
                  </label>
                )}
              </Show>
              <label class="flex items-center justify-between gap-2 cursor-pointer">
                <span>Share open tab titles ({props.tabs.length})</span>
                <input
                  type="checkbox"
                  checked={props.tellOpenTabs}
                  onChange={(e) => props.onToggleTellOpenTabs(e.currentTarget.checked)}
                />
              </label>
            </div>
          </Show>

          <Show when={pickingTabs() && otherTabs().length > 0}>
            <div class="tab-pop rim" ref={tabPopRef}>
              <div class="tab-pop-head">Attach open tabs as sources</div>
              <For each={otherTabs()}>
                {(t) => {
                  const active = () => extraTabIds().includes(t.id);
                  return (
                    <button type="button" class="opt hov press" aria-pressed={active()} onClick={() => toggleExtraTab(t.id)}>
                      <SiteTile url={t.url} />
                      <span class="flex-1 truncate">{t.title}</span>
                      <Show when={active()}><Check size={14} class="text-par-ice" /></Show>
                    </button>
                  );
                }}
              </For>
            </div>
          </Show>

          <Show when={fileNotice()}>
            {(notice) => (
              <div class="px-2.5 pt-1 text-[11.5px] leading-snug text-par-warn" role="status">{notice()}</div>
            )}
          </Show>

          <Show when={attachedExtraTabs().length > 0 || files().length > 0}>
            <div class="chips-row">
              <For each={attachedExtraTabs()}>
                {(t) => (
                  <button type="button" class="chip extra rim press" onClick={() => toggleExtraTab(t.id)} title="Remove tab from context">
                    <SiteTile url={t.url} />
                    <span class="t">{t.title}</span>
                    <span class="x"><X size={12} /></span>
                  </button>
                )}
              </For>
              <For each={files()}>
                {(f, idx) => (
                  <button
                    type="button"
                    class="chip extra rim press"
                    onClick={() => setFiles((prev) => prev.filter((_, i) => i !== idx()))}
                    title={f.clipped ? `${f.name} (clipped to 16,000 chars)` : "Remove file from context"}
                  >
                    <FileText size={13} class="text-par-ice shrink-0" />
                    <span class="t">{f.clipped ? `${f.name} (clipped)` : f.name}</span>
                    <span class="x"><X size={12} /></span>
                  </button>
                )}
              </For>
            </div>
          </Show>

          <input
            ref={fileInputRef}
            type="file"
            multiple
            class="hidden"
            onChange={(e) => {
              void ingestFiles(e.currentTarget.files);
              e.currentTarget.value = "";
            }}
          />

          <textarea
            ref={inputRef}
            dir="auto"
            value={input()}
            onInput={(e) => setInput(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
                e.preventDefault();
                void send();
              }
            }}
            placeholder="Ask Par AI (drop files or @-attach tabs)"
            aria-label="Ask Par AI"
          />
          <div class="bar">
            <div class="tools-left">
              <Show when={activeWebTab()}>
                {(tab) => (
                  <button
                    type="button"
                    class="chip relative press"
                    aria-pressed={attachTab()}
                    onClick={() => setAttachTab((v) => !v)}
                    title={attachTab() ? "Active page text & URL are included" : "Active page is not included"}
                  >
                    <span class="on rim" />
                    <SiteTile url={tab().url} />
                    <span class="t relative">{tab().title}</span>
                  </button>
                )}
              </Show>

              <Show when={otherTabs().length > 0}>
                <button
                  type="button"
                  class="icon-btn sm hov press"
                  onClick={() => setPickingTabs((v) => !v)}
                  title="Attach other open tabs (@-tabs)"
                  aria-label="Attach other open tabs"
                >
                  <AtSign size={14} />
                </button>
              </Show>

              <button
                type="button"
                class="icon-btn sm hov press"
                onClick={() => fileInputRef.click()}
                title="Attach local text/code file"
                aria-label="Attach local file"
              >
                <Paperclip size={14} />
              </button>
            </div>

            <Show
              when={!props.busySince}
              fallback={
                <button type="button" class="send stop press" onClick={() => void props.onStop()} title="Stop generating" aria-label="Stop">
                  <Square size={13} fill="currentColor" />
                </button>
              }
            >
              <button type="submit" class="send press" disabled={!input().trim()} title="Send (Enter)" aria-label="Send">
                <ArrowUp size={16} stroke-width={2.3} />
              </button>
            </Show>
          </div>
        </form>
      </div>
    </aside>
  );
}
