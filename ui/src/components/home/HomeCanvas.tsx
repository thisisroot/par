import {
  ErrorBoundary,
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount
} from "solid-js";
import { createStore, reconcile, unwrap } from "solid-js/store";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  GripVertical,
  Image as ImageIcon,
  LayoutGrid,
  Palette,
  Pencil,
  Plus,
  Settings2,
  Trash2,
  Undo2,
  Upload,
  X
} from "lucide-solid";
import type {
  CalendarStatePayload,
  HomePage,
  HomeStoreData,
  HomeTile,
  NoteItem,
  TabInfo,
  TodoItem,
  TodoList
} from "../../../../protocol";
import {
  exportHomeData,
  getCalendarState,
  getHomeData,
  importHomeData,
  listenCalendarUpdated,
  pickFile,
  saveHomeData
} from "../../lib/bridge";
import { Plume } from "../Plume";
import {
  type BreakpointKey,
  SIZE_PRESETS,
  colsForWidth,
  deriveLayoutForCols,
  findFirstFreeSlot,
  placeTileResolvingCollisions
} from "./gridMath";
import { WIDGET_REGISTRY, type WidgetCategory, getWidgetMeta } from "./widgetRegistry";
import { AgendaWidget, MeetingsWidget, MonthWidget } from "./CalendarWidgets";
import {
  AskAiWidget,
  ClockWidget,
  ContinueWidget,
  CountdownWidget,
  DownloadsWidget,
  FocusTimerWidget,
  GreetingWidget,
  NotesWidget,
  SearchWidget,
  ShortcutsWidget,
  TodoWidget,
  WorldClocksWidget
} from "./ReleaseAWidgets";
import {
  CalculatorWidget,
  DayProgressWidget,
  HabitsWidget,
  ParStatusWidget,
  QuoteWidget
} from "./ReleaseBWidgets";

export interface HomeCanvasProps {
  isVisible: boolean;
  workspaceHomeLayoutId?: string;
  tabs: TabInfo[];
  onOpen: (input: string) => void;
  onSwitchTab: (tabId: string) => void;
  onOpenAi: (prefill?: string) => void;
  onOpenDownloads: () => void;
  onNotify?: (message: string) => void;
  onWorkspaceHomeLayoutChange?: (pageId: string) => void;
  onBackgroundContextMenu?: (e: MouseEvent) => void;
}

const TILE_ACCENTS = ["", "#7dd3fc", "#86efac", "#c4b5fd", "#fca5a5", "#fcd34d", "#f9a8d4"];

