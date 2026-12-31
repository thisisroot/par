export type AiProviderKind = "claude" | "codex" | "gemini" | "ollama" | "api";

export type MotionPreset = "full" | "balanced" | "minimal";

export type TabKind = "web" | "home" | "settings" | "downloads" | "source";

export interface TabErrorInfo {
  tabId: string;
  url: string;
  status: string;
  errCode?: string | null;
  httpStatusCode: number;
  isCertError: boolean;
  isCrash: boolean;
  isPost?: boolean;
  browserProcessExited?: boolean;
  timestampMs: number;
}

export interface AiProviderStatus {
  id: AiProviderKind;
  name: string;
  installed: boolean;
  signedIn: boolean;
  version: string | null;
  binaryPath: string | null;
  authHint: string;
}

export interface TabInfo {
  id: string;
  kind: TabKind;
  title: string;
  url: string;
  active: boolean;
  sleeping: boolean;
  pinned?: boolean;
  pinnedUrl?: string | null;
  workspaceId: string;
  groupId?: string | null;
  iconKey?: string | null;
  playingAudio?: boolean;
  lastActiveMs: number;
}

export interface WorkspaceAppearance {
  accent: string;
  theme: "dark" | "light" | "system";
  background: string | null;
}

export interface Workspace {
  id: string;
  name: string;
  icon: string;
  order: number;
  profileId: string | null;
  appearance: WorkspaceAppearance;
  homeLayoutId: string;
  defaultModel: string | null;
  downloadFolder: string | null;
  lastActiveTabId: string | null;
}

export interface TabGroup {
  id: string;
  workspaceId: string;
  name: string;
  color: string;
  folded: boolean;
  order: number;
}

export interface WorkspaceStatePayload {
  activeWorkspaceId: string;
  startupWorkspaceId: string | null;
  workspaces: Workspace[];
  groups: TabGroup[];
  warning?: string | null;
}

export interface FaviconUpdatedPayload {
  profileKey: string;
  iconKey: string;
  dataUrl: string;
  tabId: string;
}

export interface ViewportRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SearchKeyword {
  keyword: string;
  url: string;
}

export interface ParSettings {
  version: number;
  general: {
    onStart: "restore" | "home" | "urls";
    startupUrls: string[];
    newTabTarget: "home" | "custom";
    newTabUrl: string;
    searchEngine: "duckduckgo" | "google" | "bing" | "startpage" | "custom";
    customSearchUrl: string;
    searchKeywords: SearchKeyword[];
    confirmCloseMultipleTabs: boolean;
    gameOnErrorPages: boolean;
    suggestSites: boolean;
    inlineAutocomplete: boolean;
    rememberVisits: boolean;
  };
  appearance: {
    theme: "dark" | "light" | "system";
    accent: string;
    glassStrength: number;
    reduceTransparency: boolean;
    pointerLight: boolean;
    iconFollowsColor: boolean;
    background: "feathers" | "solid" | "gradient" | "image";
    backgroundColor: string;
    backgroundGradient: string;
    backgroundImage: string;
    density: "comfortable" | "compact";
    textSize: number;
    uiFont: "system" | "segoe" | "inter" | "mono";
    cornerRadius: "sharp" | "standard" | "rounded";
    motion: "full" | "balanced" | "minimal" | "system";
    webColorScheme: "follow" | "light" | "dark";
  };
  layout: {
    railSide: "left" | "right";
    railWidth: number;
    compactMode: "narrow" | "always" | "never";
    aiSide: "right" | "left";
    aiWidth: number;
    toolbarButtons: string[];
    addressBarMode: "host" | "full";
  };
  tabs: {
    sleepAfterMin: number;
    neverSleepSites: string[];
    keepAwakeAudio: boolean;
    newTabPosition: "end" | "afterCurrent";
    afterClose: "neighbour" | "lastUsed";
    middleClickCloses: boolean;
    closeButton: "hover" | "always";
  };
  ai: {
    defaultProvider: AiProviderKind;
    apiVendor: string;
    models: Record<string, string>;
    binaryPaths: Record<string, string>;
    tellOpenTabs: boolean;
    attachPage: "always" | "ask" | "never";
    pageTextLimit: number;
    neverReadSites: string[];
    answerLanguage: string;
    answerLength: "concise" | "balanced" | "detailed";
    customInstructions: string;
    quickPrompts: string[];
    keepConversations: "off" | "session" | "disk";
    letParAct: boolean;
    actConsentedWorkspaces: string[];
  };
  downloads: {
    folder: string;
    askEachTime: boolean;
    byType: Record<string, string>;
    nameConflict: "keepBoth" | "ask";
    notifyDone: boolean;
    showFolderDone: boolean;
    clearFinished: "never" | "exit" | "7d" | "30d";
    warnExecutables: boolean;
  };
  privacy: {
    trackingPrevention: "off" | "basic" | "balanced" | "strict";
    clearOnExit: string[];
    permissions: Record<string, "ask" | "block">;
    savePasswords: boolean;
    autofill: boolean;
  };
  shortcuts: Record<string, string>;
  home: {
    density: "comfortable" | "compact";
    showGreeting: boolean;
    userName: string;
  };
  developer: {
    showDeveloperTools: boolean;
    dockSide: "right" | "bottom" | "left" | "undocked";
    dockSize: number;
    useSystemDevtools: boolean;
  };
  system: {
    hardwareAcceleration: boolean;
    onboarded: boolean;
  };
}

