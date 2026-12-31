import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import type {
  AiProviderKind,
  AiProviderStatus,
  FaviconUpdatedPayload,
  ParSettings,
  SettingsLoadResponse,
  SystemStats,
  TabErrorInfo,
  TabInfo,
  TabKind,
  ViewportRect,
  WorkspaceStatePayload,
  HomeStoreData,
  CalendarStatePayload,
  CalendarEvent,
  AiModelEntry,
  AiCatalogItem,
  DownloadItem
} from "../../../protocol";
import type { PopoverMenuPayload, WebContextMenuEvent } from "./menu";

export interface TabContextInput {
  id?: string;
  title: string;
  url: string;
}

export interface FileContextInput {
  name: string;
  content: string;
  clipped?: boolean;
}

export interface ChatTurnInput {
  role: "user" | "assistant";
  text: string;
}

export interface AiStreamEvent {
  requestId: string;
  kind: "delta" | "done" | "error";
  text?: string | null;
  error?: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const DEFAULT_SETTINGS: ParSettings = {
  version: 1,
  general: {
    onStart: "restore",
    startupUrls: [],
    newTabTarget: "home",
    newTabUrl: "",
    searchEngine: "duckduckgo",
    customSearchUrl: "https://duckduckgo.com/?q=%s",
    searchKeywords: [
      { keyword: "yt", url: "https://www.youtube.com/results?search_query=%s" },
      { keyword: "gh", url: "https://github.com/search?q=%s" },
      { keyword: "w", url: "https://en.wikipedia.org/w/index.php?search=%s" }
    ],
    confirmCloseMultipleTabs: true,
    gameOnErrorPages: true,
    suggestSites: true,
    inlineAutocomplete: true,
    rememberVisits: true
  },
  appearance: {
    theme: "dark",
    accent: "#a5d4ff",
    glassStrength: 75,
    reduceTransparency: false,
    pointerLight: true,
    iconFollowsColor: true,
    background: "feathers",
    backgroundColor: "#0b0f17",
    backgroundGradient: "linear-gradient(135deg, #0b1324 0%, #161026 55%, #0b0f17 100%)",
    backgroundImage: "",
    density: "comfortable",
    textSize: 100,
    uiFont: "system",
    cornerRadius: "standard",
    motion: "full",
    webColorScheme: "follow"
  },
  layout: {
    railSide: "left",
    railWidth: 240,
    compactMode: "narrow",
    aiSide: "right",
    aiWidth: 376,
    toolbarButtons: ["back", "forward", "reload", "home", "downloads", "ai"],
    addressBarMode: "host"
  },
  tabs: {
    sleepAfterMin: 15,
    neverSleepSites: [],
    keepAwakeAudio: true,
    newTabPosition: "end",
    afterClose: "neighbour",
    middleClickCloses: true,
    closeButton: "hover"
  },
  ai: {
    defaultProvider: "claude",
    apiVendor: "anthropic",
    models: {},
    binaryPaths: {},
    tellOpenTabs: true,
    attachPage: "always",
    pageTextLimit: 8000,
    neverReadSites: [],
    answerLanguage: "auto",
    answerLength: "balanced",
    customInstructions: "",
    quickPrompts: ["Summarize this page in 5 bullets", "What should I watch out for here?"],
    keepConversations: "session",
    letParAct: true,
    actConsentedWorkspaces: []
  },
  downloads: {
    folder: "",
    askEachTime: false,
    byType: {},
    nameConflict: "keepBoth",
    notifyDone: true,
    showFolderDone: false,
    clearFinished: "never",
    warnExecutables: true
  },
  privacy: {
    trackingPrevention: "balanced",
    clearOnExit: [],
    permissions: {
      camera: "ask",
      microphone: "ask",
      location: "ask",
      notifications: "ask",
      clipboard: "ask"
    },
    savePasswords: false,
    autofill: false
  },
  shortcuts: {
    "new-tab": "Ctrl+T",
    "close-tab": "Ctrl+W",
    "reopen-tab": "Ctrl+Shift+T",
    "focus-url": "Ctrl+L",
    reload: "Ctrl+R",
    back: "Alt+ArrowLeft",
    forward: "Alt+ArrowRight",
    "toggle-compact": "Ctrl+B",
    "toggle-ai": "Ctrl+I",
    "open-settings": "Ctrl+,",
    "open-downloads": "Ctrl+J",
    "next-tab": "Ctrl+Tab",
    "prev-tab": "Ctrl+Shift+Tab",
    "zoom-in": "Ctrl+=",
    "zoom-out": "Ctrl+-",
    "zoom-reset": "Ctrl+0",
    "open-devtools": "F12",
    "open-devtools-alt": "Ctrl+Shift+I",
    "open-quick-console": "Ctrl+Shift+J",
    "inspect-element": "Ctrl+Shift+C",
    "toggle-device-mode": "Ctrl+Shift+M",
    "open-task-list": "Shift+Escape",
    "view-source": "Ctrl+U",
    "reload-no-cache": "Ctrl+Shift+R"
  },
  home: {
    density: "comfortable",
    showGreeting: true,
    userName: ""
  },
  developer: {
    showDeveloperTools: true,
    dockSide: "right",
    dockSize: 420,
    useSystemDevtools: true
  },
  system: {
    hardwareAcceleration: true,
    onboarded: false
  }
};

let mockTabs: TabInfo[] = [];
let mockClosed: string[] = [];
let mockSeq = 1;
let mockSettings: ParSettings = structuredClone(DEFAULT_SETTINGS);

export async function listenTabsUpdated(cb: (tabs: TabInfo[]) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<TabInfo[]>("par:tabs-updated", (event) => cb(event.payload));
}

export async function listenTabError(cb: (err: TabErrorInfo) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<TabErrorInfo>("par:tab-error", (event) => cb(event.payload));
}

export async function listenTabErrorCleared(cb: (tabId: string) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>("par:tab-error-cleared", (event) => cb(event.payload));
}

export async function listenActEvent(cb: (ev: import("../../../protocol").ActEventPayload) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<import("../../../protocol").ActEventPayload>("par:act-event", (event) => cb(event.payload));
}

export async function actRespondApproval(taskId: string, approved: boolean, questionId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_respond_approval", { taskId, approved, questionId });
}

export async function actRespondYourTurn(taskId: string, action: "continue" | "stop", questionId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_respond_your_turn", { taskId, action, questionId });
}

export async function actRespondChoice(taskId: string, choice: string, questionId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_respond_choice", { taskId, choice, questionId });
}

export async function actPauseTask(taskId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_pause_task", { taskId });
}

export async function actResumeTask(taskId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_resume_task", { taskId });
}

export async function actStopTask(taskId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("act_stop_task", { taskId });
}

export async function openDevtools(tabId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("open_devtools", { tabId: tabId ?? null });
}

export interface DevToolsRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DevToolsThemePayload {
  theme: "dark" | "light";
  accent: string;
  ink0: string;
  ink1: string;
  ink2: string;
  text: string;
  text2: string;
  text3: string;
  line: string;
  cornerRadius: number;
}

export interface DevToolsStatePayload {
  tabId: string;
  open: boolean;
  dockSide: string;
  paused: boolean;
  seq: number;
  inspectedBounds?: DevToolsRect | null;
}

export async function listOpenDevtools(): Promise<DevToolsStatePayload[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DevToolsStatePayload[]>("list_open_devtools");
}

export async function listenDevtoolsInspectedBounds(
  cb: (ev: DevToolsRect & { tabId: string; dockSide: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DevToolsRect & { tabId: string; dockSide: string }>(
    "par:devtools-inspected-bounds",
    (e) => cb(e.payload)
  );
}

export async function openNativeDevtools(args: {
  tabId: string;
  rect: DevToolsRect;
  dockSide: string;
  theme: DevToolsThemePayload;
  panel?: string | null;
  action?: string | null;
  inspectX?: number | null;
  inspectY?: number | null;
}): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("open_native_devtools", {
    tabId: args.tabId,
    rect: args.rect,
    dockSide: args.dockSide,
    theme: args.theme,
    panel: args.panel ?? null,
    action: args.action ?? null,
    inspectX: args.inspectX ?? null,
    inspectY: args.inspectY ?? null,
  });
}

export async function closeNativeDevtools(tabId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("close_native_devtools", { tabId });
}

export async function setNativeDevtoolsBounds(args: {
  tabId: string;
  rect: DevToolsRect;
  dockSide: string;
  cornerRadius: number;
  visible: boolean;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_native_devtools_bounds", args);
}

export async function syncDevtoolsTheme(theme: DevToolsThemePayload): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("sync_devtools_theme", { theme });
}

export async function listenDevtoolsState(
  cb: (ev: DevToolsStatePayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DevToolsStatePayload>("par:devtools-state", (e) => cb(e.payload));
}

export async function listenDevtoolsDockChanged(
  cb: (ev: { tabId: string; dockSide: "right" | "bottom" | "left" | "undocked" }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ tabId: string; dockSide: "right" | "bottom" | "left" | "undocked" }>(
    "par:devtools-dock-changed",
    (e) => cb(e.payload)
  );
}

export async function listenDevtoolsOpenUrl(
  cb: (ev: { url: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ url: string }>("par:devtools-open-url", (e) => cb(e.payload));
}

export interface CdpConsoleEvent {
  tabId: string;
  event: "console" | "exception";
  payload: string;
}

export async function listenCdpConsole(cb: (ev: CdpConsoleEvent) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<CdpConsoleEvent>("par://cdp-console", (event) => cb(event.payload));
}

export async function cdpCall(
  tabId: string,
  method: string,
  params: Record<string, unknown> = {}
): Promise<string> {
  if (!isTauriRuntime()) return "{}";
  return invoke<string>("cdp_call", {
    tabId,
    method,
    paramsJson: JSON.stringify(params)
  });
}

export async function reloadNoCache(tabId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("reload_no_cache", { tabId: tabId ?? null });
}

export async function getPageSource(tabId?: string): Promise<[string, string]> {
  if (!isTauriRuntime()) return ["https://example.com/", "<!DOCTYPE html>\n<html><body>Preview source</body></html>"];
  return invoke<[string, string]>("get_page_source", { tabId: tabId ?? null });
}

export async function openNetworkSettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("open_network_settings");
}

export async function clearSiteCookies(tabId: string, url: string): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("clear_site_cookies", { tabId, url });
}

export async function probeSiteReachable(url: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("probe_site_reachable", { url });
}

export async function listenAiStream(cb: (ev: AiStreamEvent) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AiStreamEvent>("par:ai-stream", (event) => cb(event.payload));
}

export async function listenShortcut(cb: (action: string) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>("par:shortcut", (event) => cb(event.payload));
}

export async function listenSettingsChanged(cb: (s: ParSettings) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ParSettings>("par:settings-changed", (event) => cb(event.payload));
}

export async function listenDefaultAiChanged(cb: (provider: AiProviderKind) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AiProviderKind>("par://default-ai-changed", (event) => cb(event.payload));
}

export async function getSettings(): Promise<SettingsLoadResponse> {
  if (!isTauriRuntime()) {
    return { settings: structuredClone(mockSettings), damagedRecovered: false, dataDir: "preview" };
  }
  return invoke<SettingsLoadResponse>("get_settings");
}

export async function patchSettings(patch: Record<string, unknown>): Promise<ParSettings> {
  if (!isTauriRuntime()) {
    mockSettings = deepMerge(mockSettings, patch) as ParSettings;
    return structuredClone(mockSettings);
  }
  return invoke<ParSettings>("patch_settings", { patch });
}

export async function resetSettings(section?: string): Promise<ParSettings> {
  if (!isTauriRuntime()) {
    if (!section) mockSettings = structuredClone(DEFAULT_SETTINGS);
    else (mockSettings as unknown as Record<string, unknown>)[section] = structuredClone((DEFAULT_SETTINGS as unknown as Record<string, unknown>)[section]);
    return structuredClone(mockSettings);
  }
  return invoke<ParSettings>("reset_settings", { section: section ?? null });
}

export async function exportSettingsFile(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const path = await saveDialog({
    title: "Export Par settings",
    defaultPath: "par-settings.json",
    filters: [{ name: "JSON", extensions: ["json"] }]
  });
  if (!path) return false;
  await invoke("export_settings", { path });
  return true;
}

export async function importSettingsFile(): Promise<ParSettings | null> {
  if (!isTauriRuntime()) return null;
  const path = await openDialog({
    title: "Import Par settings",
    multiple: false,
    filters: [{ name: "JSON", extensions: ["json"] }]
  });
  if (!path || typeof path !== "string") return null;
  return invoke<ParSettings>("import_settings", { path });
}

export async function pickFolder(title = "Choose folder"): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const res = await openDialog({ title, directory: true, multiple: false });
  return typeof res === "string" ? res : null;
}

export async function pickFile(
  title = "Choose file",
  extensions?: string[]
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const res = await openDialog({
    title,
    multiple: false,
    filters: extensions ? [{ name: "Files", extensions }] : undefined
  });
  return typeof res === "string" ? res : null;
}

export async function openDataFolder(dir: string): Promise<void> {
  if (!isTauriRuntime() || !dir) return;
  await openPath(dir);
}

export async function revealInFolder(path: string): Promise<void> {
  if (!isTauriRuntime() || !path) return;
  await revealItemInDir(path);
}

export async function getSystemStats(): Promise<SystemStats> {
  if (!isTauriRuntime()) {
    return { version: "0.1.0", dataDir: "preview", awakeTabs: mockTabs.length, sleepingTabs: 0, totalTabs: mockTabs.length, memoryMb: 48 };
  }
  return invoke<SystemStats>("get_system_stats");
}

export async function clearBrowsingData(
  timeRange: string,
  dataKinds: string[],
  workspaceId?: string,
  scope?: "workspace" | "all"
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("clear_browsing_data", {
    timeRange,
    dataKinds,
    workspaceId: workspaceId ?? null,
    scope: scope ?? null
  });
}

export async function getSiteZooms(): Promise<Record<string, number>> {
  if (!isTauriRuntime()) return {};
  return invoke<Record<string, number>>("get_site_zooms");
}

export async function clearSiteZoom(site: string): Promise<Record<string, number>> {
  if (!isTauriRuntime()) return {};
  return invoke<Record<string, number>>("clear_site_zoom", { site });
}

export async function detectAiProviders(): Promise<AiProviderStatus[]> {
  if (!isTauriRuntime()) {
    return [
      { id: "claude", name: "Claude Code", installed: true, signedIn: true, version: "preview", binaryPath: null, authHint: "Signed in and ready" },
      { id: "codex", name: "Codex CLI", installed: true, signedIn: true, version: "preview", binaryPath: null, authHint: "Signed in and ready" },
      { id: "gemini", name: "Gemini CLI", installed: true, signedIn: false, version: "preview", binaryPath: null, authHint: "Run `gemini` in your terminal to sign in" },
      { id: "ollama", name: "Ollama (Local)", installed: false, signedIn: false, version: null, binaryPath: null, authHint: "Optional: install Ollama for offline local models" },
      { id: "api", name: "Direct API Key", installed: true, signedIn: false, version: null, binaryPath: null, authHint: "Save an Anthropic, OpenAI, or Gemini API key in Windows Credential Manager" }
    ];
  }
  return invoke<AiProviderStatus[]>("detect_ai_providers");
}

export async function listSavedApiKeyVendors(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  return invoke<string[]>("list_saved_api_key_vendors");
}

export async function testAiProvider(provider: AiProviderKind, apiVendor?: string): Promise<string> {
  if (!isTauriRuntime()) return "Par AI connection OK.";
  return invoke<string>("test_ai_provider", { provider, apiVendor: apiVendor ?? null });
}

export async function askAi(
  provider: AiProviderKind,
  prompt: string,
  contextTitle?: string,
  contextUrl?: string,
  apiVendor?: string
): Promise<string> {
  if (!isTauriRuntime()) {
    return `Yes, I'm **Par AI** running on ${provider}.\n\n- **Prompt:** \`${prompt}\``;
  }
  return invoke<string>("ask_ai", {
    provider,
    prompt,
    contextTitle: contextTitle ?? null,
    contextUrl: contextUrl ?? null,
    apiVendor: apiVendor ?? null
  });
}

export async function askAiStream(
  requestId: string,
  provider: AiProviderKind,
  prompt: string,
  tabs: TabContextInput[],
  files: FileContextInput[],
  history: ChatTurnInput[],
  tellOpenTabs: boolean,
  apiVendor?: string,
  model?: string,
  effort?: string
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("ask_ai_stream", {
    requestId,
    provider,
    prompt,
    tabs: tabs.map((t) => ({ id: t.id ?? null, title: t.title, url: t.url })),
    files: files.map((f) => ({ name: f.name, content: f.content })),
    history,
    tellOpenTabs,
    apiVendor: apiVendor ?? null,
    model: model ?? null,
    effort: effort ?? null
  });
}

export async function cancelAi(requestId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("cancel_ai", { requestId });
}

export async function saveProviderApiKey(provider: string, apiKey: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("save_provider_api_key", { provider, apiKey });
}

export async function deleteProviderApiKey(provider: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("delete_provider_api_key", { provider });
}

export async function listTabs(): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    if (mockTabs.length === 0) {
      mockTabs = [{ id: "tab-0", kind: "home", title: "Home", url: "par://home", active: true, sleeping: false, workspaceId: "personal", lastActiveMs: Date.now() }];
    }
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("list_tabs");
}

