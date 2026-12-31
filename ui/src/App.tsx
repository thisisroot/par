import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { Portal } from "solid-js/web";
import type {
  AiProviderKind,
  AiProviderStatus,
  DownloadItem,
  MotionPreset,
  ParSettings,
  TabErrorInfo,
  TabGroup,
  TabInfo,
  Workspace,
  WorkspaceStatePayload
} from "../../protocol";
import { TitleBar } from "./components/TitleBar";
import { clearRememberedModelForWorkspace } from "./lib/modelPicker";
import { VerticalTabs } from "./components/VerticalTabs";
import { OnboardingWizard } from "./components/OnboardingWizard";
import { AiSubpanel, type ActTaskUiState, type ChatMessage } from "./components/AiSubpanel";
import { HomeCanvas } from "./components/home/HomeCanvas";
import { SettingsPage, type SettingsSectionId } from "./components/SettingsPage";
import { DownloadsPage } from "./components/DownloadsPage";
import { DownloadsMenu, computeDownloadButtonStatus } from "./components/DownloadsPopover";
import { ErrorPage, resetRetryAttempts } from "./components/ErrorPage";
import { SourceViewer } from "./components/SourceViewer";
import {
  DEFAULT_DEV_OVERRIDES,
  QuickConsole,
  hasActiveDevOverrides,
  type DevOverrides
} from "./components/QuickConsole";
import { ConfirmDialog, Toast } from "./components/ui/Controls";
import { Menu } from "./components/ui/Menu";
import { TextPromptModal, WorkspaceModal } from "./components/WorkspaceModal";
import {
  DEFAULT_SETTINGS,
  actPauseTask,
  actRespondApproval,
  actRespondChoice,
  actRespondYourTurn,
  actResumeTask,
  actStopTask,
  adjustZoom,
  applyWorkspaceAppearanceToAll,
  askAi,
  askAiStream,
  cancelAi,
  listenActEvent,
  clearBrowsingData,
  clearSiteCookies,
  closeOtherTabs,
  closePopover,
  closeTab,
  closeTabGroup,
  closeTabsBelow,
  createTab,
  createTabGroup,
  createTabInWorkspace,
  createWorkspace,
  deleteWorkspace,
  detectAiProviders,
  duplicateTab,
  duplicateWorkspace,
  getFavicon,
  getHomeData,
  getPageSource,
  getSettings,
  getSystemIconSizes,
  getWorkspaces,
  goToPinnedUrl,
  isTauriRuntime,
  listDownloads,
  listTabs,
  listenAiStream,
  listenDownloadDone,
  listenDownloadsUpdated,
  listenFaviconUpdated,
  listenPopoverAction,
  listenPopoverClosed,
  listenDefaultAiChanged,
  listenSettingsChanged,
  listenShortcut,
  listenTabError,
  listenTabErrorCleared,
  listenTabsUpdated,
  listenVisitsChanged,
  closeNativeDevtools,
  listOpenDevtools,
  listenDevtoolsDockChanged,
  listenDevtoolsInspectedBounds,
  listenDevtoolsOpenUrl,
  listenDevtoolsState,
  listenWebContextMenu,
  listenWorkspacesUpdated,
  moveGroupToWorkspace,
  moveTabToWorkspace,
  navBack,
  navForward,
  navReload,
  navigateActiveTab,
  openDataFolder,
  openDevtools,
  openDownloadsFolder,
  openInternalTab,
  openNativeDevtools,
  openNetworkSettings,
  probeSiteReachable,
  openPopover,
  patchSettings,
  reloadNoCache,
  reloadTabById,
  renameTab,
  reopenClosedTab,
  reorderTabs,
  reorderWorkspaces,
  resetSettings,
  setAppIcon,
  setNativeDevtoolsBounds,
  setOverlayOpen,
  setStartupWorkspace,
  setTabGroup,
  setViewportRect,
  sleepTab,
  sleepTabGroup,
  switchTab,
  switchWorkspace,
  syncDevtoolsTheme,
  togglePinTab,
  type DevToolsThemePayload,
  undoCloseTabGroup,
  ungroupTabGroup,
  updatePinUrl,
  updateTabGroup,
  updateWorkspace,
  webTabAction,
  type ChatTurnInput,
  type FileContextInput,
  type TabContextInput
} from "./lib/bridge";
import { EXIT_MS, applyMotion, createPresence } from "./lib/motion";
import { ICE_HEX, PALETTE_CACHE_KEY, applyPaletteToRoot, type ThemeMode } from "./lib/color";
import { generateAppIconPayload } from "./lib/appIcon";
import { initPointerLight } from "./lib/pointerLight";
import {
  ADDRESS_SUGGEST_POPOVER_ID,
  dispatchAddressSuggestAction,
  invalidateAddressSuggestVisitsCache,
  setGlobalAddressSuggestContext,
  type AddressSuggestContext,
} from "./lib/useAddressSuggest";
import {
  buildAddressBarMenu,
  buildDownloadsButtonMenu,
  buildEmptyRailMenu,
  buildGroupContextMenu,
  buildPopoverPayload,
  buildReloadMenu,
  buildTabContextMenu,
  buildTextFieldMenu,
  buildToolbarButtonMenu,
  buildWebContextMenu,
  buildWorkspaceDotMenu,
  buildWorkspaceSwitcherMenu,
  stripMarkdown
} from "./lib/contextMenu";
import type { MenuEntry } from "./lib/menu";

const ONBOARDING_KEY = "par.onboarded.v1";
const PROVIDER_KEY = "par.defaultProvider.v1";
const API_VENDOR_KEY = "par.apiVendor.v1";
const MOTION_KEY = "par.motion.v1";
const MIGRATED_KEY = "par.settingsMigrated.v1";

let msgSeq = 1;

export interface AppProps {
  initial?: {
    aiOpen?: boolean;
    compact?: boolean;
    onboarding?: boolean;
    motion?: MotionPreset;
    messages?: ChatMessage[];
  };
  stagePreview?: (tab: TabInfo) => JSX.Element;
}