export interface SettingsLoadResponse {
  settings: ParSettings;
  damagedRecovered: boolean;
  dataDir: string;
}

export interface SystemStats {
  version: string;
  dataDir: string;
  awakeTabs: number;
  sleepingTabs: number;
  totalTabs: number;
  memoryMb: number;
}

export interface ParContextAttachment {
  id: string;
  kind: "active_tab" | "tab" | "file" | "selection";
  label: string;
  tabId?: string;
  url?: string;
  filePath?: string;
  mimeType?: string;
  excerpt?: string;
}

export interface ParPageAction {
  id: string;
  tabId: string;
  kind: "highlight" | "fill" | "click" | "navigate" | "extract";
  selector?: string;
  value?: string;
  url?: string;
  summary: string;
  requiresConfirmation: boolean;
}

export interface HomeStyle {
  background: "feathers" | "solid" | "gradient" | "image" | "folder";
  backgroundColor: string;
  gradientFrom: string;
  gradientTo: string;
  imagePath: string;
  folderPath: string;
  blur: number;
  dim: number;
  tileGlass: number;
  cornerSize: number;
  gap: number;
  rowHeight: number;
  contentWidth: "compact" | "normal" | "wide" | "full";
  showGreeting: boolean;
  greetingText: string;
  textSize: "sm" | "md" | "lg";
  leaveEmptySpaces: boolean;
}

export interface TileStyle {
  showTitle: boolean;
  title: string;
  accent: string;
  surface: "glass" | "solid" | "clear";
  textSize: "sm" | "md" | "lg";
  align: "left" | "center";
}

export interface HomeTile {
  id: string;
  type: string;
  x: number;
  y: number;
  w: number;
  h: number;
  style: TileStyle;
  config: Record<string, unknown>;
  stack?: HomeTile[];
  stackIndex?: number;
}

export interface HomePage {
  id: string;
  name: string;
  layouts: Record<string, HomeTile[]>;
}

export interface TodoList {
  id: string;
  name: string;
}

export interface TodoItem {
  id: string;
  listId: string;
  text: string;
  done: boolean;
  dueDate?: string | null;
  repeat?: "daily" | "weekly" | "monthly" | null;
  order: number;
}

export interface NoteItem {
  id: string;
  title: string;
  body: string;
  color: string;
  updatedMs: number;
}

export interface HomeStoreData {
  version: number;
  activePageId: string;
  style: HomeStyle;
  pages: HomePage[];
  todoLists: TodoList[];
  todos: TodoItem[];
  notes: NoteItem[];
}

export interface CalendarSource {
  id: string;
  name: string;
  kind: "ics_url" | "ics_file" | "local";
  color: string;
  enabled: boolean;
  filePath?: string | null;
  etag?: string | null;
  lastModified?: string | null;
  lastUpdatedMs?: number | null;
  lastError?: string | null;
  failCount: number;
}

export interface CalendarEvent {
  id: string;
  uid: string;
  calendarId: string;
  calendarName: string;
  calendarColor: string;
  title: string;
  startMs: number;
  endMs: number;
  startDate?: string | null;
  endDate?: string | null;
  allDay: boolean;
  location: string;
  description: string;
  joinUrl?: string | null;
  otherUrl?: string | null;
  declined: boolean;
  local: boolean;
}

export interface CalendarStatePayload {
  sources: CalendarSource[];
  events: CalendarEvent[];
}

export interface AiModelEntry {
  id: string;
  slug: string;
  name: string;
  maker: string;
  provider: AiProviderKind;
  apiVendor?: string | null;
  description: string;
  effortLevels: string[];
  defaultEffort?: string | null;
  overflow: boolean;
  isDefault?: boolean;
}

export interface AiCatalogItem {
  id: string;
  name: string;
  tool: string;
  summary: string;
  planNote: string;
  planUrl: string;
  comingSoon: boolean;
  primary: boolean;
  installHint: string;
}

export interface DownloadItem {
  id: string;
  fileName: string;
  filePath: string;
  url: string;
  site: string;
  state: "active" | "paused" | "completed" | "failed" | "interrupted" | "cancelled";
  receivedBytes: number;
  totalBytes?: number | null;
  startedMs: number;
  finishedMs?: number | null;
  error?: string | null;
  isDangerousExt: boolean;
  fileExists?: boolean;
  workspaceId?: string | null;
}

export interface ActEventPayload {
  taskId: string;
  tabId: string;
  kind:
    | "task_started"
    | "step"
    | "paused"
    | "resumed"
    | "your_turn"
    | "ask_approval"
    | "ask_choice"
    | "task_ended";
  questionId?: string;
  label?: string;
  status?: string;
  reason?: string;
  message?: string;
  verb?: string;
  siteUrl?: string;
  values?: string[];
  options?: string[];
}