export async function openInternalTab(kind: TabKind, url: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    if (kind === "settings" || kind === "downloads") {
      const existing = mockTabs.find((t) => t.kind === kind);
      if (existing) {
        mockTabs = mockTabs.map((t) => ({ ...t, active: t.id === existing.id, url: t.id === existing.id ? url : t.url }));
        return [...mockTabs];
      }
    }
    mockTabs = mockTabs.map((t) => ({ ...t, active: false }));
    mockTabs.push({
      id: `tab-${mockSeq++}`,
      kind,
      title: kind === "home" ? "Home" : kind === "settings" ? "Settings" : "Downloads",
      url,
      active: true,
      sleeping: false,
      workspaceId: "personal",
      lastActiveMs: Date.now()
    });
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("open_internal_tab", { kind, url });
}

export async function togglePinTab(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    mockTabs = mockTabs.map((t) => (t.id === id ? { ...t, pinned: !t.pinned } : t));
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("toggle_pin_tab", { id });
}

export async function createTab(url: string, typed?: boolean): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    if (url === "par://home") return openInternalTab("home", url);
    if (url.startsWith("par://settings")) return openInternalTab("settings", url);
    if (url === "par://downloads") return openInternalTab("downloads", url);
    mockTabs = mockTabs.map((t) => ({ ...t, active: false }));
    mockTabs.push({
      id: `tab-${mockSeq++}`,
      kind: "web",
      title: url.replace(/^https?:\/\//, "").split("/")[0] || "New Tab",
      url,
      active: true,
      sleeping: false,
      workspaceId: "personal",
      lastActiveMs: Date.now()
    });
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("create_tab", typed !== undefined ? { url, typed } : { url });
}

