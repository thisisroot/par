import { createEffect, createSignal, onCleanup } from "solid-js";
import type { ParSettings, TabInfo } from "../../../protocol";
import {
  buildAddressSuggestions,
  engineDisplayName,
  safeDisplayUrl,
  type SuggestRow,
  type SuggestShortcutInput,
  type VisitRecord,
} from "./addressSuggest";
import {
  closePopover,
  listVisits,
  openPopover,
  removeVisit,
} from "./bridge";

const visitCacheInvalidators = new Set<() => void>();
export function invalidateAddressSuggestVisitsCache(): void {
  for (const fn of visitCacheInvalidators) {
    try {
      fn();
    } catch {
      // ignore
    }
  }
}

export const ADDRESS_SUGGEST_POPOVER_ID = "address-suggest";

// Global action listener registry so App.tsx's single listenPopoverAction routes clicks here.
let activeSuggestActionHandler: ((actionId: string) => void) | null = null;
export function dispatchAddressSuggestAction(actionId: string): void {
  activeSuggestActionHandler?.(actionId);
}

let globalSuggestContext: AddressSuggestContext | null = null;
export function setGlobalAddressSuggestContext(ctx: AddressSuggestContext): void {
  globalSuggestContext = ctx;
}
export function getGlobalAddressSuggestContext(): AddressSuggestContext | null {
  return globalSuggestContext;
}

export interface AddressSuggestContext {
  settings: () => ParSettings;
  workspaceId: () => string;
  profileKey: () => string;
  activeTabId: () => string;
  theme: () => "dark" | "light";
  accent: () => string;
  openTabs: () => TabInfo[];
  pinnedAndShortcuts: () => SuggestShortcutInput[];
  onNavigate: (
    urlOrQuery: string,
    opts?: { newTab?: boolean; background?: boolean; typed?: boolean }
  ) => void;
  onSwitchTab: (tabId: string) => void;
  onAskAi: (prompt: string) => void;
}

export interface UseAddressSuggestOptions {
  context: AddressSuggestContext;
  getAnchorEl: () => HTMLElement | undefined;
  getInputEl: () => HTMLInputElement | undefined;
  getDisplayValue: () => string;
  setDisplayValue: (v: string) => void;
  getPageUrl: () => string;
  isHomeBox?: boolean;
}