export function HomeCanvas(props: HomeCanvasProps) {
  // Store with reconcile({ key: "id" }) so tile DOM nodes are NEVER destroyed on edits/moves
  const [store, setStore] = createStore<{ data: HomeStoreData | null }>({ data: null });
  const data = () => store.data;

  const [calendar, setCalendar] = createSignal<CalendarStatePayload>({ sources: [], events: [] });
  const [customizing, setCustomizing] = createSignal(false);
  const [galleryOpen, setGalleryOpen] = createSignal(false);
  const [styleOpen, setStyleOpen] = createSignal(false);
  const [editingTileId, setEditingTileId] = createSignal<string | null>(null);
  const [galleryQuery, setGalleryQuery] = createSignal("");
  const [galleryCat, setGalleryCat] = createSignal<WidgetCategory | "All">("All");
  const [gallerySizePreset, setGallerySizePreset] = createSignal<"default" | "s" | "m" | "l">("default");
  const [undoStack, setUndoStack] = createSignal<HomeStoreData[]>([]);
  const [containerWidth, setContainerWidth] = createSignal(1120);
  const [dragState, setDragState] = createSignal<{
    tileId: string;
    mode: "move" | "resize";
    startX: number;
    startY: number;
    orig: HomeTile;
    preview: HomeTile;
  } | null>(null);
  const [galleryDragType, setGalleryDragType] = createSignal<string | null>(null);
  const [tileMenu, setTileMenu] = createSignal<{ tileId: string; x: number; y: number } | null>(null);
  const [renamingPageId, setRenamingPageId] = createSignal<string | null>(null);
  const [renamePageText, setRenamePageText] = createSignal("");
  const [exportModalOpen, setExportModalOpen] = createSignal(false);
  const [exportIncludePrivate, setExportIncludePrivate] = createSignal(false);
  const [exportStatus, setExportStatus] = createSignal<string | null>(null);

  let rootRef!: HTMLDivElement;
  let gridRef!: HTMLDivElement;
  let holdTimer: number | undefined;
  let saveTimer: number | undefined;
  let pendingSaveData: HomeStoreData | null = null;
  let lastSyncedWsPage: string | undefined = undefined;

  const flushPendingSave = () => {
    if (saveTimer) {
      window.clearTimeout(saveTimer);
      saveTimer = undefined;
    }
    if (pendingSaveData) {
      const payload = pendingSaveData;
      pendingSaveData = null;
      void saveHomeData(payload);
    }
  };

  const scheduleSave = (next: HomeStoreData) => {
    pendingSaveData = next;
    if (saveTimer) window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => {
      flushPendingSave();
    }, 220);
  };

  const setDataReconciled = (next: HomeStoreData) => {
    setStore("data", reconcile(next, { key: "id" }));
  };

  const commitData = (updater: (cur: HomeStoreData) => HomeStoreData, recordUndo = true) => {
    const cur = data();
    if (!cur) return;
    const rawCur = structuredClone(unwrap(cur));
    if (recordUndo) {
      setUndoStack((prev) => [...prev.slice(-29), structuredClone(rawCur)]);
    }
    const next = updater(rawCur);
    setDataReconciled(next);
    scheduleSave(next);
  };

  const undo = () => {
    const stack = undoStack();
    if (stack.length === 0) return;
    const prev = stack[stack.length - 1];
    setUndoStack(stack.slice(0, -1));
    setDataReconciled(prev);
    scheduleSave(prev);
  };

  // Flush pending save whenever Home hides so the last edit is never lost
  createEffect(() => {
    if (!props.isVisible) {
      flushPendingSave();
    }
  });

  onMount(() => {
    void getHomeData().then((loaded) => setDataReconciled(loaded));
    void getCalendarState().then((cal) => setCalendar(cal));

    let unlistenCal: (() => void) | undefined;
    void listenCalendarUpdated((payload) => setCalendar(payload)).then((fn) => {
      unlistenCal = fn;
    });

    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        if (entry.contentRect.width > 0) setContainerWidth(entry.contentRect.width);
      }
    });
    if (rootRef) ro.observe(rootRef);

    const onKeyDown = (e: KeyboardEvent) => {
      if (!props.isVisible) return;
      const target = e.target as HTMLElement | null;
      const inInput = Boolean(target && target.closest("input, textarea, [contenteditable='true']"));
      if (e.key === "Escape") {
        if (tileMenu()) {
          setTileMenu(null);
          return;
        }
        if (renamingPageId()) {
          setRenamingPageId(null);
          return;
        }
        if (editingTileId()) {
          setEditingTileId(null);
          return;
        }
        if (galleryOpen()) {
          setGalleryOpen(false);
          return;
        }
        if (styleOpen()) {
          setStyleOpen(false);
          return;
        }
        if (customizing()) {
          setCustomizing(false);
          return;
        }
      }
      if (!inInput && (e.key === "e" || e.key === "E") && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        setCustomizing((v) => !v);
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !inInput) {
        if (undoStack().length > 0) {
          e.preventDefault();
          undo();
        }
      }
    };
    const onGlobalClick = () => {
      if (tileMenu()) setTileMenu(null);
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("pointerdown", onGlobalClick);

    onCleanup(() => {
      flushPendingSave();
      ro.disconnect();
      unlistenCal?.();
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("pointerdown", onGlobalClick);
      if (holdTimer) window.clearTimeout(holdTimer);
    });
  });

  // Sync active page ONLY when workspaceHomeLayoutId actually changes (prevents page-switch flicker)
  createEffect(() => {
    const wsPage = props.workspaceHomeLayoutId;
    const cur = data();
    if (!wsPage || !cur) return;
    if (wsPage === lastSyncedWsPage) return;
    lastSyncedWsPage = wsPage;
    if (cur.pages.some((p) => p.id === wsPage) && cur.activePageId !== wsPage) {
      setStore("data", "activePageId", wsPage);
    }
  });

  const bp = createMemo<{ key: BreakpointKey; cols: number }>(() => colsForWidth(containerWidth()));

  const activePage = createMemo<HomePage | null>(() => {
    const cur = data();
    if (!cur) return null;
    return cur.pages.find((p) => p.id === cur.activePageId) ?? cur.pages[0] ?? null;
  });

  const activeTiles = createMemo<HomeTile[]>(() => {
    const page = activePage();
    if (!page) return [];
    const { key, cols } = bp();
    const saved = page.layouts[key];
    if (saved) return saved;
    const fallback = page.layouts.wide ?? page.layouts.medium ?? page.layouts.narrow ?? [];
    return deriveLayoutForCols(fallback, cols);
  });

  // Live reflow: while dragging/resizing a tile, neighbors smoothly move aside!
  const displayTiles = createMemo<HomeTile[]>(() => {
    const tiles = activeTiles();
    const st = dragState();
    if (!st) return tiles;
    const { cols } = bp();
    const rawTiles = tiles.map((t) => ({ ...unwrap(t) }));
    return placeTileResolvingCollisions(
      rawTiles,
      st.preview,
      cols,
      Boolean(data()?.style.leaveEmptySpaces)
    );
  });

  // Stable ID list for <For> so DOM nodes are never recreated on edits/moves
  const activeTileIds = createMemo<string[]>(() => activeTiles().map((t) => t.id));
  const displayTileMap = createMemo(() => {
    const m = new Map<string, HomeTile>();
    for (const t of displayTiles()) m.set(t.id, t);
    return m;
  });

  const setActivePageTiles = (nextTiles: HomeTile[], recordUndo = true) => {
    const page = activePage();
    if (!page) return;
    const { key } = bp();
    commitData((cur) => {
      const target = cur.pages.find((p) => p.id === page.id);
      if (target) target.layouts[key] = nextTiles;
      return cur;
    }, recordUndo);
  };

  const addWidget = (type: string, atPos?: { x: number; y: number }, sizeChoice?: "default" | "s" | "m" | "l") => {
    const meta = getWidgetMeta(type);
    const { cols } = bp();
    const tiles = activeTiles().map((t) => structuredClone(unwrap(t)));
    const presetKey = sizeChoice ?? gallerySizePreset();
    let w = meta.defaultW;
    let h = meta.defaultH;
    if (presetKey === "s") {
      w = meta.minW;
      h = meta.minH;
    } else if (presetKey === "m") {
      w = Math.min(4, meta.maxW);
      h = Math.min(2, meta.maxH);
    } else if (presetKey === "l") {
      w = Math.min(6, meta.maxW);
      h = Math.min(3, meta.maxH);
    }
    w = Math.max(meta.minW, Math.min(w, meta.maxW, cols));
    h = Math.max(meta.minH, Math.min(h, meta.maxH));
    const slot = atPos
      ? { x: Math.max(0, Math.min(cols - w, atPos.x)), y: Math.max(0, atPos.y) }
      : findFirstFreeSlot(tiles, w, h, cols);
    const newTile: HomeTile = {
      id: `${type}-${Date.now()}`,
      type,
      x: slot.x,
      y: slot.y,
      w,
      h,
      style: {
        showTitle: false,
        title: "",
        accent: "",
        surface: "glass",
        textSize: "md",
        align: "left"
      },
      config: {}
    };
    const next = placeTileResolvingCollisions(
      [...tiles, newTile],
      newTile,
      cols,
      Boolean(data()?.style.leaveEmptySpaces)
    );
    setActivePageTiles(next);
  };

  const removeTile = (tileId: string) => {
    const next = activeTiles()
      .filter((t) => t.id !== tileId)
      .map((t) => structuredClone(unwrap(t)));
    setActivePageTiles(next);
    if (editingTileId() === tileId) setEditingTileId(null);
  };

  const duplicateTile = (tile: HomeTile) => {
    const { cols } = bp();
    const tiles = activeTiles().map((t) => structuredClone(unwrap(t)));
    const slot = findFirstFreeSlot(tiles, tile.w, tile.h, cols);
    const copy: HomeTile = {
      ...structuredClone(unwrap(tile)),
      id: `${tile.type}-${Date.now()}`,
      x: slot.x,
      y: slot.y
    };
    setActivePageTiles([...tiles, copy]);
  };

  const updateTile = (tileId: string, updater: (t: HomeTile) => HomeTile, recordUndo = true) => {
    const next = activeTiles().map((t) => {
      const cloned = structuredClone(unwrap(t));
      return cloned.id === tileId ? updater(cloned) : cloned;
    });
    setActivePageTiles(next, recordUndo);
  };

  const applyPresetSize = (tile: HomeTile, presetKey: string) => {
    const preset = SIZE_PRESETS[presetKey];
    if (!preset) return;
    const meta = getWidgetMeta(tile.type);
    const { cols } = bp();
    const w = Math.max(meta.minW, Math.min(preset.w, meta.maxW, cols));
    const h = Math.max(meta.minH, Math.min(preset.h, meta.maxH));
    const resized = { ...structuredClone(unwrap(tile)), w, h };
    const tiles = activeTiles().map((t) => structuredClone(unwrap(t)));
    const next = placeTileResolvingCollisions(
      tiles,
      resized,
      cols,
      Boolean(data()?.style.leaveEmptySpaces)
    );
    setActivePageTiles(next);
  };

  const startPointerAction = (e: PointerEvent, tile: HomeTile, mode: "move" | "resize") => {
    if (!customizing()) return;
    e.preventDefault();
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement;
    el.focus({ preventScroll: true });
    el.setPointerCapture(e.pointerId);
    const snapshot = structuredClone(unwrap(tile));
    setDragState({
      tileId: snapshot.id,
      mode,
      startX: e.clientX,
      startY: e.clientY,
      orig: snapshot,
      preview: structuredClone(snapshot)
    });
  };

  const onPointerMove = (e: PointerEvent) => {
    const st = dragState();
    if (!st || !gridRef) return;
    const rect = gridRef.getBoundingClientRect();
    const { cols } = bp();
    const gap = data()?.style.gap ?? 14;
    const rowH = data()?.style.rowHeight ?? 84;
    const colW = (rect.width - gap * (cols - 1)) / cols;
    const dxCols = Math.round((e.clientX - st.startX) / (colW + gap));
    const dyRows = Math.round((e.clientY - st.startY) / (rowH + gap));
    const meta = getWidgetMeta(st.orig.type);

    let preview = { ...st.orig };
    if (st.mode === "move") {
      preview.x = Math.max(0, Math.min(cols - st.orig.w, st.orig.x + dxCols));
      preview.y = Math.max(0, st.orig.y + dyRows);
    } else {
      preview.w = Math.max(meta.minW, Math.min(meta.maxW, cols - st.orig.x, st.orig.w + dxCols));
      preview.h = Math.max(meta.minH, Math.min(meta.maxH, st.orig.h + dyRows));
    }
    setDragState({ ...st, preview });
  };

  const onPointerUp = () => {
    const st = dragState();
    if (!st) return;
    const committed = displayTiles().map((t) => structuredClone(unwrap(t)));
    setDragState(null);
    setActivePageTiles(committed);
  };

  const onPointerCancelGrid = () => {
    if (dragState()) setDragState(null);
  };

  const onTileKeyDown = (e: KeyboardEvent, tile: HomeTile) => {
    if (!customizing()) return;
    const { cols } = bp();
    const meta = getWidgetMeta(tile.type);
    let moved: HomeTile | null = null;
    if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      removeTile(tile.id);
      return;
    }
    const base = structuredClone(unwrap(tile));
    if (e.shiftKey) {
      if (e.key === "ArrowRight") moved = { ...base, w: Math.min(meta.maxW, cols - base.x, base.w + 1) };
      if (e.key === "ArrowLeft") moved = { ...base, w: Math.max(meta.minW, base.w - 1) };
      if (e.key === "ArrowDown") moved = { ...base, h: Math.min(meta.maxH, base.h + 1) };
      if (e.key === "ArrowUp") moved = { ...base, h: Math.max(meta.minH, base.h - 1) };
    } else {
      if (e.key === "ArrowRight") moved = { ...base, x: Math.min(cols - base.w, base.x + 1) };
      if (e.key === "ArrowLeft") moved = { ...base, x: Math.max(0, base.x - 1) };
      if (e.key === "ArrowDown") moved = { ...base, y: base.y + 1 };
      if (e.key === "ArrowUp") moved = { ...base, y: Math.max(0, base.y - 1) };
    }
    if (moved) {
      e.preventDefault();
      const tiles = activeTiles().map((t) => structuredClone(unwrap(t)));
      const next = placeTileResolvingCollisions(
        tiles,
        moved,
        cols,
        Boolean(data()?.style.leaveEmptySpaces)
      );
      setActivePageTiles(next);
    }
  };

  const selectPage = (pageId: string) => {
    lastSyncedWsPage = pageId;
    commitData((cur) => {
      cur.activePageId = pageId;
      return cur;
    }, false);
    props.onWorkspaceHomeLayoutChange?.(pageId);
  };

  const addPage = () => {
    const cur = data();
    if (!cur) return;
    const id = `page-${Date.now()}`;
    const name = `Page ${cur.pages.length + 1}`;
    lastSyncedWsPage = id;
    commitData((d) => {
      d.pages.push({ id, name, layouts: { wide: [] } });
      d.activePageId = id;
      return d;
    });
    props.onWorkspaceHomeLayoutChange?.(id);
  };

  const renamePage = (pageId: string, newName: string) => {
    const trimmed = newName.trim();
    if (!trimmed) return;
    commitData((d) => {
      const p = d.pages.find((x) => x.id === pageId);
      if (p) p.name = trimmed;
      return d;
    });
    setRenamingPageId(null);
  };

  const deletePage = (pageId: string) => {
    const cur = data();
    if (!cur || cur.pages.length <= 1) return;
    commitData((d) => {
      d.pages = d.pages.filter((p) => p.id !== pageId);
      if (d.activePageId === pageId) {
        d.activePageId = d.pages[0]?.id ?? "calm";
      }
      return d;
    });
    const nextId = data()?.activePageId;
    if (nextId) {
      lastSyncedWsPage = nextId;
      props.onWorkspaceHomeLayoutChange?.(nextId);
    }
  };

  const movePage = (pageId: string, delta: -1 | 1) => {
    commitData((d) => {
      const idx = d.pages.findIndex((p) => p.id === pageId);
      const target = idx + delta;
      if (idx < 0 || target < 0 || target >= d.pages.length) return d;
      const [item] = d.pages.splice(idx, 1);
      d.pages.splice(target, 0, item);
      return d;
    });
  };

  const pickBackgroundImage = async () => {
    const path = await pickFile("Choose Home background picture", ["png", "jpg", "jpeg", "webp"]);
    if (!path) return;
    commitData((d) => {
      d.style.background = "image";
      d.style.imagePath = path;
      return d;
    });
  };

  const filteredGallery = createMemo(() => {
    const q = galleryQuery().trim().toLowerCase();
    const cat = galleryCat();
    return WIDGET_REGISTRY.filter((w) => {
      if (cat !== "All" && w.category !== cat) return false;
      if (!q) return true;
      return w.name.toLowerCase().includes(q) || w.description.toLowerCase().includes(q);
    });
  });

  const editingTile = createMemo(() => activeTiles().find((t) => t.id === editingTileId()) ?? null);

  const backgroundStyle = createMemo(() => {
    const st = data()?.style;
    if (!st) return {};
    if (st.background === "solid") return { background: st.backgroundColor };
    if (st.background === "gradient") {
      return { background: `linear-gradient(135deg, ${st.gradientFrom}, ${st.gradientTo})` };
    }
    return {};
  });

  const bgImageUrl = createMemo(() => {
    const st = data()?.style;
    if (!st || st.background !== "image" || !st.imagePath) return "";
    try {
      return convertFileSrc(st.imagePath);
    } catch {
      return "";
    }
  });

  const maxWidthClass = createMemo(() => {
    const w = data()?.style.contentWidth ?? "wide";
    if (w === "compact") return "max-w-[820px]";
    if (w === "normal") return "max-w-[1040px]";
    if (w === "full") return "max-w-none";
    return "max-w-[1260px]";
  });

  const pageTextSizeClass = createMemo(() => {
    const ts = data()?.style.textSize ?? "md";
    if (ts === "sm") return "text-[12px]";
    if (ts === "lg") return "text-[15px]";
    return "text-[13px]";
  });

  const doExport = async () => {
    try {
      flushPendingSave();
      const json = await exportHomeData(exportIncludePrivate());
      await navigator.clipboard.writeText(json);
      setExportStatus("Copied Home layout JSON to clipboard.");
    } catch (e) {
      setExportStatus(String(e));
    }
  };

  const doImportFromClipboard = async () => {
    try {
      const raw = await navigator.clipboard.readText();
      const loaded = await importHomeData(raw);
      setDataReconciled(loaded);
      setExportStatus("Imported Home layout.");
    } catch (e) {
      setExportStatus(String(e));
    }
  };

  return (
    <div
      ref={rootRef}
      class={`start relative h-full w-full overflow-y-auto ${pageTextSizeClass()}`}
      style={backgroundStyle()}
      onPointerDown={(e) => {
        if ((e.target as HTMLElement).closest(".home-tile, button, input, textarea, .home-drawer")) return;
        holdTimer = window.setTimeout(() => setCustomizing(true), 500);
      }}
      onPointerUp={() => {
        if (holdTimer) window.clearTimeout(holdTimer);
      }}
      onPointerCancel={() => {
        if (holdTimer) window.clearTimeout(holdTimer);
      }}
      onContextMenu={(e) => {
        if ((e.target as HTMLElement).closest("input, textarea, button, a, .home-tile")) return;
        e.preventDefault();
        e.stopPropagation();
        props.onBackgroundContextMenu?.(e);
      }}
    >
      {/* Own picture background with blur and dim */}
      <Show when={bgImageUrl()}>
        {(src) => (
          <div class="pointer-events-none fixed inset-0 z-0 overflow-hidden">
            <img
              src={src()}
              alt=""
              class="h-full w-full object-cover scale-105"
              style={{ filter: `blur(${data()?.style.blur ?? 0}px)` }}
            />
            <div
              class="absolute inset-0 bg-black"
              style={{ opacity: `${(data()?.style.dim ?? 20) / 100}` }}
            />
          </div>
        )}
      </Show>

      <Show when={!data() || data()!.style.background === "feathers"}>
        <Plume />
      </Show>

      {/* Top Home pages & Customize toolbar */}
      <div class={`relative z-10 mx-auto w-full px-6 pt-5 pb-20 ${maxWidthClass()}`}>
        <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1 rounded-full border border-[var(--par-border)] bg-[var(--par-surface-1)]/80 px-1.5 py-1 backdrop-blur-md">
            <For each={data()?.pages ?? []}>
              {(p, idx) => (
                <div class="flex items-center gap-0.5">
                  <Show
                    when={renamingPageId() === p.id}
                    fallback={
                      <button
                        type="button"
                        class={`rounded-full px-3 py-1 text-xs transition ${
                          activePage()?.id === p.id
                            ? "bg-[var(--par-accent)] font-medium text-[var(--par-on-accent)]"
                            : "text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
                        }`}
                        onClick={() => selectPage(p.id)}
                        onDblClick={() => {
                          if (!customizing()) return;
                          setRenamingPageId(p.id);
                          setRenamePageText(p.name);
                        }}
                      >
                        {p.name}
                      </button>
                    }
                  >
                    <input
                      class="w-24 rounded-full border border-[var(--par-accent)] bg-black/40 px-2.5 py-0.5 text-xs text-par-text-1 outline-none"
                      value={renamePageText()}
                      onInput={(e) => setRenamePageText(e.currentTarget.value)}
                      onBlur={() => renamePage(p.id, renamePageText())}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") renamePage(p.id, renamePageText());
                        if (e.key === "Escape") setRenamingPageId(null);
                      }}
                      autofocus
                    />
                  </Show>
                  <Show when={customizing() && activePage()?.id === p.id && renamingPageId() !== p.id}>
                    <button
                      type="button"
                      class="rounded-full p-0.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                      title="Rename page"
                      onClick={() => {
                        setRenamingPageId(p.id);
                        setRenamePageText(p.name);
                      }}
                    >
                      <Pencil size={11} />
                    </button>
                    <Show when={idx() > 0}>
                      <button
                        type="button"
                        class="rounded-full p-0.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                        title="Move page left"
                        onClick={() => movePage(p.id, -1)}
                      >
                        <ChevronLeft size={11} />
                      </button>
                    </Show>
                    <Show when={idx() < (data()?.pages.length ?? 1) - 1}>
                      <button
                        type="button"
                        class="rounded-full p-0.5 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                        title="Move page right"
                        onClick={() => movePage(p.id, 1)}
                      >
                        <ChevronRight size={11} />
                      </button>
                    </Show>
                    <Show when={(data()?.pages.length ?? 1) > 1}>
                      <button
                        type="button"
                        class="rounded-full p-0.5 text-par-text-3 hover:bg-rose-500/20 hover:text-rose-300"
                        title="Delete page"
                        onClick={() => deletePage(p.id)}
                      >
                        <Trash2 size={11} />
                      </button>
                    </Show>
                  </Show>
                </div>
              )}
            </For>
            <Show when={customizing()}>
              <button
                type="button"
                class="rounded-full p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                onClick={addPage}
                title="Add Home page"
              >
                <Plus size={13} />
              </button>
            </Show>
          </div>

          <div class="flex items-center gap-1.5">
            <Show when={customizing()}>
              <button
                type="button"
                disabled={undoStack().length === 0}
                class="flex items-center gap-1 rounded-full border border-[var(--par-border)] bg-[var(--par-surface-1)]/85 px-3 py-1.5 text-xs text-par-text-2 hover:bg-white/10 disabled:opacity-40"
                onClick={undo}
              >
                <Undo2 size={13} />
                <span>Undo</span>
              </button>
              <button
                type="button"
                class="flex items-center gap-1 rounded-full border border-[var(--par-border)] bg-[var(--par-surface-1)]/85 px-3 py-1.5 text-xs text-par-text-1 hover:bg-white/10"
                onClick={() => {
                  setStyleOpen(false);
                  setEditingTileId(null);
                  setGalleryOpen((v) => !v);
                }}
              >
                <Plus size={13} />
                <span>Add widget</span>
              </button>
              <button
                type="button"
                class="flex items-center gap-1 rounded-full border border-[var(--par-border)] bg-[var(--par-surface-1)]/85 px-3 py-1.5 text-xs text-par-text-1 hover:bg-white/10"
                onClick={() => {
                  setGalleryOpen(false);
                  setEditingTileId(null);
                  setStyleOpen((v) => !v);
                }}
              >
                <Palette size={13} />
                <span>Style</span>
              </button>
              <button
                type="button"
                class="flex items-center gap-1 rounded-full border border-[var(--par-border)] bg-[var(--par-surface-1)]/85 px-3 py-1.5 text-xs text-par-text-2 hover:bg-white/10"
                onClick={() => setExportModalOpen((v) => !v)}
              >
                <Download size={13} />
                <span>Export / Import</span>
              </button>
            </Show>

            <button
              type="button"
              class={`flex items-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-medium transition ${
                customizing()
                  ? "bg-[var(--par-accent)] text-[var(--par-on-accent)]"
                  : "border border-[var(--par-border)] bg-[var(--par-surface-1)]/80 text-par-text-2 hover:bg-white/10 hover:text-par-text-1"
              }`}
              onClick={() => {
                const next = !customizing();
                setCustomizing(next);
                if (!next) {
                  setGalleryOpen(false);
                  setStyleOpen(false);
                  setEditingTileId(null);
                  setRenamingPageId(null);
                }
              }}
            >
              {customizing() ? <Check size={13} /> : <LayoutGrid size={13} />}
              <span>{customizing() ? "Done" : "Customize"}</span>
            </button>
          </div>
        </div>

        {/* Tile Grid */}
        <div
          ref={gridRef}
          class={`relative grid ${customizing() ? "rounded-2xl border border-dashed border-white/15 p-2" : ""}`}
          style={{
            "grid-template-columns": `repeat(${bp().cols}, minmax(0, 1fr))`,
            "grid-auto-rows": `${data()?.style.rowHeight ?? 84}px`,
            gap: `${data()?.style.gap ?? 14}px`
          }}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerCancelGrid}
          onDragOver={(e) => {
            if (galleryDragType()) e.preventDefault();
          }}
          onDrop={(e) => {
            const type = galleryDragType();
            if (!type || !gridRef) return;
            e.preventDefault();
            const rect = gridRef.getBoundingClientRect();
            const { cols } = bp();
            const gap = data()?.style.gap ?? 14;
            const rowH = data()?.style.rowHeight ?? 84;
            const colW = (rect.width - gap * (cols - 1)) / cols;
            const x = Math.max(0, Math.min(cols - 1, Math.floor((e.clientX - rect.left) / (colW + gap))));
            const y = Math.max(0, Math.floor((e.clientY - rect.top) / (rowH + gap)));
            addWidget(type, { x, y });
            setGalleryDragType(null);
          }}
        >
          {/* Dashed drop outline when dragging or resizing */}
          <Show when={dragState()}>
            {(st) => (
              <div
                class="pointer-events-none rounded-2xl border-2 border-dashed border-[var(--par-accent)] bg-[var(--par-accent)]/10"
                style={{
                  "grid-column": `${st().preview.x + 1} / span ${st().preview.w}`,
                  "grid-row": `${st().preview.y + 1} / span ${st().preview.h}`
                }}
              />
            )}
          </Show>

          <For each={activeTileIds()}>
            {(tileId) => {
              const tile = () => displayTileMap().get(tileId);
              const isDraggingThis = () => dragState()?.tileId === tileId;
              const glassAlpha = () => Math.max(0.15, Math.min(0.95, (data()?.style.tileGlass ?? 65) / 100));
              const surfaceClass = () => {
                const s = tile()?.style?.surface ?? "glass";
                if (s === "clear") return "bg-transparent border-transparent";
                if (s === "solid") return "bg-[var(--par-surface-1)] border-[var(--par-border)]";
                return "backdrop-blur-md border-[var(--par-border)]";
              };
              const tileTextClass = () => {
                const ts = tile()?.style?.textSize ?? "md";
                if (ts === "sm") return "text-xs";
                if (ts === "lg") return "text-[15px]";
                return "";
              };
              const alignClass = () => (tile()?.style?.align === "center" ? "text-center items-center" : "");

              const commonProps = {
                get tile() { return tile()!; },
                get isVisible() { return props.isVisible; },
                get tabs() { return props.tabs; },
                get todos() { return data()?.todos ?? []; },
                get todoLists() { return data()?.todoLists ?? []; },
                get notes() { return data()?.notes ?? []; },
                onOpenUrl: props.onOpen,
                onSwitchTab: props.onSwitchTab,
                onOpenAi: props.onOpenAi,
                onOpenDownloads: props.onOpenDownloads,
                onNotify: props.onNotify,
                onUpdateTodos: (next: TodoItem[]) =>
                  commitData((d) => {
                    d.todos = next;
                    return d;
                  }, false),
                onUpdateTodoLists: (next: TodoList[]) =>
                  commitData((d) => {
                    d.todoLists = next;
                    return d;
                  }, false),
                onUpdateNotes: (next: NoteItem[]) =>
                  commitData((d) => {
                    d.notes = next;
                    return d;
                  }, false),
                onUpdateTileConfig: (patch: Record<string, unknown>) =>
                  updateTile(tileId, (t) => ({ ...t, config: { ...t.config, ...patch } }), false)
              };

              const calProps = {
                get tile() { return tile()!; },
                get calendar() { return calendar(); },
                get todos() { return data()?.todos ?? []; },
                get isVisible() { return props.isVisible; },
                onOpenUrl: props.onOpen,
                onPrepareMeeting: (prompt: string) => props.onOpenAi(prompt),
                onCalendarChanged: (next: CalendarStatePayload) => setCalendar(next)
              };

              return (
                <Show when={tile()}>
                  {(t) => (
                    <div
                      data-tile-id={tileId}
                      data-customizing={customizing() ? "" : undefined}
                      tabIndex={customizing() ? 0 : -1}
                      onKeyDown={(e) => onTileKeyDown(e, t())}
                      onContextMenu={(e) => {
                        if ((e.target as HTMLElement).closest("input, textarea")) return;
                        e.preventDefault();
                        e.stopPropagation();
                        setTileMenu({
                          tileId,
                          x: Math.min(e.clientX, window.innerWidth - 210),
                          y: Math.min(e.clientY, window.innerHeight - 240)
                        });
                      }}
                      class={`home-tile relative flex flex-col overflow-hidden border p-3.5 transition-all duration-150 ${surfaceClass()} ${tileTextClass()} ${alignClass()} ${
                        customizing() ? "ring-1 ring-white/15 focus:ring-2 focus:ring-[var(--par-accent)]" : ""
                      } ${isDraggingThis() ? "opacity-60 z-20" : ""}`}
                      style={{
                        "grid-column": `${t().x + 1} / span ${t().w}`,
                        "grid-row": `${t().y + 1} / span ${t().h}`,
                        "border-radius": `${data()?.style.cornerSize ?? 16}px`,
                        "background-color":
                          (t().style?.surface ?? "glass") === "glass"
                            ? `color-mix(in srgb, var(--par-surface-1) ${Math.round(glassAlpha() * 100)}%, transparent)`
                            : undefined,
                        ...(t().style?.accent
                          ? { "--par-accent": t().style.accent, "border-color": `${t().style.accent}55` }
                          : {})
                      }}
                    >
                      <Show when={customizing()}>
                        <div class="mb-1.5 flex w-full items-center justify-between gap-1 border-b border-[var(--par-border)] pb-1">
                          <button
                            type="button"
                            class="flex cursor-grab items-center gap-1 text-xs font-medium text-par-text-2 active:cursor-grabbing"
                            onPointerDown={(e) => startPointerAction(e, t(), "move")}
                            title="Drag to move (or use arrow keys)"
                          >
                            <GripVertical size={13} />
                            <span>{t().style?.title || getWidgetMeta(t().type).name}</span>
                          </button>
                          <div class="flex items-center gap-0.5">
                            <button
                              type="button"
                              class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                              onClick={() => duplicateTile(t())}
                              title="Duplicate"
                            >
                              <Copy size={12} />
                            </button>
                            <button
                              type="button"
                              class="rounded p-1 text-par-text-3 hover:bg-white/10 hover:text-par-text-1"
                              onClick={() => {
                                setGalleryOpen(false);
                                setStyleOpen(false);
                                setEditingTileId(tileId);
                              }}
                              title="Widget settings"
                            >
                              <Settings2 size={12} />
                            </button>
                            <button
                              type="button"
                              class="rounded p-1 text-par-text-3 hover:bg-rose-500/20 hover:text-rose-300"
                              onClick={() => removeTile(tileId)}
                              title="Remove widget"
                            >
                              <Trash2 size={12} />
                            </button>
                          </div>
                        </div>
                      </Show>

                      <Show when={!customizing() && t().style?.showTitle && t().style?.title}>
                        <div class="mb-1.5 w-full text-xs font-semibold text-par-text-2 truncate" dir="auto">
                          {t().style.title}
                        </div>
                      </Show>

                      <div class={`min-h-0 w-full flex-1 ${customizing() ? "pointer-events-none select-none opacity-85" : ""}`}>
                        <ErrorBoundary
                          fallback={(_, reset) => (
                            <div class="flex h-full flex-col items-center justify-center gap-2 text-center text-xs text-par-text-3">
                              <span>This widget ran into a problem.</span>
                              <div class="flex gap-1.5">
                                <button type="button" class="rounded bg-white/10 px-2 py-1 text-par-text-1" onClick={reset}>
                                  Reset
                                </button>
                                <button type="button" class="rounded bg-rose-500/20 px-2 py-1 text-rose-300" onClick={() => removeTile(tileId)}>
                                  Remove
                                </button>
                              </div>
                            </div>
                          )}
                        >
                          <Switch fallback={<div class="text-xs text-par-text-3">Unknown widget: {t().type}</div>}>
                            <Match when={t().type === "meetings"}><MeetingsWidget {...calProps} /></Match>
                            <Match when={t().type === "agenda"}><AgendaWidget {...calProps} /></Match>
                            <Match when={t().type === "month"}><MonthWidget {...calProps} /></Match>
                            <Match when={t().type === "search"}><SearchWidget {...commonProps} /></Match>
                            <Match when={t().type === "shortcuts"}><ShortcutsWidget {...commonProps} /></Match>
                            <Match when={t().type === "clock"}><ClockWidget {...commonProps} /></Match>
                            <Match when={t().type === "world-clocks"}><WorldClocksWidget {...commonProps} /></Match>
                            <Match when={t().type === "todo"}><TodoWidget {...commonProps} /></Match>
                            <Match when={t().type === "notes"}><NotesWidget {...commonProps} /></Match>
                            <Match when={t().type === "focus"}><FocusTimerWidget {...commonProps} /></Match>
                            <Match when={t().type === "countdown"}><CountdownWidget {...commonProps} /></Match>
                            <Match when={t().type === "ask-ai"}><AskAiWidget {...commonProps} /></Match>
                            <Match when={t().type === "continue"}><ContinueWidget {...commonProps} /></Match>
                            <Match when={t().type === "downloads"}><DownloadsWidget {...commonProps} /></Match>
                            <Match when={t().type === "greeting"}><GreetingWidget {...commonProps} /></Match>
                            <Match when={t().type === "calculator"}><CalculatorWidget /></Match>
                            <Match when={t().type === "day-progress"}><DayProgressWidget {...commonProps} /></Match>
                            <Match when={t().type === "quote"}><QuoteWidget {...commonProps} /></Match>
                            <Match when={t().type === "habits"}><HabitsWidget {...commonProps} /></Match>
                            <Match when={t().type === "par-status"}><ParStatusWidget {...commonProps} /></Match>
                          </Switch>
                        </ErrorBoundary>
                      </div>

                      {/* Corner resize handle in Customize mode */}
                      <Show when={customizing()}>
                        <div
                          class="absolute bottom-1 right-1 h-4 w-4 cursor-nwse-resize rounded-br-lg border-b-2 border-r-2 border-white/40 hover:border-[var(--par-accent)]"
                          onPointerDown={(e) => startPointerAction(e, t(), "resize")}
                          title="Drag corner to resize (or Shift + arrows)"
                        />
                      </Show>
                    </div>
                  )}
                </Show>
              );
            }}
          </For>
        </div>

        <Show when={activeTileIds().length === 0}>
          <div class="mt-16 flex flex-col items-center justify-center gap-3 text-center">
            <p class="text-sm text-par-text-2">This Home page is empty.</p>
            <button
              type="button"
              class="rounded-full bg-[var(--par-accent)] px-4 py-2 text-xs font-medium text-[var(--par-on-accent)]"
              onClick={() => {
                setCustomizing(true);
                setGalleryOpen(true);
              }}
            >
              Add your first widget
            </button>
          </div>
        </Show>
      </div>

      {/* Right-click context menu on tiles */}
      <Show when={tileMenu()}>
        {(menu) => {
          const targetTile = () => activeTiles().find((t) => t.id === menu().tileId);
          return (
            <div
              class="par-menu par-glass-live fixed z-50 w-56"
              role="menu"
              style={{ left: `${menu().x}px`, top: `${menu().y}px` }}
              onPointerDown={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                role="menuitem"
                class="par-menu-item"
                onClick={() => {
                  setCustomizing(true);
                  setGalleryOpen(false);
                  setStyleOpen(false);
                  setEditingTileId(menu().tileId);
                  setTileMenu(null);
                }}
              >
                <span class="par-menu-ico"><Settings2 size={14} /></span>
                <span class="par-menu-text">Widget settings</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="par-menu-item"
                onClick={() => {
                  const t = targetTile();
                  if (t) duplicateTile(t);
                  setTileMenu(null);
                }}
              >
                <span class="par-menu-ico"><Copy size={14} /></span>
                <span class="par-menu-text">Duplicate tile</span>
              </button>
              <div class="par-menu-sep" role="separator" />
              <div class="par-menu-label">Resize</div>
              <div class="par-tile-resize-group" role="group" aria-label="Resize tile">
                <For each={Object.entries(SIZE_PRESETS)}>
                  {([key, preset]) => {
                    const isCurrent = () => {
                      const t = targetTile();
                      return Boolean(t && t.w === preset.w && t.h === preset.h);
                    };
                    return (
                      <button
                        type="button"
                        class="par-tile-resize-btn"
                        aria-pressed={isCurrent()}
                        data-active={isCurrent() ? "true" : undefined}
                        onClick={() => {
                          const t = targetTile();
                          if (t) applyPresetSize(t, key);
                          setTileMenu(null);
                        }}
                      >
                        {preset.label}
                      </button>
                    );
                  }}
                </For>
              </div>
              <div class="par-menu-sep" role="separator" />
              <button
                type="button"
                role="menuitem"
                class="par-menu-item danger"
                onClick={() => {
                  removeTile(menu().tileId);
                  setTileMenu(null);
                }}
              >
                <span class="par-menu-ico"><Trash2 size={14} /></span>
                <span class="par-menu-text">Remove tile</span>
              </button>
            </div>
          );
        }}
      </Show>

      {/* Widget Gallery Drawer */}
      <Show when={galleryOpen()}>
        <div class="home-drawer par-glass-live fixed right-4 top-16 bottom-4 z-30 flex w-80 flex-col rounded-2xl p-4">
          <div class="mb-3 flex items-center justify-between">
            <h2 class="text-sm font-semibold text-par-text-1">Widget gallery</h2>
            <button type="button" class="rounded p-1 text-par-text-3 hover:bg-white/10" onClick={() => setGalleryOpen(false)}>
              <X size={15} />
            </button>
          </div>
          <input
            class="mb-2 w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
            placeholder="Search widgets..."
            value={galleryQuery()}
            onInput={(e) => setGalleryQuery(e.currentTarget.value)}
          />
          <div class="mb-2 flex items-center justify-between text-xs text-par-text-3">
            <span>Size to add</span>
            <div class="flex gap-1">
              <For each={[
                { id: "default", label: "Auto" },
                { id: "s", label: "S" },
                { id: "m", label: "M" },
                { id: "l", label: "L" }
              ] as const}>
                {(sz) => (
                  <button
                    type="button"
                    class={`rounded px-2 py-0.5 text-xs ${
                      gallerySizePreset() === sz.id ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2 hover:bg-white/10"
                    }`}
                    onClick={() => setGallerySizePreset(sz.id)}
                  >
                    {sz.label}
                  </button>
                )}
              </For>
            </div>
          </div>
          <div class="mb-3 flex flex-wrap gap-1">
            <For each={["All", "Calendar", "Productivity", "Browser", "Time", "AI"] as const}>
              {(cat) => (
                <button
                  type="button"
                  class={`rounded-full px-2.5 py-0.5 text-xs ${
                    galleryCat() === cat ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2 hover:bg-white/10"
                  }`}
                  onClick={() => setGalleryCat(cat)}
                >
                  {cat}
                </button>
              )}
            </For>
          </div>
          <div class="par-scroll flex-1 space-y-2 overflow-y-auto pr-0.5">
            <For each={filteredGallery()}>
              {(w) => (
                <div
                  draggable={true}
                  onDragStart={() => setGalleryDragType(w.type)}
                  onDragEnd={() => setGalleryDragType(null)}
                  class="rounded-xl border border-[var(--par-border)] bg-[var(--par-glass-1)] p-3 hover:bg-[var(--par-glass-2)] transition cursor-grab active:cursor-grabbing"
                >
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-xs font-semibold text-par-text-1">{w.name}</span>
                    <div class="flex items-center gap-1">
                      <span class="rounded bg-[var(--par-glass-2)] px-1.5 py-0.5 text-xs text-par-text-3">
                        {w.defaultW}×{w.defaultH}
                      </span>
                      <button
                        type="button"
                        class="rounded-md bg-[var(--par-accent)] px-2.5 py-0.5 text-xs font-medium text-[var(--par-on-accent)]"
                        onClick={() => addWidget(w.type)}
                      >
                        Add
                      </button>
                    </div>
                  </div>
                  <p class="mt-1 text-xs text-par-text-3 leading-snug">{w.description}</p>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>

      {/* Tile Settings Drawer */}
      <Show when={editingTile()}>
        {(tile) => {
          const meta = () => getWidgetMeta(tile().type);
          return (
            <div class="home-drawer par-glass-live par-scroll fixed right-4 top-16 bottom-4 z-30 flex w-80 flex-col rounded-2xl p-4 overflow-y-auto space-y-3">
              <div class="flex items-center justify-between">
                <h2 class="text-sm font-semibold text-par-text-1">{meta().name} settings</h2>
                <button type="button" class="rounded p-1 text-par-text-3 hover:bg-white/10" onClick={() => setEditingTileId(null)}>
                  <X size={15} />
                </button>
              </div>

              <div class="space-y-1.5">
                <div class="flex items-center justify-between">
                  <span class="text-xs font-medium text-par-text-3">Tile title</span>
                  <label class="flex items-center gap-1.5 text-xs text-par-text-2">
                    <input
                      type="checkbox"
                      checked={Boolean(tile().style?.showTitle)}
                      onChange={(e) =>
                        updateTile(tile().id, (t) => ({ ...t, style: { ...t.style, showTitle: e.currentTarget.checked } }))
                      }
                    />
                    <span>Show</span>
                  </label>
                </div>
                <input
                  class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                  placeholder={meta().name}
                  value={tile().style?.title ?? ""}
                  onInput={(e) =>
                    updateTile(tile().id, (t) => ({
                      ...t,
                      style: { ...t.style, title: e.currentTarget.value, showTitle: true }
                    }), false)
                  }
                  dir="auto"
                />
              </div>

              <div class="space-y-1.5">
                <div class="text-xs font-medium text-par-text-3">Size</div>
                <div class="flex flex-wrap gap-1">
                  <For each={Object.entries(SIZE_PRESETS)}>
                    {([key, preset]) => (
                      <button
                        type="button"
                        class="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-xs text-par-text-2 hover:bg-white/15"
                        onClick={() => applyPresetSize(tile(), key)}
                      >
                        {preset.label}
                      </button>
                    )}
                  </For>
                </div>
              </div>

              <div class="space-y-1.5">
                <div class="text-xs font-medium text-par-text-3">Surface</div>
                <div class="flex gap-1">
                  <For each={["glass", "solid", "clear"] as const}>
                    {(surf) => (
                      <button
                        type="button"
                        class={`flex-1 rounded-lg px-2 py-1 text-xs capitalize ${
                          (tile().style?.surface ?? "glass") === surf
                            ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium"
                            : "bg-white/5 text-par-text-2 hover:bg-white/10"
                        }`}
                        onClick={() =>
                          updateTile(tile().id, (t) => ({ ...t, style: { ...t.style, surface: surf } }))
                        }
                      >
                        {surf}
                      </button>
                    )}
                  </For>
                </div>
              </div>

              <div class="space-y-1.5">
                <div class="text-xs font-medium text-par-text-3">Tile accent</div>
                <div class="flex items-center gap-1.5">
                  <For each={TILE_ACCENTS}>
                    {(col) => (
                      <button
                        type="button"
                        class={`h-5 w-5 rounded-full border ${
                          (tile().style?.accent ?? "") === col ? "border-white scale-110" : "border-white/20 opacity-75"
                        }`}
                        style={{ background: col || "var(--par-surface-2)" }}
                        title={col || "Follow theme"}
                        onClick={() =>
                          updateTile(tile().id, (t) => ({ ...t, style: { ...t.style, accent: col } }))
                        }
                      />
                    )}
                  </For>
                </div>
              </div>

              <div class="grid grid-cols-2 gap-2">
                <div class="space-y-1">
                  <div class="text-xs font-medium text-par-text-3">Text size</div>
                  <div class="flex gap-1">
                    <For each={["sm", "md", "lg"] as const}>
                      {(sz) => (
                        <button
                          type="button"
                          class={`flex-1 rounded-lg py-1 text-xs uppercase ${
                            (tile().style?.textSize ?? "md") === sz
                              ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium"
                              : "bg-white/5 text-par-text-2"
                          }`}
                          onClick={() =>
                            updateTile(tile().id, (t) => ({ ...t, style: { ...t.style, textSize: sz } }))
                          }
                        >
                          {sz}
                        </button>
                      )}
                    </For>
                  </div>
                </div>
                <div class="space-y-1">
                  <div class="text-xs font-medium text-par-text-3">Alignment</div>
                  <div class="flex gap-1">
                    <For each={["left", "center"] as const}>
                      {(al) => (
                        <button
                          type="button"
                          class={`flex-1 rounded-lg py-1 text-xs capitalize ${
                            (tile().style?.align ?? "left") === al
                              ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium"
                              : "bg-white/5 text-par-text-2"
                          }`}
                          onClick={() =>
                            updateTile(tile().id, (t) => ({ ...t, style: { ...t.style, align: al } }))
                          }
                        >
                          {al}
                        </button>
                      )}
                    </For>
                  </div>
                </div>
              </div>

              <For each={meta().configSchema}>
                {(field) => (
                  <div class="space-y-1">
                    <label class="block text-xs text-par-text-2">{field.label}</label>
                    <Show when={field.type === "boolean"}>
                      <input
                        type="checkbox"
                        checked={
                          field.defaultValue
                            ? tile().config[field.key] !== false
                            : Boolean(tile().config[field.key])
                        }
                        onChange={(e) =>
                          updateTile(tile().id, (t) => ({
                            ...t,
                            config: { ...t.config, [field.key]: e.currentTarget.checked }
                          }))
                        }
                      />
                    </Show>
                    <Show when={field.type === "text"}>
                      <input
                        class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                        placeholder={field.placeholder}
                        value={String(tile().config[field.key] ?? "")}
                        onInput={(e) =>
                          updateTile(tile().id, (t) => ({
                            ...t,
                            config: { ...t.config, [field.key]: e.currentTarget.value }
                          }), false)
                        }
                        dir="auto"
                      />
                    </Show>
                    <Show when={field.type === "textarea"}>
                      <textarea
                        rows={4}
                        class="w-full resize-y rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                        placeholder={field.placeholder}
                        value={String(tile().config[field.key] ?? "")}
                        onInput={(e) =>
                          updateTile(tile().id, (t) => ({
                            ...t,
                            config: { ...t.config, [field.key]: e.currentTarget.value }
                          }), false)
                        }
                        dir="auto"
                      />
                    </Show>
                    <Show when={field.type === "number"}>
                      <input
                        type="number"
                        min={field.min}
                        max={field.max}
                        class="w-full rounded-lg border border-[var(--par-border)] bg-[var(--par-input-bg)] px-2.5 py-1.5 text-xs text-par-text-1 outline-none"
                        value={String(tile().config[field.key] ?? field.min ?? 1)}
                        onInput={(e) =>
                          updateTile(tile().id, (t) => ({
                            ...t,
                            config: { ...t.config, [field.key]: Number(e.currentTarget.value) }
                          }), false)
                        }
                      />
                    </Show>
                    <Show when={field.type === "select"}>
                      <div class="flex flex-wrap gap-1">
                        <For each={field.options ?? []}>
                          {(opt) => (
                            <button
                              type="button"
                              class={`rounded-lg px-2.5 py-1 text-xs ${
                                String(tile().config[field.key] ?? field.options?.[0]?.value) === opt.value
                                  ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium"
                                  : "bg-white/5 text-par-text-2 hover:bg-white/10"
                              }`}
                              onClick={() =>
                                updateTile(tile().id, (t) => ({
                                  ...t,
                                  config: { ...t.config, [field.key]: opt.value }
                                }))
                              }
                            >
                              {opt.label}
                            </button>
                          )}
                        </For>
                      </div>
                    </Show>
                  </div>
                )}
              </For>
            </div>
          );
        }}
      </Show>

      {/* Whole-Home Style Drawer */}
      <Show when={styleOpen() && data()}>
        <div class="home-drawer par-glass-live par-scroll fixed right-4 top-16 bottom-4 z-30 flex w-80 flex-col rounded-2xl p-4 overflow-y-auto space-y-3">
          <div class="flex items-center justify-between">
            <h2 class="text-sm font-semibold text-par-text-1">Home style</h2>
            <button type="button" class="rounded p-1 text-par-text-3 hover:bg-white/10" onClick={() => setStyleOpen(false)}>
              <X size={15} />
            </button>
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Background</div>
            <div class="grid grid-cols-2 gap-1">
              <For each={["feathers", "solid", "gradient", "image"] as const}>
                {(bg) => (
                  <button
                    type="button"
                    class={`rounded-lg px-2 py-1.5 text-xs capitalize ${
                      data()!.style.background === bg ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => {
                      if (bg === "image" && !data()!.style.imagePath) {
                        void pickBackgroundImage();
                      } else {
                        commitData((d) => { d.style.background = bg; return d; });
                      }
                    }}
                  >
                    {bg === "image" ? "Picture" : bg}
                  </button>
                )}
              </For>
            </div>
            <Show when={data()!.style.background === "image"}>
              <button
                type="button"
                class="flex w-full items-center justify-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1.5 text-xs text-par-text-1 hover:bg-white/10"
                onClick={() => void pickBackgroundImage()}
              >
                <ImageIcon size={13} /> Choose picture...
              </button>
              <div class="space-y-1">
                <div class="flex justify-between text-xs text-par-text-2">
                  <span>Picture blur</span>
                  <span>{data()!.style.blur}px</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={24}
                  value={data()!.style.blur}
                  onInput={(e) => commitData((d) => { d.style.blur = Number(e.currentTarget.value); return d; }, false)}
                  class="par-range w-full"
                />
              </div>
              <div class="space-y-1">
                <div class="flex justify-between text-xs text-par-text-2">
                  <span>Picture dim</span>
                  <span>{data()!.style.dim}%</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={80}
                  value={data()!.style.dim}
                  onInput={(e) => commitData((d) => { d.style.dim = Number(e.currentTarget.value); return d; }, false)}
                  class="par-range w-full"
                />
              </div>
            </Show>
          </div>

          <div class="space-y-1">
            <div class="flex justify-between text-xs text-par-text-2">
              <span>Glass strength</span>
              <span>{data()!.style.tileGlass}%</span>
            </div>
            <input
              type="range"
              min={15}
              max={95}
              value={data()!.style.tileGlass}
              onInput={(e) => commitData((d) => { d.style.tileGlass = Number(e.currentTarget.value); return d; }, false)}
              class="par-range w-full"
            />
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Density</div>
            <div class="grid grid-cols-3 gap-1">
              <For each={[
                { label: "Compact", h: 68 },
                { label: "Normal", h: 84 },
                { label: "Roomy", h: 104 }
              ]}>
                {(dOpt) => (
                  <button
                    type="button"
                    class={`rounded-lg py-1 text-xs ${
                      data()!.style.rowHeight === dOpt.h ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => commitData((d) => { d.style.rowHeight = dOpt.h; return d; })}
                  >
                    {dOpt.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Content width</div>
            <div class="grid grid-cols-4 gap-1">
              <For each={["compact", "normal", "wide", "full"] as const}>
                {(w) => (
                  <button
                    type="button"
                    class={`rounded-lg py-1 text-xs capitalize ${
                      data()!.style.contentWidth === w ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => commitData((d) => { d.style.contentWidth = w; return d; })}
                  >
                    {w}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="space-y-1.5">
            <div class="text-xs font-medium text-par-text-3">Text size</div>
            <div class="grid grid-cols-3 gap-1">
              <For each={[
                { id: "sm", label: "Small" },
                { id: "md", label: "Normal" },
                { id: "lg", label: "Large" }
              ] as const}>
                {(ts) => (
                  <button
                    type="button"
                    class={`rounded-lg py-1 text-xs ${
                      data()!.style.textSize === ts.id ? "bg-[var(--par-accent)] text-[var(--par-on-accent)] font-medium" : "bg-white/5 text-par-text-2"
                    }`}
                    onClick={() => commitData((d) => { d.style.textSize = ts.id; return d; })}
                  >
                    {ts.label}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="space-y-1">
            <div class="flex justify-between text-xs text-par-text-2">
              <span>Tile corner size</span>
              <span>{data()!.style.cornerSize}px</span>
            </div>
            <input
              type="range"
              min={6}
              max={28}
              value={data()!.style.cornerSize}
              onInput={(e) => commitData((d) => { d.style.cornerSize = Number(e.currentTarget.value); return d; }, false)}
              class="par-range w-full"
            />
          </div>

          <div class="space-y-1">
            <div class="flex justify-between text-xs text-par-text-2">
              <span>Grid gap</span>
              <span>{data()!.style.gap}px</span>
            </div>
            <input
              type="range"
              min={6}
              max={28}
              value={data()!.style.gap}
              onInput={(e) => commitData((d) => { d.style.gap = Number(e.currentTarget.value); return d; }, false)}
              class="par-range w-full"
            />
          </div>

          <label class="flex items-center justify-between text-xs text-par-text-2 pt-1">
            <span>Leave empty spaces</span>
            <input
              type="checkbox"
              checked={data()!.style.leaveEmptySpaces}
              onChange={(e) => commitData((d) => { d.style.leaveEmptySpaces = e.currentTarget.checked; return d; })}
            />
          </label>
        </div>
      </Show>

      {/* Export / Import popover */}
      <Show when={exportModalOpen()}>
        <div class="home-drawer par-glass-live fixed right-4 top-16 z-30 w-80 rounded-2xl p-4 space-y-3 text-xs">
          <div class="flex items-center justify-between">
            <span class="font-semibold text-par-text-1">Export or import Home</span>
            <button type="button" onClick={() => setExportModalOpen(false)}><X size={14} /></button>
          </div>
          <label class="flex items-center gap-2 text-par-text-2">
            <input
              type="checkbox"
              checked={exportIncludePrivate()}
              onChange={(e) => setExportIncludePrivate(e.currentTarget.checked)}
            />
            <span>Include personal data (shortcuts, notes, to-dos, pictures; calendar links are never exported)</span>
          </label>
          <div class="flex gap-2">
            <button type="button" class="flex-1 rounded-lg bg-[var(--par-accent)] px-3 py-1.5 font-medium text-[var(--par-on-accent)]" onClick={doExport}>
              Copy export JSON
            </button>
            <button type="button" class="flex items-center gap-1 rounded-lg border border-white/15 px-3 py-1.5 text-par-text-1" onClick={doImportFromClipboard}>
              <Upload size={12} /> Import
            </button>
          </div>
          <Show when={exportStatus()}>
            <div class="text-xs text-par-text-3">{exportStatus()}</div>
          </Show>
        </div>
      </Show>
    </div>
  );
}