export async function switchTab(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    mockTabs = mockTabs.map((t) => ({
      ...t,
      active: t.id === id,
      sleeping: t.id === id ? false : t.sleeping
    }));
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("switch_tab", { id });
}

export async function navigateActiveTab(url: string, typed?: boolean): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    if (mockTabs.length === 0) return createTab(url, typed);
    mockTabs = mockTabs.map((t) =>
      t.active ? { ...t, kind: "web", url, title: url.replace(/^https?:\/\//, "").split("/")[0] || url } : t
    );
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("navigate_active_tab", typed !== undefined ? { url, typed } : { url });
}

export async function closeTab(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    const found = mockTabs.find((t) => t.id === id);
    if (found && found.kind === "web") mockClosed.push(found.url);
    mockTabs = mockTabs.filter((t) => t.id !== id);
    if (mockTabs.length === 0) return openInternalTab("home", "par://home");
    if (!mockTabs.some((t) => t.active)) mockTabs[mockTabs.length - 1].active = true;
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("close_tab", { id });
}

export async function reopenClosedTab(): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    const url = mockClosed.pop();
    if (url) return createTab(url);
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("reopen_closed_tab");
}

export async function sleepTab(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    mockTabs = mockTabs.map((t) => (t.id === id && !t.active ? { ...t, sleeping: true } : t));
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("sleep_tab", { id });
}