function parseSettingsSection(url?: string): SettingsSectionId {
  if (!url || !url.startsWith("par://settings")) return "general";
  const sec = url.replace("par://settings", "").replace(/^\/+/, "").split(/[?#]/)[0];
  const valid: SettingsSectionId[] = [
    "general", "appearance", "workspaces", "layout", "tabs", "ai", "downloads", "privacy", "shortcuts", "home", "developer", "system"
  ];
  return (valid.includes(sec as SettingsSectionId) ? sec : "general") as SettingsSectionId;
}

function formatEventChord(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  parts.push(key);
  return parts.join("+");
}

export function App(props: AppProps = {}) {
  const [settings, setSettings] = createSignal<ParSettings>(structuredClone(DEFAULT_SETTINGS));
  const [tabStore, setTabStore] = createStore<{ items: TabInfo[] }>({ items: [] });
  const tabs = () => tabStore.items;
  const setTabs = (next: TabInfo[]) => {
    setTabStore("items", reconcile(next, { key: "id" }));
  };
  const [wsStore, setWsStore] = createStore<WorkspaceStatePayload>({
    activeWorkspaceId: "personal",
    startupWorkspaceId: null,
    workspaces: [
      {
        id: "personal",
        name: "Personal",
        icon: "home",
        order: 0,
        profileId: null,
        appearance: { accent: "#a5d4ff", theme: "dark", background: null },
        homeLayoutId: "default",
        defaultModel: null,
        downloadFolder: null,
        lastActiveTabId: null
      }
    ],
    groups: []
  });
  const wsState = () => wsStore;
  const setWsState = (next: WorkspaceStatePayload) => {
    setWsStore(reconcile(next, { key: "id" }));
  };
  const [favicons, setFavicons] = createSignal<Record<string, string>>({});
  const [homeStoreData, setHomeStoreData] = createSignal<import("../../protocol").HomeStoreData | null>(null);
  const [wsSlideDir, setWsSlideDir] = createSignal<"left" | "right" | null>(null);
  const [wsModal, setWsModal] = createSignal<{ open: boolean; mode: "create" | "edit"; workspace?: Workspace | null }>({
    open: false,
    mode: "create",
    workspace: null
  });
  const [promptModal, setPromptModal] = createSignal<{
    open: boolean;
    title: string;
    placeholder: string;
    initialValue: string;
    submitLabel?: string;
    onSubmit: (value: string) => void;
  } | null>(null);
  const [deleteWsTarget, setDeleteWsTarget] = createSignal<Workspace | null>(null);
  const [clearDataTarget, setClearDataTarget] = createSignal<Workspace | null>(null);
  const [clearSiteCookiesTarget, setClearSiteCookiesTarget] = createSignal<{
    tabId: string;
    url: string;
    host: string;
  } | null>(null);
  const [postRetryTarget, setPostRetryTarget] = createSignal<{
    tabId: string;
    host: string;
  } | null>(null);
  const [undoGroupVisible, setUndoGroupVisible] = createSignal(false);
  let undoGroupTimer: number | undefined;
  let slideTimer: number | undefined;
  let movedAcrossAccountsNoted = false;
  const [compactOverride, setCompactOverride] = createSignal<boolean | null>(props.initial?.compact ?? null);
  const [narrow, setNarrow] = createSignal(window.innerWidth < 1080);
  const [aiOpen, setAiOpen] = createSignal(props.initial?.aiOpen ?? false);
  const [peek, setPeek] = createSignal<string | null>(null);
  const [messages, setMessages] = createSignal<ChatMessage[]>(props.initial?.messages ?? []);
  const [providers, setProviders] = createSignal<AiProviderStatus[]>([]);
  const [loadingProviders, setLoadingProviders] = createSignal(true);
  const [showOnboarding, setShowOnboarding] = createSignal(
    props.initial?.onboarding ?? localStorage.getItem(ONBOARDING_KEY) !== "1"
  );
  const [toast, setToast] = createSignal<string | null>(null);

  const [activeReqId, setActiveReqId] = createSignal<string | null>(null);
  const [busySince, setBusySince] = createSignal<number | null>(null);
  const [seconds, setSeconds] = createSignal(0);
  const [streamingMsgId, setStreamingMsgId] = createSignal<number | null>(null);
  const [actTask, setActTask] = createSignal<ActTaskUiState | null>(null);
  const [activeReqProvider, setActiveReqProvider] = createSignal<AiProviderKind>("claude");
  const [wakeError, setWakeError] = createSignal<{ tabId: string; message: string } | null>(null);
  const [tabErrors, setTabErrors] = createSignal<Record<string, TabErrorInfo>>({});
  const [sourceTabs, setSourceTabs] = createSignal<Record<string, { url: string; html: string }>>({});
  const [prefillAi, setPrefillAi] = createSignal<{ seq: number; text: string } | null>(null);
  const [inlineMenu, setInlineMenu] = createSignal<{
    x: number;
    y: number;
    width: number;
    items: MenuEntry[];
    onSelect: (actionId: string) => void;
  } | null>(null);

  let viewportRef: HTMLDivElement | undefined;
  let urlInputEl: HTMLInputElement | undefined;
  let toastTimer: number | undefined;
  let menuSeq = 1;
  let activePopoverHandler: { id: string; onSelect: (actionId: string) => void } | null = null;

  const copyText = async (text: string, label = "Copied") => {
    try {
      await navigator.clipboard.writeText(text);
      showToast(label);
    } catch {
      showToast("Could not copy to clipboard");
    }
  };

  const askAiWithQuote = (quote: string) => {
    const clean = quote.trim();
    if (!clean) return;
    setAiOpen(true);
    setPrefillAi({ seq: Date.now(), text: clean.slice(0, 4000) });
  };

  const openContextMenu = (
    x: number,
    y: number,
    items: MenuEntry[],
    onSelect: (actionId: string) => void,
    width = 264,
    fixedId?: string
  ) => {
    if (items.length === 0) return;
    const id = fixedId ?? `ctx-${menuSeq++}`;
    const s = settings();
    const theme = resolveThemeMode(s);
    const { payload, rect } = buildPopoverPayload(id, items, x, y, s, theme, width);

    if (isTauriRuntime()) {
      const handler = { id, onSelect };
      activePopoverHandler = handler;
      void openPopover(id, rect.x, rect.y, rect.width, rect.height, payload).then((opened) => {
        if (!opened && activePopoverHandler === handler) {
          activePopoverHandler = null;
        }
      });
    } else {
      setInlineMenu({ x: rect.x, y: rect.y, width: rect.width, items, onSelect });
    }
  };

  const showToast = (msg: string) => {
    setToast(msg);
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => setToast(null), 4200);
  };

  const effectiveMotion = createMemo<MotionPreset>(() => {
    if (props.initial?.motion) return props.initial.motion;
    const m = settings().appearance.motion;
    if (m === "system") {
      return window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "minimal" : "full";
    }
    return m;
  });

  const activeWorkspace = createMemo<Workspace>(() => {
    const st = wsState();
    return st.workspaces.find((w) => w.id === st.activeWorkspaceId) ?? st.workspaces[0];
  });
  const visibleTabs = createMemo(() => {
    const wid = activeWorkspace().id;
    return tabs().filter((t) => (t.workspaceId || "personal") === wid);
  });
  const activeTab = createMemo(() => visibleTabs().find((t) => t.active) ?? tabs().find((t) => t.active));
  const activeTabError = createMemo(() => {
    const t = activeTab();
    if (!t || t.kind !== "web") return null;
    return tabErrors()[t.id] ?? null;
  });
  const readyAiCount = createMemo(() => providers().filter((p) => p.signedIn).length);
  const exitMs = () => EXIT_MS[effectiveMotion()];

  const railCompact = createMemo(() => {
    if (compactOverride() !== null) return compactOverride()!;
    const mode = settings().layout.compactMode;
    if (mode === "always") return true;
    if (mode === "never") return false;
    return narrow() && aiOpen();
  });

  const railWide = createPresence(() => !railCompact(), exitMs);
  const aiDock = createPresence(aiOpen, exitMs);
  const wizard = createPresence(showOnboarding, exitMs);

  const resolveThemeMode = (s: ParSettings): ThemeMode => {
    const wsTheme = activeWorkspace()?.appearance.theme ?? s.appearance.theme;
    return wsTheme === "system"
      ? window.matchMedia("(prefers-color-scheme: light)").matches
        ? "light"
        : "dark"
      : wsTheme;
  };

  const effectiveAccent = () => activeWorkspace()?.appearance.accent ?? settings().appearance.accent;

  const applySettingsToDom = (s: ParSettings) => {
    const root = document.documentElement;
    const theme = resolveThemeMode(s);
    const accent = effectiveAccent();
    root.dataset.theme = theme;
    root.dataset.density = s.appearance.density;
    root.dataset.radius = s.appearance.cornerRadius;
    root.dataset.reduceTransparency = String(s.appearance.reduceTransparency);
    root.dataset.pointerLight = String(s.appearance.pointerLight !== false);
    applyPaletteToRoot(
      root,
      accent,
      theme,
      s.appearance.glassStrength,
      s.appearance.reduceTransparency
    );
    try {
      localStorage.setItem(
        PALETTE_CACHE_KEY,
        JSON.stringify({
          theme: s.appearance.theme,
          accent: s.appearance.accent,
          glassStrength: s.appearance.glassStrength,
          reduceTransparency: s.appearance.reduceTransparency
        })
      );
    } catch {
      // ignore storage quota errors
    }
    root.style.setProperty("--par-rail", `${s.layout.railWidth}px`);
    root.style.setProperty("--par-panel", `${s.layout.aiWidth}px`);
    root.style.fontSize = `${Math.round(13 * (s.appearance.textSize / 100))}px`;
    const fontMap: Record<string, string> = {
      system: '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif',
      segoe: '"Segoe UI", system-ui, sans-serif',
      inter: 'Inter, "Segoe UI", system-ui, sans-serif',
      mono: '"Cascadia Code", "Cascadia Mono", Consolas, monospace'
    };
    root.style.setProperty("--par-font", fontMap[s.appearance.uiFont] ?? fontMap.system);
    applyMotion(effectiveMotion());
  };

  const handlePreviewAccent = (hex: string) => {
    const s = settings();
    applyPaletteToRoot(
      document.documentElement,
      hex,
      resolveThemeMode(s),
      s.appearance.glassStrength,
      s.appearance.reduceTransparency
    );
  };

  createEffect(() => {
    applySettingsToDom(settings());
  });

  // Update taskbar & window icon only on committed App color / workspace switch / iconFollowsColor changes
  let lastAppliedIconHex = "";
  createEffect(() => {
    const ap = settings().appearance;
    const accent = effectiveAccent();
    const targetHex = ap.iconFollowsColor ? accent : ICE_HEX;
    if (!isTauriRuntime() || targetHex === lastAppliedIconHex) return;
    lastAppliedIconHex = targetHex;
    void getSystemIconSizes().then(async ([bigSize, smallSize]) => {
      try {
        const payload = await generateAppIconPayload(targetHex, bigSize, smallSize);
        await setAppIcon(payload);
      } catch {
        // ignore icon generation errors
      }
    });
  });

  // Lazily load cached WebView2 favicons from disk when tabs carry an iconKey
  createEffect(() => {
    const list = tabs();
    const cache = favicons();
    for (const t of list) {
      if (!t.iconKey) continue;
      const key = `${t.workspaceId}:${t.iconKey}`;
      if (cache[key]) continue;
      void getFavicon(t.workspaceId, t.iconKey).then((url) => {
        if (url) {
          setFavicons((prev) => (prev[key] === url ? prev : { ...prev, [key]: url }));
        }
      });
    }
  });

  const [quickConsoleOpen, setQuickConsoleOpen] = createSignal(false);
  const [devOverridesByTab, setDevOverridesByTab] = createSignal<Record<string, DevOverrides>>({});
  const [taskListOpen, setTaskListOpen] = createSignal(false);
  const [downloadsMenuOpen, setDownloadsMenuOpen] = createSignal(false);
  const [downloadsItems, setDownloadsItems] = createSignal<DownloadItem[]>([]);
  const [downloadsUnreadDone, setDownloadsUnreadDone] = createSignal(false);
  const [downloadsUnreadFailed, setDownloadsUnreadFailed] = createSignal(false);

  const downloadButtonStatus = createMemo(() =>
    computeDownloadButtonStatus(downloadsItems(), downloadsUnreadDone(), downloadsUnreadFailed())
  );

  const openDownloadsMenu = (anchorRect: DOMRect, placement: "down" | "up") => {
    const width = 360;
    const height = 420;
    const margin = 8;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let x = placement === "down" ? anchorRect.right - width : anchorRect.left;
    x = Math.max(margin, Math.min(x, vw - width - margin));
    let y = placement === "down" ? anchorRect.bottom + 8 : anchorRect.top - height - 8;
    y = Math.max(margin, Math.min(y, vh - height - margin));

    setDownloadsUnreadDone(false);
    setDownloadsUnreadFailed(false);

    if (isTauriRuntime()) {
      const s = settings();
      const theme = resolveThemeMode(s);
      const id = "downloads-menu";
      const handler = {
        id,
        onSelect: (actionId: string) => {
          if (actionId === "dl:see-all") void handleOpenDownloads();
        }
      };
      activePopoverHandler = handler;
      void openPopover(id, Math.round(x), Math.round(y), width, height, {
        id,
        kind: "downloads",
        role: "menu",
        items: [],
        theme,
        accent: s.appearance.accent,
        glassStrength: s.appearance.glassStrength,
        reduceTransparency: s.appearance.reduceTransparency,
        cornerRadius: s.appearance.cornerRadius,
        motion: s.appearance.motion,
        width,
        maxHeight: 440,
        anchorX: Math.round(x),
        anchorY: Math.round(y)
      }).then((opened) => {
        setDownloadsMenuOpen(Boolean(opened));
        if (!opened && activePopoverHandler === handler) {
          activePopoverHandler = null;
        }
      });
    } else {
      setDownloadsMenuOpen((v) => !v);
    }
  };

  const toggleDownloadsMenuFromShortcut = () => {
    const tbBtn = document.querySelector<HTMLElement>('[data-downloads-btn="titlebar"]');
    if (tbBtn) {
      openDownloadsMenu(tbBtn.getBoundingClientRect(), "down");
      return;
    }
    const sbBtn = document.querySelector<HTMLElement>('[data-downloads-btn="sidebar"]');
    if (sbBtn) {
      openDownloadsMenu(sbBtn.getBoundingClientRect(), "up");
      return;
    }
    openDownloadsMenu(new DOMRect(window.innerWidth - 40, 44, 32, 32), "down");
  };

  const devOverrideTabIds = createMemo(() => {
    const out = new Set<string>();
    for (const [tid, ov] of Object.entries(devOverridesByTab())) {
      if (hasActiveDevOverrides(ov)) out.add(tid);
    }
    return out;
  });

  const [devtoolsOpenByTab, setDevtoolsOpenByTab] = createSignal<Record<string, boolean>>({});
  const [inspectedBoundsByTab, setInspectedBoundsByTab] = createSignal<
    Record<string, { x: number; y: number; width: number; height: number }>
  >({});
  const [stageWidth, setStageWidth] = createSignal(1000);
  const devtoolsStateSeqByTab: Record<string, number> = {};
  const devtoolsChainByTab: Record<string, Promise<void>> = {};

  const activeDevtoolsOpen = createMemo(() => {
    const cur = activeTab();
    return Boolean(
      cur &&
        cur.kind === "web" &&
        !activeTabError() &&
        !settings().developer.useSystemDevtools &&
        devtoolsOpenByTab()[cur.id]
    );
  });

  const cornerRadiusPx = () => {
    const cr = settings().appearance.cornerRadius;
    if (cr === "sharp") return 8;
    if (cr === "rounded") return 18;
    return 14;
  };

  const buildDevtoolsTheme = (): DevToolsThemePayload => {
    const cs = getComputedStyle(document.documentElement);
    const v = (name: string, fallback: string) => cs.getPropertyValue(name).trim() || fallback;
    const isLight = resolveThemeMode(settings()) === "light";
    return {
      theme: isLight ? "light" : "dark",
      accent: v("--par-accent", isLight ? "#2563eb" : "#a5d4ff"),
      ink0: v("--par-ink-0", isLight ? "#f4f6fa" : "#0b0f17"),
      ink1: v("--par-ink-1", isLight ? "#ffffff" : "#111724"),
      ink2: v("--par-ink-2", isLight ? "#eef2f8" : "#182032"),
      text: v("--par-text", isLight ? "#0f172a" : "#eef3fc"),
      text2: v("--par-text-2", isLight ? "#334155" : "#b4c0d4"),
      text3: isLight ? "#4b5563" : v("--par-text-3", "#7c8ba3"),
      line: v("--par-line", isLight ? "rgba(15,23,42,0.12)" : "rgba(255,255,255,0.10)"),
      cornerRadius: cornerRadiusPx()
    };
  };

  const effectiveDevtoolsDock = createMemo<"right" | "bottom" | "left" | "undocked">(() => {
    const saved = settings().developer.dockSide ?? "right";
    if (saved === "undocked" || saved === "bottom") return saved;
    const availW = stageWidth();
    const cur = activeTab();
    const b = cur ? inspectedBoundsByTab()[cur.id] : undefined;
    const isDeviceCanvas = Boolean(b && (b.x > 0 || b.y > 0));
    const dtSize =
      b && !isDeviceCanvas && b.width > 0 && availW > b.width
        ? Math.max(320, Math.round(availW - b.width))
        : Math.max(320, settings().developer.dockSize ?? 420);
    // Rule: under 480 px for the page -> dock at bottom until there is room
    if (availW > 0 && availW - dtSize - 8 < 480) {
      return "bottom";
    }
    return saved;
  });

  const computeStageLayout = (forceOpenForTab?: boolean) => {
    const rect = viewportRef?.getBoundingClientRect() ?? new DOMRect(0, 48, 1000, 700);
    const consoleH = quickConsoleOpen() && isWebStage() ? 260 : 0;
    const availH = Math.max(120, Math.round(rect.height - consoleH));
    const availW = Math.max(240, Math.round(rect.width));
    const baseX = Math.round(rect.left);
    const baseY = Math.round(rect.top);
    const dtOpen = forceOpenForTab ?? activeDevtoolsOpen();
    const side = effectiveDevtoolsDock();
    const gap = 8;

    // Docked: DevTools covers the ENTIRE stage; the page sits on top at setInspectedPageBounds
    // with an 8 px inset on the side facing the tools.
    const dtRect = { x: baseX, y: baseY, width: availW, height: availH };
    let webRect = { x: baseX, y: baseY, width: availW, height: availH };

    if (dtOpen && side !== "undocked") {
      const cur = activeTab();
      const b = cur ? inspectedBoundsByTab()[cur.id] : undefined;
      if (b && b.width > 0 && b.height > 0) {
        const bx = Math.max(0, Math.round(b.x));
        const by = Math.max(0, Math.round(b.y));
        const bw = Math.min(availW - bx, Math.round(b.width));
        const bh = Math.min(availH - by, Math.round(b.height));
        if (side === "right") {
          const maxWebW = Math.max(120, availW - 320 - gap);
          const w = Math.max(120, Math.min(bw - gap, maxWebW));
          webRect = { x: baseX + bx, y: baseY + by, width: w, height: Math.max(80, bh) };
        } else if (side === "left") {
          const maxWebW = Math.max(120, availW - 320 - gap);
          const w = Math.max(120, Math.min(bw - gap, maxWebW));
          webRect = { x: baseX + bx + gap, y: baseY + by, width: w, height: Math.max(80, bh) };
        } else if (side === "bottom") {
          const maxWebH = Math.max(80, availH - 200 - gap);
          const h = Math.max(80, Math.min(bh - gap, maxWebH));
          webRect = { x: baseX + bx, y: baseY + by, width: Math.max(120, bw), height: h };
        }
      } else {
        // Initial estimate before the first setInspectedPageBounds arrives (~100 ms on cold open)
        const rawSize = Math.max(320, settings().developer.dockSize ?? 420);
        if (side === "right") {
          const dtW = Math.round(Math.max(320, Math.min(rawSize, Math.max(320, availW - 240))));
          webRect = { x: baseX, y: baseY, width: Math.max(120, availW - dtW - gap), height: availH };
        } else if (side === "left") {
          const dtW = Math.round(Math.max(320, Math.min(rawSize, Math.max(320, availW - 240))));
          webRect = { x: baseX + dtW + gap, y: baseY, width: Math.max(120, availW - dtW - gap), height: availH };
        } else if (side === "bottom") {
          const dtH = Math.round(Math.max(240, Math.min(rawSize, Math.max(240, availH - 180))));
          webRect = { x: baseX, y: baseY, width: availW, height: Math.max(80, availH - dtH - gap) };
        }
      }
    }

    return { webRect, dtRect, side, dtOpen, baseX, baseY, availW, availH };
  };

  const syncViewport = () => {
    if (!viewportRef) return;
    const { webRect, dtRect, side, dtOpen, availW } = computeStageLayout();
    if (availW !== stageWidth()) setStageWidth(availW);
    void setViewportRect(webRect);
    const cur = activeTab();
    if (cur && devtoolsOpenByTab()[cur.id]) {
      void setNativeDevtoolsBounds({
        tabId: cur.id,
        rect: dtRect,
        dockSide: side,
        cornerRadius: cornerRadiusPx(),
        visible: dtOpen
      });
    }
  };

  const handleOpenOrToggleDevtools = async (
    targetTabId?: string,
    opts?: { toggle?: boolean; panel?: string; action?: string; inspectX?: number; inspectY?: number }
  ) => {
    if (!settings().developer.showDeveloperTools) return;
    const cur = targetTabId ? tabs().find((t) => t.id === targetTabId) : activeTab();
    if (!cur || cur.kind !== "web") {
      setToast("Developer tools work on websites.");
      return;
    }
    if (settings().developer.useSystemDevtools) {
      void openDevtools(cur.id);
      return;
    }
    const tid = cur.id;
    const prevChain = devtoolsChainByTab[tid] ?? Promise.resolve();
    const nextOp = prevChain.catch(() => {}).then(async () => {
      const isOpen = Boolean(devtoolsOpenByTab()[tid]);
      if (opts?.toggle && isOpen) {
        setDevtoolsOpenByTab((prev) => {
          const next = { ...prev };
          delete next[tid];
          return next;
        });
        setInspectedBoundsByTab((prev) => {
          const next = { ...prev };
          delete next[tid];
          return next;
        });
        await closeNativeDevtools(tid);
        requestAnimationFrame(syncViewport);
        return;
      }
      setDevtoolsOpenByTab((prev) => ({ ...prev, [tid]: true }));
      const { webRect, dtRect, side } = computeStageLayout(true);
      void setViewportRect(webRect);
      try {
        await openNativeDevtools({
          tabId: tid,
          rect: dtRect,
          dockSide: side,
          theme: buildDevtoolsTheme(),
          panel: opts?.panel ?? null,
          action: opts?.action ?? null,
          inspectX: opts?.inspectX ?? null,
          inspectY: opts?.inspectY ?? null
        });
        requestAnimationFrame(syncViewport);
      } catch (err) {
        setDevtoolsOpenByTab((prev) => {
          const next = { ...prev };
          delete next[tid];
          return next;
        });
        setToast(String(err));
        requestAnimationFrame(syncViewport);
      }
    });
    devtoolsChainByTab[tid] = nextOp;
    await nextOp;
  };

  createEffect(() => {
    // Reactively re-sync when effectiveDevtoolsDock flips (e.g. AI panel opening/closing)
    effectiveDevtoolsDock();
    if (activeDevtoolsOpen()) {
      requestAnimationFrame(syncViewport);
    }
  });

  createEffect(() => {
    // Sync Par theme & accent live to open native DevTools webviews
    resolveThemeMode(settings());
    activeWorkspace();
    settings().appearance.accent;
    settings().appearance.cornerRadius;
    if (Object.keys(devtoolsOpenByTab()).length > 0) {
      requestAnimationFrame(() => void syncDevtoolsTheme(buildDevtoolsTheme()));
    }
  });

  const [defaultAiVersion, setDefaultAiVersion] = createSignal(0);

  const applySettingsUpdate = (next: ParSettings, forceDefaultAi = false) => {
    const prevProv = settings().ai.defaultProvider;
    if (forceDefaultAi || next.ai.defaultProvider !== prevProv) {
      clearRememberedModelForWorkspace(
        activeWorkspace().id,
        typeof localStorage !== "undefined" ? localStorage : undefined
      );
      setDefaultAiVersion((v) => v + 1);
    }
    setSettings(next);
  };

  const handlePatchSettings = async (patch: Record<string, unknown>) => {
    const aiPatch = patch.ai as Record<string, unknown> | undefined;
    const touchedDefault = Boolean(aiPatch && "defaultProvider" in aiPatch);
    const next = await patchSettings(patch);
    applySettingsUpdate(next, touchedDefault);
    requestAnimationFrame(syncViewport);
  };

  const handleResetSettings = async (section?: string) => {
    const next = await resetSettings(section);
    applySettingsUpdate(next);
    requestAnimationFrame(syncViewport);
  };

  const refreshProviders = async () => {
    setLoadingProviders(true);
    try {
      const detected = await detectAiProviders();
      setProviders(detected);
      const firstReady = detected.find((p) => p.signedIn);
      if (firstReady && !localStorage.getItem(PROVIDER_KEY)) {
        void handlePatchSettings({ ai: { defaultProvider: firstReady.id } });
      }
    } finally {
      setLoadingProviders(false);
    }
  };

  createEffect(() => {
    void setOverlayOpen(
      wizard.laid() ||
        wsModal().open ||
        Boolean(promptModal()) ||
        Boolean(deleteWsTarget()) ||
        taskListOpen()
    );
  });

  createEffect(() => {
    aiDock.laid();
    railWide.laid();
    settings().layout.railWidth;
    settings().layout.aiWidth;
    settings().layout.railSide;
    settings().layout.aiSide;
    activeDevtoolsOpen();
    effectiveDevtoolsDock();
    settings().developer.dockSize;
    activeTab()?.id;
    requestAnimationFrame(syncViewport);
  });

  const handleNavigate = async (input: string, typed?: boolean) => {
    setWakeError(null);
    try {
      const next = await navigateActiveTab(input, typed);
      setTabs(next);
      syncViewport();
    } catch (err) {
      const cur = activeTab();
      const latest = await listTabs();
      setTabs(latest);
      if (cur) setWakeError({ tabId: cur.id, message: String(err) });
    }
  };

  const handleNewTab = async (url?: string, typed?: boolean) => {
    setWakeError(null);
    const target =
      url ??
      (settings().general.newTabTarget === "custom" && settings().general.newTabUrl.trim()
        ? settings().general.newTabUrl.trim()
        : "par://home");
    try {
      const next = await createTab(target, typed);
      setTabs(next);
      syncViewport();
    } catch {
      setTabs(await listTabs());
    }
  };

  const handleViewPageSource = async (tabId?: string) => {
    const target = tabId ? tabs().find((t) => t.id === tabId) : activeTab();
    if (!target || target.kind !== "web") return;
    try {
      const [srcUrl, html] = await getPageSource(target.id);
      const next = await openInternalTab("source", `par://source/${srcUrl}`);
      setTabs(next);
      const opened = next.find((t) => t.active && t.kind === "source");
      if (opened) {
        setSourceTabs((prev) => ({ ...prev, [opened.id]: { url: srcUrl, html } }));
      }
    } catch (err) {
      showToast(`Could not read page source: ${String(err)}`);
    }
  };

  const handleOpenSettings = async (section: SettingsSectionId = "general") => {
    setWakeError(null);
    const next = await openInternalTab("settings", `par://settings/${section}`);
    setTabs(next);
  };

  const handleOpenDownloads = async () => {
    setWakeError(null);
    const next = await openInternalTab("downloads", "par://downloads");
    setTabs(next);
  };

  const handleOpenHome = async () => {
    setWakeError(null);
    const next = await openInternalTab("home", "par://home");
    setTabs(next);
  };

  const handleSelectTab = async (id: string) => {
    setPeek(null);
    setWakeError(null);
    try {
      const next = await switchTab(id);
      setTabs(next);
      syncViewport();
    } catch (err) {
      setTabs(await listTabs());
      setWakeError({ tabId: id, message: String(err) });
    }
  };

  const handleCloseTab = async (id: string) => {
    setPeek(null);
    if (wakeError()?.tabId === id) setWakeError(null);
    setTabs(await closeTab(id));
  };

  const handleReopenTab = async () => {
    setTabs(await reopenClosedTab());
    syncViewport();
  };

  const handleSleepTab = async (id: string) => {
    setTabs(await sleepTab(id));
  };

  const handleSwitchWorkspace = async (id: string) => {
    const list = wsState().workspaces;
    const curIdx = list.findIndex((w) => w.id === activeWorkspace().id);
    const nextIdx = list.findIndex((w) => w.id === id);
    if (curIdx >= 0 && nextIdx >= 0 && curIdx !== nextIdx) {
      setWsSlideDir(nextIdx > curIdx ? "left" : "right");
      if (slideTimer) window.clearTimeout(slideTimer);
      slideTimer = window.setTimeout(() => setWsSlideDir(null), 210);
    }
    try {
      const next = await switchWorkspace(id);
      setWsState(next);
      setTabs(await listTabs());
      syncViewport();
    } catch (err) {
      showToast(`Could not switch workspace: ${String(err)}`);
    }
  };

  const handleCloseGroup = async (groupId: string) => {
    const next = await closeTabGroup(groupId);
    setWsState(next);
    setTabs(await listTabs());
    setUndoGroupVisible(true);
    if (undoGroupTimer) window.clearTimeout(undoGroupTimer);
    undoGroupTimer = window.setTimeout(() => setUndoGroupVisible(false), 8000);
  };

  const handleUndoCloseGroup = async () => {
    if (undoGroupTimer) window.clearTimeout(undoGroupTimer);
    setUndoGroupVisible(false);
    const next = await undoCloseTabGroup();
    setWsState(next);
    setTabs(await listTabs());
  };

  const handleMoveTabToWorkspace = async (tab: TabInfo, targetWsId: string) => {
    const srcWs = wsState().workspaces.find((w) => w.id === tab.workspaceId);
    const dstWs = wsState().workspaces.find((w) => w.id === targetWsId);
    const separateAccounts = (srcWs?.profileId ?? "default") !== (dstWs?.profileId ?? "default");
    setTabs(await moveTabToWorkspace(tab.id, targetWsId));
    if (separateAccounts && !movedAcrossAccountsNoted) {
      movedAcrossAccountsNoted = true;
      showToast(`Moved to ${dstWs?.name ?? "workspace"}. Because it uses separate accounts, the page will reopen there and may need sign-in.`);
    } else {
      showToast(`Moved tab to ${dstWs?.name ?? "workspace"}.`);
    }
  };

  const cycleTab = (dir: 1 | -1) => {
    const list = visibleTabs();
    if (list.length < 2) return;
    const idx = list.findIndex((t) => t.active);
    const next = list[(idx + dir + list.length) % list.length];
    if (next) void handleSelectTab(next.id);
  };

  const cycleWorkspace = (dir: 1 | -1) => {
    const list = wsState().workspaces;
    if (list.length < 2) return;
    const idx = list.findIndex((w) => w.id === activeWorkspace().id);
    const next = list[(idx + dir + list.length) % list.length];
    if (next) void handleSwitchWorkspace(next.id);
  };

  const runShortcut = (action: string) => {
    if (showOnboarding()) return;
    switch (action) {
      case "reload": void navReload(); break;
      case "reload-no-cache": {
        const cur = activeTab();
        if (cur?.kind === "web") void reloadNoCache(cur.id);
        break;
      }
      case "open-devtools":
      case "open-devtools-alt": {
        void handleOpenOrToggleDevtools(undefined, { toggle: true });
        break;
      }
      case "quick-console":
      case "open-quick-console": {
        void handleOpenOrToggleDevtools(undefined, { toggle: false, panel: "console" });
        break;
      }
      case "inspect-element": {
        void handleOpenOrToggleDevtools(undefined, { toggle: false, panel: "elements", action: "inspect" });
        break;
      }
      case "toggle-device-mode": {
        void handleOpenOrToggleDevtools(undefined, { toggle: false, action: "device" });
        break;
      }
      case "task-list":
      case "open-task-list": {
        setTaskListOpen((v) => !v);
        break;
      }
      case "view-source": {
        const cur = activeTab();
        if (cur?.kind === "web") void handleViewPageSource(cur.id);
        break;
      }
      case "back": void navBack(); break;
      case "forward": void navForward(); break;
      case "reopen-tab": void handleReopenTab(); break;
      case "new-tab": void handleNewTab(); break;
      case "close-tab": {
        const cur = activeTab();
        if (cur) void handleCloseTab(cur.id);
        break;
      }
      case "focus-url":
        urlInputEl?.focus();
        urlInputEl?.select();
        break;
      case "toggle-compact":
        setCompactOverride((c) => !(c ?? railCompact()));
        break;
      case "toggle-ai":
        setAiOpen((o) => !o);
        break;
      case "open-settings":
        void handleOpenSettings("general");
        break;
      case "open-downloads":
        toggleDownloadsMenuFromShortcut();
        break;
      case "next-tab":
        cycleTab(1);
        break;
      case "prev-tab":
        cycleTab(-1);
        break;
      case "zoom-in":
        void adjustZoom(0.1, false);
        break;
      case "zoom-out":
        void adjustZoom(-0.1, false);
        break;
      case "zoom-reset":
        void adjustZoom(0, true);
        break;
      case "prev-workspace":
        cycleWorkspace(-1);
        break;
      case "next-workspace":
        cycleWorkspace(1);
        break;
      default:
        if (action.startsWith("workspace-")) {
          const idx = Number(action.slice(10)) - 1;
          const target = wsState().workspaces[idx];
          if (target) void handleSwitchWorkspace(target.id);
        } else if (action.startsWith("tab-")) {
          const idx = Number(action.slice(4)) - 1;
          const target = visibleTabs()[idx];
          if (target) void handleSelectTab(target.id);
        }
    }
  };

  const handleSendAi = async (
    prompt: string,
    tabContexts: TabContextInput[],
    fileContexts: FileContextInput[],
    tellTabs: boolean,
    model?: string,
    effort?: string,
    providerOverride?: AiProviderKind
  ) => {
    const trimmed = prompt.trim();
    if (!trimmed || busySince()) return;
    const provider = providerOverride ?? settings().ai.defaultProvider;
    const vendor = provider === "api" ? settings().ai.apiVendor : undefined;

    // Send earlier conversation turns (user + assistant) before appending the new prompt
    const history: ChatTurnInput[] = messages()
      .filter((m): m is ChatMessage & { role: "user" | "assistant" } => m.role === "user" || m.role === "assistant")
      .map((m) => ({ role: m.role, text: m.text }));

    setMessages((prev) => [...prev, { id: msgSeq++, role: "user", text: trimmed }]);
    setSeconds(0);
    setBusySince(Date.now());
    setActiveReqProvider(provider);
    setStreamingMsgId(null);
    setActTask(null);

    if (!isTauriRuntime()) {
      try {
        const reply = await askAi(provider, trimmed, tabContexts[0]?.title, tabContexts[0]?.url, vendor);
        setMessages((prev) => [...prev, { id: msgSeq++, role: "assistant", provider, text: reply }]);
      } catch (err) {
        setMessages((prev) => [...prev, { id: msgSeq++, role: "error", provider, text: String(err) }]);
      } finally {
        setBusySince(null);
      }
      return;
    }

    const reqId = `req-${Date.now()}-${msgSeq++}`;
    setActiveReqId(reqId);
    try {
      await askAiStream(reqId, provider, trimmed, tabContexts, fileContexts, history, tellTabs, vendor, model, effort);
    } catch (err) {
      setMessages((prev) => [...prev, { id: msgSeq++, role: "error", provider, text: String(err) }]);
      setActiveReqId(null);
      setBusySince(null);
    }
  };

  const handleStopAi = async () => {
    const id = activeReqId();
    if (id) await cancelAi(id);
    setStreamingMsgId(null);
    setActiveReqId(null);
    setBusySince(null);
  };

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const registerUnlisten = (promise: Promise<() => void>) => {
      void promise.then((fn) => {
        if (disposed) fn();
        else unlisteners.push(fn);
      });
    };

    void getSettings().then(async (res) => {
      if (disposed) return;
      let loaded = res.settings;
      if (res.damagedRecovered) {
        showToast("Settings file was damaged, backed up to settings.bad.json, and defaults loaded.");
      }
      // One-time migration from legacy localStorage keys
      if (localStorage.getItem(MIGRATED_KEY) !== "1") {
        const patch: Record<string, unknown> = {};
        const oldMotion = localStorage.getItem(MOTION_KEY);
        if (oldMotion) patch.appearance = { motion: oldMotion };
        const oldProv = localStorage.getItem(PROVIDER_KEY);
        const oldVendor = localStorage.getItem(API_VENDOR_KEY);
        if (oldProv || oldVendor) {
          patch.ai = {
            ...(oldProv ? { defaultProvider: oldProv } : {}),
            ...(oldVendor ? { apiVendor: oldVendor } : {})
          };
        }
        if (localStorage.getItem(ONBOARDING_KEY) === "1") {
          patch.system = { onboarded: true };
        }
        if (Object.keys(patch).length > 0) {
          loaded = await patchSettings(patch);
        }
        localStorage.setItem(MIGRATED_KEY, "1");
      }
      setSettings(loaded);
      if (loaded.system.onboarded && props.initial?.onboarding === undefined) {
        setShowOnboarding(false);
      }
    });

    void refreshProviders();
    void getWorkspaces().then((ws) => {
      if (!disposed) setWsState(ws);
    });
    void listTabs().then((existing) => {
      if (!disposed) setTabs(existing);
    });
    void listDownloads().then((existing) => {
      if (!disposed) setDownloadsItems(existing);
    });

    registerUnlisten(
      listenActEvent((ev) => {
        setActTask((prev) => {
          const base: ActTaskUiState =
            prev && prev.taskId === ev.taskId
              ? { ...prev, steps: [...prev.steps] }
              : { taskId: ev.taskId, tabId: ev.tabId, status: "running", steps: [] };
          if (ev.kind === "task_started") {
            return { ...base, status: "running" };
          }
          if (ev.kind === "step") {
            const label = ev.label ?? "Working on the page";
            const st = (ev.status as "running" | "done" | "error") ?? "running";
            if (st === "running") {
              base.steps.push({ label, status: "running" });
            } else {
              const idx = [...base.steps].reverse().findIndex((s) => s.status === "running");
              if (idx >= 0) {
                base.steps[base.steps.length - 1 - idx] = { label, status: st };
              } else {
                base.steps.push({ label, status: st });
              }
            }
            return { ...base, status: base.status === "paused" ? "paused" : "running" };
          }
          if (ev.kind === "paused") {
            return { ...base, status: "paused", pausedReason: ev.reason, pausedMessage: ev.message };
          }
          if (ev.kind === "resumed") {
            return { ...base, status: "running", pausedReason: undefined, pausedMessage: undefined };
          }
          if (ev.kind === "your_turn") {
            return { ...base, status: "your_turn", yourTurnMessage: ev.message, yourTurnQuestionId: ev.questionId };
          }
          if (ev.kind === "ask_approval") {
            return {
              ...base,
              status: "ask_approval",
              approval: {
                questionId: ev.questionId,
                verb: ev.verb ?? "Continue",
                reason: ev.reason ?? ev.message ?? "Confirm this action.",
                siteUrl: ev.siteUrl ?? "",
                values: ev.values
              }
            };
          }
          if (ev.kind === "ask_choice") {
            return {
              ...base,
              status: "ask_choice",
              choice: { questionId: ev.questionId, question: ev.message ?? "Choose an option", options: ev.options ?? [] }
            };
          }
          if (ev.kind === "task_ended") {
            return {
              ...base,
              status: (ev.status as "done" | "stopped" | "error") ?? "done",
              endSummary: ev.message ?? ev.reason
            };
          }
          return base;
        });
      })
    );

    registerUnlisten(listenTabsUpdated((updated) => setTabs(updated)));
    registerUnlisten(
      listenDownloadsUpdated((updated) => {
        const prev = downloadsItems();
        for (const item of updated) {
          const old = prev.find((p) => p.id === item.id);
          if (item.state === "completed" && old?.state !== "completed" && !downloadsMenuOpen()) {
            setDownloadsUnreadDone(true);
          }
          if (
            (item.state === "failed" || item.state === "interrupted") &&
            old?.state !== item.state &&
            !downloadsMenuOpen()
          ) {
            setDownloadsUnreadFailed(true);
          }
        }
        setDownloadsItems(updated);
      })
    );
    registerUnlisten(
      listenDownloadDone((ev) => {
        showToast(`Downloaded ${ev.fileName}`);
      })
    );
    registerUnlisten(
      listenPopoverClosed((ev) => {
        if (ev.id === "downloads-menu") {
          setDownloadsMenuOpen(false);
        }
      })
    );
    registerUnlisten(
      listenTabError((err) => {
        setTabErrors((prev) => ({ ...prev, [err.tabId]: err }));
      })
    );
    registerUnlisten(
      listenTabErrorCleared((tabId) => {
        resetRetryAttempts(tabId);
        setTabErrors((prev) => {
          if (!(tabId in prev)) return prev;
          const next = { ...prev };
          delete next[tabId];
          return next;
        });
      })
    );
    registerUnlisten(listenWorkspacesUpdated((updated) => setWsState(updated)));
    registerUnlisten(
      listenFaviconUpdated((ev) => {
        const wsMatches = wsState().workspaces.filter(
          (w) => (w.profileId ?? "default") === ev.profileKey
        );
        setFavicons((prev) => {
          const next = { ...prev, [ev.iconKey]: ev.dataUrl };
          for (const w of wsMatches) {
            next[`${w.id}:${ev.iconKey}`] = ev.dataUrl;
          }
          return next;
        });
      })
    );
    registerUnlisten(listenSettingsChanged((next) => applySettingsUpdate(next)));
    registerUnlisten(
      listenDefaultAiChanged(() => {
        clearRememberedModelForWorkspace(
          activeWorkspace().id,
          typeof localStorage !== "undefined" ? localStorage : undefined
        );
        setDefaultAiVersion((v) => v + 1);
      })
    );
    registerUnlisten(listenShortcut((action) => runShortcut(action)));
    registerUnlisten(listenVisitsChanged(() => invalidateAddressSuggestVisitsCache()));
    void getHomeData().then((d) => setHomeStoreData(d)).catch(() => {});
    const onHomeDataSaved = (ev: Event) => {
      const detail = (ev as CustomEvent<import("../../protocol").HomeStoreData>).detail;
      if (detail) setHomeStoreData(detail);
    };
    window.addEventListener("par:home-data-saved", onHomeDataSaved);
    onCleanup(() => window.removeEventListener("par:home-data-saved", onHomeDataSaved));
    registerUnlisten(
      listenPopoverAction((ev) => {
        if (ev.id === ADDRESS_SUGGEST_POPOVER_ID) {
          dispatchAddressSuggestAction(ev.actionId);
          return;
        }
        if (activePopoverHandler && activePopoverHandler.id === ev.id) {
          const fn = activePopoverHandler.onSelect;
          activePopoverHandler = null;
          fn(ev.actionId);
        }
      })
    );
    registerUnlisten(
      listenWebContextMenu((ev) => {
        const items = buildWebContextMenu(
          ev,
          wsState().workspaces,
          activeWorkspace().id,
          settings().developer.showDeveloperTools
        );
        openContextMenu(ev.x, ev.y, items, (actionId) => {
          if (actionId.startsWith("web:open-link-ws:")) {
            const targetWs = actionId.slice("web:open-link-ws:".length);
            void createTabInWorkspace(ev.linkUri, targetWs).then((next) => setTabs(next));
            return;
          }
          switch (actionId) {
            case "web:open-link-tab": void handleNewTab(ev.linkUri); break;
            case "web:copy-link": void copyText(ev.linkUri, "Link copied"); break;
            case "web:open-image-tab": void handleNewTab(ev.sourceUri); break;
            case "web:copy-image-url": void copyText(ev.sourceUri, "Image address copied"); break;
            case "web:copy-selection": void copyText(ev.selectionText, "Copied"); break;
            case "web:search-selection": void handleNewTab(ev.selectionText); break;
            case "web:ask-ai-selection": askAiWithQuote(ev.selectionText); break;
            case "web:undo": void webTabAction("undo", ev.tabId); break;
            case "web:cut": void webTabAction("cut", ev.tabId); break;
            case "web:copy": void webTabAction("copy", ev.tabId); break;
            case "web:paste": void webTabAction("paste", ev.tabId); break;
            case "web:select-all": void webTabAction("select-all", ev.tabId); break;
            case "web:back": void navBack(); break;
            case "web:forward": void navForward(); break;
            case "web:reload": void navReload(); break;
            case "web:copy-page-url": void copyText(ev.pageUri, "Page link copied"); break;
            case "web:print": void webTabAction("print", ev.tabId); break;
            case "web:quick-console":
              if (settings().developer.showDeveloperTools) {
                setQuickConsoleOpen((v) => !v);
                requestAnimationFrame(syncViewport);
              }
              break;
            case "web:view-source": void handleViewPageSource(ev.tabId); break;
            case "web:devtools":
              void handleOpenOrToggleDevtools(ev.tabId, {
                toggle: false,
                panel: "elements",
                inspectX: ev.x,
                inspectY: ev.y
              });
              break;
            case "web:task-list": setTaskListOpen(true); break;
          }
        });
      })
    );
    // Hydrate any already-open native DevTools sessions (e.g. after a main-window reload)
    void listOpenDevtools().then((openList) => {
      if (!openList || openList.length === 0) return;
      const openMap: Record<string, boolean> = {};
      const boundsMap: Record<string, { x: number; y: number; width: number; height: number }> = {};
      for (const item of openList) {
        openMap[item.tabId] = true;
        devtoolsStateSeqByTab[item.tabId] = Math.max(
          devtoolsStateSeqByTab[item.tabId] ?? 0,
          item.seq ?? 0
        );
        if (item.inspectedBounds) {
          boundsMap[item.tabId] = item.inspectedBounds;
        }
      }
      setDevtoolsOpenByTab((prev) => ({ ...prev, ...openMap }));
      if (Object.keys(boundsMap).length > 0) {
        setInspectedBoundsByTab((prev) => ({ ...prev, ...boundsMap }));
      }
      requestAnimationFrame(syncViewport);
    });
    registerUnlisten(
      listenDevtoolsState((ev) => {
        const lastSeq = devtoolsStateSeqByTab[ev.tabId] ?? 0;
        if (typeof ev.seq === "number" && ev.seq < lastSeq) return;
        if (typeof ev.seq === "number") devtoolsStateSeqByTab[ev.tabId] = ev.seq;
        setDevtoolsOpenByTab((prev) => {
          const next = { ...prev };
          if (ev.open) next[ev.tabId] = true;
          else delete next[ev.tabId];
          return next;
        });
        if (!ev.open) {
          setInspectedBoundsByTab((prev) => {
            const next = { ...prev };
            delete next[ev.tabId];
            return next;
          });
        }
        requestAnimationFrame(syncViewport);
      })
    );
    registerUnlisten(
      listenDevtoolsInspectedBounds((ev) => {
        setInspectedBoundsByTab((prev) => ({
          ...prev,
          [ev.tabId]: { x: ev.x, y: ev.y, width: ev.width, height: ev.height }
        }));
        requestAnimationFrame(syncViewport);
      })
    );
    registerUnlisten(
      listenDevtoolsDockChanged((ev) => {
        void handlePatchSettings({ developer: { dockSide: ev.dockSide } });
        requestAnimationFrame(syncViewport);
      })
    );
    registerUnlisten(
      listenDevtoolsOpenUrl((ev) => {
        if (ev.url) void handleNewTab(ev.url);
      })
    );
    registerUnlisten(
      listenAiStream((ev) => {
        if (ev.requestId !== activeReqId()) return;
        const provider = activeReqProvider();
        if (ev.kind === "delta" && ev.text) {
          const curId = streamingMsgId();
          if (curId === null) {
            const id = msgSeq++;
            setStreamingMsgId(id);
            setMessages((prev) => [...prev, { id, role: "assistant", provider, text: ev.text! }]);
          } else {
            setMessages((prev) =>
              prev.map((m) => (m.id === curId ? { ...m, text: m.text + ev.text! } : m))
            );
          }
        } else if (ev.kind === "error") {
          const msg = ev.error || "Unknown AI error";
          setMessages((prev) => [...prev, { id: msgSeq++, role: "error", provider, text: msg }]);
          setStreamingMsgId(null);
          setActiveReqId(null);
          setBusySince(null);
          setActTask((p) =>
            p && p.taskId === ev.requestId && !["done", "stopped", "error"].includes(p.status)
              ? { ...p, status: "error" }
              : p
          );
        } else if (ev.kind === "done") {
          setStreamingMsgId(null);
          setActiveReqId(null);
          setBusySince(null);
          setActTask((p) =>
            p && p.taskId === ev.requestId && !["done", "stopped", "error"].includes(p.status)
              ? { ...p, status: "done", steps: p.steps.map((s) => (s.status === "running" ? { ...s, status: "done" } : s)) }
              : p
          );
        }
      })
    );

    const timer = setInterval(() => {
      const since = busySince();
      if (since) setSeconds(Math.floor((Date.now() - since) / 1000));
    }, 1000);

    const onKeyDown = (e: KeyboardEvent) => {
      // Never allow reload keys to reload Par's own window; always route them to the active tab
      if (e.key === "F5" && !e.altKey) {
        e.preventDefault();
        if (!showOnboarding()) runShortcut(e.ctrlKey || e.shiftKey ? "reload-no-cache" : "reload");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        if (!showOnboarding()) runShortcut(e.shiftKey ? "reload-no-cache" : "reload");
        return;
      }
      if (showOnboarding()) return;
      if ((e.shiftKey && e.key === "F10") || e.key === "ContextMenu") {
        e.preventDefault();
        const el = (document.activeElement as HTMLElement | null) ?? document.body;
        const r = el.getBoundingClientRect();
        el.dispatchEvent(
          new MouseEvent("contextmenu", {
            bubbles: true,
            cancelable: true,
            clientX: Math.round(r.left + Math.min(r.width / 2, 120)),
            clientY: Math.round(r.top + Math.min(r.height / 2, 24))
          })
        );
        return;
      }
      if (e.key === "F12") {
        e.preventDefault();
        runShortcut("open-devtools");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "i") {
        e.preventDefault();
        runShortcut("open-devtools-alt");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        runShortcut("inspect-element");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "m") {
        e.preventDefault();
        runShortcut("toggle-device-mode");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && /^[1-9]$/.test(e.key)) {
        e.preventDefault();
        runShortcut(`tab-${e.key}`);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "j") {
        e.preventDefault();
        runShortcut("quick-console");
        return;
      }
      if (e.shiftKey && e.key === "Escape") {
        e.preventDefault();
        runShortcut("task-list");
        return;
      }
      const chord = formatEventChord(e);
      const match = Object.entries(settings().shortcuts).find(
        ([, bound]) => bound.toLowerCase() === chord.toLowerCase()
      );
      if (match) {
        e.preventDefault();
        runShortcut(match[0]);
      }
    };

    const observer = new ResizeObserver(() => syncViewport());
    if (viewportRef) observer.observe(viewportRef);
    const onResize = () => {
      setNarrow(innerWidth < 1080);
      syncViewport();
    };
    const onIdle = () => {
      document.documentElement.toggleAttribute("data-idle", !document.hasFocus());
      if (!document.hasFocus()) setPeek(null);
    };
    const onMouseLeave = () => setPeek(null);
    const onGlobalContextMenu = (e: MouseEvent) => {
      e.preventDefault();
      const target = e.target as HTMLElement | null;
      if (!target) return;
      const inputEl = target.closest("input, textarea") as HTMLInputElement | HTMLTextAreaElement | null;
      if (inputEl && inputEl.type !== "range" && inputEl.type !== "checkbox") {
        const hasSel = (inputEl.selectionStart ?? 0) !== (inputEl.selectionEnd ?? 0);
        openContextMenu(e.clientX, e.clientY, buildTextFieldMenu(hasSel, true), async (actionId) => {
          inputEl.focus();
          if (actionId === "text:undo") document.execCommand("undo");
          else if (actionId === "text:cut") document.execCommand("cut");
          else if (actionId === "text:copy") document.execCommand("copy");
          else if (actionId === "text:select-all") inputEl.select();
          else if (actionId === "text:paste") {
            try {
              const clip = await navigator.clipboard.readText();
              const start = inputEl.selectionStart ?? inputEl.value.length;
              const end = inputEl.selectionEnd ?? inputEl.value.length;
              inputEl.setRangeText(clip, start, end, "end");
              inputEl.dispatchEvent(new Event("input", { bubbles: true }));
            } catch {
              document.execCommand("paste");
            }
          }
        });
        return;
      }
      const sel = window.getSelection()?.toString().trim() ?? "";
      if (sel) {
        openContextMenu(e.clientX, e.clientY, buildTextFieldMenu(true, false), (actionId) => {
          if (actionId === "text:copy") void copyText(sel, "Copied");
          else if (actionId === "text:search") void handleNewTab(sel);
          else if (actionId === "text:ask-ai") askAiWithQuote(sel);
        });
      }
    };
    const onSettingRowContext = (ev: Event) => {
      const detail = (ev as CustomEvent<{
        x: number;
        y: number;
        id?: string;
        title: string;
        modified: boolean;
        onReset?: () => void;
      }>).detail;
      const items: MenuEntry[] = [];
      if (detail.modified && detail.onReset) {
        items.push({ kind: "item", id: "set:reset", label: "Reset to default", icon: "reset" });
      }
      const sec = parseSettingsSection(activeTab()?.url);
      const link = detail.id ? `par://settings/${sec}#${detail.id}` : `par://settings/${sec}`;
      items.push({ kind: "item", id: "set:copy-link", label: "Copy link to this setting", icon: "link" });
      openContextMenu(detail.x, detail.y, items, (actionId) => {
        if (actionId === "set:reset") detail.onReset?.();
        else if (actionId === "set:copy-link") void copyText(link, "Setting link copied");
      });
    };
    const onGlobalPointerDown = (e: PointerEvent) => {
      if (inlineMenu() && !(e.target as HTMLElement).closest(".par-menu-portal")) {
        setInlineMenu(null);
      }
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("blur", onIdle);
    window.addEventListener("focus", onIdle);
    window.addEventListener("keydown", onKeyDown);
    document.addEventListener("mouseleave", onMouseLeave);
    document.addEventListener("contextmenu", onGlobalContextMenu);
    window.addEventListener("par:setting-row-context", onSettingRowContext);
    document.addEventListener("pointerdown", onGlobalPointerDown, true);
    const stopPointerLight = initPointerLight();
    syncViewport();

    onCleanup(() => {
      disposed = true;
      stopPointerLight();
      clearInterval(timer);
      for (const fn of unlisteners) fn();
      observer.disconnect();
      window.removeEventListener("resize", onResize);
      window.removeEventListener("blur", onIdle);
      window.removeEventListener("focus", onIdle);
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("mouseleave", onMouseLeave);
      document.removeEventListener("contextmenu", onGlobalContextMenu);
      window.removeEventListener("par:setting-row-context", onSettingRowContext);
      document.removeEventListener("pointerdown", onGlobalPointerDown, true);
      void closePopover("cleanup");
    });
  });

  const handleFinishOnboarding = () => {
    localStorage.setItem(ONBOARDING_KEY, "1");
    void handlePatchSettings({ system: { onboarded: true } });
    setShowOnboarding(false);
    syncViewport();
  };

  const railNode = () => (
    <VerticalTabs
      tabs={visibleTabs()}
      allTabs={tabs()}
      workspaces={wsState().workspaces}
      activeWorkspace={activeWorkspace()}
      groups={wsState().groups}
      favicons={favicons()}
      theme={resolveThemeMode(settings())}
      compact={railCompact()}
      laidCompact={!railWide.laid()}
      exitMs={exitMs()}
      middleClickCloses={settings().tabs.middleClickCloses}
      closeButtonAlways={settings().tabs.closeButton === "always"}
      activeKind={activeTab()?.kind}
      slideDir={wsSlideDir()}
      devOverrideTabIds={devOverrideTabIds()}
      actingTabId={
        actTask() && !["done", "stopped", "error"].includes(actTask()!.status)
          ? actTask()!.tabId
          : null
      }
      downloadStatus={downloadButtonStatus()}
      downloadsOpen={downloadsMenuOpen()}
      onSelect={(id) => void handleSelectTab(id)}
      onClose={(id) => void handleCloseTab(id)}
      onSleep={(id) => void handleSleepTab(id)}
      onNewTab={() => void handleNewTab()}
      onOpenDownloads={(rect) => openDownloadsMenu(rect, "up")}
      onOpenSettings={() => void handleOpenSettings("general")}
      onPeek={setPeek}
      onSwitchWorkspace={(id) => void handleSwitchWorkspace(id)}
      onOpenCreateWorkspace={() => setWsModal({ open: true, mode: "create", workspace: null })}
      onWorkspaceMenu={(e) => {
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        const items = buildWorkspaceSwitcherMenu(wsState().workspaces, activeWorkspace().id);
        openContextMenu(
          r.left,
          r.bottom + 6,
          items,
          (actionId) => {
            if (actionId.startsWith("ws:switch:")) {
              void handleSwitchWorkspace(actionId.slice("ws:switch:".length));
            } else if (actionId === "ws:new") {
              setWsModal({ open: true, mode: "create", workspace: null });
            } else if (actionId === "ws:manage") {
              void handleOpenSettings("workspaces");
            }
          },
          264,
          "workspace-menu"
        );
      }}
      onWorkspaceDotContextMenu={(e, ws) => {
        const items = buildWorkspaceDotMenu(ws, wsState().workspaces.length);
        openContextMenu(e.clientX, e.clientY, items, async (actionId) => {
          if (actionId === `ws:edit:${ws.id}`) {
            setWsModal({ open: true, mode: "edit", workspace: ws });
          } else if (actionId === `ws:duplicate:${ws.id}`) {
            setWsState(await duplicateWorkspace(ws.id));
            showToast(`Duplicated ${ws.name} layout with fresh accounts.`);
          } else if (actionId === `ws:clear-data:${ws.id}`) {
            setClearDataTarget(ws);
          } else if (actionId === `ws:delete:${ws.id}`) {
            setDeleteWsTarget(ws);
          }
        });
      }}
      onReorderWorkspaces={(ids) => void reorderWorkspaces(ids).then(setWsState)}
      onTogglePin={(id) => void togglePinTab(id).then(setTabs)}
      onReorderTabs={(ids) => void reorderTabs(activeWorkspace().id, ids).then(setTabs)}
      onGroupTabs={(tabIds) => {
        setPromptModal({
          open: true,
          title: "New tab group",
          placeholder: "Research, Reading, Docs…",
          initialValue: "Group",
          submitLabel: "Create group",
          onSubmit: (name) => {
            void createTabGroup({
              workspaceId: activeWorkspace().id,
              name,
              tabIds
            }).then(async (next) => {
              setWsState(next);
              setTabs(await listTabs());
            });
          }
        });
      }}
      onSetTabGroup={(tabId, groupId) => void setTabGroup(tabId, groupId).then(setTabs)}
      onToggleGroupFold={(g) => void updateTabGroup({ id: g.id, folded: !g.folded }).then(setWsState)}
      onGroupContextMenu={(e, g) => {
        const items = buildGroupContextMenu(g, wsState().workspaces);
        openContextMenu(e.clientX, e.clientY, items, async (actionId) => {
          if (actionId === `grp:rename:${g.id}`) {
            setPromptModal({
              open: true,
              title: "Rename group",
              placeholder: "Group name",
              initialValue: g.name,
              onSubmit: (name) => void updateTabGroup({ id: g.id, name }).then(setWsState)
            });
          } else if (actionId === `grp:new-tab:${g.id}`) {
            setTabs(await createTabInWorkspace("https://duckduckgo.com", g.workspaceId, g.id));
          } else if (actionId === `grp:sleep:${g.id}`) {
            setTabs(await sleepTabGroup(g.id));
          } else if (actionId.startsWith(`grp:color:${g.id}:`)) {
            const color = actionId.slice(`grp:color:${g.id}:`.length);
            setWsState(await updateTabGroup({ id: g.id, color }));
          } else if (actionId.startsWith(`grp:move-ws:${g.id}:`)) {
            const targetWs = actionId.slice(`grp:move-ws:${g.id}:`.length);
            setWsState(await moveGroupToWorkspace(g.id, targetWs));
            setTabs(await listTabs());
          } else if (actionId === `grp:ungroup:${g.id}`) {
            setWsState(await ungroupTabGroup(g.id));
            setTabs(await listTabs());
          } else if (actionId === `grp:close:${g.id}`) {
            void handleCloseGroup(g.id);
          }
        });
      }}
      onTabContextMenu={(e, tab) => {
        const items = buildTabContextMenu(tab, tabs(), wsState().groups, wsState().workspaces);
        openContextMenu(e.clientX, e.clientY, items, async (actionId) => {
          if (actionId.startsWith("tab:add-group:")) {
            const gid = actionId.slice("tab:add-group:".length);
            setTabs(await setTabGroup(tab.id, gid));
            return;
          }
          if (actionId.startsWith("tab:move-ws:")) {
            const targetWs = actionId.slice("tab:move-ws:".length);
            void handleMoveTabToWorkspace(tab, targetWs);
            return;
          }
          switch (actionId) {
            case "tab:go-pinned": setTabs(await goToPinnedUrl(tab.id)); break;
            case "tab:use-current-pin":
              setTabs(await updatePinUrl(tab.id));
              showToast("Updated pinned address.");
              break;
            case "tab:rename":
              setPromptModal({
                open: true,
                title: "Rename tab",
                placeholder: "Tab name",
                initialValue: tab.title,
                onSubmit: (title) => void renameTab(tab.id, title).then(setTabs)
              });
              break;
            case "tab:new-group":
              setPromptModal({
                open: true,
                title: "New tab group",
                placeholder: "Research, Reading…",
                initialValue: "Group",
                submitLabel: "Create group",
                onSubmit: (name) => {
                  void createTabGroup({
                    workspaceId: tab.workspaceId,
                    name,
                    tabIds: [tab.id]
                  }).then(async (next) => {
                    setWsState(next);
                    setTabs(await listTabs());
                  });
                }
              });
              break;
            case "tab:remove-group": setTabs(await setTabGroup(tab.id, null)); break;
            case "tab:reload": void reloadTabById(tab.id); break;
            case "tab:duplicate": setTabs(await duplicateTab(tab.id)); break;
            case "tab:pin": setTabs(await togglePinTab(tab.id)); break;
            case "tab:sleep": void handleSleepTab(tab.id); break;
            case "tab:copy-link": void copyText(tab.url, "Tab link copied"); break;
            case "tab:ask-ai":
              await handleSelectTab(tab.id);
              setAiOpen(true);
              break;
            case "tab:close": void handleCloseTab(tab.id); break;
            case "tab:close-others": setTabs(await closeOtherTabs(tab.id)); break;
            case "tab:close-below": setTabs(await closeTabsBelow(tab.id)); break;
            case "tab:reopen": void handleReopenTab(); break;
          }
        });
      }}
      onRailContextMenu={(e) => {
        const items = buildEmptyRailMenu(railCompact(), settings().layout.railSide);
        openContextMenu(e.clientX, e.clientY, items, (actionId) => {
          switch (actionId) {
            case "rail:new-tab": void handleNewTab(); break;
            case "rail:reopen": void handleReopenTab(); break;
            case "rail:toggle-compact": setCompactOverride((c) => !(c ?? railCompact())); break;
            case "rail:flip-side":
              void handlePatchSettings({
                layout: { railSide: settings().layout.railSide === "left" ? "right" : "left" }
              });
              break;
            case "rail:layout-settings": void handleOpenSettings("layout"); break;
          }
        });
      }}
      onDownloadsContextMenu={(e) => {
        const folder = settings().downloads.folder;
        openContextMenu(e.clientX, e.clientY, buildDownloadsButtonMenu(Boolean(folder)), (actionId) => {
          if (actionId === "dl:open-folder" && folder) void openDataFolder(folder);
          else if (actionId === "dl:see-all") void handleOpenDownloads();
          else if (actionId === "dl:settings") void handleOpenSettings("downloads");
        });
      }}
    />
  );

  const aiNode = () => (
    <Show when={aiDock.laid()}>
      <AiSubpanel
        phase={aiDock.phase()}
        workspaceId={activeWorkspace().id}
        providers={providers()}
        selectedProvider={settings().ai.defaultProvider}
        activeReqProvider={activeReqProvider()}
        defaultProviderVersion={defaultAiVersion()}
        activeTab={activeTab()}
        tabs={visibleTabs()}
        messages={messages()}
        busySince={busySince()}
        streamingMsgId={streamingMsgId()}
        seconds={seconds()}
        quickPrompts={settings().ai.quickPrompts}
        defaultAttachPage={settings().ai.attachPage}
        tellOpenTabs={settings().ai.tellOpenTabs}
        letParAct={settings().ai.letParAct ?? true}
        actConsented={(settings().ai.actConsentedWorkspaces ?? []).includes(activeWorkspace().id)}
        actTask={actTask()}
        onConsentActWorkspace={async () => {
          const cur = settings().ai.actConsentedWorkspaces ?? [];
          const wsId = activeWorkspace().id;
          if (!cur.includes(wsId)) {
            await handlePatchSettings({ ai: { actConsentedWorkspaces: [...cur, wsId] } });
          }
        }}
        onActApproval={async (taskId, approved, questionId) => {
          await actRespondApproval(taskId, approved, questionId);
          setActTask((p) => (p && p.taskId === taskId ? { ...p, status: "running", approval: undefined } : p));
        }}
        onActYourTurn={async (taskId, action, questionId) => {
          await actRespondYourTurn(taskId, action, questionId);
          setActTask((p) => (p && p.taskId === taskId ? { ...p, status: action === "stop" ? "stopped" : "running", yourTurnMessage: undefined, yourTurnQuestionId: undefined } : p));
        }}
        onActChoice={async (taskId, choice, questionId) => {
          await actRespondChoice(taskId, choice, questionId);
          setActTask((p) => (p && p.taskId === taskId ? { ...p, status: "running", choice: undefined } : p));
        }}
        onActPause={async (taskId) => {
          await actPauseTask(taskId);
        }}
        onActResume={async (taskId) => {
          await actResumeTask(taskId);
        }}
        onActStop={async (taskId) => {
          await actStopTask(taskId);
          setActTask((p) => (p && p.taskId === taskId ? { ...p, status: "stopped" } : p));
        }}
        onToggleTellOpenTabs={(v) => void handlePatchSettings({ ai: { tellOpenTabs: v } })}
        onOpenLink={(u) => void handleNewTab(u)}
        onSend={handleSendAi}
        onStop={handleStopAi}
        onClearMessages={() => {
          setMessages([]);
          setActTask(null);
        }}
        onSelectProvider={(id) => void handlePatchSettings({ ai: { defaultProvider: id } })}
        onClose={() => setAiOpen(false)}
        prefillText={prefillAi()}
        onHeaderContextMenu={(e) => {
          const side = settings().layout.aiSide;
          const items: MenuEntry[] = [
            { kind: "item", id: "ai:new-chat", label: "New chat", icon: "plus", disabled: messages().length === 0 },
            { kind: "item", id: "ai:flip-side", label: side === "right" ? "Move panel to left" : "Move panel to right", icon: "panel" },
            { kind: "divider" },
            { kind: "item", id: "ai:settings", label: "AI settings", icon: "settings" }
          ];
          openContextMenu(e.clientX, e.clientY, items, (actionId) => {
            if (actionId === "ai:new-chat") setMessages([]);
            else if (actionId === "ai:flip-side") void handlePatchSettings({ layout: { aiSide: side === "right" ? "left" : "right" } });
            else if (actionId === "ai:settings") void handleOpenSettings("ai");
          });
        }}
        onMessageContextMenu={(e, msg, extra) => {
          const items: MenuEntry[] = [];
          if (extra.linkHref) {
            items.push({ kind: "item", id: "msg:open-link", label: "Open link in new tab", icon: "external" });
            items.push({ kind: "item", id: "msg:copy-link", label: "Copy link", icon: "link" });
            items.push({ kind: "divider" });
          }
          if (extra.codeText) {
            items.push({ kind: "item", id: "msg:copy-code", label: "Copy code", icon: "code" });
            items.push({ kind: "divider" });
          }
          if (msg.role === "user") {
            items.push({ kind: "item", id: "msg:copy", label: "Copy", icon: "copy" });
            items.push({ kind: "item", id: "msg:edit", label: "Edit and send again", icon: "edit" });
          } else {
            items.push({ kind: "item", id: "msg:copy", label: "Copy", icon: "copy" });
            items.push({ kind: "item", id: "msg:copy-plain", label: "Copy as plain text", icon: "copy" });
            items.push({ kind: "item", id: "msg:retry", label: "Try again", icon: "reload", disabled: Boolean(busySince()) });
          }
          openContextMenu(e.clientX, e.clientY, items, (actionId) => {
            if (actionId === "msg:open-link" && extra.linkHref) void handleNewTab(extra.linkHref);
            else if (actionId === "msg:copy-link" && extra.linkHref) void copyText(extra.linkHref, "Link copied");
            else if (actionId === "msg:copy-code" && extra.codeText) void copyText(extra.codeText, "Code copied");
            else if (actionId === "msg:copy") void copyText(msg.text, "Copied");
            else if (actionId === "msg:copy-plain") void copyText(stripMarkdown(msg.text), "Plain text copied");
            else if (actionId === "msg:edit") extra.onEdit();
            else if (actionId === "msg:retry") extra.onRetry();
          });
        }}
      />
    </Show>
  );

  const isWebStage = () =>
    activeTab()?.kind === "web" && isTauriRuntime() && !wakeError() && !activeTabError();

  const addressSuggestContext: AddressSuggestContext = {
    settings,
    workspaceId: () => activeWorkspace().id,
    profileKey: () => activeWorkspace().profileId ?? activeWorkspace().id,
    activeTabId: () => activeTab()?.id ?? "",
    theme: () => resolveThemeMode(settings()),
    accent: () => effectiveAccent(),
    openTabs: () => tabs().filter((t) => t.workspaceId === activeWorkspace().id),
    pinnedAndShortcuts: () => {
      const pins = tabs()
        .filter((t) => t.workspaceId === activeWorkspace().id && t.pinned && !t.url.startsWith("par://"))
        .map((t) => ({ title: t.title, url: t.url }));
      const hd = homeStoreData();
      const shortcuts: { title: string; url: string }[] = [];
      if (hd && Array.isArray(hd.pages)) {
        const wsLayoutId = activeWorkspace().homeLayoutId;
        const page =
          hd.pages.find((p) => p.id === wsLayoutId) ??
          hd.pages.find((p) => p.id === hd.activePageId) ??
          hd.pages[0];
        const layoutTiles = page?.layouts
          ? (page.layouts.lg ?? page.layouts.md ?? Object.values(page.layouts)[0] ?? [])
          : [];
        if (Array.isArray(layoutTiles)) {
          for (const tile of layoutTiles) {
            if (tile.type !== "shortcuts") continue;
            const rawItems = tile.config?.items;
            const list = Array.isArray(rawItems)
              ? (rawItems as { name?: string; title?: string; url?: string }[])
              : [
                  { name: "GitHub", url: "https://github.com" },
                  { name: "YouTube", url: "https://youtube.com" },
                  { name: "Gmail", url: "https://mail.google.com" },
                  { name: "DuckDuckGo", url: "https://duckduckgo.com" },
                ];
            for (const item of list) {
              if (item.url && !item.url.startsWith("par://")) {
                shortcuts.push({ title: item.name || item.title || item.url, url: item.url });
              }
            }
          }
        }
      }
      return [...pins, ...shortcuts];
    },
    onNavigate: (urlOrQuery, navOpts) => {
      if (navOpts?.newTab) {
        void handleNewTab(urlOrQuery, navOpts.typed);
      } else {
        void handleNavigate(urlOrQuery, navOpts?.typed);
      }
    },
    onSwitchTab: (tabId) => void handleSelectTab(tabId),
    onAskAi: (prompt) => {
      setAiOpen(true);
      setPrefillAi((p) => ({ seq: (p?.seq ?? 0) + 1, text: prompt }));
      void handleSendAi(prompt, [], [], settings().ai.tellOpenTabs);
    },
  };
  setGlobalAddressSuggestContext(addressSuggestContext);

  return (
    <div class="par-app">
      <TitleBar
        activeTabId={activeTab()?.id}
        activeUrl={activeTab()?.url ?? ""}
        hasError={Boolean(activeTabError())}
        peek={peek()}
        veiled={showOnboarding()}
        compact={railCompact()}
        aiOpen={aiOpen()}
        readyAiCount={readyAiCount()}
        addressBarMode={settings().layout.addressBarMode}
        toolbarButtons={settings().layout.toolbarButtons}
        downloadStatus={downloadButtonStatus()}
        downloadsOpen={downloadsMenuOpen()}
        suggestContext={addressSuggestContext}
        urlInputRef={(el) => (urlInputEl = el)}
        onNavigate={(u) => void handleNavigate(u)}
        onToggleCompact={() => setCompactOverride((c) => !(c ?? railCompact()))}
        onToggleAi={() => setAiOpen((o) => !o)}
        onOpenHome={() => void handleOpenHome()}
        onOpenDownloads={(rect) => openDownloadsMenu(rect, "down")}
        onOpenOnboarding={() => setShowOnboarding(true)}
        onReloadContextMenu={(e) => {
          openContextMenu(e.clientX, e.clientY, buildReloadMenu(), (actionId) => {
            if (actionId === "nav:reload") void navReload();
            else if (actionId === "nav:reload-no-cache") void reloadNoCache();
            else if (actionId === "nav:stop") void webTabAction("stop");
          });
        }}
        onAddressContextMenu={(e, input) => {
          const hasSel = (input.selectionStart ?? 0) !== (input.selectionEnd ?? 0);
          const curUrl = activeTab()?.url ?? "";
          openContextMenu(e.clientX, e.clientY, buildAddressBarMenu(hasSel, curUrl), async (actionId) => {
            input.focus();
            if (actionId === "addr:cut") document.execCommand("cut");
            else if (actionId === "addr:copy") document.execCommand("copy");
            else if (actionId === "addr:select-all") input.select();
            else if (actionId === "addr:copy-page-link" && curUrl) void copyText(curUrl, "Page link copied");
            else if (actionId === "addr:paste" || actionId === "addr:paste-go") {
              try {
                const clip = await navigator.clipboard.readText();
                if (actionId === "addr:paste-go" && clip.trim()) {
                  void handleNavigate(clip.trim());
                } else {
                  const start = input.selectionStart ?? input.value.length;
                  const end = input.selectionEnd ?? input.value.length;
                  input.setRangeText(clip, start, end, "end");
                  input.dispatchEvent(new Event("input", { bubbles: true }));
                }
              } catch {
                document.execCommand("paste");
              }
            }
          });
        }}
        onToolbarButtonContextMenu={(e, btnId, label) => {
          openContextMenu(e.clientX, e.clientY, buildToolbarButtonMenu(btnId, label), (actionId) => {
            if (actionId.startsWith("tb:hide:")) {
              const id = actionId.slice("tb:hide:".length);
              const next = settings().layout.toolbarButtons.filter((b) => b !== id);
              void handlePatchSettings({ layout: { toolbarButtons: next } });
            } else if (actionId === "tb:customize") {
              void handleOpenSettings("layout");
            }
          });
        }}
        onDownloadsContextMenu={(e) => {
          openContextMenu(e.clientX, e.clientY, buildDownloadsButtonMenu(true), (actionId) => {
            if (actionId === "dl:open-folder") void openDownloadsFolder();
            else if (actionId === "dl:see-all") void handleOpenDownloads();
            else if (actionId === "dl:settings") void handleOpenSettings("downloads");
          });
        }}
      />

      <div class="body" inert={showOnboarding()}>
        <Show when={settings().layout.railSide === "left"}>{railNode()}</Show>
        <Show when={settings().layout.aiSide === "left"}>{aiNode()}</Show>

        <main
          ref={viewportRef}
          class="stage"
          classList={{
            "ring-2 ring-amber-400/80 ring-inset": Boolean(
              actTask() &&
                !["done", "stopped", "error"].includes(actTask()!.status) &&
                actTask()!.tabId === activeTab()?.id
            )
          }}
          data-page={isWebStage() ? "native" : undefined}
        >
          <Show when={!activeTab() || activeTab()?.kind === "home"}>
            <HomeCanvas
              isVisible={!activeTab() || activeTab()?.kind === "home"}
              workspaceHomeLayoutId={activeWorkspace()?.homeLayoutId}
              tabs={tabs()}
              onOpen={(u) => void handleNavigate(u)}
              onSwitchTab={(id) => void handleSelectTab(id)}
              onOpenAi={(prefill) => {
                if (prefill) askAiWithQuote(prefill);
                else setAiOpen(true);
              }}
              onOpenDownloads={() => void openInternalTab("downloads", "par://downloads")}
              onNotify={(msg) => showToast(msg)}
              onWorkspaceHomeLayoutChange={(pageId) => {
                const ws = activeWorkspace();
                if (ws) void updateWorkspace({ id: ws.id, homeLayoutId: pageId });
              }}
              onBackgroundContextMenu={(e) => {
                const items: MenuEntry[] = [
                  { kind: "item", id: "home:bg", label: "Change background", icon: "image" },
                  { kind: "item", id: "home:settings", label: "Home settings", icon: "settings" }
                ];
                openContextMenu(e.clientX, e.clientY, items, (actionId) => {
                  if (actionId === "home:bg") void handleOpenSettings("appearance");
                  else if (actionId === "home:settings") void handleOpenSettings("home");
                });
              }}
            />
          </Show>
          <Show when={activeTab()?.kind === "settings"}>
            <SettingsPage
              settings={settings()}
              section={parseSettingsSection(activeTab()?.url)}
              providers={providers()}
              loadingProviders={loadingProviders()}
              workspaces={wsState().workspaces}
              activeWorkspace={activeWorkspace()}
              startupWorkspaceId={wsState().startupWorkspaceId}
              onChangeSection={(sec) => void handleOpenSettings(sec)}
              onPatch={handlePatchSettings}
              onReset={handleResetSettings}
              onPreviewAccent={handlePreviewAccent}
              onRefreshProviders={() => void refreshProviders()}
              onToast={showToast}
              onSwitchWorkspace={(id) => void handleSwitchWorkspace(id)}
              onOpenCreateWorkspace={() => setWsModal({ open: true, mode: "create", workspace: null })}
              onEditWorkspace={(ws) => setWsModal({ open: true, mode: "edit", workspace: ws })}
              onDuplicateWorkspace={(id) =>
                void duplicateWorkspace(id).then((next) => {
                  setWsState(next);
                  showToast("Workspace layout duplicated with fresh accounts.");
                })
              }
              onDeleteWorkspace={(ws) => setDeleteWsTarget(ws)}
              onReorderWorkspaces={(ids) => void reorderWorkspaces(ids).then(setWsState)}
              onSetStartupWorkspace={(id) => void setStartupWorkspace(id).then(setWsState)}
              onUpdateWorkspaceAppearance={(p) =>
                void updateWorkspace({
                  id: activeWorkspace().id,
                  accent: p.accent,
                  theme: p.theme,
                  background: p.background
                }).then(setWsState)
              }
              onApplyAppearanceToAll={() => {
                const ap = activeWorkspace().appearance;
                void applyWorkspaceAppearanceToAll({
                  accent: ap.accent,
                  theme: ap.theme,
                  background: ap.background
                }).then((next) => {
                  setWsState(next);
                  showToast("Applied this theme and color to all workspaces.");
                });
              }}
              onClearWorkspaceData={(wid) => {
                const ws = wsState().workspaces.find((w) => w.id === wid);
                if (ws) setClearDataTarget(ws);
              }}
            />
          </Show>
          <Show when={activeTab()?.kind === "downloads"}>
            <DownloadsPage
              downloadFolder={settings().downloads.folder}
              onOpenSettings={() => void handleOpenSettings("downloads")}
              onCopyLink={(u) => void copyText(u, "Download link copied")}
            />
          </Show>
          <Show when={activeTab()?.kind === "source"}>
            {(() => {
              const src = () => {
                const tid = activeTab()?.id ?? "";
                return sourceTabs()[tid] ?? { url: activeTab()?.url.replace(/^par:\/\/source\//, "") ?? "", html: "" };
              };
              return (
                <SourceViewer
                  url={src().url}
                  html={src().html}
                  onCopy={(text) => void copyText(text, "Page source copied")}
                />
              );
            })()}
          </Show>
          <Show
            when={
              activeTabError()
                ? `${activeTabError()!.tabId}::${activeTabError()!.url}::${activeTabError()!.isCrash ? "c" : activeTabError()!.isCertError ? "cert" : "e"}`
                : null
            }
            keyed
          >
            {(_errKey) => {
              const err = () => activeTabError()!;
              const buildSearchUrl = (query: string) => {
                const g = settings().general;
                const q = encodeURIComponent(query);
                if (g.searchEngine === "google") return `https://www.google.com/search?q=${q}`;
                if (g.searchEngine === "bing") return `https://www.bing.com/search?q=${q}`;
                if (g.searchEngine === "startpage") return `https://www.startpage.com/sp/search?query=${q}`;
                if (g.searchEngine === "custom" && g.customSearchUrl.includes("%s")) {
                  return g.customSearchUrl.replace("%s", q);
                }
                return `https://duckduckgo.com/?q=${q}`;
              };
              const hostOf = (raw: string) => {
                try {
                  return new URL(raw).hostname || raw;
                } catch {
                  return raw || "this site";
                }
              };
              return (
                <ErrorPage
                  error={err()}
                  active={true}
                  gameEnabled={settings().general.gameOnErrorPages}
                  reducedMotion={effectiveMotion() === "minimal"}
                  theme={resolveThemeMode(settings())}
                  onRetry={(manual) => {
                    if (manual && err().isPost) {
                      setPostRetryTarget({ tabId: err().tabId, host: hostOf(err().url) });
                      return;
                    }
                    void navReload();
                  }}
                  onGoBack={() => void navBack()}
                  onSearch={(q) => void handleNavigate(buildSearchUrl(q))}
                  onNetworkSettings={() => void openNetworkSettings()}
                  onClearSiteCookies={() =>
                    setClearSiteCookiesTarget({
                      tabId: err().tabId,
                      url: err().url,
                      host: hostOf(err().url)
                    })
                  }
                  onProbeSite={(u) => probeSiteReachable(u)}
                  onCopyDetails={(text) => void copyText(text, "Technical details copied")}
                  onAskAi={(prompt) => askAiWithQuote(prompt)}
                />
              );
            }}
          </Show>
          <Show when={wakeError()}>
            {(err) => (
              <div class="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
                <p class="text-par-text-2">Could not wake this tab: {err().message}</p>
                <button type="button" class="btn-primary press" onClick={() => void handleSelectTab(err().tabId)}>
                  Retry
                </button>
              </div>
            )}
          </Show>
          <Show keyed when={props.stagePreview && !wizard.laid() && activeTab()}>{(tab) => props.stagePreview!(tab)}</Show>
          <Show when={quickConsoleOpen() && settings().developer.showDeveloperTools && activeTab()?.kind === "web" && !activeTabError()}>
            <div class="absolute inset-x-0 bottom-0 z-20">
              <QuickConsole
                tab={activeTab()!}
                overrides={devOverridesByTab()[activeTab()!.id] ?? DEFAULT_DEV_OVERRIDES}
                onOverridesChange={(next) =>
                  setDevOverridesByTab((prev) => ({ ...prev, [activeTab()!.id]: next }))
                }
                onOpenFullTools={() => {
                  setQuickConsoleOpen(false);
                  void handleOpenOrToggleDevtools(activeTab()!.id, { toggle: false });
                }}
                onClose={() => {
                  setQuickConsoleOpen(false);
                  requestAnimationFrame(syncViewport);
                }}
              />
            </div>
          </Show>
        </main>

        <Show when={settings().layout.aiSide === "right"}>{aiNode()}</Show>
        <Show when={settings().layout.railSide === "right"}>{railNode()}</Show>
      </div>

      <Show when={wizard.laid()}>
        <OnboardingWizard
          phase={wizard.phase()}
          providers={providers()}
          loading={loadingProviders()}
          defaultProvider={settings().ai.defaultProvider}
          apiVendor={settings().ai.apiVendor}
          onRefresh={() => void refreshProviders()}
          onSelectDefault={(id) => void handlePatchSettings({ ai: { defaultProvider: id } })}
          onSelectApiVendor={(v) => void handlePatchSettings({ ai: { apiVendor: v } })}
          onFinish={handleFinishOnboarding}
        />
      </Show>

      <Toast message={toast()} onDismiss={() => setToast(null)} />

      <Show when={undoGroupVisible()}>
        <div
          class="par-toast rim"
          style={{ bottom: toast() ? "66px" : "20px", display: "flex", "align-items": "center", gap: "10px" }}
          role="status"
        >
          <span>Group closed.</span>
          <button
            type="button"
            class="btn-quiet hov press"
            style={{ height: "26px", padding: "0 10px" }}
            onClick={() => void handleUndoCloseGroup()}
          >
            Undo
          </button>
        </div>
      </Show>

      <WorkspaceModal
        open={wsModal().open}
        mode={wsModal().mode}
        workspace={wsModal().workspace}
        workspaces={wsState().workspaces}
        defaultTheme={activeWorkspace().appearance.theme}
        onClose={() => setWsModal({ open: false, mode: "create", workspace: null })}
        onSaveCreate={(data) => {
          void createWorkspace(data).then(async (next) => {
            setWsState(next);
            setTabs(await listTabs());
            showToast(`Created workspace "${data.name}".`);
          });
        }}
        onSaveEdit={(data) => {
          void updateWorkspace(data).then((next) => {
            setWsState(next);
            showToast(`Updated workspace "${data.name}".`);
          });
        }}
      />

      <Show when={promptModal()}>
        {(pm) => (
          <TextPromptModal
            open={pm().open}
            title={pm().title}
            placeholder={pm().placeholder}
            initialValue={pm().initialValue}
            submitLabel={pm().submitLabel}
            onClose={() => setPromptModal(null)}
            onSubmit={(val) => pm().onSubmit(val)}
          />
        )}
      </Show>

      <Show when={clearSiteCookiesTarget()}>
        {(target) => (
          <ConfirmDialog
            open={true}
            title={`Clear cookies for ${target().host}?`}
            description={`This clears cookies only for ${target().host} in this workspace. Other websites and workspaces won't be affected.`}
            confirmLabel="Clear site cookies"
            onCancel={() => setClearSiteCookiesTarget(null)}
            onConfirm={() => {
              const t = target();
              setClearSiteCookiesTarget(null);
              void clearSiteCookies(t.tabId, t.url)
                .then(() => {
                  showToast(`Cleared cookies for ${t.host}.`);
                  void navReload();
                })
                .catch((err) => showToast(`Could not clear cookies for ${t.host}: ${String(err)}`));
            }}
          />
        )}
      </Show>

      <Show when={postRetryTarget()}>
        {(target) => (
          <ConfirmDialog
            open={true}
            title={`Resend form data to ${target().host}?`}
            description={`This page failed after sending a form. Trying again will resend that data to ${target().host}, which could repeat a submission.`}
            confirmLabel="Resend and try again"
            onCancel={() => setPostRetryTarget(null)}
            onConfirm={() => {
              setPostRetryTarget(null);
              void navReload();
            }}
          />
        )}
      </Show>

      <Show when={clearDataTarget()}>
        {(ws) => {
          const sharedWith = () =>
            wsState()
              .workspaces.filter(
                (o) => o.id !== ws().id && (o.profileId ?? null) === (ws().profileId ?? null)
              )
              .map((o) => o.name);
          return (
            <ConfirmDialog
              open={true}
              title={`Clear website data for ${ws().name}?`}
              description={
                sharedWith().length > 0
                  ? `Cookies, cache, and site storage for ${ws().name} will be cleared (this also affects ${sharedWith().join(", ")}, which shares its accounts). You will be signed out of websites in these workspaces.`
                  : `Cookies, cache, and site storage for ${ws().name} will be cleared. You will be signed out of websites in ${ws().name}.`
              }
              confirmLabel="Clear data"
              onCancel={() => setClearDataTarget(null)}
              onConfirm={() => {
                const targetId = ws().id;
                const targetName = ws().name;
                setClearDataTarget(null);
                void clearBrowsingData("all", ["cookies", "cache", "siteData"], targetId, "workspace")
                  .then(() => showToast(`Cleared cookies, cache, and site storage for ${targetName}.`))
                  .catch((err) => showToast(`Could not clear data for ${targetName}: ${String(err)}`));
              }}
            />
          );
        }}
      </Show>

      <Show when={deleteWsTarget()}>
        {(ws) => {
          const tabCount = () => tabs().filter((t) => t.workspaceId === ws().id && t.kind === "web").length;
          const isShared = () =>
            wsState().workspaces.some(
              (o) => o.id !== ws().id && (o.profileId ?? null) === (ws().profileId ?? null)
            );
          return (
            <ConfirmDialog
              open={true}
              title={`Delete ${ws().name}?`}
              description={
                isShared()
                  ? `${tabCount()} tabs in ${ws().name} will be removed. Its shared website sign-ins will be kept for the other workspace using them.`
                  : `${tabCount()} tabs and its website sign-ins on this PC will be removed.`
              }
              confirmLabel={`Delete ${ws().name}`}
              onCancel={() => setDeleteWsTarget(null)}
              onConfirm={() => {
                const targetId = ws().id;
                const targetName = ws().name;
                setDeleteWsTarget(null);
                void deleteWorkspace(targetId)
                  .then(async (next) => {
                    setWsState(next);
                    setTabs(await listTabs());
                    showToast(next.warning ?? `Deleted workspace "${targetName}".`);
                  })
                  .catch((err) => showToast(`Could not delete ${targetName}: ${String(err)}`));
              }}
            />
          );
        }}
      </Show>

      <Show when={!isTauriRuntime() && downloadsMenuOpen()}>
        <div class="fixed inset-0 z-40" onClick={() => setDownloadsMenuOpen(false)} />
        <div class="fixed right-4 top-14 z-50 h-[420px] w-[360px]">
          <DownloadsMenu
            onClose={() => setDownloadsMenuOpen(false)}
            onSeeAll={() => {
              setDownloadsMenuOpen(false);
              void handleOpenDownloads();
            }}
          />
        </div>
      </Show>

      <Show when={taskListOpen()}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-sm"
          onClick={() => setTaskListOpen(false)}
        >
          <div
            class="w-[540px] max-w-[92vw] max-h-[75vh] flex flex-col rounded-2xl border border-[var(--par-border)] bg-[var(--par-surface-1)] p-4 shadow-2xl text-xs"
            onClick={(e) => e.stopPropagation()}
          >
            <div class="mb-3 flex items-center justify-between">
              <div>
                <h2 class="text-sm font-semibold text-par-text-1">Task list</h2>
                <p class="text-[11px] text-par-text-3">
                  {tabs().filter((t) => !t.sleeping).length} awake, {tabs().filter((t) => t.sleeping).length} sleeping
                </p>
              </div>
              <button
                type="button"
                class="rounded-lg border border-white/15 px-2.5 py-1 text-par-text-2 hover:bg-white/10"
                onClick={() => setTaskListOpen(false)}
              >
                Close
              </button>
            </div>
            <div class="flex-1 space-y-1 overflow-y-auto pr-1">
              <For each={tabs()}>
                {(t) => (
                  <div class="flex items-center justify-between gap-2 rounded-lg bg-white/[0.04] px-2.5 py-2">
                    <div class="min-w-0 flex-1">
                      <div class="truncate font-medium text-par-text-1">{t.title || t.url}</div>
                      <div class="truncate text-[10px] text-par-text-3">{t.sleeping ? "Sleeping" : t.kind === "web" ? "Awake webview" : "Internal"} · {t.url}</div>
                    </div>
                    <div class="flex items-center gap-1 shrink-0">
                      <Show when={t.kind === "web" && !t.sleeping}>
                        <button
                          type="button"
                          class="rounded bg-white/10 px-2 py-1 text-[11px] text-par-text-2 hover:bg-white/15"
                          onClick={() => void handleSleepTab(t.id)}
                        >
                          Sleep
                        </button>
                      </Show>
                      <button
                        type="button"
                        class="rounded bg-rose-500/20 px-2 py-1 text-[11px] text-rose-300 hover:bg-rose-500/30"
                        onClick={() => void handleCloseTab(t.id)}
                      >
                        End
                      </button>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </div>
        </div>
      </Show>

      <Show when={inlineMenu()}>
        {(m) => (
          <Portal>
            <div
              class="par-menu-portal"
              style={{ left: `${m().x}px`, top: `${m().y}px`, width: `${m().width}px` }}
            >
              <Menu
                items={m().items}
                role="menu"
                width={m().width}
                maxHeight={380}
                onSelect={(actionId) => {
                  const fn = m().onSelect;
                  setInlineMenu(null);
                  fn(actionId);
                }}
                onClose={() => setInlineMenu(null)}
              />
            </div>
          </Portal>
        )}
      </Show>
    </div>
  );
}
