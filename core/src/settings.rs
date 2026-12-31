use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const SETTINGS_VERSION: u32 = 1;
pub const SETTINGS_CHANGED_EVENT: &str = "par:settings-changed";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchKeyword {
    pub keyword: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub on_start: String, // "restore" | "home" | "urls"
    pub startup_urls: Vec<String>,
    pub new_tab_target: String, // "home" | "custom"
    pub new_tab_url: String,
    pub search_engine: String, // "duckduckgo" | "google" | "bing" | "startpage" | "custom"
    pub custom_search_url: String,
    pub search_keywords: Vec<SearchKeyword>,
    pub confirm_close_multiple_tabs: bool,
    pub game_on_error_pages: bool,
    pub suggest_sites: bool,
    pub inline_autocomplete: bool,
    pub remember_visits: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            on_start: "restore".into(),
            startup_urls: Vec::new(),
            new_tab_target: "home".into(),
            new_tab_url: String::new(),
            search_engine: "duckduckgo".into(),
            custom_search_url: "https://duckduckgo.com/?q=%s".into(),
            search_keywords: vec![
                SearchKeyword {
                    keyword: "yt".into(),
                    url: "https://www.youtube.com/results?search_query=%s".into(),
                },
                SearchKeyword {
                    keyword: "gh".into(),
                    url: "https://github.com/search?q=%s".into(),
                },
                SearchKeyword {
                    keyword: "w".into(),
                    url: "https://en.wikipedia.org/w/index.php?search=%s".into(),
                },
            ],
            confirm_close_multiple_tabs: true,
            game_on_error_pages: true,
            suggest_sites: true,
            inline_autocomplete: true,
            remember_visits: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub theme: String,              // "dark" | "light" | "system"
    pub accent: String,             // hex color e.g. "#a5d4ff"
    pub glass_strength: u8,         // 0..=100
    pub reduce_transparency: bool,
    pub pointer_light: bool,
    pub icon_follows_color: bool,
    pub background: String,         // "feathers" | "solid" | "gradient" | "image"
    pub background_color: String,
    pub background_gradient: String,
    pub background_image: String,
    pub density: String,            // "comfortable" | "compact"
    pub text_size: u8,              // 90..=130
    pub ui_font: String,            // "system" | "segoe" | "inter" | "mono"
    pub corner_radius: String,      // "sharp" | "standard" | "rounded"
    pub motion: String,             // "full" | "balanced" | "minimal" | "system"
    pub web_color_scheme: String,   // "follow" | "light" | "dark"
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#a5d4ff".into(),
            glass_strength: 75,
            reduce_transparency: false,
            pointer_light: true,
            icon_follows_color: true,
            background: "feathers".into(),
            background_color: "#0b0f17".into(),
            background_gradient:
                "linear-gradient(135deg, #0b1324 0%, #161026 55%, #0b0f17 100%)".into(),
            background_image: String::new(),
            density: "comfortable".into(),
            text_size: 100,
            ui_font: "system".into(),
            corner_radius: "standard".into(),
            motion: "full".into(),
            web_color_scheme: "follow".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutSettings {
    pub rail_side: String,    // "left" | "right"
    pub rail_width: u16,      // 200..=340
    pub compact_mode: String, // "narrow" | "always" | "never"
    pub ai_side: String,      // "right" | "left"
    pub ai_width: u16,        // 320..=480
    pub toolbar_buttons: Vec<String>,
    pub address_bar_mode: String, // "host" | "full"
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            rail_side: "left".into(),
            rail_width: 240,
            compact_mode: "narrow".into(),
            ai_side: "right".into(),
            ai_width: 376,
            toolbar_buttons: vec![
                "back".into(),
                "forward".into(),
                "reload".into(),
                "home".into(),
                "downloads".into(),
                "ai".into(),
            ],
            address_bar_mode: "host".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TabsSettings {
    pub sleep_after_min: u32, // 0 = never, 5, 15, 30, 60
    pub never_sleep_sites: Vec<String>,
    pub keep_awake_audio: bool,
    pub new_tab_position: String, // "end" | "afterCurrent"
    pub after_close: String,      // "neighbour" | "lastUsed"
    pub middle_click_closes: bool,
    pub close_button: String,     // "hover" | "always"
}

impl Default for TabsSettings {
    fn default() -> Self {
        Self {
            sleep_after_min: 15,
            never_sleep_sites: Vec::new(),
            keep_awake_audio: true,
            new_tab_position: "end".into(),
            after_close: "neighbour".into(),
            middle_click_closes: true,
            close_button: "hover".into(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub default_provider: String,
    pub api_vendor: String,
    pub models: HashMap<String, String>,
    pub binary_paths: HashMap<String, String>,
    pub tell_open_tabs: bool,
    pub attach_page: String, // "always" | "ask" | "never"
    pub page_text_limit: u32,
    pub never_read_sites: Vec<String>,
    pub answer_language: String,
    pub answer_length: String, // "concise" | "balanced" | "detailed"
    pub custom_instructions: String,
    pub quick_prompts: Vec<String>,
    pub keep_conversations: String, // "off" | "session" | "disk"
    #[serde(default = "default_true")]
    pub let_par_act: bool,
    #[serde(default)]
    pub act_consented_workspaces: Vec<String>,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            default_provider: "claude".into(),
            api_vendor: "anthropic".into(),
            models: HashMap::new(),
            binary_paths: HashMap::new(),
            tell_open_tabs: true,
            attach_page: "always".into(),
            page_text_limit: 8000,
            never_read_sites: Vec::new(),
            answer_language: "auto".into(),
            answer_length: "balanced".into(),
            custom_instructions: String::new(),
            quick_prompts: vec![
                "Summarize this page in 5 bullets".into(),
                "What should I watch out for here?".into(),
            ],
            keep_conversations: "session".into(),
            let_par_act: true,
            act_consented_workspaces: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadsSettings {
    pub folder: String,
    pub ask_each_time: bool,
    pub by_type: HashMap<String, String>,
    pub name_conflict: String, // "keepBoth" | "ask"
    pub notify_done: bool,
    pub show_folder_done: bool,
    pub clear_finished: String, // "never" | "exit" | "7d" | "30d"
    pub warn_executables: bool,
}

impl Default for DownloadsSettings {
    fn default() -> Self {
        let default_dir = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|h| PathBuf::from(h).join("Downloads").to_string_lossy().to_string())
            .unwrap_or_default();
        Self {
            folder: default_dir,
            ask_each_time: false,
            by_type: HashMap::new(),
            name_conflict: "keepBoth".into(),
            notify_done: true,
            show_folder_done: false,
            clear_finished: "never".into(),
            warn_executables: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivacySettings {
    pub tracking_prevention: String, // "off" | "basic" | "balanced" | "strict"
    pub clear_on_exit: Vec<String>,
    pub permissions: HashMap<String, String>, // camera|microphone|location|notifications|clipboard -> "ask"|"block"
    pub save_passwords: bool,
    pub autofill: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        let mut permissions = HashMap::new();
        for key in ["camera", "microphone", "location", "notifications", "clipboard"] {
            permissions.insert(key.into(), "ask".into());
        }
        Self {
            tracking_prevention: "balanced".into(),
            clear_on_exit: Vec::new(),
            permissions,
            save_passwords: false,
            autofill: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HomeSettings {
    pub density: String, // "comfortable" | "compact"
    pub show_greeting: bool,
    pub user_name: String,
}

impl Default for HomeSettings {
    fn default() -> Self {
        Self {
            density: "comfortable".into(),
            show_greeting: true,
            user_name: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeveloperSettings {
    pub show_developer_tools: bool,
    pub dock_side: String,
    pub dock_size: f64,
    pub use_system_devtools: bool,
}

impl Default for DeveloperSettings {
    fn default() -> Self {
        Self {
            show_developer_tools: true,
            dock_side: "right".to_string(),
            dock_size: 420.0,
            use_system_devtools: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemSettings {
    pub hardware_acceleration: bool,
    pub onboarded: bool,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            hardware_acceleration: true,
            onboarded: false,
        }
    }
}

pub fn default_shortcuts() -> HashMap<String, String> {
    let pairs = [
        ("new-tab", "Ctrl+T"),
        ("close-tab", "Ctrl+W"),
        ("reopen-tab", "Ctrl+Shift+T"),
        ("focus-url", "Ctrl+L"),
        ("reload", "Ctrl+R"),
        ("back", "Alt+ArrowLeft"),
        ("forward", "Alt+ArrowRight"),
        ("toggle-compact", "Ctrl+B"),
        ("toggle-ai", "Ctrl+I"),
        ("open-settings", "Ctrl+,"),
        ("open-downloads", "Ctrl+J"),
        ("next-tab", "Ctrl+Tab"),
        ("prev-tab", "Ctrl+Shift+Tab"),
        ("zoom-in", "Ctrl+="),
        ("zoom-out", "Ctrl+-"),
        ("zoom-reset", "Ctrl+0"),
        ("prev-workspace", "Ctrl+Alt+ArrowLeft"),
        ("next-workspace", "Ctrl+Alt+ArrowRight"),
        ("workspace-1", "Ctrl+Alt+1"),
        ("workspace-2", "Ctrl+Alt+2"),
        ("workspace-3", "Ctrl+Alt+3"),
        ("workspace-4", "Ctrl+Alt+4"),
        ("workspace-5", "Ctrl+Alt+5"),
        ("workspace-6", "Ctrl+Alt+6"),
        ("workspace-7", "Ctrl+Alt+7"),
        ("workspace-8", "Ctrl+Alt+8"),
        ("workspace-9", "Ctrl+Alt+9"),
        ("open-devtools", "F12"),
        ("open-devtools-alt", "Ctrl+Shift+I"),
        ("open-quick-console", "Ctrl+Shift+J"),
        ("inspect-element", "Ctrl+Shift+C"),
        ("toggle-device-mode", "Ctrl+Shift+M"),
        ("open-task-list", "Shift+Escape"),
        ("view-source", "Ctrl+U"),
        ("reload-no-cache", "Ctrl+Shift+R"),
    ];
    pairs
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParSettings {
    pub version: u32,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub layout: LayoutSettings,
    pub tabs: TabsSettings,
    pub ai: AiSettings,
    pub downloads: DownloadsSettings,
    pub privacy: PrivacySettings,
    pub shortcuts: HashMap<String, String>,
    pub home: HomeSettings,
    pub developer: DeveloperSettings,
    pub system: SystemSettings,
}

impl Default for ParSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            layout: LayoutSettings::default(),
            tabs: TabsSettings::default(),
            ai: AiSettings::default(),
            downloads: DownloadsSettings::default(),
            privacy: PrivacySettings::default(),
            shortcuts: default_shortcuts(),
            home: HomeSettings::default(),
            developer: DeveloperSettings::default(),
            system: SystemSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsLoadResponse {
    pub settings: ParSettings,
    pub damaged_recovered: bool,
    pub data_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSessionTab {
    #[serde(default)]
    pub id: Option<String>,
    pub kind: String,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    #[serde(default)]
    pub pinned_url: Option<String>,
    pub sleeping: bool,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub icon_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedSession {
    pub version: u32,
    pub tabs: Vec<SavedSessionTab>,
    pub active_index: usize,
    #[serde(default)]
    pub active_workspace_id: Option<String>,
    #[serde(default)]
    pub active_tab_ids: HashMap<String, String>,
}

/// Resolves Par's persistent config/data directory. Honors `PAR_DATA_DIR` for isolated test runs.
pub fn par_data_dir() -> PathBuf {
    if let Some(custom) = std::env::var_os("PAR_DATA_DIR") {
        let p = PathBuf::from(custom);
        if !p.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(&p);
            return p;
        }
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .or_else(|| std::env::var_os("USERPROFILE"))
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("dev.par.browser");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Atomically writes a JSON file by writing to `<name>.tmp` and renaming into place.
pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| format!("Serialize failed: {e}"))?;
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Write temp file failed: {e}"))?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        // On Windows if destination is briefly locked, retry once after removing old file
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path).map_err(|e2| format!("Rename failed: {err} / {e2}"))?;
    }
    Ok(())
}

/// Loads `settings.json` from `dir`. If damaged, renames to `settings.bad.json` and returns defaults + `true`.
pub fn load_settings_from_dir(dir: &Path) -> (ParSettings, bool) {
    let path = dir.join("settings.json");
    if !path.exists() {
        return (ParSettings::default(), false);
    }
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<ParSettings>(&raw) {
            Ok(mut s) => {
                s.version = SETTINGS_VERSION;
                // Ensure every default shortcut key exists even if an older file omitted new ones
                for (k, v) in default_shortcuts() {
                    s.shortcuts.entry(k).or_insert(v);
                }
                (s, false)
            }
            Err(_) => {
                let bad = dir.join("settings.bad.json");
                let _ = std::fs::remove_file(&bad);
                let _ = std::fs::rename(&path, &bad);
                (ParSettings::default(), true)
            }
        },
        Err(_) => (ParSettings::default(), false),
    }
}

pub fn save_settings_to_dir(dir: &Path, settings: &ParSettings) -> Result<(), String> {
    atomic_write_json(&dir.join("settings.json"), settings)
}

pub fn load_session_from_dir(dir: &Path) -> SavedSession {
    let path = dir.join("session.json");
    if !path.exists() {
        return SavedSession::default();
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return SavedSession::default();
    };
    match serde_json::from_str::<SavedSession>(&raw) {
        Ok(mut session) => {
            // Migrate v1 session files safely: keep a backup copy before assigning "personal"
            if session.version < 2 && !session.tabs.is_empty() {
                let bak = dir.join("session.v1.bak.json");
                if !bak.exists() {
                    let _ = std::fs::copy(&path, &bak);
                }
                for t in &mut session.tabs {
                    if t.workspace_id.is_none() {
                        t.workspace_id = Some("personal".into());
                    }
                    if t.pinned && t.pinned_url.is_none() && !t.url.is_empty() {
                        t.pinned_url = Some(t.url.clone());
                    }
                }
                session.version = 2;
            }
            session
        }
        Err(_) => {
            let bad = dir.join("session.bad.json");
            let _ = std::fs::remove_file(&bad);
            let _ = std::fs::rename(&path, &bad);
            SavedSession::default()
        }
    }
}

pub fn save_session_to_dir(dir: &Path, session: &SavedSession) -> Result<(), String> {
    atomic_write_json(&dir.join("session.json"), session)
}

/// Deep-merges a JSON object `patch` into `target`.
pub fn merge_json(target: &mut serde_json::Value, patch: &serde_json::Value) {
    if let (serde_json::Value::Object(t_map), serde_json::Value::Object(p_map)) = (target, patch) {
        for (k, v) in p_map {
            if v.is_object() && t_map.get(k).map(|x| x.is_object()).unwrap_or(false) {
                if let Some(existing) = t_map.get_mut(k) {
                    merge_json(existing, v);
                    continue;
                }
            }
            t_map.insert(k.clone(), v.clone());
        }
    }
}

pub fn apply_settings_patch(
    current: &ParSettings,
    patch: &serde_json::Value,
) -> Result<ParSettings, String> {
    let mut val = serde_json::to_value(current).map_err(|e| e.to_string())?;
    merge_json(&mut val, patch);
    let mut next: ParSettings = serde_json::from_value(val).map_err(|e| e.to_string())?;
    next.version = SETTINGS_VERSION;
    next.appearance.glass_strength = next.appearance.glass_strength.min(100);
    next.appearance.text_size = next.appearance.text_size.clamp(90, 130);
    next.layout.rail_width = next.layout.rail_width.clamp(200, 340);
    next.layout.ai_width = next.layout.ai_width.clamp(320, 480);
    next.ai.page_text_limit = next.ai.page_text_limit.clamp(2000, 24000);
    Ok(next)
}

pub fn reset_settings_section(current: &ParSettings, section: Option<&str>) -> ParSettings {
    let defaults = ParSettings::default();
    let Some(sec) = section else {
        return defaults;
    };
    let mut next = current.clone();
    match sec {
        "general" => next.general = defaults.general,
        "appearance" => next.appearance = defaults.appearance,
        "layout" => next.layout = defaults.layout,
        "tabs" => next.tabs = defaults.tabs,
        "ai" => next.ai = defaults.ai,
        "downloads" => next.downloads = defaults.downloads,
        "privacy" => next.privacy = defaults.privacy,
        "shortcuts" => next.shortcuts = defaults.shortcuts,
        "home" => next.home = defaults.home,
        "developer" => next.developer = defaults.developer,
        "system" => next.system = defaults.system,
        _ => {}
    }
    next
}

/// Strips custom binary paths on export/import for safety; keys are never in settings.json anyway.
pub fn sanitize_for_export(settings: &ParSettings) -> ParSettings {
    let mut clean = settings.clone();
    clean.ai.binary_paths.clear();
    clean
}

pub struct SettingsStore {
    pub data_dir: PathBuf,
    pub current: ParSettings,
    pub damaged_recovered: bool,
    pub save_seq: u64,
}

impl SettingsStore {
    pub fn load() -> Self {
        let data_dir = par_data_dir();
        let (current, damaged_recovered) = load_settings_from_dir(&data_dir);
        Self {
            data_dir,
            current,
            damaged_recovered,
            save_seq: 0,
        }
    }

    pub fn flush(&self) -> Result<(), String> {
        save_settings_to_dir(&self.data_dir, &self.current)
    }
}