export async function setViewportRect(rect: ViewportRect): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_viewport_rect", { rect });
}

export async function setOverlayOpen(open: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_overlay_open", { open });
}

export async function adjustZoom(delta: number, reset = false): Promise<number> {
  if (!isTauriRuntime()) return 1;
  return invoke<number>("adjust_zoom", { delta, reset });
}

export async function navBack(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("nav_back");
}

export async function navForward(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("nav_forward");
}

export async function navReload(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("nav_reload");
}

const POPOVER_SEQ_EPOCH =
  typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
let popoverSeqCounter = 0;
function nextPopoverSeq(): { seq: number; seqEpoch: string } {
  popoverSeqCounter += 1;
  return { seq: popoverSeqCounter, seqEpoch: POPOVER_SEQ_EPOCH };
}

export async function openPopover(
  id: string,
  x: number,
  y: number,
  width: number,
  height: number,
  payload: PopoverMenuPayload,
  noFocus = false
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  const { seq, seqEpoch } = nextPopoverSeq();
  const stamped: PopoverMenuPayload = { ...payload, seq, seqEpoch };
  return invoke<boolean>("open_popover", { id, x, y, width, height, payload: stamped, noFocus, seq, seqEpoch });
}

export async function listVisits(workspaceId?: string): Promise<import("./addressSuggest").VisitRecord[]> {
  if (!isTauriRuntime()) return [];
  return invoke<import("./addressSuggest").VisitRecord[]>("list_visits", { workspaceId });
}

