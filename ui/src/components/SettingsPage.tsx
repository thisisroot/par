import { For, Match, Show, Switch, createEffect, createMemo, createSignal, onMount } from "solid-js";
import {
  ArrowDown,
  ArrowUp,
  Code2,
  Cpu,
  Download,
  FolderOpen,
  Home,
  Keyboard,
  Layers,
  Layout,
  Palette,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  Sliders,
  Sparkles,
  SquareStack,
  Trash2,
  Upload
} from "lucide-solid";
import type { AiProviderKind, AiProviderStatus, ParSettings, SystemStats, Workspace } from "../../../protocol";
import { WorkspaceIcon } from "../lib/workspaceIcons";
import { invalidateAddressSuggestVisitsCache } from "../lib/useAddressSuggest";
import {
  DEFAULT_SETTINGS,
  clearBrowsingData,
  clearSiteZoom,
  clearVisits,
  deleteProviderApiKey,
  exportSettingsFile,
  getSiteZooms,
  getSystemStats,
  importSettingsFile,
  listSavedApiKeyVendors,
  openDataFolder,
  pickFile,
  saveProviderApiKey,
  testAiProvider
} from "../lib/bridge";
import { providerState } from "../lib/providers";
import {
  ColorField,
  ConfirmDialog,
  FolderField,
  KeyRecorder,
  ListEditor,
  Segmented,
  Select,
  SettingRow,
  Slider,
  Toggle
} from "./ui/Controls";
import { ParMark } from "./ParMark";
import { ProviderGlyph } from "./ProviderGlyph";

export type SettingsSectionId =
  | "general"
  | "appearance"
  | "workspaces"
  | "layout"
  | "tabs"
  | "ai"
  | "downloads"
  | "privacy"
  | "shortcuts"
  | "home"
  | "developer"
  | "system";

const SECTIONS: ReadonlyArray<{ id: SettingsSectionId; label: string; keywords: string }> = [
  { id: "general", label: "General", keywords: "startup restore home search engine keywords duckduckgo google bing game error" },
  { id: "appearance", label: "Appearance", keywords: "theme dark light accent color glass transparency blur background font corner radius motion animation" },
  { id: "workspaces", label: "Workspaces", keywords: "workspaces profiles accounts separate share startup order delete clear" },
  { id: "layout", label: "Layout", keywords: "rail sidebar left right width compact ai panel toolbar buttons address bar url" },
  { id: "tabs", label: "Tabs", keywords: "sleep idle audio sound position close middle click pin" },
  { id: "ai", label: "Par AI", keywords: "claude codex gemini antigravity ollama api key model prompt language length instructions context history" },
  { id: "downloads", label: "Downloads", keywords: "folder save ask conflict notify clear executable" },
  { id: "privacy", label: "Privacy", keywords: "tracking prevention clear browsing data cookies cache history permissions camera mic location clipboard zoom password autofill" },
  { id: "shortcuts", label: "Shortcuts", keywords: "keyboard hotkeys keybindings ctrl alt f12" },
  { id: "home", label: "Home", keywords: "widgets greeting name density" },
  { id: "developer", label: "Developer", keywords: "devtools f12 console inspect source reload cache" },
  { id: "system", label: "System", keywords: "memory gpu hardware acceleration export import reset version diagnostics data folder" }
];

const SHORTCUT_LABELS: Record<string, string> = {
  "new-tab": "New tab",
  "close-tab": "Close tab",
  "reopen-tab": "Reopen closed tab",
  "focus-url": "Focus address bar",
  reload: "Reload page",
  back: "Go back",
  forward: "Go forward",
  "toggle-compact": "Toggle compact tab rail",
  "toggle-ai": "Toggle Par AI panel",
  "open-settings": "Open Settings",
  "open-downloads": "Open Downloads",
  "next-tab": "Next tab",
  "prev-tab": "Previous tab",
  "zoom-in": "Zoom in",
  "zoom-out": "Zoom out",
  "zoom-reset": "Reset zoom",
  "prev-workspace": "Previous workspace",
  "next-workspace": "Next workspace",
  "workspace-1": "Switch to workspace 1",
  "workspace-2": "Switch to workspace 2",
  "workspace-3": "Switch to workspace 3",
  "workspace-4": "Switch to workspace 4",
  "workspace-5": "Switch to workspace 5",
  "workspace-6": "Switch to workspace 6",
  "workspace-7": "Switch to workspace 7",
  "workspace-8": "Switch to workspace 8",
  "workspace-9": "Switch to workspace 9",
  "open-devtools": "Developer tools",
  "open-devtools-alt": "Developer tools (alt)",
  "open-quick-console": "Developer tools (Console)",
  "inspect-element": "Inspect element picker",
  "toggle-device-mode": "Toggle device mode",
  "open-task-list": "Tab task list",
  "view-source": "View page source",
  "reload-no-cache": "Reload without cache"
};

interface SettingsPageProps {
  settings: ParSettings;
  section: SettingsSectionId;
  providers: AiProviderStatus[];
  loadingProviders: boolean;
  workspaces?: Workspace[];
  activeWorkspace?: Workspace;
  startupWorkspaceId?: string | null;
  onChangeSection: (section: SettingsSectionId) => void;
  onPatch: (patch: Record<string, unknown>) => Promise<void>;
  onReset: (section?: string) => Promise<void>;
  onPreviewAccent?: (hex: string) => void;
  onRefreshProviders: () => void;
  onToast: (msg: string) => void;
  onSwitchWorkspace?: (id: string) => void;
  onOpenCreateWorkspace?: () => void;
  onEditWorkspace?: (ws: Workspace) => void;
  onDuplicateWorkspace?: (id: string) => void;
  onDeleteWorkspace?: (ws: Workspace) => void;
  onReorderWorkspaces?: (orderedIds: string[]) => void;
  onSetStartupWorkspace?: (id: string | null) => void;
  onUpdateWorkspaceAppearance?: (patch: { accent?: string; theme?: "dark" | "light" | "system"; background?: string | null }) => void;
  onApplyAppearanceToAll?: () => void;
  onClearWorkspaceData?: (workspaceId: string) => void;
}