export function useAddressSuggest(opts: UseAddressSuggestOptions) {
  const [rows, setRows] = createSignal<SuggestRow[]>([]);
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const [open, setOpen] = createSignal(false);
  const [announcement, setAnnouncement] = createSignal("");

  let visitsCache: VisitRecord[] = [];
  let visitsLoadedForWs = "";
  let typedText = "";
  let inlineSuffix = "";
  let suppressInline = false;
  let composing = false;
  let escStage = 0; // 0 = normal, 1 = list closed & typed restored
  let blurTimer = 0;
  let lastEvalMs = 0;
  let suppressFocusSuggestUntil = 0;

  // Expose perf metric for automated checks
  const perfStats = { lastMatchMs: 0, maxMatchMs: 0, lastTotalMs: 0 };
  (window as unknown as Record<string, unknown>).__parSuggestPerf = perfStats;

  const dropCache = () => {
    visitsCache = [];
    visitsLoadedForWs = "";
  };
  visitCacheInvalidators.add(dropCache);

  createEffect(() => {
    // Drop cached visits immediately when workspace, profile, or rememberVisits changes
    opts.context.workspaceId();
    opts.context.profileKey();
    const remember = opts.context.settings().general.rememberVisits;
    if (remember === false) {
      dropCache();
    } else {
      dropCache();
    }
  });

  const ensureVisitsLoaded = async (force = false) => {
    if (opts.context.settings().general.rememberVisits === false) {
      dropCache();
      return;
    }
    const wsId = opts.context.workspaceId();
    if (!force && visitsLoadedForWs === wsId) return;
    try {
      const fresh = await listVisits(wsId);
      // Only commit if still on same workspace and rememberVisits is still enabled
      if (
        opts.context.workspaceId() === wsId &&
        opts.context.settings().general.rememberVisits !== false
      ) {
        visitsCache = fresh;
        visitsLoadedForWs = wsId;
      }
    } catch {
      visitsCache = [];
    }
  };

  const closeList = (reason = "close") => {
    if (blurTimer) {
      window.clearTimeout(blurTimer);
      blurTimer = 0;
    }
    if (open()) {
      setOpen(false);
      setRows([]);
      setSelectedIndex(0);
      if (activeSuggestActionHandler === handlePopoverAction) {
        activeSuggestActionHandler = null;
      }
      void closePopover(reason, { id: ADDRESS_SUGGEST_POPOVER_ID });
    }
  };

  const buildCurrent = (query: string, emptyFocused: boolean, allowInline: boolean) => {
    const s = opts.context.settings();
    const t0 = performance.now();
    const res = buildAddressSuggestions({
      query,
      emptyFocused,
      allowInline: allowInline && s.general.inlineAutocomplete !== false,
      activeTabId: opts.context.activeTabId(),
      searchEngineName: engineDisplayName(s.general.searchEngine),
      searchKeywords: s.general.searchKeywords ?? [],
      openTabs: opts.context.openTabs().map((t) => ({
        id: t.id,
        title: t.title,
        url: t.url,
        pinned: t.pinned,
      })),
      pinnedAndShortcuts: opts.context.pinnedAndShortcuts(),
      visits: s.general.rememberVisits === false ? [] : visitsCache,
    });
    const dt = performance.now() - t0;
    perfStats.lastMatchMs = dt;
    if (dt > perfStats.maxMatchMs) perfStats.maxMatchMs = dt;
    return res;
  };

  const syncPopover = (nextRows: SuggestRow[], nextIdx: number) => {
    const s = opts.context.settings();
    if (s.general.suggestSites === false || nextRows.length === 0) {
      closeList("empty");
      return;
    }
    const anchor = opts.getAnchorEl();
    if (!anchor) return;
    const rect = anchor.getBoundingClientRect();
    if (rect.width <= 0) return;

    const margin = 8;
    const maxAllowedW = Math.max(180, window.innerWidth - margin * 2);
    const popWidth = Math.round(Math.min(maxAllowedW, Math.max(380, rect.width)));
    const popX = Math.round(
      Math.max(margin, Math.min(rect.left, window.innerWidth - popWidth - margin))
    );
    const popY = Math.round(rect.bottom + 6);

    const mainCount = nextRows.filter((r) => r.kind !== "ai").length;
    const hasAi = nextRows.some((r) => r.kind === "ai");
    const estHeight = 12 + mainCount * 40 + (hasAi ? 11 + 40 : 0);

    const theme = opts.context.theme();
    activeSuggestActionHandler = handlePopoverAction;
    setOpen(true);

    const t0 = performance.now();
    void openPopover(
      ADDRESS_SUGGEST_POPOVER_ID,
      popX,
      popY,
      popWidth,
      Math.min(420, Math.max(48, estHeight)),
      {
        id: ADDRESS_SUGGEST_POPOVER_ID,
        kind: "address-suggest",
        role: "listbox",
        items: [],
        suggestRows: nextRows,
        suggestSelectedIndex: nextIdx,
        theme,
        accent: opts.context.accent(),
        glassStrength: s.appearance.glassStrength,
        reduceTransparency: s.appearance.reduceTransparency,
        cornerRadius: s.appearance.cornerRadius,
        motion: s.appearance.motion,
        width: popWidth,
        maxHeight: 420,
        anchorX: popX,
        anchorY: popY,
      },
      true // noFocus = true (never steal caret, update in place)
    ).then(() => {
      lastEvalMs = performance.now() - t0;
      perfStats.lastTotalMs = lastEvalMs;
    });
  };

  const executeRow = (row: SuggestRow, navOpts?: { newTab?: boolean; background?: boolean }) => {
    closeList("select");
    opts.getInputEl()?.blur();
    if (row.kind === "ai") {
      const q = (row.query || typedText).trim();
      if (q) opts.context.onAskAi(q);
      return;
    }
    if (row.kind === "tab" && row.tabId && !navOpts?.newTab) {
      opts.context.onSwitchTab(row.tabId);
      return;
    }
    if (row.url) {
      opts.context.onNavigate(row.url, { ...navOpts, typed: row.kind !== "search" });
      return;
    }
    if (row.query) {
      opts.context.onNavigate(row.query, navOpts);
    }
  };

  const handlePopoverAction = (actionId: string) => {
    if (blurTimer) {
      window.clearTimeout(blurTimer);
      blurTimer = 0;
    }
    if (actionId.startsWith("remove:")) {
      const visitUrl = actionId.slice("remove:".length);
      if (visitUrl) {
        visitsCache = visitsCache.filter((v) => v.url !== visitUrl);
        void removeVisit(visitUrl, opts.context.workspaceId());
        refreshForTyped(typedText, typedText.trim() === "", false);
      }
      return;
    }
    const isMiddle = actionId.startsWith("middle:");
    const rowId = isMiddle
      ? actionId.slice("middle:".length)
      : actionId.startsWith("open:")
        ? actionId.slice("open:".length)
        : actionId;
    const target = rows().find((r) => r.id === rowId);
    if (target) {
      executeRow(target, isMiddle ? { newTab: true, background: true } : undefined);
    }
  };

  const refreshForTyped = (value: string, emptyFocused: boolean, allowInline: boolean) => {
    typedText = value;
    escStage = 0;
    const input = opts.getInputEl();
    const caretAtEnd =
      !input ||
      (input.selectionStart === value.length && input.selectionEnd === value.length);
    const canInline = allowInline && !suppressInline && !composing && caretAtEnd && !/\s/.test(value);

    const res = buildCurrent(value, emptyFocused, canInline);
    inlineSuffix = res.inlineCompletion;
    setRows(res.rows);
    setSelectedIndex(0);
    setAnnouncement(res.rows.length > 0 ? `${res.rows.length} suggestions available` : "");

    if (canInline && res.inlineCompletion && input) {
      const completed = value + res.inlineCompletion;
      opts.setDisplayValue(completed);
      input.value = completed;
      try {
        input.setSelectionRange(value.length, completed.length);
      } catch {
        // ignore
      }
    }

    if (res.rows.length > 0) {
      syncPopover(res.rows, 0);
    } else {
      closeList("empty");
    }
  };

  const onMouseDown = (e: MouseEvent) => {
    if (e.button === 2 || (e.buttons & 2) !== 0) {
      suppressFocusSuggestUntil = performance.now() + 800;
      closeList("contextmenu");
      return;
    }
    if (e.button === 0) {
      suppressFocusSuggestUntil = 0;
    }
  };

  const onContextMenu = () => {
    suppressFocusSuggestUntil = performance.now() + 800;
    closeList("contextmenu");
  };

  const onFocus = () => {
    if (blurTimer) {
      window.clearTimeout(blurTimer);
      blurTimer = 0;
    }
    if (performance.now() < suppressFocusSuggestUntil) {
      return;
    }
    // Refresh visits on every focus so newly visited pages appear without restart
    // and cleared visits vanish immediately.
    void ensureVisitsLoaded(true).then(() => {
      if (performance.now() < suppressFocusSuggestUntil) return;
      const input = opts.getInputEl();
      if (!input || document.activeElement !== input) return;
      const cur = opts.getDisplayValue();
      // Empty focused bar (Home or cleared text) -> show up to 6 pinned & most used sites.
      // When a page address is selected and nothing is typed yet -> NO list.
      if (!cur.trim() && escStage === 0) {
        refreshForTyped("", true, false);
      } else if (typedText.trim() && !composing && open()) {
        // User started typing while visits were loading: refresh list rows without disturbing caret/selection
        const res = buildCurrent(typedText, false, Boolean(inlineSuffix) && !suppressInline);
        setRows(res.rows);
        if (res.rows.length > 0) {
          syncPopover(res.rows, Math.min(selectedIndex(), res.rows.length - 1));
        }
      }
    });
  };

  const onBlur = () => {
    if (blurTimer) window.clearTimeout(blurTimer);
    // Short grace period so a click on a popover row handles selection first
    blurTimer = window.setTimeout(() => {
      blurTimer = 0;
      closeList("blur");
    }, 140);
  };

  const onInput = (e: InputEvent & { currentTarget: HTMLInputElement }) => {
    suppressFocusSuggestUntil = 0;
    const val = e.currentTarget.value;
    opts.setDisplayValue(val);
    const inputType = e.inputType || "";
    const isDelete = inputType.startsWith("delete");
    const isPaste = inputType === "insertFromPaste" || inputType === "insertFromDrop";
    if (isDelete || isPaste) {
      suppressInline = true;
    } else if (inputType.startsWith("insert")) {
      suppressInline = false;
    }
    const isEmpty = !val.trim();
    refreshForTyped(val, isEmpty, !isDelete && !isPaste);
  };

  const onPaste = () => {
    suppressInline = true;
  };

  const onCompositionStart = () => {
    composing = true;
    suppressInline = true;
  };

  const onCompositionEnd = (e: CompositionEvent & { currentTarget: HTMLInputElement }) => {
    composing = false;
    const val = e.currentTarget.value;
    opts.setDisplayValue(val);
    refreshForTyped(val, !val.trim(), false);
  };

  const onKeyDown = (e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
    const list = rows();
    const isOpen = open() && list.length > 0;

    if (e.key === "Backspace" || e.key === "Delete") {
      if (e.shiftKey && e.key === "Delete" && isOpen) {
        const curRow = list[selectedIndex()];
        if (curRow?.removable && (curRow.visitUrl || curRow.url)) {
          e.preventDefault();
          handlePopoverAction(`remove:${curRow.visitUrl ?? curRow.url}`);
          return;
        }
      }
      suppressInline = true;
      inlineSuffix = "";
      return;
    }

    if (e.key === "Tab" && inlineSuffix && !e.shiftKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      const input = opts.getInputEl();
      if (input) {
        const full = input.value;
        typedText = full;
        inlineSuffix = "";
        suppressInline = false;
        opts.setDisplayValue(full);
        input.setSelectionRange(full.length, full.length);
        refreshForTyped(full, false, false);
      }
      return;
    }

    if (e.key === "ArrowDown" && isOpen) {
      e.preventDefault();
      const next = (selectedIndex() + 1) % list.length;
      setSelectedIndex(next);
      const row = list[next];
      if (row) {
        const preview = row.kind === "ai" ? typedText : row.url ? safeDisplayUrl(row.url) : row.title;
        opts.setDisplayValue(preview);
        const input = opts.getInputEl();
        if (input) {
          input.value = preview;
          input.setSelectionRange(preview.length, preview.length);
        }
      }
      syncPopover(list, next);
      return;
    }

    if (e.key === "ArrowUp" && isOpen) {
      e.preventDefault();
      const next = (selectedIndex() - 1 + list.length) % list.length;
      setSelectedIndex(next);
      const row = list[next];
      if (row) {
        const preview = row.kind === "ai" ? typedText : row.url ? safeDisplayUrl(row.url) : row.title;
        opts.setDisplayValue(preview);
        const input = opts.getInputEl();
        if (input) {
          input.value = preview;
          input.setSelectionRange(preview.length, preview.length);
        }
      }
      syncPopover(list, next);
      return;
    }

    if (e.key === "Escape") {
      if (isOpen) {
        e.preventDefault();
        closeList("escape");
        opts.setDisplayValue(typedText);
        const input = opts.getInputEl();
        if (input) {
          input.value = typedText;
          input.setSelectionRange(typedText.length, typedText.length);
        }
        escStage = 1;
        return;
      }
      if (escStage === 1 || !opts.isHomeBox) {
        e.preventDefault();
        const pageUrl = opts.getPageUrl();
        const restored = pageUrl.startsWith("par://") ? "" : pageUrl;
        opts.setDisplayValue(restored);
        const input = opts.getInputEl();
        if (input) {
          input.value = restored;
          input.blur();
        }
        escStage = 0;
        return;
      }
    }

    if (e.key === "Enter" && !composing) {
      e.preventDefault();
      if (e.altKey) {
        const q = (typedText || opts.getDisplayValue()).trim();
        closeList("select");
        opts.getInputEl()?.blur();
        if (q) opts.context.onAskAi(q);
        return;
      }
      submitCurrent({ newTab: e.ctrlKey || e.metaKey });
    }
  };

  const submitCurrent = (navOpts?: { newTab?: boolean; background?: boolean }) => {
    const list = rows();
    if (open() && list.length > 0) {
      const chosen = list[selectedIndex()] ?? list[0];
      if (chosen) {
        executeRow(chosen, navOpts);
        return;
      }
    }
    // Synchronously evaluate so Enter ALWAYS opens the exact first row even if pressed before list appeared
    const rawVal = opts.getDisplayValue().trim();
    if (!rawVal) return;
    const baseQuery = typedText.trim() || rawVal;
    const res = buildCurrent(baseQuery, false, !suppressInline);
    if (res.rows.length > 0) {
      executeRow(res.rows[0], navOpts);
    } else {
      closeList("select");
      opts.context.onNavigate(rawVal, navOpts);
    }
  };

  const onWindowBlurOrResize = () => closeList("window");
  window.addEventListener("blur", onWindowBlurOrResize);
  window.addEventListener("resize", onWindowBlurOrResize);
  onCleanup(() => {
    visitCacheInvalidators.delete(dropCache);
    window.removeEventListener("blur", onWindowBlurOrResize);
    window.removeEventListener("resize", onWindowBlurOrResize);
    closeList("cleanup");
  });

  return {
    rows,
    selectedIndex,
    open,
    announcement,
    closeList,
    onMouseDown,
    onContextMenu,
    onFocus,
    onBlur,
    onInput,
    onPaste,
    onCompositionStart,
    onCompositionEnd,
    onKeyDown,
    submitCurrent,
    refreshVisits: () => void ensureVisitsLoaded(true),
  };
}