export async function recordTypedVisit(url: string, title?: string, workspaceId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("record_typed_visit", { url, title, workspaceId });
}

export async function removeVisit(url: string, workspaceId?: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("remove_visit", { url, workspaceId });
}

export async function clearVisits(workspaceId?: string, allProfiles = false): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("clear_visits", { workspaceId, allProfiles });
}

export async function listenVisitsChanged(cb: () => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen("visits:changed", () => cb());
}

export async function resizePopover(
  x: number,
  y: number,
  width: number,
  height: number
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("resize_popover", { x, y, width, height });
}

export async function popoverPainted(gen: number): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("popover_painted", { gen });
}

export async function listenPopoverClear(cb: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen("par:popover-clear", () => cb());
}

export async function closePopover(
  reason = "close",
  opts?: { fromPopover?: boolean; id?: string }
): Promise<void> {
  if (!isTauriRuntime()) return;
  if (opts?.fromPopover) {
    await invoke("close_popover", { reason, id: opts.id });
    return;
  }
  const { seq, seqEpoch } = nextPopoverSeq();
  await invoke("close_popover", { reason, seq, seqEpoch, id: opts?.id });
}

export async function popoverSelect(id: string, actionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("popover_select", { id, actionId });
}

export async function popoverReady(): Promise<PopoverMenuPayload | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PopoverMenuPayload | null>("popover_ready");
}