export function SettingsPage(props: SettingsPageProps) {
  const [query, setQuery] = createSignal("");
  const [flashId, setFlashId] = createSignal<string | null>(null);
  const [stats, setStats] = createSignal<SystemStats | null>(null);
  const [siteZooms, setSiteZooms] = createSignal<Record<string, number>>({});
  const [savedVendors, setSavedVendors] = createSignal<string[]>([]);
  const [keyVendor, setKeyVendor] = createSignal<"anthropic" | "openai" | "gemini">("anthropic");
  const [keyDraft, setKeyDraft] = createSignal("");
  const [testingId, setTestingId] = createSignal<string | null>(null);
  const [testResult, setTestResult] = createSignal<Record<string, string>>({});
  const [clearRange, setClearRange] = createSignal("24h");
  const [clearScope, setClearScope] = createSignal<"workspace" | "all">("workspace");
  const [clearKinds, setClearKinds] = createSignal<string[]>(["cache", "cookies"]);
  const [confirmClearOpen, setConfirmClearOpen] = createSignal(false);
  const [confirmResetAllOpen, setConfirmResetAllOpen] = createSignal(false);
  const [shortcutConflict, setShortcutConflict] = createSignal<{
    action: string;
    other: string;
    chord: string;
  } | null>(null);
  const [kwKey, setKwKey] = createSignal("");
  const [kwUrl, setKwUrl] = createSignal("");
  const [confirmClearVisits, setConfirmClearVisits] = createSignal(false);

  const resolvedTheme = createMemo<"dark" | "light">(() => {
    if (props.settings.appearance.theme === "light") return "light";
    if (props.settings.appearance.theme === "dark") return "dark";
    return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  });

  const refreshAux = async () => {
    try {
      const [st, zooms, vendors] = await Promise.all([
        getSystemStats(),
        getSiteZooms(),
        listSavedApiKeyVendors()
      ]);
      setStats(st);
      setSiteZooms(zooms);
      setSavedVendors(vendors);
    } catch {
      // ignore in preview
    }
  };

  onMount(() => {
    void refreshAux();
  });

  let navRef: HTMLElement | undefined;

  createEffect(() => {
    props.section;
    void refreshAux();
    requestAnimationFrame(() => {
      navRef?.querySelector<HTMLElement>("[data-active]")?.scrollIntoView({
        block: "nearest",
        inline: "nearest",
        behavior: "smooth"
      });
    });
  });

  const filteredSections = createMemo(() => {
    const q = query().trim().toLowerCase();
    if (!q) return SECTIONS;
    return SECTIONS.filter(
      (s) => s.label.toLowerCase().includes(q) || s.keywords.toLowerCase().includes(q)
    );
  });

  createEffect(() => {
    const q = query().trim().toLowerCase();
    if (!q) return;
    const list = filteredSections();
    if (list.length > 0 && !list.some((s) => s.id === props.section)) {
      props.onChangeSection(list[0].id);
      setFlashId(list[0].id);
      setTimeout(() => setFlashId(null), 1100);
    }
  });

  const renderSectionIcon = (id: SettingsSectionId) => {
    switch (id) {
      case "general": return <Sliders size={15} />;
      case "appearance": return <Palette size={15} />;
      case "workspaces": return <Layers size={15} />;
      case "layout": return <Layout size={15} />;
      case "tabs": return <SquareStack size={15} />;
      case "ai": return <Sparkles size={15} />;
      case "downloads": return <Download size={15} />;
      case "privacy": return <Shield size={15} />;
      case "shortcuts": return <Keyboard size={15} />;
      case "home": return <Home size={15} />;
      case "developer": return <Code2 size={15} />;
      case "system": return <Cpu size={15} />;
    }
  };

  const patch = (section: string, values: Record<string, unknown>) =>
    void props.onPatch({ [section]: values });

  const moveToolbarBtn = (idx: number, dir: -1 | 1) => {
    const list = [...props.settings.layout.toolbarButtons];
    const target = idx + dir;
    if (target < 0 || target >= list.length) return;
    [list[idx], list[target]] = [list[target], list[idx]];
    patch("layout", { toolbarButtons: list });
  };

  const toggleToolbarBtn = (id: string) => {
    const list = props.settings.layout.toolbarButtons;
    const next = list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
    patch("layout", { toolbarButtons: next });
  };

  const assignShortcut = (action: string, chord: string) => {
    const existing = Object.entries(props.settings.shortcuts).find(
      ([k, v]) => k !== action && v.toLowerCase() === chord.toLowerCase()
    );
    if (existing) {
      setShortcutConflict({ action, other: existing[0], chord });
      return;
    }
    patch("shortcuts", { [action]: chord });
  };

  const swapShortcutConflict = () => {
    const c = shortcutConflict();
    if (!c) return;
    const prevChord = props.settings.shortcuts[c.action] ?? "";
    patch("shortcuts", { [c.action]: c.chord, [c.other]: prevChord });
    setShortcutConflict(null);
  };

  const runClearData = async () => {
    setConfirmClearOpen(false);
    try {
      const kinds = Array.from(
        new Set(clearKinds().includes("cookies") ? [...clearKinds(), "siteData"] : clearKinds())
      );
      await clearBrowsingData(
        clearRange(),
        kinds,
        props.activeWorkspace?.id,
        clearScope()
      );
      props.onToast(
        clearScope() === "all"
          ? "Browsing data cleared for all workspaces."
          : `Browsing data cleared for ${props.activeWorkspace?.name ?? "this workspace"}.`
      );
    } catch (err) {
      props.onToast(`Could not clear data: ${String(err)}`);
    }
  };

  const runExport = async () => {
    try {
      const ok = await exportSettingsFile();
      if (ok) props.onToast("Settings exported (API keys and custom tool paths excluded).");
    } catch (err) {
      props.onToast(`Export failed: ${String(err)}`);
    }
  };

  const runImport = async () => {
    try {
      const next = await importSettingsFile();
      if (next) props.onToast("Settings imported.");
    } catch (err) {
      props.onToast(`Import failed: ${String(err)}`);
    }
  };

  const copyDiagnostics = async () => {
    const st = stats();
    const diag = [
      `Par v${st?.version ?? "0.1.0"}`,
      `Tabs: ${st?.awakeTabs ?? 0} awake, ${st?.sleepingTabs ?? 0} sleeping, ${st?.totalTabs ?? 0} total`,
      `Memory: ${st?.memoryMb ?? 0} MB`,
      `Theme: ${props.settings.appearance.theme}, Motion: ${props.settings.appearance.motion}`,
      `Hardware acceleration: ${props.settings.system.hardwareAcceleration ? "on" : "off"}`,
      `AI ready: ${props.providers.filter((p) => p.signedIn).map((p) => p.id).join(", ") || "none"}`
    ].join("\n");
    await navigator.clipboard.writeText(diag);
    props.onToast("Diagnostic info copied (no URLs or keys included).");
  };

  const handleSaveKey = async () => {
    const v = keyDraft().trim();
    if (!v) return;
    try {
      await saveProviderApiKey(keyVendor(), v);
      setKeyDraft("");
      props.onToast(`${keyVendor()} key saved in Windows Credential Manager.`);
      await refreshAux();
      props.onRefreshProviders();
    } catch (err) {
      props.onToast(`Save failed: ${String(err)}`);
    }
  };

  const handleDeleteKey = async (vendor: string) => {
    try {
      await deleteProviderApiKey(vendor);
      props.onToast(`${vendor} key removed.`);
      await refreshAux();
      props.onRefreshProviders();
    } catch (err) {
      props.onToast(`Remove failed: ${String(err)}`);
    }
  };

  const handleTestProvider = async (id: AiProviderKind) => {
    setTestingId(id);
    try {
      const res = await testAiProvider(id, id === "api" ? props.settings.ai.apiVendor : undefined);
      setTestResult((prev) => ({ ...prev, [id]: `OK: ${res.slice(0, 80)}` }));
    } catch (err) {
      setTestResult((prev) => ({ ...prev, [id]: `Failed: ${String(err).slice(0, 120)}` }));
    } finally {
      setTestingId(null);
    }
  };

  const s = () => props.settings;
  const d = DEFAULT_SETTINGS;

  return (
    <div class="settings-shell">
      <div class="settings-top">
        <div class="flex items-center gap-3">
          <ParMark size={26} />
          <h1 class="font-display text-[20px] font-semibold">Settings</h1>
        </div>
        <div class="settings-search">
          <Search size={14} class="ico" />
          <input
            type="search"
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            placeholder="Search settings (theme, sleep, shortcuts…)"
            aria-label="Search settings"
          />
        </div>
      </div>

      <div class="settings-body">
        <nav
          ref={navRef}
          class="settings-nav par-scroll"
          aria-label="Settings sections"
          onWheel={(e) => {
            if (!navRef) return;
            if (navRef.scrollWidth > navRef.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
              e.preventDefault();
              navRef.scrollLeft += e.deltaY;
            }
          }}
        >
          <For each={filteredSections()}>
            {(sec) => (
              <button
                type="button"
                class="settings-nav-item hov press"
                data-active={props.section === sec.id ? "" : undefined}
                onClick={() => props.onChangeSection(sec.id)}
              >
                {renderSectionIcon(sec.id)}
                <span>{sec.label}</span>
              </button>
            )}
          </For>
        </nav>

        <div class="settings-main par-scroll">
          <div class="settings-col">
            <div class="sec-head">
              <h2>{SECTIONS.find((x) => x.id === props.section)?.label}</h2>
              <button
                type="button"
                class="btn-quiet glass rim hov press"
                onClick={() => {
                  void props.onReset(props.section);
                  props.onToast(`Reset ${props.section} settings to defaults.`);
                }}
              >
                <RotateCcw size={13} />
                <span>Reset section</span>
              </button>
            </div>

            <Switch>
              {/* GENERAL */}
              <Match when={props.section === "general"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="On startup"
                    description="Choose what Par opens when you launch it."
                    modified={s().general.onStart !== d.general.onStart}
                    onReset={() => patch("general", { onStart: d.general.onStart })}
                    flash={flashId() === "general"}
                  >
                    <Segmented
                      label="On startup"
                      value={s().general.onStart}
                      options={[
                        { value: "restore", label: "Restore tabs" },
                        { value: "home", label: "Home" },
                        { value: "urls", label: "Chosen pages" }
                      ]}
                      onChange={(v) => patch("general", { onStart: v })}
                    />
                  </SettingRow>

                  <Show when={s().general.onStart === "urls"}>
                    <SettingRow title="Startup pages" description="URLs to open when Par starts." stack>
                      <ListEditor
                        items={s().general.startupUrls}
                        placeholder="https://github.com"
                        onChange={(urls) => patch("general", { startupUrls: urls })}
                      />
                    </SettingRow>
                  </Show>

                  <SettingRow
                    title="New tab opens"
                    description="What Ctrl+T and the New Tab button open."
                    modified={s().general.newTabTarget !== d.general.newTabTarget}
                    onReset={() => patch("general", { newTabTarget: d.general.newTabTarget, newTabUrl: "" })}
                  >
                    <Segmented
                      label="New tab opens"
                      value={s().general.newTabTarget}
                      options={[
                        { value: "home", label: "Home" },
                        { value: "custom", label: "Custom URL" }
                      ]}
                      onChange={(v) => patch("general", { newTabTarget: v })}
                    />
                  </SettingRow>

                  <Show when={s().general.newTabTarget === "custom"}>
                    <SettingRow title="Custom new tab address">
                      <input
                        type="text"
                        class="par-input w-64"
                        value={s().general.newTabUrl}
                        placeholder="https://duckduckgo.com"
                        onInput={(e) => patch("general", { newTabUrl: e.currentTarget.value })}
                      />
                    </SettingRow>
                  </Show>

                  <SettingRow
                    title="Search engine"
                    description="Used when you type search terms in the address bar."
                    modified={s().general.searchEngine !== d.general.searchEngine}
                    onReset={() => patch("general", { searchEngine: d.general.searchEngine })}
                  >
                    <Select
                      label="Search engine"
                      value={s().general.searchEngine}
                      options={[
                        { value: "duckduckgo", label: "DuckDuckGo" },
                        { value: "google", label: "Google" },
                        { value: "bing", label: "Bing" },
                        { value: "startpage", label: "Startpage" },
                        { value: "custom", label: "Custom (%s)" }
                      ]}
                      onChange={(v) => patch("general", { searchEngine: v })}
                    />
                  </SettingRow>

                  <Show when={s().general.searchEngine === "custom"}>
                    <SettingRow title="Custom search URL" description="Use %s where the search query goes.">
                      <input
                        type="text"
                        class="par-input w-72"
                        value={s().general.customSearchUrl}
                        placeholder="https://example.com/search?q=%s"
                        onInput={(e) => patch("general", { customSearchUrl: e.currentTarget.value })}
                      />
                    </SettingRow>
                  </Show>

                  <SettingRow
                    title="Search keywords"
                    description="Type a short prefix in the address bar, e.g. 'yt cats'."
                    stack
                  >
                    <div class="grid w-full gap-2">
                      <div class="flex gap-2">
                        <input
                          type="text"
                          class="par-input w-20"
                          placeholder="yt"
                          value={kwKey()}
                          onInput={(e) => setKwKey(e.currentTarget.value)}
                        />
                        <input
                          type="text"
                          class="par-input flex-1"
                          placeholder="https://www.youtube.com/results?search_query=%s"
                          value={kwUrl()}
                          onInput={(e) => setKwUrl(e.currentTarget.value)}
                        />
                        <button
                          type="button"
                          class="btn-quiet glass rim hov press"
                          onClick={() => {
                            const k = kwKey().trim();
                            const u = kwUrl().trim();
                            if (!k || !u.includes("%s")) {
                              props.onToast("Keyword needs a short prefix and a URL with %s.");
                              return;
                            }
                            patch("general", {
                              searchKeywords: [
                                ...s().general.searchKeywords.filter((x) => x.keyword !== k),
                                { keyword: k, url: u }
                              ]
                            });
                            setKwKey("");
                            setKwUrl("");
                          }}
                        >
                          Add
                        </button>
                      </div>
                      <For each={s().general.searchKeywords}>
                        {(item) => (
                          <div class="flex items-center justify-between rounded-par-sm bg-par-glass-1 px-3 py-1.5 text-[12.5px]">
                            <span>
                              <strong class="font-mono text-par-ice">{item.keyword}</strong>{" "}
                              <span class="text-par-text-2">{item.url}</span>
                            </span>
                            <button
                              type="button"
                              class="icon-btn sm hov press"
                              aria-label={`Remove ${item.keyword}`}
                              onClick={() =>
                                patch("general", {
                                  searchKeywords: s().general.searchKeywords.filter((x) => x.keyword !== item.keyword)
                                })
                              }
                            >
                              <Trash2 size={13} />
                            </button>
                          </div>
                        )}
                      </For>
                    </div>
                  </SettingRow>

                  <SettingRow
                    title="Ask before closing several tabs"
                    description="Confirm before closing Par when multiple tabs are open."
                    modified={s().general.confirmCloseMultipleTabs !== d.general.confirmCloseMultipleTabs}
                    onReset={() => patch("general", { confirmCloseMultipleTabs: d.general.confirmCloseMultipleTabs })}
                  >
                    <Toggle
                      label="Ask before closing several tabs"
                      checked={s().general.confirmCloseMultipleTabs}
                      onChange={(v) => patch("general", { confirmCloseMultipleTabs: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Game on error pages"
                    description="Show the Feather flight mini-game when a website can't be reached (never shown on security errors)."
                    modified={s().general.gameOnErrorPages !== d.general.gameOnErrorPages}
                    onReset={() => patch("general", { gameOnErrorPages: d.general.gameOnErrorPages })}
                  >
                    <Toggle
                      label="Game on error pages"
                      checked={s().general.gameOnErrorPages}
                      onChange={(v) => patch("general", { gameOnErrorPages: v })}
                    />
                  </SettingRow>
                </div>

                <div class="setting-card rim mt-4">
                  <div class="text-[13px] font-semibold text-par-text-1 px-1 pb-2 border-b border-[var(--par-border)]">
                    Address bar
                  </div>
                  <SettingRow
                    title="Suggest sites and pages"
                    description="Show matching open tabs, visited pages, and well-known sites while typing."
                    modified={s().general.suggestSites !== d.general.suggestSites}
                    onReset={() => patch("general", { suggestSites: d.general.suggestSites })}
                  >
                    <Toggle
                      label="Suggest sites and pages"
                      checked={s().general.suggestSites !== false}
                      onChange={(v) => patch("general", { suggestSites: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Complete addresses while typing"
                    description="Inline-complete matching site names right inside the address bar."
                    modified={s().general.inlineAutocomplete !== d.general.inlineAutocomplete}
                    onReset={() => patch("general", { inlineAutocomplete: d.general.inlineAutocomplete })}
                  >
                    <Toggle
                      label="Complete addresses while typing"
                      checked={s().general.inlineAutocomplete !== false}
                      onChange={(v) => patch("general", { inlineAutocomplete: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Remember visited pages for suggestions"
                    description="Store visited sites locally on this computer for faster address bar suggestions."
                    modified={s().general.rememberVisits !== d.general.rememberVisits}
                    onReset={() => patch("general", { rememberVisits: d.general.rememberVisits })}
                  >
                    <Toggle
                      label="Remember visited pages for suggestions"
                      checked={s().general.rememberVisits !== false}
                      onChange={(v) => {
                        patch("general", { rememberVisits: v });
                        if (!v) {
                          invalidateAddressSuggestVisitsCache();
                          setConfirmClearVisits(true);
                        } else {
                          setConfirmClearVisits(false);
                        }
                      }}
                    />
                  </SettingRow>

                  <Show when={confirmClearVisits()}>
                    <div class="mt-2 rounded-xl border border-amber-500/35 bg-[var(--par-surface-2)] p-3 text-[13px] text-par-text-1 flex flex-wrap items-center justify-between gap-2">
                      <span>Delete previously stored visits for this profile?</span>
                      <div class="flex items-center gap-2">
                        <button
                          type="button"
                          class="btn-quiet glass rim hov press text-[12.5px] text-[var(--par-bad)]"
                          onClick={async () => {
                            await clearVisits(props.activeWorkspace?.id, false);
                            invalidateAddressSuggestVisitsCache();
                            setConfirmClearVisits(false);
                          }}
                        >
                          Delete stored visits
                        </button>
                        <button
                          type="button"
                          class="btn-quiet glass rim hov press text-[12.5px]"
                          onClick={() => setConfirmClearVisits(false)}
                        >
                          Keep for now
                        </button>
                      </div>
                    </div>
                  </Show>
                </div>
              </Match>

              {/* APPEARANCE */}
              <Match when={props.section === "appearance"}>
                <div class="preview-card rim">
                  <div class="flex items-center gap-3">
                    <ParMark size={30} />
                    <div>
                      <div class="font-semibold text-[14px] flex items-center gap-2">
                        <span>Live Appearance Preview</span>
                        <Show when={props.activeWorkspace}>
                          {(ws) => (
                            <span class="rounded-full bg-par-glass-2 px-2 py-0.5 text-[11px] font-medium text-par-ice">
                              For {ws().name}
                            </span>
                          )}
                        </Show>
                      </div>
                      <div class="text-[12px] text-par-text-2">
                        {s().appearance.theme} theme · {s().appearance.motion} motion · {s().appearance.textSize}% text
                      </div>
                    </div>
                  </div>
                  <div class="flex items-center gap-2">
                    <Show when={(props.workspaces?.length ?? 0) > 1 && props.onApplyAppearanceToAll}>
                      <button
                        type="button"
                        class="btn-quiet glass rim hov press"
                        onClick={() => props.onApplyAppearanceToAll?.()}
                      >
                        Use for all workspaces
                      </button>
                    </Show>
                    <button type="button" class="btn-primary press">Primary</button>
                  </div>
                </div>

                <div class="setting-card rim">
                  <SettingRow
                    title="Theme"
                    description={props.activeWorkspace ? `For ${props.activeWorkspace.name}` : undefined}
                    modified={s().appearance.theme !== d.appearance.theme}
                    onReset={() => {
                      patch("appearance", { theme: d.appearance.theme });
                      props.onUpdateWorkspaceAppearance?.({ theme: d.appearance.theme });
                    }}
                  >
                    <Segmented
                      label="Theme"
                      value={props.activeWorkspace?.appearance.theme ?? s().appearance.theme}
                      options={[
                        { value: "dark", label: "Dark" },
                        { value: "light", label: "Light" },
                        { value: "system", label: "Follow Windows" }
                      ]}
                      onChange={(v) => {
                        patch("appearance", { theme: v });
                        props.onUpdateWorkspaceAppearance?.({ theme: v });
                      }}
                    />
                  </SettingRow>

                  <SettingRow
                    title="App color"
                    description={
                      props.activeWorkspace
                        ? `Changes the color of the whole app for ${props.activeWorkspace.name}.`
                        : "Changes the color of the whole app."
                    }
                    modified={(props.activeWorkspace?.appearance.accent ?? s().appearance.accent) !== d.appearance.accent}
                    onReset={() => {
                      patch("appearance", { accent: d.appearance.accent });
                      props.onUpdateWorkspaceAppearance?.({ accent: d.appearance.accent });
                    }}
                    stack
                  >
                    <ColorField
                      value={props.activeWorkspace?.appearance.accent ?? s().appearance.accent}
                      theme={resolvedTheme()}
                      onPreview={props.onPreviewAccent}
                      onChange={(hex) => {
                        patch("appearance", { accent: hex });
                        props.onUpdateWorkspaceAppearance?.({ accent: hex });
                      }}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Glass strength"
                    modified={s().appearance.glassStrength !== d.appearance.glassStrength}
                    onReset={() => patch("appearance", { glassStrength: d.appearance.glassStrength })}
                  >
                    <Slider
                      label="Glass strength"
                      value={s().appearance.glassStrength}
                      min={0}
                      max={100}
                      unit="%"
                      onChange={(v) => patch("appearance", { glassStrength: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Reduce transparency"
                    description="Replaces frosted blur with crisp solid surfaces."
                    modified={s().appearance.reduceTransparency !== d.appearance.reduceTransparency}
                    onReset={() => patch("appearance", { reduceTransparency: d.appearance.reduceTransparency })}
                  >
                    <Toggle
                      label="Reduce transparency"
                      checked={s().appearance.reduceTransparency}
                      onChange={(v) => patch("appearance", { reduceTransparency: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    id="appearance-pointer-light"
                    title="Pointer light"
                    description="Soft glow that follows your pointer behind buttons and edges."
                    modified={s().appearance.pointerLight !== d.appearance.pointerLight}
                    onReset={() => patch("appearance", { pointerLight: d.appearance.pointerLight })}
                  >
                    <Toggle
                      label="Pointer light"
                      checked={s().appearance.pointerLight}
                      onChange={(v) => patch("appearance", { pointerLight: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    id="appearance-icon-color"
                    title="App icon follows color"
                    description="Updates Par's taskbar and window icon to match your chosen App color."
                    modified={s().appearance.iconFollowsColor !== d.appearance.iconFollowsColor}
                    onReset={() => patch("appearance", { iconFollowsColor: d.appearance.iconFollowsColor })}
                  >
                    <Toggle
                      label="App icon follows color"
                      checked={s().appearance.iconFollowsColor}
                      onChange={(v) => patch("appearance", { iconFollowsColor: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Motion"
                    description="Spring physics and animation intensity across Par."
                    modified={s().appearance.motion !== d.appearance.motion}
                    onReset={() => patch("appearance", { motion: d.appearance.motion })}
                  >
                    <Segmented
                      label="Motion"
                      value={s().appearance.motion}
                      options={[
                        { value: "full", label: "Full" },
                        { value: "balanced", label: "Balanced" },
                        { value: "minimal", label: "Minimal" },
                        { value: "system", label: "Windows" }
                      ]}
                      onChange={(v) => patch("appearance", { motion: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Density"
                    modified={s().appearance.density !== d.appearance.density}
                    onReset={() => patch("appearance", { density: d.appearance.density })}
                  >
                    <Segmented
                      label="Density"
                      value={s().appearance.density}
                      options={[
                        { value: "comfortable", label: "Comfortable" },
                        { value: "compact", label: "Compact" }
                      ]}
                      onChange={(v) => patch("appearance", { density: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Text size"
                    modified={s().appearance.textSize !== d.appearance.textSize}
                    onReset={() => patch("appearance", { textSize: d.appearance.textSize })}
                  >
                    <Slider
                      label="Text size"
                      value={s().appearance.textSize}
                      min={90}
                      max={130}
                      step={5}
                      unit="%"
                      onChange={(v) => patch("appearance", { textSize: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Interface font"
                    modified={s().appearance.uiFont !== d.appearance.uiFont}
                    onReset={() => patch("appearance", { uiFont: d.appearance.uiFont })}
                  >
                    <Select
                      label="Interface font"
                      value={s().appearance.uiFont}
                      options={[
                        { value: "system", label: "Segoe UI Variable (Default)" },
                        { value: "segoe", label: "Classic Segoe UI" },
                        { value: "inter", label: "Sans-serif Clean" },
                        { value: "mono", label: "Cascadia Mono" }
                      ]}
                      onChange={(v) => patch("appearance", { uiFont: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Corner roundness"
                    modified={s().appearance.cornerRadius !== d.appearance.cornerRadius}
                    onReset={() => patch("appearance", { cornerRadius: d.appearance.cornerRadius })}
                  >
                    <Segmented
                      label="Corner roundness"
                      value={s().appearance.cornerRadius}
                      options={[
                        { value: "sharp", label: "Sharp" },
                        { value: "standard", label: "Standard" },
                        { value: "rounded", label: "Rounded" }
                      ]}
                      onChange={(v) => patch("appearance", { cornerRadius: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Website color preference"
                    description="Tells websites whether you prefer dark or light mode."
                    modified={s().appearance.webColorScheme !== d.appearance.webColorScheme}
                    onReset={() => patch("appearance", { webColorScheme: d.appearance.webColorScheme })}
                  >
                    <Segmented
                      label="Website color preference"
                      value={s().appearance.webColorScheme}
                      options={[
                        { value: "follow", label: "Follow theme" },
                        { value: "light", label: "Light" },
                        { value: "dark", label: "Dark" }
                      ]}
                      onChange={(v) => patch("appearance", { webColorScheme: v })}
                    />
                  </SettingRow>
                </div>
              </Match>

              {/* LAYOUT */}
              <Match when={props.section === "layout"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Tab rail side"
                    modified={s().layout.railSide !== d.layout.railSide}
                    onReset={() => patch("layout", { railSide: d.layout.railSide })}
                  >
                    <Segmented
                      label="Tab rail side"
                      value={s().layout.railSide}
                      options={[
                        { value: "left", label: "Left" },
                        { value: "right", label: "Right" }
                      ]}
                      onChange={(v) => patch("layout", { railSide: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Tab rail width"
                    modified={s().layout.railWidth !== d.layout.railWidth}
                    onReset={() => patch("layout", { railWidth: d.layout.railWidth })}
                  >
                    <Slider
                      label="Tab rail width"
                      value={s().layout.railWidth}
                      min={200}
                      max={340}
                      step={4}
                      unit="px"
                      onChange={(v) => patch("layout", { railWidth: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Compact rail"
                    modified={s().layout.compactMode !== d.layout.compactMode}
                    onReset={() => patch("layout", { compactMode: d.layout.compactMode })}
                  >
                    <Segmented
                      label="Compact rail"
                      value={s().layout.compactMode}
                      options={[
                        { value: "narrow", label: "Narrow windows" },
                        { value: "always", label: "Always" },
                        { value: "never", label: "Never" }
                      ]}
                      onChange={(v) => patch("layout", { compactMode: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Par AI panel side"
                    modified={s().layout.aiSide !== d.layout.aiSide}
                    onReset={() => patch("layout", { aiSide: d.layout.aiSide })}
                  >
                    <Segmented
                      label="Par AI panel side"
                      value={s().layout.aiSide}
                      options={[
                        { value: "right", label: "Right" },
                        { value: "left", label: "Left" }
                      ]}
                      onChange={(v) => patch("layout", { aiSide: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Par AI panel width"
                    modified={s().layout.aiWidth !== d.layout.aiWidth}
                    onReset={() => patch("layout", { aiWidth: d.layout.aiWidth })}
                  >
                    <Slider
                      label="Par AI panel width"
                      value={s().layout.aiWidth}
                      min={320}
                      max={480}
                      step={4}
                      unit="px"
                      onChange={(v) => patch("layout", { aiWidth: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Address bar shows"
                    modified={s().layout.addressBarMode !== d.layout.addressBarMode}
                    onReset={() => patch("layout", { addressBarMode: d.layout.addressBarMode })}
                  >
                    <Segmented
                      label="Address bar shows"
                      value={s().layout.addressBarMode}
                      options={[
                        { value: "host", label: "Site name" },
                        { value: "full", label: "Full address" }
                      ]}
                      onChange={(v) => patch("layout", { addressBarMode: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Toolbar buttons" description="Show, hide, or reorder top bar controls." stack>
                    <div class="grid w-full gap-1.5">
                      <For each={["back", "forward", "reload", "home", "downloads", "ai"]}>
                        {(btnId) => {
                          const enabled = () => s().layout.toolbarButtons.includes(btnId);
                          const idx = () => s().layout.toolbarButtons.indexOf(btnId);
                          return (
                            <div class="flex items-center justify-between rounded-par-sm bg-par-glass-1 px-3 py-1.5 text-[13px]">
                              <span class="capitalize">{btnId}</span>
                              <div class="flex items-center gap-1.5">
                                <Show when={enabled()}>
                                  <button type="button" class="icon-btn sm hov press" onClick={() => moveToolbarBtn(idx(), -1)} aria-label={`Move ${btnId} up`}>
                                    <ArrowUp size={13} />
                                  </button>
                                  <button type="button" class="icon-btn sm hov press" onClick={() => moveToolbarBtn(idx(), 1)} aria-label={`Move ${btnId} down`}>
                                    <ArrowDown size={13} />
                                  </button>
                                </Show>
                                <Toggle label={`Show ${btnId}`} checked={enabled()} onChange={() => toggleToolbarBtn(btnId)} />
                              </div>
                            </div>
                          );
                        }}
                      </For>
                    </div>
                  </SettingRow>
                </div>
              </Match>

              {/* TABS */}
              <Match when={props.section === "tabs"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Sleep idle tabs after"
                    description="Background tabs unload to free RAM and wake automatically when clicked."
                    modified={s().tabs.sleepAfterMin !== d.tabs.sleepAfterMin}
                    onReset={() => patch("tabs", { sleepAfterMin: d.tabs.sleepAfterMin })}
                  >
                    <Select
                      label="Sleep idle tabs after"
                      value={String(s().tabs.sleepAfterMin)}
                      options={[
                        { value: "5", label: "5 minutes" },
                        { value: "15", label: "15 minutes" },
                        { value: "30", label: "30 minutes" },
                        { value: "60", label: "60 minutes" },
                        { value: "0", label: "Never" }
                      ]}
                      onChange={(v) => patch("tabs", { sleepAfterMin: Number(v) })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Keep awake while playing sound"
                    description="Tabs playing audio are skipped by the automatic sleeper. Active downloads also stay awake."
                    modified={s().tabs.keepAwakeAudio !== d.tabs.keepAwakeAudio}
                    onReset={() => patch("tabs", { keepAwakeAudio: d.tabs.keepAwakeAudio })}
                  >
                    <Toggle
                      label="Keep awake while playing sound"
                      checked={s().tabs.keepAwakeAudio}
                      onChange={(v) => patch("tabs", { keepAwakeAudio: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Never sleep these sites" description="Domains like mail.google.com or music.youtube.com." stack>
                    <ListEditor
                      items={s().tabs.neverSleepSites}
                      placeholder="example.com"
                      onChange={(list) => patch("tabs", { neverSleepSites: list })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="New tab position"
                    modified={s().tabs.newTabPosition !== d.tabs.newTabPosition}
                    onReset={() => patch("tabs", { newTabPosition: d.tabs.newTabPosition })}
                  >
                    <Segmented
                      label="New tab position"
                      value={s().tabs.newTabPosition}
                      options={[
                        { value: "end", label: "At end" },
                        { value: "afterCurrent", label: "After current" }
                      ]}
                      onChange={(v) => patch("tabs", { newTabPosition: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="After closing active tab"
                    modified={s().tabs.afterClose !== d.tabs.afterClose}
                    onReset={() => patch("tabs", { afterClose: d.tabs.afterClose })}
                  >
                    <Segmented
                      label="After closing active tab"
                      value={s().tabs.afterClose}
                      options={[
                        { value: "neighbour", label: "Neighbour" },
                        { value: "lastUsed", label: "Last used" }
                      ]}
                      onChange={(v) => patch("tabs", { afterClose: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Middle click closes tab"
                    modified={s().tabs.middleClickCloses !== d.tabs.middleClickCloses}
                    onReset={() => patch("tabs", { middleClickCloses: d.tabs.middleClickCloses })}
                  >
                    <Toggle
                      label="Middle click closes tab"
                      checked={s().tabs.middleClickCloses}
                      onChange={(v) => patch("tabs", { middleClickCloses: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Close button visibility"
                    modified={s().tabs.closeButton !== d.tabs.closeButton}
                    onReset={() => patch("tabs", { closeButton: d.tabs.closeButton })}
                  >
                    <Segmented
                      label="Close button visibility"
                      value={s().tabs.closeButton}
                      options={[
                        { value: "hover", label: "On hover" },
                        { value: "always", label: "Always" }
                      ]}
                      onChange={(v) => patch("tabs", { closeButton: v })}
                    />
                  </SettingRow>
                </div>
              </Match>

              {/* PAR AI */}
              <Match when={props.section === "ai"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Default AI"
                    description="Used automatically when you open Par AI."
                    modified={s().ai.defaultProvider !== d.ai.defaultProvider}
                    onReset={() => patch("ai", { defaultProvider: d.ai.defaultProvider })}
                  >
                    <Select
                      label="Default AI"
                      value={s().ai.defaultProvider}
                      options={props.providers.map((p) => {
                        if (p.id === "gemini") {
                          return {
                            value: p.id,
                            label: p.name,
                            disabled: true,
                            disabledReason: "Use API key"
                          };
                        }
                        if (!p.installed && p.id !== "api") {
                          return {
                            value: p.id,
                            label: p.name,
                            disabled: true,
                            disabledReason: "Not installed"
                          };
                        }
                        if (!p.signedIn) {
                          return {
                            value: p.id,
                            label: p.name,
                            disabled: true,
                            disabledReason: p.id === "api" ? "Add a key first" : "Needs sign-in"
                          };
                        }
                        return { value: p.id, label: p.name };
                      })}
                      onChange={(v) => patch("ai", { defaultProvider: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Installed AIs" description="Status, test connection, and optional custom tool paths." stack>
                    <div class="grid w-full min-w-0 gap-2" style={{ "grid-template-columns": "minmax(0, 1fr)" }}>
                      <div class="flex justify-end">
                        <button type="button" class="btn-quiet glass rim hov press" onClick={props.onRefreshProviders} disabled={props.loadingProviders}>
                          <RefreshCw size={13} classList={{ spin: props.loadingProviders }} />
                          <span>Check again</span>
                        </button>
                      </div>
                      <For each={props.providers}>
                        {(p) => (
                          <div class="rounded-par-sm bg-par-glass-1 p-3 grid gap-2 min-w-0" style={{ "grid-template-columns": "minmax(0, 1fr)" }}>
                            <div class="flex items-start justify-between gap-2 min-w-0">
                              <div class="flex items-start gap-2.5 min-w-0 flex-1">
                                <div class="flex-none pt-0.5"><ProviderGlyph id={p.id} /></div>
                                <div class="min-w-0 flex-1">
                                  <div class="font-medium text-[13.5px] flex flex-wrap items-center gap-2">
                                    <span>{p.name}</span>
                                    <Show when={p.version}><span class="text-[11px] text-par-text-3">{p.version}</span></Show>
                                  </div>
                                  <div class="text-[11.5px] text-par-text-2 break-words whitespace-normal leading-snug mt-0.5">{p.authHint}</div>
                                </div>
                              </div>
                              <div class="flex items-center gap-2 flex-none">
                                <span class="text-[11.5px] whitespace-nowrap" style={{ color: p.id === "gemini" ? "var(--par-text-3)" : providerState(p).color }}>
                                  {p.id === "gemini" ? "Use API key" : providerState(p).label}
                                </span>
                                <Show when={p.id !== "gemini"}>
                                  <button
                                    type="button"
                                    class="btn-quiet glass rim hov press"
                                    disabled={testingId() === p.id}
                                    onClick={() => void handleTestProvider(p.id)}
                                  >
                                    {testingId() === p.id ? "Testing…" : "Test"}
                                  </button>
                                </Show>
                              </div>
                            </div>
                            <Show when={p.id === "gemini"}>
                              <div class="flex flex-wrap items-center gap-2 pt-1">
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press"
                                  onClick={() => {
                                    setKeyVendor("gemini");
                                    props.onToast("Selected Gemini under Direct API keys below.");
                                  }}
                                >
                                  Use an API key
                                </button>
                              </div>
                            </Show>
                            <Show when={testResult()[p.id]}>
                              {(msg) => <div class="text-[11.5px] text-par-text-2 break-words">{msg()}</div>}
                            </Show>
                            <Show when={p.id !== "api"}>
                              <div class="flex flex-wrap items-center gap-2 min-w-0">
                                <input
                                  type="text"
                                  class="par-input flex-1 min-w-[160px] text-[12px]"
                                  placeholder="Optional model override"
                                  value={s().ai.models[p.id] ?? ""}
                                  onInput={(e) =>
                                    patch("ai", { models: { ...s().ai.models, [p.id]: e.currentTarget.value } })
                                  }
                                />
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press flex-none"
                                  onClick={async () => {
                                    const picked = await pickFile(`Choose ${p.name} executable`, ["exe", "cmd", "bat"]);
                                    if (picked) {
                                      patch("ai", { binaryPaths: { ...s().ai.binaryPaths, [p.id]: picked } });
                                    }
                                  }}
                                >
                                  <FolderOpen size={13} />
                                  <span>{s().ai.binaryPaths[p.id] ? "Custom path set" : "Pick binary"}</span>
                                </button>
                              </div>
                            </Show>
                          </div>
                        )}
                      </For>
                    </div>
                  </SettingRow>

                  <SettingRow
                    title="API keys (Windows Credential Manager)"
                    description="Keys are stored only in Windows Credential Manager, never in settings.json."
                    stack
                  >
                    <div class="grid w-full gap-2">
                      <div class="flex flex-wrap items-center gap-2">
                        <Segmented
                          label="API key vendor"
                          value={keyVendor()}
                          options={[
                            { value: "anthropic", label: `Anthropic${savedVendors().includes("anthropic") ? " ✓" : ""}` },
                            { value: "openai", label: `OpenAI${savedVendors().includes("openai") ? " ✓" : ""}` },
                            { value: "gemini", label: `Gemini${savedVendors().includes("gemini") ? " ✓" : ""}` }
                          ]}
                          onChange={(v) => {
                            setKeyVendor(v);
                            if (savedVendors().includes(v)) patch("ai", { apiVendor: v });
                          }}
                        />
                        <Show when={savedVendors().includes(keyVendor())}>
                          <button type="button" class="btn-quiet glass rim hov press" onClick={() => void handleDeleteKey(keyVendor())}>
                            <Trash2 size={13} />
                            <span>Remove</span>
                          </button>
                        </Show>
                      </div>
                      <div class="flex gap-2">
                        <input
                          type="password"
                          class="par-input flex-1"
                          value={keyDraft()}
                          onInput={(e) => setKeyDraft(e.currentTarget.value)}
                          placeholder={`Paste ${keyVendor()} API key`}
                          autocomplete="off"
                        />
                        <button type="button" class="btn-primary press" disabled={!keyDraft().trim()} onClick={() => void handleSaveKey()}>
                          {savedVendors().includes(keyVendor()) ? "Replace" : "Save"}
                        </button>
                      </div>
                    </div>
                  </SettingRow>

                  <SettingRow
                    title="Let Par act on pages"
                    description="Allow Par AI (Claude) to click, type, and navigate on open pages when you ask. Passwords, codes, and payments always stay with you."
                    modified={s().ai.letParAct !== d.ai.letParAct}
                    onReset={() => patch("ai", { letParAct: d.ai.letParAct })}
                  >
                    <Toggle
                      label="Let Par act on pages"
                      checked={s().ai.letParAct}
                      onChange={(v) => patch("ai", { letParAct: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Tell Par AI which tabs are open"
                    description="Shares open tab titles and sites so Par AI understands your workspace."
                    modified={s().ai.tellOpenTabs !== d.ai.tellOpenTabs}
                    onReset={() => patch("ai", { tellOpenTabs: d.ai.tellOpenTabs })}
                  >
                    <Toggle
                      label="Tell Par AI which tabs are open"
                      checked={s().ai.tellOpenTabs}
                      onChange={(v) => patch("ai", { tellOpenTabs: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Attach active page by default"
                    modified={s().ai.attachPage !== d.ai.attachPage}
                    onReset={() => patch("ai", { attachPage: d.ai.attachPage })}
                  >
                    <Segmented
                      label="Attach active page"
                      value={s().ai.attachPage}
                      options={[
                        { value: "always", label: "Always" },
                        { value: "ask", label: "Ask" },
                        { value: "never", label: "Never" }
                      ]}
                      onChange={(v) => patch("ai", { attachPage: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Page text limit"
                    description="Maximum characters read from each attached tab."
                    modified={s().ai.pageTextLimit !== d.ai.pageTextLimit}
                    onReset={() => patch("ai", { pageTextLimit: d.ai.pageTextLimit })}
                  >
                    <Slider
                      label="Page text limit"
                      value={s().ai.pageTextLimit}
                      min={2000}
                      max={24000}
                      step={1000}
                      onChange={(v) => patch("ai", { pageTextLimit: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Never read these sites" description="Par AI will never extract page text from these domains." stack>
                    <ListEditor
                      items={s().ai.neverReadSites}
                      placeholder="bank.example.com"
                      onChange={(list) => patch("ai", { neverReadSites: list })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Answer language & length"
                    modified={s().ai.answerLanguage !== d.ai.answerLanguage || s().ai.answerLength !== d.ai.answerLength}
                    onReset={() => patch("ai", { answerLanguage: d.ai.answerLanguage, answerLength: d.ai.answerLength })}
                  >
                    <Select
                      label="Answer language"
                      value={s().ai.answerLanguage}
                      options={[
                        { value: "auto", label: "Match my message" },
                        { value: "English", label: "English" },
                        { value: "Persian", label: "Persian (فارسی)" },
                        { value: "Polish", label: "Polish (Polski)" }
                      ]}
                      onChange={(v) => patch("ai", { answerLanguage: v })}
                    />
                    <Segmented
                      label="Answer length"
                      value={s().ai.answerLength}
                      options={[
                        { value: "concise", label: "Short" },
                        { value: "balanced", label: "Balanced" },
                        { value: "detailed", label: "Detailed" }
                      ]}
                      onChange={(v) => patch("ai", { answerLength: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Custom instructions" description="Applied to every Par AI reply." stack>
                    <textarea
                      class="par-input h-20 w-full py-2"
                      value={s().ai.customInstructions}
                      placeholder="e.g. Always use bullet points and highlight deadlines."
                      onInput={(e) => patch("ai", { customInstructions: e.currentTarget.value })}
                    />
                  </SettingRow>

                  <SettingRow title="Quick prompts" description="Shown when Par AI has no messages yet." stack>
                    <ListEditor
                      items={s().ai.quickPrompts}
                      placeholder="Add a quick prompt…"
                      onChange={(list) => patch("ai", { quickPrompts: list })}
                    />
                  </SettingRow>
                </div>
              </Match>

              {/* DOWNLOADS */}
              <Match when={props.section === "downloads"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Download folder"
                    description="Where Par saves downloaded files (engine hooks arrive in Step 3)."
                  >
                    <FolderField
                      label="Download folder"
                      value={s().downloads.folder}
                      onChange={(dir) => patch("downloads", { folder: dir })}
                    />
                  </SettingRow>
                  <SettingRow title="Ask where to save each file">
                    <Toggle
                      label="Ask where to save each file"
                      checked={s().downloads.askEachTime}
                      onChange={(v) => patch("downloads", { askEachTime: v })}
                    />
                  </SettingRow>
                  <SettingRow title="When a file name already exists">
                    <Segmented
                      label="Name conflict"
                      value={s().downloads.nameConflict}
                      options={[
                        { value: "keepBoth", label: "Keep both" },
                        { value: "ask", label: "Ask" }
                      ]}
                      onChange={(v) => patch("downloads", { nameConflict: v })}
                    />
                  </SettingRow>
                  <SettingRow title="Notify when finished">
                    <Toggle
                      label="Notify when finished"
                      checked={s().downloads.notifyDone}
                      onChange={(v) => patch("downloads", { notifyDone: v })}
                    />
                  </SettingRow>
                  <SettingRow title="Warn before opening apps and scripts">
                    <Toggle
                      label="Warn before opening apps and scripts"
                      checked={s().downloads.warnExecutables}
                      onChange={(v) => patch("downloads", { warnExecutables: v })}
                    />
                  </SettingRow>
                </div>
              </Match>

              {/* PRIVACY */}
              <Match when={props.section === "privacy"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Tracking prevention"
                    description="Blocks known cross-site trackers in WebView2."
                    modified={s().privacy.trackingPrevention !== d.privacy.trackingPrevention}
                    onReset={() => patch("privacy", { trackingPrevention: d.privacy.trackingPrevention })}
                  >
                    <Segmented
                      label="Tracking prevention"
                      value={s().privacy.trackingPrevention}
                      options={[
                        { value: "off", label: "Off" },
                        { value: "basic", label: "Basic" },
                        { value: "balanced", label: "Balanced" },
                        { value: "strict", label: "Strict" }
                      ]}
                      onChange={(v) => patch("privacy", { trackingPrevention: v })}
                    />
                  </SettingRow>

                  <SettingRow title="Clear browsing data" description="Delete cookies, cache, or history from WebView2." stack>
                    <div class="flex flex-wrap items-center gap-2">
                      <Select
                        label="Scope"
                        value={clearScope()}
                        options={[
                          { value: "workspace", label: `This workspace (${props.activeWorkspace?.name ?? "Personal"})` },
                          { value: "all", label: "All workspaces" }
                        ]}
                        onChange={(v) => setClearScope(v as "workspace" | "all")}
                      />
                      <Select
                        label="Time range"
                        value={clearRange()}
                        options={[
                          { value: "1h", label: "Last hour" },
                          { value: "24h", label: "Last 24 hours" },
                          { value: "7d", label: "Last 7 days" },
                          { value: "30d", label: "Last 30 days" },
                          { value: "all", label: "All time" }
                        ]}
                        onChange={setClearRange}
                      />
                      <For each={["cookies", "cache", "history", "downloads"]}>
                        {(k) => {
                          const on = () => clearKinds().includes(k);
                          return (
                            <button
                              type="button"
                              class="btn-quiet glass rim hov press capitalize"
                              style={{ opacity: on() ? 1 : 0.45 }}
                              onClick={() =>
                                setClearKinds((prev) =>
                                  prev.includes(k) ? prev.filter((x) => x !== k) : [...prev, k]
                                )
                              }
                            >
                              {k}
                            </button>
                          );
                        }}
                      </For>
                      <button
                        type="button"
                        class="btn-primary press"
                        disabled={clearKinds().length === 0}
                        onClick={() => setConfirmClearOpen(true)}
                      >
                        Clear now
                      </button>
                    </div>
                  </SettingRow>

                  <SettingRow title="Site permissions" description="Choose whether websites may prompt or are blocked automatically." stack>
                    <div class="grid w-full gap-1.5">
                      <For each={["camera", "microphone", "location", "notifications", "clipboard"]}>
                        {(perm) => (
                          <div class="flex items-center justify-between rounded-par-sm bg-par-glass-1 px-3 py-1.5 text-[13px]">
                            <span class="capitalize">{perm}</span>
                            <Segmented
                              label={`${perm} permission`}
                              value={s().privacy.permissions[perm] ?? "ask"}
                              options={[
                                { value: "ask", label: "Ask" },
                                { value: "block", label: "Block" }
                              ]}
                              onChange={(v) =>
                                patch("privacy", { permissions: { ...s().privacy.permissions, [perm]: v } })
                              }
                            />
                          </div>
                        )}
                      </For>
                    </div>
                  </SettingRow>

                  <SettingRow
                    title="Save passwords"
                    modified={s().privacy.savePasswords !== d.privacy.savePasswords}
                    onReset={() => patch("privacy", { savePasswords: d.privacy.savePasswords })}
                  >
                    <Toggle
                      label="Save passwords"
                      checked={s().privacy.savePasswords}
                      onChange={(v) => patch("privacy", { savePasswords: v })}
                    />
                  </SettingRow>

                  <SettingRow
                    title="Autofill forms"
                    modified={s().privacy.autofill !== d.privacy.autofill}
                    onReset={() => patch("privacy", { autofill: d.privacy.autofill })}
                  >
                    <Toggle
                      label="Autofill forms"
                      checked={s().privacy.autofill}
                      onChange={(v) => patch("privacy", { autofill: v })}
                    />
                  </SettingRow>

                  <Show when={Object.keys(siteZooms()).length > 0}>
                    <SettingRow title="Per-site zoom levels" stack>
                      <div class="grid w-full gap-1.5">
                        <For each={Object.entries(siteZooms())}>
                          {([site, zoom]) => (
                            <div class="flex items-center justify-between rounded-par-sm bg-par-glass-1 px-3 py-1.5 text-[12.5px]">
                              <span>{site} · {Math.round(zoom * 100)}%</span>
                              <button
                                type="button"
                                class="reset-link"
                                onClick={async () => setSiteZooms(await clearSiteZoom(site))}
                              >
                                Reset
                              </button>
                            </div>
                          )}
                        </For>
                      </div>
                    </SettingRow>
                  </Show>

                  <SettingRow
                    title="What Par stores on this computer"
                    description={`Settings and open tabs are stored locally in ${stats()?.dataDir ?? "your AppData folder"}. API keys are stored in Windows Credential Manager. Par sends zero telemetry.`}
                  >
                    <span />
                  </SettingRow>
                </div>
              </Match>

              {/* SHORTCUTS */}
              <Match when={props.section === "shortcuts"}>
                <Show when={shortcutConflict()}>
                  {(c) => (
                    <div class="preview-card rim">
                      <span class="text-[13px]">
                        <strong>{c().chord}</strong> is already assigned to{" "}
                        <strong>{SHORTCUT_LABELS[c().other] ?? c().other}</strong>. Swap them?
                      </span>
                      <div class="flex gap-2">
                        <button type="button" class="btn-quiet glass rim hov press" onClick={() => setShortcutConflict(null)}>Cancel</button>
                        <button type="button" class="btn-primary press" onClick={swapShortcutConflict}>Swap</button>
                      </div>
                    </div>
                  )}
                </Show>

                <div class="setting-card rim">
                  <For each={Object.entries(SHORTCUT_LABELS)}>
                    {([action, label]) => (
                      <SettingRow
                        title={label}
                        modified={s().shortcuts[action] !== d.shortcuts[action]}
                        onReset={() => patch("shortcuts", { [action]: d.shortcuts[action] })}
                      >
                        <KeyRecorder
                          label={label}
                          value={s().shortcuts[action] ?? d.shortcuts[action] ?? ""}
                          onChange={(chord) => assignShortcut(action, chord)}
                        />
                      </SettingRow>
                    )}
                  </For>
                </div>
              </Match>

              {/* HOME */}
              <Match when={props.section === "home"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Show greeting"
                    modified={s().home.showGreeting !== d.home.showGreeting}
                    onReset={() => patch("home", { showGreeting: d.home.showGreeting })}
                  >
                    <Toggle
                      label="Show greeting"
                      checked={s().home.showGreeting}
                      onChange={(v) => patch("home", { showGreeting: v })}
                    />
                  </SettingRow>
                  <SettingRow title="Your name" description="Shown in the Home greeting.">
                    <input
                      type="text"
                      class="par-input w-56"
                      value={s().home.userName}
                      placeholder="Optional"
                      onInput={(e) => patch("home", { userName: e.currentTarget.value })}
                    />
                  </SettingRow>
                  <SettingRow
                    title="Grid density"
                    modified={s().home.density !== d.home.density}
                    onReset={() => patch("home", { density: d.home.density })}
                  >
                    <Segmented
                      label="Home density"
                      value={s().home.density}
                      options={[
                        { value: "comfortable", label: "Comfortable" },
                        { value: "compact", label: "Compact" }
                      ]}
                      onChange={(v) => patch("home", { density: v })}
                    />
                  </SettingRow>
                </div>
              </Match>

              {/* DEVELOPER */}
              <Match when={props.section === "developer"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Show developer tools"
                    description="Show developer options in the page right-click menu and enable F12 / Ctrl+Shift+I on web tabs (Par's own interface stays closed in release builds)."
                    modified={s().developer.showDeveloperTools !== d.developer.showDeveloperTools}
                    onReset={() => patch("developer", { showDeveloperTools: d.developer.showDeveloperTools })}
                  >
                    <Toggle
                      label="Show developer tools"
                      checked={s().developer.showDeveloperTools}
                      onChange={(v) => patch("developer", { showDeveloperTools: v })}
                    />
                  </SettingRow>
                  <SettingRow
                    title="Default dock side"
                    description="Where Developer tools open inside Par. When both Par AI and Developer tools are open on a narrow screen, tools temporarily dock at the bottom."
                    modified={(s().developer.dockSide ?? "right") !== (d.developer.dockSide ?? "right")}
                    onReset={() => patch("developer", { dockSide: d.developer.dockSide ?? "right" })}
                  >
                    <Select
                      label="Default dock side"
                      value={s().developer.dockSide ?? "right"}
                      options={[
                        { value: "right", label: "Right" },
                        { value: "bottom", label: "Bottom" },
                        { value: "left", label: "Left" },
                        { value: "undocked", label: "Separate window" }
                      ]}
                      onChange={(v) => patch("developer", { dockSide: v })}
                    />
                  </SettingRow>
                  <SettingRow
                    title="Use the system tools window"
                    description="Fallback option to open the operating system's external developer tools window instead of Par's docked tools."
                    modified={Boolean(s().developer.useSystemDevtools) !== Boolean(d.developer.useSystemDevtools)}
                    onReset={() => patch("developer", { useSystemDevtools: d.developer.useSystemDevtools })}
                  >
                    <Toggle
                      label="Use the system tools window"
                      checked={Boolean(s().developer.useSystemDevtools)}
                      onChange={(v) => patch("developer", { useSystemDevtools: v })}
                    />
                  </SettingRow>
                  <SettingRow
                    title="Shortcuts"
                    description="F12 or Ctrl+Shift+I toggles Developer tools, Ctrl+Shift+J opens Console, Ctrl+Shift+C picks an element, Ctrl+Shift+M toggles device mode."
                  >
                    <button
                      type="button"
                      class="btn-quiet glass rim hov press"
                      onClick={() => props.onChangeSection("shortcuts")}
                    >
                      Customize shortcuts
                    </button>
                  </SettingRow>
                </div>
              </Match>

              {/* WORKSPACES */}
              <Match when={props.section === "workspaces"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Default workspace at startup"
                    description="Choose which workspace opens when you start Par."
                  >
                    <Select
                      label="Default workspace at startup"
                      value={props.startupWorkspaceId ?? "__last__"}
                      options={[
                        { value: "__last__", label: "Last active workspace" },
                        ...(props.workspaces ?? []).map((w) => ({ value: w.id, label: w.name }))
                      ]}
                      onChange={(v) => props.onSetStartupWorkspace?.(v === "__last__" ? null : v)}
                    />
                  </SettingRow>

                  <SettingRow title="Your workspaces" description="Each workspace can have its own theme, pinned grid, tab groups, and separate website accounts." stack>
                    <div class="grid w-full gap-2">
                      <div class="flex justify-end">
                        <button
                          type="button"
                          class="btn-primary press"
                          onClick={() => props.onOpenCreateWorkspace?.()}
                        >
                          <Plus size={14} />
                          <span>New workspace</span>
                        </button>
                      </div>
                      <For each={props.workspaces ?? []}>
                        {(ws, idx) => {
                          const list = () => props.workspaces ?? [];
                          const accountLabel = () => {
                            if (!ws.profileId) return "Original profile (default)";
                            const shared = list().find((o) => o.id !== ws.id && o.profileId === ws.profileId);
                            return shared ? `Shares accounts with ${shared.name}` : "Separate accounts";
                          };
                          return (
                            <div class="rounded-par-sm bg-par-glass-1 p-3 flex flex-wrap items-center justify-between gap-2">
                              <div class="flex items-center gap-2.5 min-w-0">
                                <span
                                  class="w-8 h-8 rounded-lg grid place-items-center shrink-0"
                                  style={{ background: "var(--par-glass-2)", color: ws.appearance.accent }}
                                >
                                  <WorkspaceIcon name={ws.icon} size={15} />
                                </span>
                                <div class="min-w-0">
                                  <div class="font-medium text-[13.5px] flex items-center gap-2">
                                    <span>{ws.name}</span>
                                    <Show when={props.activeWorkspace?.id === ws.id}>
                                      <span class="rounded-full bg-par-chip-on-bg px-2 py-0.5 text-[10.5px] text-par-ice">
                                        Active
                                      </span>
                                    </Show>
                                  </div>
                                  <div class="text-[11.5px] text-par-text-3">
                                    {accountLabel()} · {ws.appearance.theme}
                                  </div>
                                </div>
                              </div>
                              <div class="flex flex-wrap items-center gap-1.5">
                                <button
                                  type="button"
                                  class="icon-btn sm hov press"
                                  disabled={idx() === 0}
                                  title="Move up"
                                  aria-label={`Move ${ws.name} up`}
                                  onClick={() => {
                                    const ids = list().map((w) => w.id);
                                    [ids[idx() - 1], ids[idx()]] = [ids[idx()], ids[idx() - 1]];
                                    props.onReorderWorkspaces?.(ids);
                                  }}
                                >
                                  <ArrowUp size={13} />
                                </button>
                                <button
                                  type="button"
                                  class="icon-btn sm hov press"
                                  disabled={idx() === list().length - 1}
                                  title="Move down"
                                  aria-label={`Move ${ws.name} down`}
                                  onClick={() => {
                                    const ids = list().map((w) => w.id);
                                    [ids[idx() + 1], ids[idx()]] = [ids[idx()], ids[idx() + 1]];
                                    props.onReorderWorkspaces?.(ids);
                                  }}
                                >
                                  <ArrowDown size={13} />
                                </button>
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press"
                                  onClick={() => props.onEditWorkspace?.(ws)}
                                >
                                  Edit
                                </button>
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press"
                                  onClick={() => props.onDuplicateWorkspace?.(ws.id)}
                                >
                                  Duplicate
                                </button>
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press"
                                  onClick={() => props.onClearWorkspaceData?.(ws.id)}
                                >
                                  Clear data
                                </button>
                                <button
                                  type="button"
                                  class="btn-quiet glass rim hov press"
                                  style={{ color: "var(--par-bad)" }}
                                  disabled={list().length <= 1}
                                  onClick={() => props.onDeleteWorkspace?.(ws)}
                                >
                                  Delete
                                </button>
                              </div>
                            </div>
                          );
                        }}
                      </For>
                      <div class="ws-note">
                        Separate accounts keep cookies, storage, cache, and saved logins apart per workspace, but this is not a locked or secret area. Anyone using this Windows account can open every workspace, and websites still see the same internet address.
                      </div>
                    </div>
                  </SettingRow>
                </div>
              </Match>

              {/* SYSTEM */}
              <Match when={props.section === "system"}>
                <div class="setting-card rim">
                  <SettingRow
                    title="Live resource status"
                    description={`${stats()?.awakeTabs ?? 0} awake web tabs · ${stats()?.sleepingTabs ?? 0} sleeping · ~${stats()?.memoryMb ?? 0} MB host RAM`}
                  >
                    <button type="button" class="btn-quiet glass rim hov press" onClick={() => void refreshAux()}>
                      <RefreshCw size={13} />
                      <span>Refresh</span>
                    </button>
                  </SettingRow>

                  <SettingRow
                    title="Hardware acceleration"
                    description="Restart needed for GPU flag changes to take effect."
                    modified={s().system.hardwareAcceleration !== d.system.hardwareAcceleration}
                    onReset={() => patch("system", { hardwareAcceleration: d.system.hardwareAcceleration })}
                  >
                    <Toggle
                      label="Hardware acceleration"
                      checked={s().system.hardwareAcceleration}
                      onChange={(v) => {
                        patch("system", { hardwareAcceleration: v });
                        props.onToast("Restart Par to apply hardware acceleration changes.");
                      }}
                    />
                  </SettingRow>

                  <SettingRow title="Export & import settings" description="Back up or move your Par preferences (keys are never exported).">
                    <button type="button" class="btn-quiet glass rim hov press" onClick={() => void runExport()}>
                      <Upload size={13} />
                      <span>Export</span>
                    </button>
                    <button type="button" class="btn-quiet glass rim hov press" onClick={() => void runImport()}>
                      <Download size={13} />
                      <span>Import</span>
                    </button>
                  </SettingRow>

                  <SettingRow title="Data folder & diagnostics" description={`Par v${stats()?.version ?? "0.1.0"}`}>
                    <button
                      type="button"
                      class="btn-quiet glass rim hov press"
                      onClick={() => void openDataFolder(stats()?.dataDir ?? "")}
                    >
                      <FolderOpen size={13} />
                      <span>Open data folder</span>
                    </button>
                    <button type="button" class="btn-quiet glass rim hov press" onClick={() => void copyDiagnostics()}>
                      Copy diagnostics
                    </button>
                  </SettingRow>

                  <SettingRow
                    title="Open-source notices"
                    description="Chromium DevTools Frontend (rev 1739871, BSD-3-Clause), Tauri (Apache-2.0 / MIT), SolidJS (MIT), Lucide Icons (ISC), Tailwind CSS (MIT). Full license text is included in THIRD_PARTY_NOTICES.md."
                  >
                    <span class="text-xs text-par-text-3">BSD-3-Clause / MIT</span>
                  </SettingRow>

                  <SettingRow title="Reset everything" description="Restores all Par settings to factory defaults (saved API keys stay untouched).">
                    <button
                      type="button"
                      class="btn-quiet glass rim hov press"
                      style={{ color: "var(--par-bad)" }}
                      onClick={() => setConfirmResetAllOpen(true)}
                    >
                      <Trash2 size={13} />
                      <span>Reset all</span>
                    </button>
                  </SettingRow>
                </div>
              </Match>
            </Switch>
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={confirmClearOpen()}
        title="Clear browsing data?"
        description={`This will clear ${clearKinds().join(", ")} for the selected time range.`}
        confirmLabel="Clear data"
        onConfirm={() => void runClearData()}
        onCancel={() => setConfirmClearOpen(false)}
      />

      <ConfirmDialog
        open={confirmResetAllOpen()}
        title="Reset all Par settings?"
        description="Every preference will return to its default value. Your saved API keys in Windows Credential Manager will not be deleted."
        confirmLabel="Reset everything"
        requireText="RESET"
        onConfirm={() => {
          setConfirmResetAllOpen(false);
          void props.onReset();
          props.onToast("All settings reset to defaults.");
        }}
        onCancel={() => setConfirmResetAllOpen(false)}
      />
    </div>
  );
}