export async function listenPopoverShow(cb: (p: PopoverMenuPayload) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PopoverMenuPayload>("par:popover-show", (e) => cb(e.payload));
}

export async function listenPopoverAction(
  cb: (ev: { id: string; actionId: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ id: string; actionId: string }>("par:popover-action", (e) => cb(e.payload));
}

export async function listenPopoverClosed(
  cb: (ev: { id: string | null; reason: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ id: string | null; reason: string }>("par:popover-closed", (e) => cb(e.payload));
}

export async function listenWebContextMenu(
  cb: (ev: WebContextMenuEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<WebContextMenuEvent>("par:web-context-menu", (e) => cb(e.payload));
}

export async function webTabAction(action: string, tabId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("web_tab_action", { action, tabId: tabId ?? null });
}

export async function duplicateTab(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    const found = mockTabs.find((t) => t.id === id);
    return found ? createTab(found.url) : [...mockTabs];
  }
  return invoke<TabInfo[]>("duplicate_tab", { id });
}

export async function closeOtherTabs(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    mockTabs = mockTabs.filter((t) => t.id === id || t.pinned);
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("close_other_tabs", { id });
}

export async function closeTabsBelow(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) {
    const idx = mockTabs.findIndex((t) => t.id === id);
    if (idx >= 0) mockTabs = mockTabs.filter((t, i) => i <= idx || t.pinned);
    return [...mockTabs];
  }
  return invoke<TabInfo[]>("close_tabs_below", { id });
}

export async function reloadTabById(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("reload_tab_by_id", { id });
}

export async function getSystemIconSizes(): Promise<[number, number]> {
  if (!isTauriRuntime()) return [32, 16];
  return invoke<[number, number]>("get_system_icon_sizes");
}

export async function setAppIcon(payload: {
  bigRgba: number[];
  bigSize: number;
  smallRgba: number[];
  smallSize: number;
  icoBytes: number[];
}): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_app_icon", payload);
}

// --- Workspaces, Pinned Tabs, Tab Groups & Favicons ---

let mockWorkspaces: WorkspaceStatePayload = {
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
};

export async function getWorkspaces(): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("get_workspaces");
}

export async function createWorkspace(params: {
  name: string;
  icon: string;
  accent: string;
  theme: "dark" | "light" | "system";
  shareWithWorkspaceId?: string | null;
}): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) {
    const id = `ws-${Date.now()}`;
    mockWorkspaces.workspaces.push({
      id,
      name: params.name,
      icon: params.icon,
      order: mockWorkspaces.workspaces.length,
      profileId: params.shareWithWorkspaceId ? null : id,
      appearance: { accent: params.accent, theme: params.theme, background: null },
      homeLayoutId: "default",
      defaultModel: null,
      downloadFolder: null,
      lastActiveTabId: null
    });
    mockWorkspaces.activeWorkspaceId = id;
    return structuredClone(mockWorkspaces);
  }
  return invoke<WorkspaceStatePayload>("create_workspace", {
    name: params.name,
    icon: params.icon,
    accent: params.accent,
    theme: params.theme,
    shareWithWorkspaceId: params.shareWithWorkspaceId ?? null
  });
}

export async function duplicateWorkspace(id: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("duplicate_workspace", { id });
}

export async function updateWorkspace(params: {
  id: string;
  name?: string;
  icon?: string;
  accent?: string;
  theme?: "dark" | "light" | "system";
  background?: string | null;
  defaultModel?: string | null;
  downloadFolder?: string | null;
  homeLayoutId?: string;
}): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("update_workspace", params);
}

export async function applyWorkspaceAppearanceToAll(params: {
  accent: string;
  theme: "dark" | "light" | "system";
  background?: string | null;
}): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("apply_workspace_appearance_to_all", {
    accent: params.accent,
    theme: params.theme,
    background: params.background ?? null
  });
}

export async function reorderWorkspaces(orderedIds: string[]): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("reorder_workspaces", { orderedIds });
}

export async function setStartupWorkspace(workspaceId: string | null): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("set_startup_workspace", { workspaceId });
}

export async function switchWorkspace(id: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) {
    mockWorkspaces.activeWorkspaceId = id;
    return structuredClone(mockWorkspaces);
  }
  return invoke<WorkspaceStatePayload>("switch_workspace", { id });
}

export async function deleteWorkspace(id: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("delete_workspace", { id });
}

export async function createTabGroup(params: {
  workspaceId: string;
  name: string;
  color?: string;
  tabIds: string[];
}): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("create_tab_group", {
    workspaceId: params.workspaceId,
    name: params.name,
    color: params.color ?? null,
    tabIds: params.tabIds
  });
}

export async function updateTabGroup(params: {
  id: string;
  name?: string;
  color?: string;
  folded?: boolean;
}): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("update_tab_group", params);
}

export async function ungroupTabGroup(id: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("ungroup_tab_group", { id });
}

export async function sleepTabGroup(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("sleep_tab_group", { id });
}

export async function closeTabGroup(id: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("close_tab_group", { id });
}

export async function undoCloseTabGroup(): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("undo_close_tab_group");
}

export async function setTabGroup(tabId: string, groupId: string | null): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("set_tab_group", { tabId, groupId });
}

export async function reorderTabs(workspaceId: string, orderedIds: string[]): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("reorder_tabs", { workspaceId, orderedIds });
}

export async function moveTabToWorkspace(tabId: string, targetWorkspaceId: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("move_tab_to_workspace", { tabId, targetWorkspaceId });
}

export async function moveGroupToWorkspace(groupId: string, targetWorkspaceId: string): Promise<WorkspaceStatePayload> {
  if (!isTauriRuntime()) return structuredClone(mockWorkspaces);
  return invoke<WorkspaceStatePayload>("move_group_to_workspace", { groupId, targetWorkspaceId });
}

export async function createTabInWorkspace(
  url: string,
  workspaceId: string,
  groupId?: string | null
): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return createTab(url);
  return invoke<TabInfo[]>("create_tab_in_workspace", {
    url,
    workspaceId,
    groupId: groupId ?? null
  });
}

export async function goToPinnedUrl(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("go_to_pinned_url", { id });
}

export async function updatePinUrl(id: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("update_pin_url", { id });
}

export async function renameTab(id: string, title: string): Promise<TabInfo[]> {
  if (!isTauriRuntime()) return [...mockTabs];
  return invoke<TabInfo[]>("rename_tab", { id, title });
}

export async function getFavicon(workspaceId: string, iconKey: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("get_favicon", { workspaceId, iconKey });
}

export async function listenWorkspacesUpdated(
  cb: (payload: WorkspaceStatePayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<WorkspaceStatePayload>("par:workspaces-updated", (e) => cb(e.payload));
}

export async function listenFaviconUpdated(
  cb: (payload: FaviconUpdatedPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<FaviconUpdatedPayload>("par:favicon-updated", (e) => cb(e.payload));
}

export async function getHomeData(): Promise<HomeStoreData> {
  if (!isTauriRuntime()) {
    return {
      version: 1,
      activePageId: "calm",
      style: {
        background: "feathers",
        backgroundColor: "#111216",
        gradientFrom: "#141824",
        gradientTo: "#1a1426",
        imagePath: "",
        folderPath: "",
        blur: 0,
        dim: 20,
        tileGlass: 65,
        cornerSize: 16,
        gap: 14,
        rowHeight: 84,
        contentWidth: "wide",
        showGreeting: true,
        greetingText: "",
        textSize: "md",
        leaveEmptySpaces: false
      },
      pages: [
        {
          id: "calm",
          name: "Calm",
          layouts: {
            wide: [
              { id: "c-g", type: "greeting", x: 2, y: 0, w: 8, h: 2, style: { showTitle: false, title: "", accent: "", surface: "clear", textSize: "md", align: "center" }, config: {} },
              { id: "c-s", type: "search", x: 2, y: 2, w: 8, h: 1, style: { showTitle: false, title: "", accent: "", surface: "glass", textSize: "md", align: "left" }, config: {} }
            ]
          }
        }
      ],
      todoLists: [{ id: "default", name: "Tasks" }],
      todos: [],
      notes: []
    };
  }
  return invoke<HomeStoreData>("get_home_data");
}

export async function saveHomeData(data: HomeStoreData): Promise<void> {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("par:home-data-saved", { detail: data }));
  }
  if (!isTauriRuntime()) return;
  await invoke("save_home_data", { data });
}

export async function exportHomeData(includePrivate: boolean): Promise<string> {
  if (!isTauriRuntime()) return "{}";
  return invoke<string>("export_home_data", { includePrivate });
}

export async function importHomeData(raw: string): Promise<HomeStoreData> {
  if (!isTauriRuntime()) return getHomeData();
  return invoke<HomeStoreData>("import_home_data", { raw });
}

export async function getCalendarState(): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("get_calendar_state");
}

export async function addCalendarIcsUrl(name: string, url: string, color: string): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("add_calendar_ics_url", { name, url, color });
}

export async function addCalendarIcsFile(name: string, filePath: string, color: string): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("add_calendar_ics_file", { name, filePath, color });
}

export async function updateCalendarSource(args: {
  id: string;
  name?: string;
  color?: string;
  enabled?: boolean;
  reconnectUrl?: string;
}): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("update_calendar_source", {
    id: args.id,
    name: args.name ?? null,
    color: args.color ?? null,
    enabled: args.enabled ?? null,
    reconnectUrl: args.reconnectUrl ?? null
  });
}

export async function removeCalendarSource(id: string): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("remove_calendar_source", { id });
}

export async function toggleCalendarSource(id: string, enabled: boolean): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("toggle_calendar_source", { id, enabled });
}

export async function refreshCalendars(): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("refresh_calendars");
}

export async function addLocalCalendarEvent(event: CalendarEvent): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("add_local_calendar_event", { event });
}

export async function deleteLocalCalendarEvent(eventId: string): Promise<CalendarStatePayload> {
  if (!isTauriRuntime()) return { sources: [], events: [] };
  return invoke<CalendarStatePayload>("delete_local_calendar_event", { eventId });
}

export async function listAiModels(forceRefresh = false): Promise<AiModelEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AiModelEntry[]>("list_ai_models", { forceRefresh });
}

export async function getAiCatalog(): Promise<AiCatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AiCatalogItem[]>("get_ai_catalog");
}

export async function listenCalendarUpdated(
  cb: (payload: CalendarStatePayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<CalendarStatePayload>("par://calendar-updated", (e) => cb(e.payload));
}

export async function listDownloads(): Promise<DownloadItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DownloadItem[]>("list_downloads");
}

export async function retryDownload(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("retry_download", { id });
}

export async function removeDownload(id: string): Promise<DownloadItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DownloadItem[]>("remove_download", { id });
}

export async function clearFinishedDownloads(): Promise<DownloadItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DownloadItem[]>("clear_finished_downloads");
}

export async function pauseDownload(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("pause_download", { id });
}

export async function resumeDownload(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("resume_download", { id });
}

export async function cancelDownload(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("cancel_download", { id });
}

export async function openDownloadFile(id: string, confirmedDangerous = false): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("open_download_file", { id, confirmedDangerous });
}

export async function revealDownloadFile(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("reveal_download_file", { id });
}

export async function openDownloadsFolder(): Promise<string> {
  if (!isTauriRuntime()) return "";
  return invoke<string>("open_downloads_folder");
}

export async function listenDownloadsUpdated(
  cb: (items: DownloadItem[]) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DownloadItem[]>("par://downloads-updated", (e) => cb(e.payload));
}

export async function listenDownloadDone(
  cb: (ev: { id: string; fileName: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ id: string; fileName: string }>("par://download-done", (e) => cb(e.payload));
}

export async function minimizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().toggleMaximize();
}

export async function closeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().close();
}

export async function startDraggingWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().startDragging();
}

function deepMerge(target: unknown, patch: unknown): unknown {
  if (typeof target !== "object" || target === null || typeof patch !== "object" || patch === null || Array.isArray(patch)) {
    return patch;
  }
  const out: Record<string, unknown> = { ...(target as Record<string, unknown>) };
  for (const [k, v] of Object.entries(patch as Record<string, unknown>)) {
    out[k] = k in out ? deepMerge(out[k], v) : v;
  }
  return out;
}
