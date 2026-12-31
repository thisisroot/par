use crate::commands::AppState;
use crate::settings::{
    GeneralSettings, ParSettings, SavedSession, SavedSessionTab, TabsSettings,
};
use crate::workspaces::{self, DEFAULT_WORKSPACE_ID, FAVICON_UPDATED_EVENT, FaviconUpdatedPayload};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};
use url::Url;

pub const SLEEP_AFTER_MS: u64 = 15 * 60 * 1000;
pub const TABS_UPDATED_EVENT: &str = "par:tabs-updated";
pub const SHORTCUT_EVENT: &str = "par:shortcut";
pub const TAB_ERROR_EVENT: &str = "par:tab-error";
pub const TAB_ERROR_CLEARED_EVENT: &str = "par:tab-error-cleared";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabErrorInfo {
    pub tab_id: String,
    pub url: String,
    pub status: String,
    pub err_code: Option<String>,
    pub http_status_code: i32,
    pub is_cert_error: bool,
    pub is_crash: bool,
    #[serde(default)]
    pub is_post: bool,
    #[serde(default)]
    pub browser_process_exited: bool,
    pub timestamp_ms: u64,
}

const NON_TLD_EXTENSIONS: &[&str] = &[
    "js", "ts", "tsx", "jsx", "mjs", "cjs", "py", "css", "scss", "html", "htm", "json", "md",
    "txt", "pdf", "png", "jpg", "jpeg", "gif", "webp", "svg", "exe", "dll", "zip", "tar", "gz",
    "yml", "yaml", "toml", "xml", "csv", "log", "env", "lock",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabKind {
    Web,
    Home,
    Settings,
    Downloads,
    Source,
}

impl Default for TabKind {
    fn default() -> Self {
        Self::Web
    }
}

impl TabKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Home => "home",
            Self::Settings => "settings",
            Self::Downloads => "downloads",
            Self::Source => "source",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "home" => Self::Home,
            "settings" => Self::Settings,
            "downloads" => Self::Downloads,
            "source" => Self::Source,
            _ => Self::Web,
        }
    }

    pub fn is_internal(self) -> bool {
        self != Self::Web
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabInfo {
    pub id: String,
    #[serde(default)]
    pub kind: TabKind,
    pub title: String,
    pub url: String,
    pub active: bool,
    pub sleeping: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pinned_url: Option<String>,
    #[serde(default = "default_tab_workspace_id")]
    pub workspace_id: String,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub icon_key: Option<String>,
    #[serde(default)]
    pub playing_audio: bool,
    pub last_active_ms: u64,
}

fn default_tab_workspace_id() -> String {
    DEFAULT_WORKSPACE_ID.to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ViewportRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for ViewportRect {
    fn default() -> Self {
        Self {
            x: 248.0,
            y: 52.0,
            width: 1064.0,
            height: 800.0,
        }
    }
}

pub struct CreateTabPlan {
    pub tab: TabInfo,
    pub prev_active_id: Option<String>,
    pub viewport: ViewportRect,
    pub overlay_open: bool,
    pub zoom_level: f64,
    pub hide_ids: Vec<String>,
}

pub struct SwitchPlan {
    pub hide_ids: Vec<String>,
    pub show_id: Option<String>,
    pub wake_tab: Option<TabInfo>,
    pub viewport: ViewportRect,
    pub overlay_open: bool,
    pub zoom_level: f64,
}

pub enum NavigatePlan {
    OpenNewWebTab(String),
    WakeOrSpawnWeb {
        tab: TabInfo,
        hide_ids: Vec<String>,
        viewport: ViewportRect,
        overlay_open: bool,
        zoom_level: f64,
    },
    NavigateExisting {
        id: String,
        url: Url,
        zoom_level: f64,
    },
}

pub struct TabManager {
    tabs: Vec<TabInfo>,
    openers: HashMap<String, String>,
    site_zooms: HashMap<String, f64>,
    closed_urls_by_workspace: HashMap<String, Vec<String>>,
    active_workspace_id: String,
    active_tab_by_workspace: HashMap<String, String>,
    tab_errors: HashMap<String, TabErrorInfo>,
    next_id: u64,
    viewport: ViewportRect,
    overlay_open: bool,
    session_restored: bool,
}

impl Default for TabManager {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            openers: HashMap::new(),
            site_zooms: HashMap::new(),
            closed_urls_by_workspace: HashMap::new(),
            active_workspace_id: DEFAULT_WORKSPACE_ID.to_string(),
            active_tab_by_workspace: HashMap::new(),
            tab_errors: HashMap::new(),
            next_id: 1,
            viewport: ViewportRect::default(),
            overlay_open: false,
            session_restored: false,
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Blocks navigation to Par's own UI origin (`tauri.localhost`, `tauri://`, `par://`, and dev server in debug).
pub fn is_blocked_tab_url(url: &Url) -> bool {
    let scheme = url.scheme();
    if scheme == "tauri" || scheme == "par" || scheme == "file" {
        return true;
    }
    if let Some(host) = url.host_str() {
        let lower = host.to_ascii_lowercase();
        if lower == "tauri.localhost" || lower.ends_with(".tauri.localhost") {
            return true;
        }
        #[cfg(debug_assertions)]
        if (lower == "localhost" || lower == "127.0.0.1") && url.port() == Some(1420) {
            return true;
        }
    }
    false
}

pub fn site_key(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            let mut key = format!("{}://{}", parsed.scheme(), host.to_ascii_lowercase());
            if let Some(port) = parsed.port() {
                key.push(':');
                key.push_str(&port.to_string());
            }
            return key;
        }
    }
    url.to_string()
}

pub fn host_matches_pattern(url: &str, pattern: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    if pat.is_empty() {
        return false;
    }
    let host = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .unwrap_or_default();
    if host.is_empty() {
        return false;
    }
    host == pat || host.ends_with(&format!(".{pat}"))
}

fn search_url_for_settings(query: &str, general: &GeneralSettings) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    match general.search_engine.as_str() {
        "google" => format!("https://www.google.com/search?q={encoded}"),
        "bing" => format!("https://www.bing.com/search?q={encoded}"),
        "startpage" => format!("https://www.startpage.com/do/search?query={encoded}"),
        "custom" => {
            if general.custom_search_url.contains("%s") {
                general.custom_search_url.replace("%s", &encoded)
            } else {
                format!("https://duckduckgo.com/?q={encoded}")
            }
        }
        _ => format!("https://duckduckgo.com/?q={encoded}"),
    }
}

fn is_valid_host_label(label: &str) -> bool {
    !label.is_empty()
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn normalize_url(input: &str) -> String {
    normalize_url_with_settings(input, &GeneralSettings::default())
}

pub fn normalize_url_with_settings(input: &str, general: &GeneralSettings) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return "https://duckduckgo.com".into();
    }

    // Check search keywords (e.g. "yt cats")
    if let Some((first, rest)) = trimmed.split_once(char::is_whitespace) {
        let rest_trimmed = rest.trim();
        if !rest_trimmed.is_empty() {
            if let Some(kw) = general
                .search_keywords
                .iter()
                .find(|k| k.keyword.eq_ignore_ascii_case(first))
            {
                let encoded: String =
                    url::form_urlencoded::byte_serialize(rest_trimmed.as_bytes()).collect();
                if kw.url.contains("%s") {
                    return kw.url.replace("%s", &encoded);
                }
            }
        }
    }

    if let Ok(parsed) = Url::parse(trimmed) {
        if parsed.scheme() == "http" || parsed.scheme() == "https" {
            return parsed.to_string();
        }
    }

    if !trimmed.chars().any(char::is_whitespace) {
        let authority_end = trimmed
            .find(|c| c == '/' || c == '?' || c == '#')
            .unwrap_or(trimmed.len());
        let authority = &trimmed[..authority_end];
        let has_path = authority_end < trimmed.len();

        if authority.starts_with('[') {
            let candidate = format!("http://{trimmed}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }

        let (host_part, port_part) = match authority.rfind(':') {
            Some(idx) if !authority[..idx].contains(':') => {
                let maybe_port = &authority[idx + 1..];
                if !maybe_port.is_empty() && maybe_port.parse::<u16>().is_ok() {
                    (&authority[..idx], Some(maybe_port))
                } else {
                    (authority, None)
                }
            }
            _ => (authority, None),
        };

        let host_lower = host_part.to_ascii_lowercase();

        if host_lower == "localhost" {
            let candidate = format!("http://{trimmed}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }

        if host_part.parse::<IpAddr>().is_ok() {
            let candidate = format!("http://{trimmed}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }

        if port_part.is_some()
            && !host_part.is_empty()
            && host_part.split('.').all(is_valid_host_label)
        {
            let candidate = format!("http://{trimmed}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }

        if host_part.contains('.') {
            let labels: Vec<&str> = host_part.split('.').collect();
            let tld = labels.last().copied().unwrap_or("");
            let tld_lower = tld.to_ascii_lowercase();
            let valid_tld = tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic());
            let is_file_ext = !has_path && NON_TLD_EXTENSIONS.contains(&tld_lower.as_str());
            if labels.len() >= 2
                && labels.iter().all(|l| is_valid_host_label(l))
                && valid_tld
                && !is_file_ext
            {
                let candidate = format!("https://{trimmed}");
                if Url::parse(&candidate).is_ok() {
                    return candidate;
                }
            }
        }
    }

    search_url_for_settings(trimmed, general)
}

fn derive_title(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_else(|| "New Tab".into())
}

fn internal_title(kind: TabKind) -> String {
    match kind {
        TabKind::Home => "Home".into(),
        TabKind::Settings => "Settings".into(),
        TabKind::Downloads => "Downloads".into(),
        TabKind::Source => "Page source (as shown now)".into(),
        TabKind::Web => "New Tab".into(),
    }
}

#[cfg(target_os = "windows")]
fn vk_to_key_name(vk: u32) -> Option<String> {
    let s = match vk {
        0x09 => "Tab".into(),
        0x1B => "Escape".into(),
        0x25 => "ArrowLeft".into(),
        0x26 => "ArrowUp".into(),
        0x27 => "ArrowRight".into(),
        0x28 => "ArrowDown".into(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0xBB | 0x6B => "=".into(),
        0xBD | 0x6D => "-".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x60..=0x69 => (((vk - 0x60) as u8 + b'0') as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => return None,
    };
    Some(s)
}

#[cfg(target_os = "windows")]
fn format_chord(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let key = vk_to_key_name(vk)?;
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

#[cfg(target_os = "windows")]
fn resolve_shortcut_action(
    vk: u32,
    ctrl: bool,
    shift: bool,
    alt: bool,
    shortcuts: &HashMap<String, String>,
) -> Option<String> {
    // Built-in F5 reload & Ctrl+1..9 tab jumping
    if !ctrl && !alt && !shift && vk == 0x74 {
        return Some("reload".into());
    }
    if ctrl && !alt && !shift && (0x31..=0x39).contains(&vk) {
        return Some(format!("tab-{}", vk - 0x30));
    }
    let chord = format_chord(vk, ctrl, shift, alt)?;
    for (action, bound) in shortcuts {
        if bound.eq_ignore_ascii_case(&chord) {
            return Some(action.clone());
        }
    }
    None
}

#[cfg(target_os = "windows")]
pub fn apply_webview2_settings_to_webview(wv: &tauri::Webview, settings: &ParSettings) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Profile2, ICoreWebView2Profile3, ICoreWebView2Settings4,
        ICoreWebView2_13, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
    };
    use windows_core::Interface;

    let scheme = settings.appearance.web_color_scheme.clone();
    let app_theme = settings.appearance.theme.clone();
    let tracking = settings.privacy.tracking_prevention.clone();
    let save_pw = settings.privacy.save_passwords;
    let autofill = settings.privacy.autofill;
    let dev_tools = settings.developer.show_developer_tools;

    let _ = wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            return;
        };
        if let Ok(s) = core_wv.Settings() {
            let _ = s.SetAreDevToolsEnabled(dev_tools);
            if let Ok(s4) = s.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(save_pw);
                let _ = s4.SetIsGeneralAutofillEnabled(autofill);
            }
        }
        if let Ok(wv13) = core_wv.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = wv13.Profile() {
                let desired = match scheme.as_str() {
                    "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                    "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                    _ => match app_theme.as_str() {
                        "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                        "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                        _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
                    },
                };
                let _ = profile.SetPreferredColorScheme(desired);

                if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                    let level = match tracking.as_str() {
                        "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                        "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                        "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                        _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
                    };
                    let _ = p3.SetPreferredTrackingPreventionLevel(level);
                }
                let _ = profile.cast::<ICoreWebView2Profile2>();
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn apply_webview2_settings_to_webview(_wv: &tauri::Webview, _settings: &ParSettings) {}

#[cfg(target_os = "windows")]
pub fn apply_webview2_settings_all(app: &AppHandle, settings: &ParSettings) {
    let ids: Vec<String> = app
        .try_state::<AppState>()
        .and_then(|st| st.tabs.lock().ok().map(|m| m.live_web_ids()))
        .unwrap_or_default();
    for id in ids {
        if let Some(wv) = app.get_webview(&id) {
            apply_webview2_settings_to_webview(&wv, settings);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_webview2_settings_all(_app: &AppHandle, _settings: &ParSettings) {}

#[cfg(target_os = "windows")]
async fn clear_profile_on_webview(
    wv: &tauri::Webview,
    time_range: &str,
    data_kinds: &[String],
) -> Result<(), String> {
    use webview2_com::ClearBrowsingDataCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Profile2, ICoreWebView2_13,
        COREWEBVIEW2_BROWSING_DATA_KINDS,
        COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
        COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
        COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
    };
    use windows_core::Interface;

    let mut mask = 0i32;
    for k in data_kinds {
        match k.as_str() {
            "cookies" => mask |= COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES.0,
            "cache" => mask |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0,
            "history" => mask |= COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0,
            "downloads" => mask |= COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY.0,
            "siteData" => mask |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0,
            _ => {}
        }
    }
    if mask == 0 {
        return Ok(());
    }
    let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(mask);

    let now_sec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let start_sec = match time_range {
        "1h" => (now_sec - 3600.0).max(0.0),
        "24h" => (now_sec - 86400.0).max(0.0),
        "7d" => (now_sec - 7.0 * 86400.0).max(0.0),
        "30d" => (now_sec - 30.0 * 86400.0).max(0.0),
        _ => 0.0,
    };

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let tx_cell = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));

    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let tx_err = tx_cell.clone();
        let send_err = move |msg: String| {
            if let Ok(mut g) = tx_err.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Err(msg));
                }
            }
        };
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            send_err("CoreWebView2 unavailable".into());
            return;
        };
        let Ok(wv13) = core_wv.cast::<ICoreWebView2_13>() else {
            send_err("WebView2 profile API unavailable".into());
            return;
        };
        let Ok(profile) = wv13.Profile() else {
            send_err("WebView2 profile unavailable".into());
            return;
        };
        let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() else {
            send_err("WebView2 ClearBrowsingData unavailable".into());
            return;
        };
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |res| {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(res.map_err(|e| e.to_string()));
                }
            }
            Ok(())
        }));
        let res = if start_sec > 0.0 {
            p2.ClearBrowsingDataInTimeRange(kinds, start_sec, now_sec, &handler)
        } else {
            p2.ClearBrowsingData(kinds, &handler)
        };
        if let Err(e) = res {
            send_err(e.to_string());
        }
    });

    if let Err(e) = scheduled {
        return Err(e.to_string());
    }

    tokio::time::timeout(Duration::from_secs(10), rx)
        .await
        .map_err(|_| "Clearing browsing data timed out".to_string())?
        .map_err(|_| "Channel closed".to_string())?
}

#[cfg(target_os = "windows")]
pub async fn clear_webview2_browsing_data_for_profiles(
    app: &AppHandle,
    target_profiles: &[Option<[u8; 16]>],
    time_range: &str,
    data_kinds: &[String],
) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let mut errors: Vec<String> = Vec::new();
    for target in target_profiles {
        // 1. Try to find an already-live webview belonging to this exact profile
        let live_wv: Option<tauri::Webview> = {
            let mut found = None;
            if let Some(st) = app.try_state::<AppState>() {
                let candidate_ids: Vec<(String, String)> = st
                    .tabs
                    .lock()
                    .ok()
                    .map(|m| {
                        m.list()
                            .into_iter()
                            .filter(|t| t.kind == TabKind::Web && !t.sleeping)
                            .map(|t| (t.id, t.workspace_id))
                            .collect()
                    })
                    .unwrap_or_default();
                for (tid, ws_id) in candidate_ids {
                    let matches = st
                        .workspaces
                        .lock()
                        .ok()
                        .and_then(|w| w.resolve_profile_id_strict(&ws_id).ok())
                        .map(|p| p == *target)
                        .unwrap_or(false);
                    if matches {
                        if let Some(wv) = app.get_webview(&tid) {
                            found = Some(wv);
                            break;
                        }
                    }
                }
            }
            if found.is_none() && target.is_none() {
                found = app.get_webview("main");
            }
            found
        };

        if let Some(wv) = live_wv {
            if let Err(e) = clear_profile_on_webview(&wv, time_range, data_kinds).await {
                errors.push(e);
            }
            continue;
        }

        // 2. No live webview for this profile: open a temporary hidden child webview in that profile, clear, close
        let Some(main_window) = app.get_window("main") else {
            errors.push("Main window unavailable for profile clear".into());
            continue;
        };
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_id = format!("par-clear-tmp-{seq}");
        let Ok(blank_url) = Url::parse("about:blank") else {
            errors.push("Failed to parse about:blank".into());
            continue;
        };
        let mut builder = WebviewBuilder::new(&tmp_id, WebviewUrl::External(blank_url))
            .disable_drag_drop_handler();
        if let Some(bytes) = *target {
            builder = builder.profile_identifier(bytes);
        }
        match main_window.add_child(
            builder,
            LogicalPosition::new(-100.0, -100.0),
            LogicalSize::new(1.0, 1.0),
        ) {
            Ok(tmp_wv) => {
                let _ = tmp_wv.hide();
                let res = clear_profile_on_webview(&tmp_wv, time_range, data_kinds).await;
                let _ = tmp_wv.close();
                if let Err(e) = res {
                    errors.push(e);
                }
            }
            Err(e) => {
                errors.push(format!("Failed to open temporary profile webview: {e}"));
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(not(target_os = "windows"))]
pub async fn clear_webview2_browsing_data_for_profiles(
    _app: &AppHandle,
    _target_profiles: &[Option<[u8; 16]>],
    _time_range: &str,
    _data_kinds: &[String],
) -> Result<(), String> {
    Ok(())
}

/// Checks whether a live tab webview is currently playing audio (for `tabs.keep_awake_audio`).
#[cfg(target_os = "windows")]
pub async fn is_tab_playing_audio(app: &AppHandle, tab_id: &str) -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;

    let Some(wv) = app.get_webview(tab_id) else {
        return false;
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let mut playing = false;
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            if let Ok(wv8) = core_wv.cast::<ICoreWebView2_8>() {
                let mut b = windows_core::BOOL(0);
                if wv8.IsDocumentPlayingAudio(&mut b).is_ok() {
                    playing = b.as_bool();
                }
            }
        }
        if let Ok(mut g) = tx_cell.lock() {
            if let Some(tx) = g.take() {
                let _ = tx.send(playing);
            }
        }
    });
    if scheduled.is_err() {
        return false;
    }
    tokio::time::timeout(Duration::from_secs(1), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub async fn is_tab_playing_audio(_app: &AppHandle, _tab_id: &str) -> bool {
    false
}

#[cfg(target_os = "windows")]
fn attach_webview2_hooks(
    wv: &tauri::Webview,
    app: AppHandle,
    tab_id: String,
    initial_url: Option<String>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_11, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        COREWEBVIEW2_PERMISSION_STATE_DENY,
    };
    use webview2_com::{
        AcceleratorKeyPressedEventHandler, ContextMenuRequestedEventHandler,
        PermissionRequestedEventHandler, SourceChangedEventHandler,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };
    use windows_core::{Interface, PWSTR};

    let accel_app = app.clone();
    let src_app = app.clone();
    let perm_app = app.clone();
    let fav_app = app.clone();
    let audio_app = app.clone();
    let ctx_app = app.clone();
    let src_tid = tab_id.clone();
    let perm_tid = tab_id.clone();
    let fav_tid = tab_id.clone();
    let audio_tid = tab_id.clone();
    let tracker_tid_outer = tab_id.clone();
    let ctx_tid = tab_id;

    let _ = wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();

        // 1. Dynamic global browser shortcuts while page webview has focus
        let mut accel_token = 0i64;
        let accel_handler = AcceleratorKeyPressedEventHandler::create(Box::new(
            move |_ctrl, args| {
                if let Some(args) = args {
                    let mut kind = Default::default();
                    if args.KeyEventKind(&mut kind).is_ok()
                        && (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)
                    {
                        let mut vk = 0u32;
                        if args.VirtualKey(&mut vk).is_ok() {
                            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
                            let shortcuts = accel_app
                                .try_state::<AppState>()
                                .and_then(|st| {
                                    st.settings
                                        .lock()
                                        .ok()
                                        .map(|s| s.current.shortcuts.clone())
                                })
                                .unwrap_or_else(crate::settings::default_shortcuts);
                            if let Some(action) =
                                resolve_shortcut_action(vk, ctrl, shift, alt, &shortcuts)
                            {
                                let _ = args.SetHandled(true);
                                let _ = accel_app.emit(SHORTCUT_EVENT, action);
                            }
                        }
                    }
                }
                Ok(())
            },
        ));
        let _ = controller.add_AcceleratorKeyPressed(&accel_handler, &mut accel_token);

        if let Ok(core_wv) = controller.CoreWebView2() {
            // 0. Per web tab ONLY: disable WebView2 built-in error page (Par draws its own) and sync DevTools setting
            let dev_tools_enabled = src_app
                .try_state::<AppState>()
                .and_then(|s| s.settings.lock().ok().map(|st| st.current.developer.show_developer_tools))
                .unwrap_or(true);
            if let Ok(settings) = core_wv.Settings() {
                let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                let _ = settings.SetAreDevToolsEnabled(dev_tools_enabled);
            }

            let download_perm_pending: std::sync::Arc<std::sync::atomic::AtomicBool> =
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let download_perm_ts: std::sync::Arc<std::sync::atomic::AtomicU64> =
                std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let has_loaded_doc: std::sync::Arc<std::sync::atomic::AtomicBool> =
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

            // 0b. Main-frame navigation error tracking, POST detection & ProcessFailed crash handling
            {
                use std::sync::atomic::{AtomicBool, Ordering};
                use webview2_com::Microsoft::Web::WebView2::Win32::{
                    ICoreWebView2NavigationCompletedEventArgs2,
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
                    COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
                    COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE,
                    COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
                    COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR,
                    COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED,
                    COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                };
                use webview2_com::{
                    NavigationCompletedEventHandler, NavigationStartingEventHandler,
                    ProcessFailedEventHandler, WebResourceRequestedEventHandler,
                };
                use windows_core::HSTRING;

                let latest_nav: std::sync::Arc<std::sync::Mutex<(u64, String)>> =
                    std::sync::Arc::new(std::sync::Mutex::new((0, String::new())));
                let latest_nav_is_post: std::sync::Arc<AtomicBool> =
                    std::sync::Arc::new(AtomicBool::new(false));
                let last_download_started_ms: std::sync::Arc<std::sync::atomic::AtomicU64> =
                    std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                let nc_dl_ts = last_download_started_ms.clone();

                // Track main-frame POST requests so we never auto-retry a failed form submission
                let star = HSTRING::from("*");
                let _ = core_wv.AddWebResourceRequestedFilter(
                    &star,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                );
                let wrr_post = latest_nav_is_post.clone();
                let mut wrr_token = 0i64;
                let wrr_handler = WebResourceRequestedEventHandler::create(Box::new(
                    move |_sender, args| {
                        if let Some(args) = args {
                            if let Ok(req) = args.Request() {
                                let mut raw_method = PWSTR::null();
                                if req.Method(&mut raw_method).is_ok() && !raw_method.is_null() {
                                    let method = raw_method.to_string().unwrap_or_default();
                                    windows::Win32::System::Com::CoTaskMemFree(Some(
                                        raw_method.0 as *const std::ffi::c_void,
                                    ));
                                    if method.eq_ignore_ascii_case("POST") {
                                        wrr_post.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                        Ok(())
                    },
                ));
                let _ = core_wv.add_WebResourceRequested(&wrr_handler, &mut wrr_token);

                // Register isolated-world password-field & user-touch tracker at document creation
                // across all frames so fields that start as type="password" and later switch to
                // type="text" are remembered before any page script can run.
                // Also listen for Runtime.executionContextCreated so page_act reuses the EXACT
                // isolated world where window.__parEverPwd lives.
                {
                    use webview2_com::DevToolsProtocolEventReceivedEventHandler;
                    let ev_created = HSTRING::from("Runtime.executionContextCreated");
                    if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_created) {
                        let ctx_tid = src_tid.clone();
                        let mut tok = 0i64;
                        let h = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                            move |_sender, args| {
                                let Some(args) = args else { return Ok(()); };
                                let mut raw = PWSTR::null();
                                if args.ParameterObjectAsJson(&mut raw).is_ok() && !raw.is_null() {
                                    let json_s = raw.to_string().unwrap_or_default();
                                    windows::Win32::System::Com::CoTaskMemFree(Some(
                                        raw.0 as *const std::ffi::c_void,
                                    ));
                                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_s) {
                                        let ctx = v.get("context");
                                        let name = ctx.and_then(|c| c.get("name")).and_then(|s| s.as_str()).unwrap_or("");
                                        if name == "par-act-isolated" {
                                            let cid = ctx.and_then(|c| c.get("id")).and_then(|n| n.as_i64());
                                            let fid = ctx
                                                .and_then(|c| c.get("auxData"))
                                                .and_then(|a| a.get("frameId"))
                                                .and_then(|s| s.as_str());
                                            if let (Some(cid), Some(fid)) = (cid, fid) {
                                                set_cached_isolated_world(&ctx_tid, fid, cid);
                                            }
                                        }
                                    }
                                }
                                Ok(())
                            },
                        ));
                        let _ = receiver.add_DevToolsProtocolEventReceived(&h, &mut tok);
                    }
                    let ev_destroyed = HSTRING::from("Runtime.executionContextDestroyed");
                    if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_destroyed) {
                        let ctx_tid = src_tid.clone();
                        let mut tok = 0i64;
                        let h = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                            move |_sender, args| {
                                let Some(args) = args else { return Ok(()); };
                                let mut raw = PWSTR::null();
                                if args.ParameterObjectAsJson(&mut raw).is_ok() && !raw.is_null() {
                                    let json_s = raw.to_string().unwrap_or_default();
                                    windows::Win32::System::Com::CoTaskMemFree(Some(
                                        raw.0 as *const std::ffi::c_void,
                                    ));
                                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_s) {
                                        if let Some(cid) = v.get("executionContextId").and_then(|n| n.as_i64()) {
                                            remove_cached_isolated_world_by_id(&ctx_tid, cid);
                                        }
                                    }
                                }
                                Ok(())
                            },
                        ));
                        let _ = receiver.add_DevToolsProtocolEventReceived(&h, &mut tok);
                    }
                    let ev_cleared = HSTRING::from("Runtime.executionContextsCleared");
                    if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_cleared) {
                        let ctx_tid = src_tid.clone();
                        let mut tok = 0i64;
                        let h = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                            move |_sender, _args| {
                                clear_cached_isolated_worlds_for_tab(&ctx_tid);
                                Ok(())
                            },
                        ));
                        let _ = receiver.add_DevToolsProtocolEventReceived(&h, &mut tok);
                    }

                    let page_en = HSTRING::from("Page.enable");
                    let rt_en = HSTRING::from("Runtime.enable");
                    let empty_p = HSTRING::from("{}");
                    let noop1 = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(
                        Box::new(|hr, _| {
                            if !hr.is_ok() {
                                eprintln!("[par][safety] Page.enable failed: {hr:?}");
                            }
                            Ok(())
                        }),
                    );
                    let _ = core_wv.CallDevToolsProtocolMethod(&page_en, &empty_p, &noop1);
                    let noop_rt = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(
                        Box::new(|hr, _| {
                            if !hr.is_ok() {
                                eprintln!("[par][safety] Runtime.enable failed: {hr:?}");
                            }
                            Ok(())
                        }),
                    );
                    let _ = core_wv.CallDevToolsProtocolMethod(&rt_en, &empty_p, &noop_rt);
                }

                let nav_start_state = latest_nav.clone();
                let nav_start_post = latest_nav_is_post.clone();
                let mut ns_token = 0i64;
                let ns_handler = NavigationStartingEventHandler::create(Box::new(
                    move |_sender, args| {
                        if let Some(args) = args {
                            let mut nav_id = 0u64;
                            let _ = args.NavigationId(&mut nav_id);
                            let mut raw_uri = PWSTR::null();
                            let uri = if args.Uri(&mut raw_uri).is_ok() && !raw_uri.is_null() {
                                let s = raw_uri.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw_uri.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                String::new()
                            };
                            nav_start_post.store(false, Ordering::Relaxed);
                            if let Ok(mut g) = nav_start_state.lock() {
                                *g = (nav_id, uri);
                            }
                        }
                        Ok(())
                    },
                ));
                let _ = core_wv.add_NavigationStarting(&ns_handler, &mut ns_token);

                let nav_done_state = latest_nav.clone();
                let nav_done_post = latest_nav_is_post.clone();
                let nav_done_app = src_app.clone();
                let nav_done_tid = src_tid.clone();
                let nc_dl_perm_pending = download_perm_pending.clone();
                let nc_dl_perm_ts = download_perm_ts.clone();
                let nc_has_loaded_doc = has_loaded_doc.clone();
                let mut nc_token = 0i64;
                let nc_handler = NavigationCompletedEventHandler::create(Box::new(
                    move |sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let mut nav_id = 0u64;
                        let _ = args.NavigationId(&mut nav_id);
                        let (expected_id, expected_url) = nav_done_state
                            .lock()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or((0, String::new()));
                        if expected_id != 0 && nav_id != expected_id {
                            return Ok(());
                        }

                        let mut is_success = windows_core::BOOL(0);
                        let _ = args.IsSuccess(&mut is_success);
                        let mut http_status = 0i32;
                        if let Ok(args2) =
                            args.cast::<ICoreWebView2NavigationCompletedEventArgs2>()
                        {
                            let _ = args2.HttpStatusCode(&mut http_status);
                        }

                        if is_success.as_bool() {
                            nc_has_loaded_doc.store(true, Ordering::Relaxed);
                            nc_dl_perm_pending.store(false, Ordering::Relaxed);
                            let final_uri = sender
                                .as_ref()
                                .and_then(|s| {
                                    let mut raw = PWSTR::null();
                                    if s.Source(&mut raw).is_ok() && !raw.is_null() {
                                        let u = raw.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            raw.0 as *const std::ffi::c_void,
                                        ));
                                        Some(u)
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or_else(|| expected_url.clone());
                            let final_title = sender
                                .as_ref()
                                .and_then(|s| {
                                    let mut raw = PWSTR::null();
                                    if s.DocumentTitle(&mut raw).is_ok() && !raw.is_null() {
                                        let t = raw.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            raw.0 as *const std::ffi::c_void,
                                        ));
                                        Some(t)
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or_default();
                            let handle = nav_done_app.clone();
                            let tid = nav_done_tid.clone();
                            let latest_check = nav_done_state.clone();
                            let status_code = http_status;
                            tauri::async_runtime::spawn(async move {
                                let cur_id = latest_check.lock().ok().map(|g| g.0).unwrap_or(0);
                                if cur_id != 0 && cur_id != nav_id {
                                    return;
                                }
                                if let Some(state) = handle.try_state::<AppState>() {
                                    // Record local visit if enabled, HTTP < 400, and not driven by Par AI.
                                    // Always consume any pending typed mark for this tab so it applies once.
                                    let was_typed = state
                                        .visits
                                        .lock()
                                        .ok()
                                        .map(|mut vs| vs.take_pending_typed(&tid))
                                        .unwrap_or(false);
                                    let remember = state
                                        .settings
                                        .lock()
                                        .ok()
                                        .map(|s| s.current.general.remember_visits)
                                        .unwrap_or(true);
                                    let is_ai_tab = state
                                        .act_tasks
                                        .lock()
                                        .ok()
                                        .and_then(|m| m.current.as_ref().map(|t| t.tab_id == tid))
                                        .unwrap_or(false);
                                    if remember && !is_ai_tab && (status_code == 0 || status_code < 400) {
                                        let pkey = state
                                            .tabs
                                            .lock()
                                            .ok()
                                            .and_then(|m| m.tab_by_id(&tid).map(|t| t.workspace_id.clone()))
                                            .and_then(|ws_id| {
                                                state
                                                    .workspaces
                                                    .lock()
                                                    .ok()
                                                    .map(|ws| ws.profile_key_for_workspace(&ws_id))
                                            })
                                            .unwrap_or_else(|| "default".into());
                                        if let Ok(mut vs) = state.visits.lock() {
                                            vs.record_visit(&pkey, &final_uri, &final_title, was_typed);
                                        }
                                    }

                                    let should_show = state
                                        .tabs
                                        .lock()
                                        .ok()
                                        .map(|mut m| {
                                            let had = m.clear_tab_error(&tid);
                                            let active_ok = m.tab_by_id(&tid).map(|t| t.active).unwrap_or(false)
                                                && !m.overlay_open;
                                            (had, active_ok)
                                        })
                                        .unwrap_or((false, false));
                                    if should_show.0 {
                                        let _ = handle.emit_to("main", TAB_ERROR_CLEARED_EVENT, &tid);
                                        if should_show.1 {
                                            let cur_id2 = latest_check.lock().ok().map(|g| g.0).unwrap_or(0);
                                            if cur_id2 == 0 || cur_id2 == nav_id {
                                                if let Some(wv) = handle.get_webview(&tid) {
                                                    let _ = wv.show();
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                            return Ok(());
                        }

                        let mut err_status = Default::default();
                        let _ = args.WebErrorStatus(&mut err_status);
                        if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            return Ok(());
                        }
                        // Navigation failed: drop any pending typed mark so failed/typo URLs are not recorded
                        if let Some(state) = nav_done_app.try_state::<AppState>() {
                            if let Ok(mut vs) = state.visits.lock() {
                                vs.take_pending_typed(&nav_done_tid);
                            }
                        }
                        let is_conn_aborted =
                            err_status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED;
                        if is_conn_aborted
                            && (nc_dl_perm_pending.load(Ordering::Relaxed)
                                || now_ms().saturating_sub(nc_dl_ts.load(Ordering::Relaxed)) < 2500)
                        {
                            // WebView2 aborts the navigation when turning a link click into a download
                            // or while asking the user for MultipleAutomaticDownloads permission
                            return Ok(());
                        }

                        let current_source = if let Some(wv_sender) = &sender {
                            let mut raw = PWSTR::null();
                            if wv_sender.Source(&mut raw).is_ok() && !raw.is_null() {
                                let s = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        };

                        // Only map 1-to-1 Chromium error codes; coarser statuses stay None so the UI shows the plain status
                        let (status_name, err_code, is_cert) = if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED
                        {
                            ("HOST_NAME_NOT_RESOLVED", Some("ERR_NAME_NOT_RESOLVED"), false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED {
                            ("DISCONNECTED", Some("ERR_INTERNET_DISCONNECTED"), false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT {
                            ("TIMEOUT", Some("ERR_CONNECTION_TIMED_OUT"), false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT {
                            ("CANNOT_CONNECT", None, false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE {
                            ("SERVER_UNREACHABLE", None, false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED {
                            ("CONNECTION_ABORTED", Some("ERR_CONNECTION_ABORTED"), false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET {
                            ("CONNECTION_RESET", Some("ERR_CONNECTION_RESET"), false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED {
                            ("REDIRECT_FAILED", Some("ERR_TOO_MANY_REDIRECTS"), false)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE
                        {
                            ("ERROR_HTTP_INVALID_SERVER_RESPONSE", None, false)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                        {
                            ("CERTIFICATE_EXPIRED", Some("ERR_CERT_DATE_INVALID"), true)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                        {
                            ("CERTIFICATE_COMMON_NAME_IS_INCORRECT", Some("ERR_CERT_COMMON_NAME_INVALID"), true)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
                        {
                            ("CERTIFICATE_REVOKED", Some("ERR_CERT_REVOKED"), true)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
                        {
                            ("CERTIFICATE_IS_INVALID", None, true)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS
                        {
                            ("CLIENT_CERTIFICATE_CONTAINS_ERRORS", Some("ERR_BAD_SSL_CLIENT_AUTH_CERT"), true)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED
                        {
                            ("VALID_AUTHENTICATION_CREDENTIALS_REQUIRED", None, false)
                        } else if err_status
                            == COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED
                        {
                            ("VALID_PROXY_AUTHENTICATION_REQUIRED", None, false)
                        } else if err_status == COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR {
                            ("UNEXPECTED_ERROR", None, false)
                        } else {
                            ("UNKNOWN", None, false)
                        };

                        let url = if !expected_url.is_empty() {
                            expected_url
                        } else if let Some(wv_sender) = sender {
                            let mut raw = PWSTR::null();
                            if wv_sender.Source(&mut raw).is_ok() && !raw.is_null() {
                                let s = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        };

                        let info = TabErrorInfo {
                            tab_id: nav_done_tid.clone(),
                            url,
                            status: status_name.to_string(),
                            err_code: err_code.map(str::to_string),
                            http_status_code: http_status,
                            is_cert_error: is_cert,
                            is_crash: false,
                            is_post: nav_done_post.load(Ordering::Relaxed),
                            browser_process_exited: false,
                            timestamp_ms: now_ms(),
                        };

                        let handle = nav_done_app.clone();
                        let tid = nav_done_tid.clone();
                        let latest_check = nav_done_state.clone();
                        let dl_ts_check = nc_dl_ts.clone();
                        let dl_perm_pending_check = nc_dl_perm_pending.clone();
                        let dl_perm_ts_check = nc_dl_perm_ts.clone();
                        let has_loaded_doc_check = nc_has_loaded_doc.clone();
                        let aborted_at_ms = now_ms();
                        tauri::async_runtime::spawn(async move {
                            // WebView2 often fires NavigationCompleted(CONNECTION_ABORTED) right before
                            // DownloadStarting or PermissionRequested(MultipleAutomaticDownloads) when
                            // a page starts a download. Hold this one error briefly and drop it if a
                            // download starts or a download permission prompt is active/recent.
                            if is_conn_aborted {
                                tokio::time::sleep(std::time::Duration::from_millis(450)).await;
                                if dl_perm_pending_check.load(Ordering::Relaxed)
                                    || dl_ts_check.load(Ordering::Relaxed)
                                        >= aborted_at_ms.saturating_sub(2500)
                                    || dl_perm_ts_check.load(Ordering::Relaxed)
                                        >= aborted_at_ms.saturating_sub(2500)
                                {
                                    return;
                                }
                                // If the tab already has a loaded document that did not change and this
                                // aborted URL was a download/multi-download attempt on that page, keep the page.
                                let perm_ts = dl_perm_ts_check.load(Ordering::Relaxed);
                                if has_loaded_doc_check.load(Ordering::Relaxed)
                                    && !current_source.is_empty()
                                    && current_source != info.url
                                    && perm_ts > 0
                                    && now_ms().saturating_sub(perm_ts) < 120_000
                                {
                                    return;
                                }
                            }
                            // For HTTP 4xx/5xx, show the website's own page unless the body has no elements and no text.
                            // If the website sent content (or the check fails/times out), clear any earlier error and show it.
                            if info.http_status_code >= 400 && !info.is_cert_error {
                                let body_empty = is_live_tab_body_empty(&handle, &tid).await;
                                let cur_id = latest_check.lock().ok().map(|g| g.0).unwrap_or(0);
                                if cur_id != 0 && cur_id != nav_id {
                                    return;
                                }
                                if !body_empty {
                                    if let Some(state) = handle.try_state::<AppState>() {
                                        let should_show = state
                                            .tabs
                                            .lock()
                                            .ok()
                                            .map(|mut m| {
                                                let had = m.clear_tab_error(&tid);
                                                let active_ok = m.tab_by_id(&tid).map(|t| t.active).unwrap_or(false)
                                                    && !m.overlay_open;
                                                (had, active_ok)
                                            })
                                            .unwrap_or((false, false));
                                        if should_show.0 {
                                            let _ = handle.emit_to("main", TAB_ERROR_CLEARED_EVENT, &tid);
                                        }
                                        if should_show.1 {
                                            let cur_id2 = latest_check.lock().ok().map(|g| g.0).unwrap_or(0);
                                            if cur_id2 == 0 || cur_id2 == nav_id {
                                                if let Some(wv) = handle.get_webview(&tid) {
                                                    let _ = wv.show();
                                                }
                                            }
                                        }
                                    }
                                    return;
                                }
                            }

                            let cur_id = latest_check.lock().ok().map(|g| g.0).unwrap_or(0);
                            if cur_id != 0 && cur_id != nav_id {
                                return;
                            }
                            if let Some(wv) = handle.get_webview(&tid) {
                                let _ = wv.hide();
                            }
                            if let Some(state) = handle.try_state::<AppState>() {
                                if let Ok(mut mgr) = state.tabs.lock() {
                                    mgr.set_tab_error(info.clone());
                                }
                            }
                            let _ = handle.emit_to("main", TAB_ERROR_EVENT, info);
                        });
                        Ok(())
                    },
                ));
                let _ = core_wv.add_NavigationCompleted(&nc_handler, &mut nc_token);

                let crash_app = src_app.clone();
                let crash_tid = src_tid.clone();
                let mut pf_token = 0i64;
                let pf_handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut kind = Default::default();
                    if args.ProcessFailedKind(&mut kind).is_err() {
                        return Ok(());
                    }
                    let is_render_exit = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
                    let is_browser_exit = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
                    if !is_render_exit && !is_browser_exit {
                        // Ignore GPU, utility, sandbox helper, frame, and unresponsive notifications
                        return Ok(());
                    }

                    let url = sender
                        .and_then(|s| {
                            let mut raw = PWSTR::null();
                            if s.Source(&mut raw).is_ok() && !raw.is_null() {
                                let out = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                Some(out)
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();

                    let handle = crash_app.clone();
                    let tid = crash_tid.clone();
                    tauri::async_runtime::spawn(async move {
                        let affected: Vec<(String, String)> = if is_browser_exit {
                            // All live web tabs sharing this tab's profile also lost their browser process
                            if let Some(state) = handle.try_state::<AppState>() {
                                let target_profile = state
                                    .tabs
                                    .lock()
                                    .ok()
                                    .and_then(|m| m.tab_by_id(&tid).map(|t| t.workspace_id))
                                    .and_then(|ws_id| {
                                        state
                                            .workspaces
                                            .lock()
                                            .ok()
                                            .and_then(|w| w.resolve_profile_id_strict(&ws_id).ok())
                                    });
                                let live_tabs: Vec<TabInfo> = state
                                    .tabs
                                    .lock()
                                    .ok()
                                    .map(|m| {
                                        m.list()
                                            .into_iter()
                                            .filter(|t| t.kind == TabKind::Web && !t.sleeping)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let mut list = Vec::new();
                                for t in live_tabs {
                                    let prof = state
                                        .workspaces
                                        .lock()
                                        .ok()
                                        .and_then(|w| w.resolve_profile_id_strict(&t.workspace_id).ok());
                                    if t.id == tid || (target_profile.is_some() && prof == target_profile) {
                                        let u = if t.id == tid && !url.is_empty() {
                                            url.clone()
                                        } else {
                                            t.url.clone()
                                        };
                                        list.push((t.id, u));
                                    }
                                }
                                if list.is_empty() {
                                    list.push((tid.clone(), url.clone()));
                                }
                                list
                            } else {
                                vec![(tid.clone(), url.clone())]
                            }
                        } else {
                            vec![(tid.clone(), url.clone())]
                        };

                        for (aff_id, aff_url) in affected {
                            let info = TabErrorInfo {
                                tab_id: aff_id.clone(),
                                url: aff_url,
                                status: "PROCESS_FAILED".into(),
                                err_code: Some(if is_browser_exit {
                                    "BROWSER_PROCESS_EXITED".into()
                                } else {
                                    "RENDER_PROCESS_EXITED".into()
                                }),
                                http_status_code: 0,
                                is_cert_error: false,
                                is_crash: true,
                                is_post: false,
                                browser_process_exited: is_browser_exit,
                                timestamp_ms: now_ms(),
                            };
                            if let Some(wv) = handle.get_webview(&aff_id) {
                                let _ = wv.hide();
                            }
                            if let Some(state) = handle.try_state::<AppState>() {
                                if let Ok(mut mgr) = state.tabs.lock() {
                                    mgr.set_tab_error(info.clone());
                                }
                            }
                            let _ = handle.emit_to("main", TAB_ERROR_EVENT, info);
                        }
                    });
                    Ok(())
                }));
                let _ = core_wv.add_ProcessFailed(&pf_handler, &mut pf_token);

                // 0c. Real WebView2 DownloadStarting + DownloadOperation lifecycle hooks
                {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4;
                    use webview2_com::DownloadStartingEventHandler;

                    if let Ok(wv4) = core_wv.cast::<ICoreWebView2_4>() {
                        let dl_app = src_app.clone();
                        let dl_tid = src_tid.clone();
                        let dl_ts = last_download_started_ms.clone();
                        let dl_perm_pending = download_perm_pending.clone();
                        let mut dl_token = 0i64;
                        let dl_handler = DownloadStartingEventHandler::create(Box::new(
                            move |_sender, args| {
                                let Some(args) = args else {
                                    return Ok(());
                                };
                                dl_ts.store(now_ms(), Ordering::Relaxed);
                                dl_perm_pending.store(false, Ordering::Relaxed);
                                // Hide WebView2's built-in download popup; Par handles downloads in its own UI.
                                let _ = args.SetHandled(true);

                                // If a download link briefly triggered a tab error, clear it and keep the page visible.
                                if let Some(st) = dl_app.try_state::<AppState>() {
                                    let cleared = st
                                        .tabs
                                        .lock()
                                        .ok()
                                        .map(|mut m| {
                                            let had = m.clear_tab_error(&dl_tid);
                                            let active_ok = m.tab_by_id(&dl_tid).map(|t| t.active).unwrap_or(false)
                                                && !m.overlay_open;
                                            (had, active_ok)
                                        })
                                        .unwrap_or((false, false));
                                    if cleared.0 {
                                        let _ = dl_app.emit_to("main", TAB_ERROR_CLEARED_EVENT, &dl_tid);
                                        if cleared.1 {
                                            if let Some(wv) = dl_app.get_webview(&dl_tid) {
                                                let _ = wv.show();
                                            }
                                        }
                                    }
                                }

                                let Ok(op) = args.DownloadOperation() else {
                                    return Ok(());
                                };

                                let uri = {
                                    let mut raw = PWSTR::null();
                                    if op.Uri(&mut raw).is_ok() && !raw.is_null() {
                                        let s = raw.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            raw.0 as *const std::ffi::c_void,
                                        ));
                                        s
                                    } else {
                                        String::new()
                                    }
                                };

                                let suggested_path = {
                                    let mut raw = PWSTR::null();
                                    if args.ResultFilePath(&mut raw).is_ok() && !raw.is_null() {
                                        let s = raw.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            raw.0 as *const std::ffi::c_void,
                                        ));
                                        s
                                    } else {
                                        String::new()
                                    }
                                };

                                let total_raw = {
                                    let mut t = 0i64;
                                    if op.TotalBytesToReceive(&mut t).is_ok() && t > 0 {
                                        Some(t as u64)
                                    } else {
                                        None
                                    }
                                };

                                let workspace_id = dl_app
                                    .try_state::<AppState>()
                                    .and_then(|st| {
                                        st.tabs.lock().ok().map(|m| {
                                            m.tab_by_id(&dl_tid)
                                                .map(|t| t.workspace_id)
                                                .unwrap_or_else(|| m.active_workspace_id())
                                        })
                                    })
                                    .unwrap_or_else(|| DEFAULT_WORKSPACE_ID.to_string());

                                let (configured_dir, conflict_mode, ask_each_time) = dl_app
                                    .try_state::<AppState>()
                                    .and_then(|st| {
                                        st.settings.lock().ok().map(|s| {
                                            (
                                                s.current.downloads.folder.clone(),
                                                s.current.downloads.name_conflict.clone(),
                                                s.current.downloads.ask_each_time,
                                            )
                                        })
                                    })
                                    .unwrap_or_else(|| (String::new(), "keepBoth".into(), false));

                                let target_dir = crate::downloads::default_downloads_dir(&configured_dir);
                                let _ = std::fs::create_dir_all(&target_dir);
                                let raw_name = std::path::Path::new(&suggested_path)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or("download")
                                    .to_string();

                                if ask_each_time {
                                    // Non-blocking Save As via WebView2 deferral so Par stays responsive while dialog is open.
                                    let Ok(deferral) = args.GetDeferral() else {
                                        let _ = args.SetCancel(true);
                                        return Ok(());
                                    };
                                    let pending_id = rand_seq();
                                    PENDING_DOWNLOAD_DEFERRALS.with(|map| {
                                        map.borrow_mut().insert(
                                            pending_id,
                                            PendingDownloadDeferral {
                                                args: args.clone(),
                                                deferral,
                                                op,
                                            },
                                        );
                                    });
                                    use tauri_plugin_dialog::DialogExt;
                                    let mut builder = dl_app
                                        .dialog()
                                        .file()
                                        .set_directory(&target_dir)
                                        .set_file_name(crate::downloads::sanitize_file_name(&raw_name));
                                    if let Some(main_win) = dl_app.get_window("main") {
                                        builder = builder.set_parent(&main_win);
                                    }
                                    let cb_app = dl_app.clone();
                                    builder.save_file(move |picked| {
                                        let chosen = picked.and_then(|fp| fp.into_path().ok());
                                        let app_mt = cb_app.clone();
                                        let _ = cb_app.run_on_main_thread(move || {
                                            let entry = PENDING_DOWNLOAD_DEFERRALS
                                                .with(|map| map.borrow_mut().remove(&pending_id));
                                            let Some(entry) = entry else {
                                                return;
                                            };
                                            match chosen {
                                                Some(dest_path) => {
                                                    let dest_str = dest_path.to_string_lossy().into_owned();
                                                    let dest_h = HSTRING::from(dest_str.as_str());
                                                    let _ = entry.args.SetResultFilePath(&dest_h);
                                                    register_and_track_download(
                                                        app_mt,
                                                        entry.op,
                                                        dest_path,
                                                        uri,
                                                        total_raw,
                                                        workspace_id,
                                                        None,
                                                        None,
                                                    );
                                                }
                                                None => {
                                                    let _ = entry.args.SetCancel(true);
                                                }
                                            }
                                            let _ = entry.deferral.Complete();
                                        });
                                    });
                                    return Ok(());
                                }

                                let dest_path = if conflict_mode == "overwrite" {
                                    target_dir.join(crate::downloads::sanitize_file_name(&raw_name))
                                } else {
                                    crate::downloads::unique_download_path(&target_dir, &raw_name)
                                };
                                let dest_str = dest_path.to_string_lossy().into_owned();
                                let dest_h = HSTRING::from(dest_str.as_str());
                                let _ = args.SetResultFilePath(&dest_h);
                                register_and_track_download(
                                    dl_app.clone(),
                                    op,
                                    dest_path,
                                    uri,
                                    total_raw,
                                    workspace_id,
                                    None,
                                    None,
                                );

                                Ok(())
                            },
                        ));
                        let _ = wv4.add_DownloadStarting(&dl_handler, &mut dl_token);
                    }
                }
            }

            // 0d. Forward page console messages & uncaught exceptions (CDP Runtime events) to Quick Console
            {
                use webview2_com::DevToolsProtocolEventReceivedEventHandler;
                use windows_core::HSTRING;

                for (ev_name, kind_label) in [
                    ("Runtime.consoleAPICalled", "console"),
                    ("Runtime.exceptionThrown", "exception"),
                ] {
                    let ev_h = HSTRING::from(ev_name);
                    if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_h) {
                        let cdp_app = src_app.clone();
                        let cdp_tid = src_tid.clone();
                        let mut cdp_token = 0i64;
                        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                            move |_sender, args| {
                                let Some(args) = args else {
                                    return Ok(());
                                };
                                let mut raw = PWSTR::null();
                                if args.ParameterObjectAsJson(&mut raw).is_ok() && !raw.is_null() {
                                    let json = raw.to_string().unwrap_or_default();
                                    windows::Win32::System::Com::CoTaskMemFree(Some(
                                        raw.0 as *const std::ffi::c_void,
                                    ));
                                    let _ = cdp_app.emit_to(
                                        "main",
                                        "par://cdp-console",
                                        serde_json::json!({
                                            "tabId": cdp_tid,
                                            "event": kind_label,
                                            "payload": json,
                                        }),
                                    );
                                }
                                Ok(())
                            },
                        ));
                        let _ = receiver.add_DevToolsProtocolEventReceived(&handler, &mut cdp_token);
                    }
                }
            }

            // 2. SPA history.pushState / replaceState URL changes
            let mut src_token = 0i64;
            let src_handler = SourceChangedEventHandler::create(Box::new(move |sender, _args| {
                if let Some(webview) = sender {
                    let mut raw_uri = PWSTR::null();
                    if webview.Source(&mut raw_uri).is_ok() && !raw_uri.is_null() {
                        if let Ok(url_str) = raw_uri.to_string() {
                            if url_str == "about:blank" {
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw_uri.0 as *const std::ffi::c_void,
                                ));
                                return Ok(());
                            }
                            let handle = src_app.clone();
                            let tid = src_tid.clone();
                            tauri::async_runtime::spawn(async move {
                                if let Some(state) = handle.try_state::<AppState>() {
                                    let updated = state
                                        .tabs
                                        .lock()
                                        .ok()
                                        .and_then(|mut mgr| mgr.update_tab_url(&tid, url_str));
                                    if let Some(tabs) = updated {
                                        let _ = handle.emit(TABS_UPDATED_EVENT, tabs);
                                    }
                                }
                            });
                        }
                        windows::Win32::System::Com::CoTaskMemFree(Some(
                            raw_uri.0 as *const std::ffi::c_void,
                        ));
                    }
                }
                Ok(())
            }));
            let _ = core_wv.add_SourceChanged(&src_handler, &mut src_token);

            // 3. Site permissions (camera, microphone, location, notifications, clipboard, multiple downloads)
            let perm_dl_pending = download_perm_pending.clone();
            let perm_dl_ts = download_perm_ts.clone();
            let mut perm_token = 0i64;
            let perm_handler =
                PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
                    if let Some(args) = args {
                        let mut pkind = Default::default();
                        if args.PermissionKind(&mut pkind).is_ok() {
                            if pkind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS {
                                // Keep WebView2's native Allow/Block prompt visible over the page and
                                // prevent NavigationCompleted(CONNECTION_ABORTED) from hiding it.
                                perm_dl_pending.store(true, std::sync::atomic::Ordering::Relaxed);
                                perm_dl_ts.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
                                if let Some(st) = perm_app.try_state::<AppState>() {
                                    let cleared = st
                                        .tabs
                                        .lock()
                                        .ok()
                                        .map(|mut m| {
                                            let had = m.clear_tab_error(&perm_tid);
                                            let active_ok = m.tab_by_id(&perm_tid).map(|t| t.active).unwrap_or(false)
                                                && !m.overlay_open;
                                            (had, active_ok)
                                        })
                                        .unwrap_or((false, false));
                                    if cleared.0 {
                                        let _ = perm_app.emit_to("main", TAB_ERROR_CLEARED_EVENT, &perm_tid);
                                        if cleared.1 {
                                            if let Some(wv) = perm_app.get_webview(&perm_tid) {
                                                let _ = wv.show();
                                            }
                                        }
                                    }
                                }
                                return Ok(());
                            }
                            let key = if pkind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                                Some("camera")
                            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                                Some("microphone")
                            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
                                Some("location")
                            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
                                Some("notifications")
                            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
                                Some("clipboard")
                            } else {
                                None
                            };
                            if let Some(k) = key {
                                let policy = perm_app
                                    .try_state::<AppState>()
                                    .and_then(|st| {
                                        st.settings
                                            .lock()
                                            .ok()
                                            .and_then(|s| s.current.privacy.permissions.get(k).cloned())
                                    })
                                    .unwrap_or_else(|| "ask".into());
                                if policy == "block" {
                                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                                }
                            }
                        }
                    }
                    Ok(())
                }));
            let _ = core_wv.add_PermissionRequested(&perm_handler, &mut perm_token);

            // 4. Custom themed web-page context menu via Par's popover window
            if let Ok(wv11) = core_wv.cast::<ICoreWebView2_11>() {
                let mut ctx_token = 0i64;
                let ctx_handler =
                    ContextMenuRequestedEventHandler::create(Box::new(move |sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let _ = args.SetHandled(true);

                        let mut can_go_back = false;
                        let mut can_go_forward = false;
                        if let Some(wv_sender) = sender {
                            let mut b_back = windows_core::BOOL(0);
                            if wv_sender.CanGoBack(&mut b_back).is_ok() {
                                can_go_back = b_back.as_bool();
                            }
                            let mut b_fwd = windows_core::BOOL(0);
                            if wv_sender.CanGoForward(&mut b_fwd).is_ok() {
                                can_go_forward = b_fwd.as_bool();
                            }
                        }

                        let mut loc = windows::Win32::Foundation::POINT::default();
                        let _ = args.Location(&mut loc);

                        let mut kind = "page".to_string();
                        let mut has_link = false;
                        let mut link_uri = String::new();
                        let mut link_text = String::new();
                        let mut has_source = false;
                        let mut source_uri = String::new();
                        let mut has_selection = false;
                        let mut selection_text = String::new();
                        let mut is_editable = false;
                        let mut page_uri = String::new();

                        let take_pwstr = |pw: PWSTR| -> String {
                            if pw.is_null() {
                                return String::new();
                            }
                            let s = pw.to_string().unwrap_or_default();
                            windows::Win32::System::Com::CoTaskMemFree(Some(
                                pw.0 as *const std::ffi::c_void,
                            ));
                            s
                        };

                        if let Ok(target) = args.ContextMenuTarget() {
                            let mut tkind = Default::default();
                            if target.Kind(&mut tkind).is_ok() {
                                kind = if tkind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE {
                                    "image".into()
                                } else if tkind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT {
                                    "selection".into()
                                } else if tkind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO {
                                    "audio".into()
                                } else if tkind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO {
                                    "video".into()
                                } else {
                                    "page".into()
                                };
                            }
                            let mut b = windows_core::BOOL(0);
                            if target.HasLinkUri(&mut b).is_ok() && b.as_bool() {
                                has_link = true;
                                let mut raw = PWSTR::null();
                                if target.LinkUri(&mut raw).is_ok() {
                                    link_uri = take_pwstr(raw);
                                }
                                let mut raw_t = PWSTR::null();
                                if target.LinkText(&mut raw_t).is_ok() {
                                    link_text = take_pwstr(raw_t);
                                }
                            }
                            let mut b_src = windows_core::BOOL(0);
                            if target.HasSourceUri(&mut b_src).is_ok() && b_src.as_bool() {
                                has_source = true;
                                let mut raw = PWSTR::null();
                                if target.SourceUri(&mut raw).is_ok() {
                                    source_uri = take_pwstr(raw);
                                }
                            }
                            let mut b_sel = windows_core::BOOL(0);
                            if target.HasSelection(&mut b_sel).is_ok() && b_sel.as_bool() {
                                has_selection = true;
                                let mut raw = PWSTR::null();
                                if target.SelectionText(&mut raw).is_ok() {
                                    selection_text = take_pwstr(raw);
                                }
                            }
                            let mut b_edit = windows_core::BOOL(0);
                            if target.IsEditable(&mut b_edit).is_ok() {
                                is_editable = b_edit.as_bool();
                            }
                            let mut raw_page = PWSTR::null();
                            if target.PageUri(&mut raw_page).is_ok() {
                                page_uri = take_pwstr(raw_page);
                            }
                        }

                        let (vp, scale) = {
                            let vp = ctx_app
                                .try_state::<AppState>()
                                .and_then(|st| st.tabs.lock().ok().map(|m| m.viewport()))
                                .unwrap_or_default();
                            let sc = ctx_app
                                .get_window("main")
                                .and_then(|w| w.scale_factor().ok())
                                .unwrap_or(1.0);
                            (vp, sc)
                        };

                        let payload = crate::popover::WebContextMenuPayload {
                            tab_id: ctx_tid.clone(),
                            x: vp.x + (loc.x as f64 / scale),
                            y: vp.y + (loc.y as f64 / scale),
                            kind,
                            has_link,
                            link_uri,
                            link_text,
                            has_source,
                            source_uri,
                            has_selection,
                            selection_text,
                            is_editable,
                            page_uri,
                            can_go_back,
                            can_go_forward,
                        };
                        let _ = ctx_app.emit_to(
                            "main",
                            crate::popover::WEB_CONTEXT_MENU_EVENT,
                            payload,
                        );
                        Ok(())
                    }));
                let _ = wv11.add_ContextMenuRequested(&ctx_handler, &mut ctx_token);
            }

            // 4b. Close page context menus when the page scrolls
            {
                let scroll_script = windows_core::HSTRING::from(
                    "(() => { if (window.__parScrollHook) return; window.__parScrollHook = true; let last = 0; const notify = () => { const now = Date.now(); if (now - last < 80) return; last = now; try { window.chrome?.webview?.postMessage('__par_scroll'); } catch {} }; window.addEventListener('wheel', notify, { passive: true, capture: true }); window.addEventListener('scroll', notify, { passive: true, capture: true }); })();",
                );
                let _ = core_wv.AddScriptToExecuteOnDocumentCreated(&scroll_script, None);
                let scroll_app = app.clone();
                let mut msg_token = 0i64;
                let msg_handler = webview2_com::WebMessageReceivedEventHandler::create(Box::new(
                    move |_wv, args| {
                        if let Some(a) = args {
                            let mut raw = PWSTR::null();
                            if a.TryGetWebMessageAsString(&mut raw).is_ok() && !raw.is_null() {
                                let text = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                if text == "__par_scroll" {
                                    crate::popover::hide_page_popover(&scroll_app);
                                }
                            }
                        }
                        Ok(())
                    },
                ));
                let _ = core_wv.add_WebMessageReceived(&msg_handler, &mut msg_token);
            }

            // 5. Real website favicon capture via WebView2 FaviconChanged + GetFavicon (no third-party icon service)
            if let Ok(wv15) = core_wv.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_15>() {
                let mut fav_token = 0i64;
                let fav_handler = webview2_com::FaviconChangedEventHandler::create(Box::new(
                    move |sender, _args| {
                        let Some(sender_wv) = sender else {
                            return Ok(());
                        };
                        let Ok(sender_15) = sender_wv
                            .cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_15>()
                        else {
                            return Ok(());
                        };
                        let mut raw_uri = PWSTR::null();
                        let page_url = if sender_wv.Source(&mut raw_uri).is_ok() && !raw_uri.is_null() {
                            let s = raw_uri.to_string().unwrap_or_default();
                            windows::Win32::System::Com::CoTaskMemFree(Some(
                                raw_uri.0 as *const std::ffi::c_void,
                            ));
                            s
                        } else {
                            String::new()
                        };
                        let Some(icon_key) = workspaces::favicon_key_for_url(&page_url) else {
                            return Ok(());
                        };
                        let app_handle = fav_app.clone();
                        let tid = fav_tid.clone();
                        let get_handler = webview2_com::GetFaviconCompletedHandler::create(Box::new(
                            move |hr, stream_opt| {
                                if hr.is_err() {
                                    return Ok(());
                                }
                                let Some(stream) = stream_opt else {
                                    return Ok(());
                                };
                                let mut png_bytes = Vec::with_capacity(4096);
                                let mut chunk = [0u8; 4096];
                                loop {
                                    let mut read_n = 0u32;
                                    let r = stream.Read(
                                        chunk.as_mut_ptr() as *mut std::ffi::c_void,
                                        chunk.len() as u32,
                                        Some(&mut read_n),
                                    );
                                    if r.is_err() || read_n == 0 {
                                        break;
                                    }
                                    png_bytes.extend_from_slice(&chunk[..read_n as usize]);
                                    if png_bytes.len() > 65_536 {
                                        return Ok(());
                                    }
                                }
                                if png_bytes.is_empty() {
                                    return Ok(());
                                }
                                let app2 = app_handle.clone();
                                let tid2 = tid.clone();
                                let key2 = icon_key.clone();
                                tauri::async_runtime::spawn(async move {
                                    let Some(state) = app2.try_state::<AppState>() else {
                                        return;
                                    };
                                    let data_dir = state
                                        .settings
                                        .lock()
                                        .ok()
                                        .map(|s| s.data_dir.clone())
                                        .unwrap_or_else(crate::settings::par_data_dir);
                                    let ws_id = state
                                        .tabs
                                        .lock()
                                        .ok()
                                        .and_then(|m| m.tab_by_id(&tid2).map(|t| t.workspace_id))
                                        .unwrap_or_else(|| DEFAULT_WORKSPACE_ID.to_string());
                                    let profile_key = state
                                        .workspaces
                                        .lock()
                                        .ok()
                                        .map(|w| w.profile_key_for_workspace(&ws_id))
                                        .unwrap_or_else(|| "default".into());
                                    if let Ok(data_url) = workspaces::save_favicon_png(
                                        &data_dir,
                                        &profile_key,
                                        &key2,
                                        &png_bytes,
                                    ) {
                                        let updated = state
                                            .tabs
                                            .lock()
                                            .ok()
                                            .and_then(|mut m| m.update_tab_icon_key(&tid2, key2.clone()));
                                        let _ = app2.emit_to(
                                            "main",
                                            FAVICON_UPDATED_EVENT,
                                            FaviconUpdatedPayload {
                                                profile_key,
                                                icon_key: key2,
                                                data_url,
                                                tab_id: tid2,
                                            },
                                        );
                                        if let Some(tabs) = updated {
                                            let _ = app2.emit(TABS_UPDATED_EVENT, tabs);
                                        }
                                    }
                                });
                                Ok(())
                            },
                        ));
                        let _ = sender_15.GetFavicon(
                            webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                            &get_handler,
                        );
                        Ok(())
                    },
                ));
                let _ = wv15.add_FaviconChanged(&fav_handler, &mut fav_token);
            }

            // 6. Live audio indicator for pinned tiles and workspace dots
            if let Ok(wv8) = core_wv.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8>() {
                let mut audio_token = 0i64;
                let audio_handler = webview2_com::IsDocumentPlayingAudioChangedEventHandler::create(
                    Box::new(move |sender, _args| {
                        let playing = sender
                            .and_then(|s| s.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8>().ok())
                            .map(|s8| {
                                let mut b = windows_core::BOOL(0);
                                s8.IsDocumentPlayingAudio(&mut b).is_ok() && b.as_bool()
                            })
                            .unwrap_or(false);
                        let handle = audio_app.clone();
                        let tid = audio_tid.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Some(state) = handle.try_state::<AppState>() {
                                let updated = state
                                    .tabs
                                    .lock()
                                    .ok()
                                    .and_then(|mut m| m.update_tab_audio(&tid, playing));
                                if let Some(tabs) = updated {
                                    let _ = handle.emit(TABS_UPDATED_EVENT, tabs);
                                }
                            }
                        });
                        Ok(())
                    }),
                );
                let _ = wv8.add_IsDocumentPlayingAudioChanged(&audio_handler, &mut audio_token);
            }

            // Install the isolated-world password-field tracker BEFORE navigating to the initial URL,
            // waiting for the CDP response and recording success/failure so safety never fails open.
            {
                use windows_core::HSTRING;
                let doc_script = crate::ai::page_act::ISOLATED_DOC_CREATED_SCRIPT;
                let params = serde_json::json!({
                    "source": doc_script,
                    "worldName": "par-act-isolated",
                    "includeCommandLineAPI": false,
                    "runImmediately": true
                })
                .to_string();
                let add_m = HSTRING::from("Page.addScriptToEvaluateOnNewDocument");
                let add_p = HSTRING::from(params);
                let nav_wv = core_wv.clone();
                let nav_target = initial_url.clone();
                let tracker_tid = tracker_tid_outer.clone();
                set_tab_pwd_tracker_installed(&tracker_tid, false);
                let on_added = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(
                    Box::new(move |hr, result_json| {
                        let parsed_ok = hr.is_ok()
                            && serde_json::from_str::<serde_json::Value>(&result_json)
                                .ok()
                                .and_then(|v| v.get("identifier").and_then(|s| s.as_str()).map(|s| !s.is_empty()))
                                .unwrap_or(false);
                        if parsed_ok {
                            set_tab_pwd_tracker_installed(&tracker_tid, true);
                        } else {
                            eprintln!(
                                "[par][safety] Page.addScriptToEvaluateOnNewDocument failed for tab {tracker_tid}: hr={hr:?} res={result_json}"
                            );
                            set_tab_pwd_tracker_installed(&tracker_tid, false);
                        }
                        if let Some(ref target_url) = nav_target {
                            if !target_url.is_empty() && target_url != "about:blank" {
                                let h = HSTRING::from(target_url.as_str());
                                let _ = nav_wv.Navigate(&h);
                            }
                        }
                        Ok(())
                    }),
                );
                if let Err(e) = core_wv.CallDevToolsProtocolMethod(&add_m, &add_p, &on_added) {
                    eprintln!(
                        "[par][safety] Page.addScriptToEvaluateOnNewDocument call error for tab {tracker_tid_outer}: {e}"
                    );
                    set_tab_pwd_tracker_installed(&tracker_tid_outer, false);
                    if let Some(ref target_url) = initial_url {
                        if !target_url.is_empty() && target_url != "about:blank" {
                            let h = HSTRING::from(target_url.as_str());
                            let _ = core_wv.Navigate(&h);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(target_os = "windows")]
struct PendingDownloadDeferral {
    args: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadStartingEventArgs,
    deferral: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral,
    op: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation,
}

#[cfg(target_os = "windows")]
thread_local! {
    static ACTIVE_DOWNLOADS: std::cell::RefCell<
        std::collections::HashMap<
            String,
            webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation,
        >,
    > = std::cell::RefCell::new(std::collections::HashMap::new());

    static PENDING_DOWNLOAD_DEFERRALS: std::cell::RefCell<
        std::collections::HashMap<u64, PendingDownloadDeferral>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
unsafe fn register_and_track_download(
    dl_app: AppHandle,
    op: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation,
    dest_path: std::path::PathBuf,
    uri: String,
    total_raw: Option<u64>,
    workspace_id: String,
    existing_id: Option<String>,
    close_helper_label: Option<String>,
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
    };
    use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler};

    let dest_str = dest_path.to_string_lossy().into_owned();
    let file_name = dest_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download")
        .to_string();
    let site = url::Url::parse(&uri)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
        .unwrap_or_default();
    let dl_id = existing_id.unwrap_or_else(|| format!("dl-{}-{}", now_ms(), rand_seq()));

    let item = crate::downloads::DownloadItem {
        id: dl_id.clone(),
        file_name: file_name.clone(),
        file_path: dest_str.clone(),
        url: uri,
        site,
        state: "active".into(),
        received_bytes: 0,
        total_bytes: total_raw,
        started_ms: now_ms(),
        finished_ms: None,
        error: None,
        is_dangerous_ext: crate::downloads::is_dangerous_extension(&file_name),
        file_exists: true,
        workspace_id: Some(workspace_id),
    };

    if let Some(st) = dl_app.try_state::<AppState>() {
        if let Ok(mut store) = st.downloads.lock() {
            store.upsert(item, true);
            let _ = dl_app.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
        }
    }

    ACTIVE_DOWNLOADS.with(|map| {
        map.borrow_mut().insert(dl_id.clone(), op.clone());
    });

    // BytesReceivedChanged (throttled to avoid IPC spam)
    let last_emit = std::sync::Arc::new(AtomicU64::new(0));
    let bytes_app = dl_app.clone();
    let bytes_id = dl_id.clone();
    let mut bytes_token = 0i64;
    let bytes_handler = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _args| {
        let Some(op) = sender else {
            return Ok(());
        };
        let now = now_ms();
        let prev = last_emit.load(Ordering::Relaxed);
        if now.saturating_sub(prev) < 120 {
            return Ok(());
        }
        last_emit.store(now, Ordering::Relaxed);
        let mut rec = 0i64;
        let mut tot = 0i64;
        let received = if op.BytesReceived(&mut rec).is_ok() && rec >= 0 {
            rec as u64
        } else {
            0
        };
        let total = if op.TotalBytesToReceive(&mut tot).is_ok() && tot > 0 {
            Some(tot as u64)
        } else {
            None
        };
        if let Some(st) = bytes_app.try_state::<AppState>() {
            if let Ok(mut store) = st.downloads.lock() {
                if store.update_progress(&bytes_id, received, total) {
                    let _ = bytes_app.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
                }
            }
        }
        Ok(())
    }));
    let _ = op.add_BytesReceivedChanged(&bytes_handler, &mut bytes_token);

    // StateChanged (active / paused / completed / cancelled / failed)
    let st_app = dl_app.clone();
    let st_id = dl_id.clone();
    let st_file_name = file_name.clone();
    let st_file_path = dest_str.clone();
    let st_helper = close_helper_label;
    let mut st_token = 0i64;
    let st_handler = StateChangedEventHandler::create(Box::new(move |sender, _args| {
        let Some(op) = sender else {
            return Ok(());
        };
        let mut state = Default::default();
        if op.State(&mut state).is_err() {
            return Ok(());
        }
        let mut rec = 0i64;
        let mut tot = 0i64;
        let received = if op.BytesReceived(&mut rec).is_ok() && rec >= 0 {
            Some(rec as u64)
        } else {
            None
        };
        let total = if op.TotalBytesToReceive(&mut tot).is_ok() && tot > 0 {
            Some(tot as u64)
        } else {
            None
        };

        let (new_state, err_msg, finished, remove_op, close_helper) =
            if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                ("completed", None, Some(now_ms()), true, true)
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                let mut reason = Default::default();
                let _ = op.InterruptReason(&mut reason);
                if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                    ("paused", None, None, false, false)
                } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                    ("cancelled", None, Some(now_ms()), true, true)
                } else {
                    let mut can_resume = windows_core::BOOL(0);
                    let _ = op.CanResume(&mut can_resume);
                    let keep_for_resume = can_resume.as_bool();
                    let plain = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
                    {
                        "Failed: no connection"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT {
                        "Failed: timed out"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN {
                        "Failed: site unreachable"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED {
                        "Failed: folder not writable"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE {
                        "Failed: disk full"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
                    {
                        "Blocked by security"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN
                    {
                        "Failed: permission denied"
                    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
                        || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
                    {
                        "Failed: server error"
                    } else {
                        "Failed: download interrupted"
                    };
                    (
                        "failed",
                        Some(plain.to_string()),
                        Some(now_ms()),
                        !keep_for_resume,
                        !keep_for_resume,
                    )
                }
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                ("active", None, None, false, false)
            } else {
                ("active", None, None, false, false)
            };

        if remove_op {
            ACTIVE_DOWNLOADS.with(|map| {
                map.borrow_mut().remove(&st_id);
            });
        }
        if close_helper {
            if let Some(ref lbl) = st_helper {
                if let Some(wv) = st_app.get_webview(lbl) {
                    let _ = wv.close();
                }
            }
        }

        if let Some(st) = st_app.try_state::<AppState>() {
            if let Ok(mut store) = st.downloads.lock() {
                if store.update_state(&st_id, new_state, received, total, err_msg, finished) {
                    let _ = st_app.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
                }
            }
            if new_state == "completed" {
                let (notify_done, show_folder_done) = st
                    .settings
                    .lock()
                    .ok()
                    .map(|s| {
                        (
                            s.current.downloads.notify_done,
                            s.current.downloads.show_folder_done,
                        )
                    })
                    .unwrap_or((true, false));
                if notify_done {
                    let _ = st_app.emit_to(
                        "main",
                        crate::downloads::DOWNLOAD_DONE_EVENT,
                        serde_json::json!({
                            "id": st_id,
                            "fileName": st_file_name,
                        }),
                    );
                }
                if show_folder_done {
                    use tauri_plugin_opener::OpenerExt;
                    let _ = st_app.opener().reveal_item_in_dir(&st_file_path);
                }
            }
        }
        Ok(())
    }));
    let _ = op.add_StateChanged(&st_handler, &mut st_token);
}

#[cfg(target_os = "windows")]
pub fn retry_download_in_webview(
    app: &AppHandle,
    id: String,
    url: String,
    workspace_id: String,
) -> Result<(), String> {
    let parsed = Url::parse(&url).map_err(|_| "Invalid download URL.".to_string())?;
    let profile_bytes = app
        .try_state::<AppState>()
        .ok_or_else(|| "App state unavailable".to_string())?
        .workspaces
        .lock()
        .map_err(|_| "Workspace state lock poisoned".to_string())?
        .resolve_profile_id_strict(&workspace_id)?;

    let app_mt = app.clone();
    app.run_on_main_thread(move || {
        // 1. If the interrupted operation is still live in ACTIVE_DOWNLOADS and resumable, call Resume().
        let resumed = ACTIVE_DOWNLOADS.with(|map| {
            if let Some(op) = map.borrow().get(&id) {
                unsafe {
                    let mut can_resume = windows_core::BOOL(0);
                    if op.CanResume(&mut can_resume).is_ok() && can_resume.as_bool() {
                        if op.Resume().is_ok() {
                            return true;
                        }
                    }
                }
            }
            false
        });
        if resumed {
            if let Some(st) = app_mt.try_state::<AppState>() {
                if let Ok(mut store) = st.downloads.lock() {
                    if store.update_state(&id, "active", None, None, None, None) {
                        let _ = app_mt.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
                    }
                }
            }
            return;
        }

        // 2. Otherwise start the URL again in a hidden WebView2 child using the same workspace profile.
        let Some(main_window) = app_mt.get_window("main") else {
            return;
        };
        let helper_label = format!("dl-retry-{}-{}", now_ms(), rand_seq());
        let blank_url = Url::parse("about:blank").unwrap();
        let mut builder = tauri::webview::WebviewBuilder::new(
            helper_label.clone(),
            WebviewUrl::External(blank_url),
        )
        .auto_resize();
        if let Some(bytes) = profile_bytes {
            builder = builder.profile_identifier(bytes);
        }
        let Ok(wv) = main_window.add_child(
            builder,
            LogicalPosition::new(-10000.0, -10000.0),
            LogicalSize::new(1.0, 1.0),
        ) else {
            if let Some(st) = app_mt.try_state::<AppState>() {
                if let Ok(mut store) = st.downloads.lock() {
                    store.update_state(
                        &id,
                        "failed",
                        None,
                        None,
                        Some("Failed: could not start retry".into()),
                        Some(now_ms()),
                    );
                    let _ = app_mt.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
                }
            }
            return;
        };
        let _ = wv.hide();

        if let Some(st) = app_mt.try_state::<AppState>() {
            if let Ok(mut store) = st.downloads.lock() {
                store.update_state(&id, "active", Some(0), None, None, None);
                let _ = app_mt.emit(crate::downloads::DOWNLOADS_UPDATED_EVENT, &store.items);
            }
        }

        let dl_started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let dl_started_nav = dl_started.clone();
        let hook_app = app_mt.clone();
        let nav_app = app_mt.clone();
        let retry_id = id.clone();
        let nav_retry_id = id.clone();
        let helper_lbl_dl = helper_label.clone();
        let helper_lbl_nav = helper_label.clone();
        let target_url = parsed.to_string();

        let _ = wv.with_webview(move |platform_wv| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4;
            use webview2_com::{DownloadStartingEventHandler, NavigationCompletedEventHandler};
            use windows_core::{Interface, HSTRING, PWSTR};

            let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
                return;
            };
            if let Ok(wv4) = core_wv.cast::<ICoreWebView2_4>() {
                let mut dl_token = 0i64;
                let dl_handler = DownloadStartingEventHandler::create(Box::new(
                    move |_sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        dl_started.store(true, std::sync::atomic::Ordering::Relaxed);
                        let _ = args.SetHandled(true);
                        let Ok(op) = args.DownloadOperation() else {
                            return Ok(());
                        };
                        let uri = {
                            let mut raw = PWSTR::null();
                            if op.Uri(&mut raw).is_ok() && !raw.is_null() {
                                let s = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                String::new()
                            }
                        };
                        let suggested_path = {
                            let mut raw = PWSTR::null();
                            if args.ResultFilePath(&mut raw).is_ok() && !raw.is_null() {
                                let s = raw.to_string().unwrap_or_default();
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                String::new()
                            }
                        };
                        let total_raw = {
                            let mut t = 0i64;
                            if op.TotalBytesToReceive(&mut t).is_ok() && t > 0 {
                                Some(t as u64)
                            } else {
                                None
                            }
                        };
                        let (configured_dir, conflict_mode) = hook_app
                            .try_state::<AppState>()
                            .and_then(|st| {
                                st.settings.lock().ok().map(|s| {
                                    (
                                        s.current.downloads.folder.clone(),
                                        s.current.downloads.name_conflict.clone(),
                                    )
                                })
                            })
                            .unwrap_or_else(|| (String::new(), "keepBoth".into()));
                        let target_dir = crate::downloads::default_downloads_dir(&configured_dir);
                        let _ = std::fs::create_dir_all(&target_dir);
                        let raw_name = std::path::Path::new(&suggested_path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("download");
                        let dest_path = if conflict_mode == "overwrite" {
                            target_dir.join(crate::downloads::sanitize_file_name(raw_name))
                        } else {
                            crate::downloads::unique_download_path(&target_dir, raw_name)
                        };
                        let dest_str = dest_path.to_string_lossy().into_owned();
                        let dest_h = HSTRING::from(dest_str.as_str());
                        let _ = args.SetResultFilePath(&dest_h);
                        register_and_track_download(
                            hook_app.clone(),
                            op,
                            dest_path,
                            uri,
                            total_raw,
                            workspace_id.clone(),
                            Some(retry_id.clone()),
                            Some(helper_lbl_dl.clone()),
                        );
                        Ok(())
                    },
                ));
                let _ = wv4.add_DownloadStarting(&dl_handler, &mut dl_token);
            }

            // If navigation finishes without starting a download (e.g. site now returns an HTML error page
            // or server is unreachable), mark the retry failed and close the helper webview.
            let nav_triggered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let nav_triggered_cb = nav_triggered.clone();
            let mut nc_token = 0i64;
            let nc_handler = NavigationCompletedEventHandler::create(Box::new(
                move |_sender, _args| {
                    if !nav_triggered_cb.load(std::sync::atomic::Ordering::Relaxed) {
                        return Ok(());
                    }
                    let started_flag = dl_started_nav.clone();
                    let app_f = nav_app.clone();
                    let id_f = nav_retry_id.clone();
                    let lbl_f = helper_lbl_nav.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                        if started_flag.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        if let Some(st) = app_f.try_state::<AppState>() {
                            if let Ok(mut store) = st.downloads.lock() {
                                store.update_state(
                                    &id_f,
                                    "failed",
                                    None,
                                    None,
                                    Some("Failed: file not available".into()),
                                    Some(now_ms()),
                                );
                                let _ = app_f.emit(
                                    crate::downloads::DOWNLOADS_UPDATED_EVENT,
                                    &store.items,
                                );
                            }
                        }
                        if let Some(wv) = app_f.get_webview(&lbl_f) {
                            let _ = wv.close();
                        }
                    });
                    Ok(())
                },
            ));
            let _ = core_wv.add_NavigationCompleted(&nc_handler, &mut nc_token);

            nav_triggered.store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = core_wv.Navigate(&HSTRING::from(target_url.as_str()));
        });
    })
    .map_err(|e| format!("Failed to retry download: {e}"))
}

#[cfg(not(target_os = "windows"))]
pub fn retry_download_in_webview(
    _app: &AppHandle,
    _id: String,
    _url: String,
    _workspace_id: String,
) -> Result<(), String> {
    Err("Download retry is only supported on Windows.".into())
}

fn rand_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_os = "windows")]
pub fn attach_main_shortcut_handler(app: &AppHandle, wv: &tauri::Webview) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use webview2_com::{
        AcceleratorKeyPressedEventHandler, NavigationCompletedEventHandler,
        NavigationStartingEventHandler,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };

    let accel_app = app.clone();
    let nav_app = app.clone();
    let prewarm_app = app.clone();
    let prewarm_scheduled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let _ = wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();
        if let Ok(core_wv) = controller.CoreWebView2() {
            let mut nav_token = 0i64;
            let nav_handler = NavigationStartingEventHandler::create(Box::new(move |_wv, _args| {
                let handle = nav_app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::popover::hide_popover_internal(&handle, "main-reload");
                });
                Ok(())
            }));
            let _ = core_wv.add_NavigationStarting(&nav_handler, &mut nav_token);

            let mut done_token = 0i64;
            let done_handler = NavigationCompletedEventHandler::create(Box::new(move |_wv, _args| {
                if !prewarm_scheduled.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    let handle = prewarm_app.clone();
                    tauri::async_runtime::spawn(async move {
                        // Let the main window finish its first paint before pre-warming the hidden popover.
                        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                        crate::popover::prewarm_popover_webview(&handle);
                    });
                }
                Ok(())
            }));
            let _ = core_wv.add_NavigationCompleted(&done_handler, &mut done_token);
        }
        let mut token = 0i64;
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_ctrl, args| {
            if let Some(args) = args {
                let mut kind = Default::default();
                if args.KeyEventKind(&mut kind).is_ok()
                    && (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)
                {
                    let mut vk = 0u32;
                    if args.VirtualKey(&mut vk).is_ok() {
                        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                        let alt = GetKeyState(VK_MENU.0 as i32) < 0;
                        // Never allow browser-level reload keys (F5, Ctrl+F5, Shift+F5, Ctrl+R, Ctrl+Shift+R)
                        // to reload Par's own main window; always route them to the active web tab.
                        if !alt && vk == 0x74 {
                            let _ = args.SetHandled(true);
                            let act = if ctrl || shift { "reload-no-cache" } else { "reload" };
                            let _ = accel_app.emit(SHORTCUT_EVENT, act.to_string());
                            return Ok(());
                        }
                        if ctrl && !alt && vk == 0x52 {
                            let _ = args.SetHandled(true);
                            let act = if shift { "reload-no-cache" } else { "reload" };
                            let _ = accel_app.emit(SHORTCUT_EVENT, act.to_string());
                            return Ok(());
                        }
                        let shortcuts = accel_app
                            .try_state::<AppState>()
                            .and_then(|st| {
                                st.settings
                                    .lock()
                                    .ok()
                                    .map(|s| s.current.shortcuts.clone())
                            })
                            .unwrap_or_else(crate::settings::default_shortcuts);
                        if let Some(action) =
                            resolve_shortcut_action(vk, ctrl, shift, alt, &shortcuts)
                        {
                            // Intercept browser-level shortcuts that Chromium otherwise swallows in main webview
                            if matches!(
                                action.as_str(),
                                "open-quick-console"
                                    | "open-task-list"
                                    | "open-devtools"
                                    | "open-devtools-alt"
                                    | "inspect-element"
                                    | "toggle-device-mode"
                                    | "view-source"
                                    | "reload"
                                    | "reload-no-cache"
                            ) {
                                let _ = args.SetHandled(true);
                                let _ = accel_app.emit(SHORTCUT_EVENT, action);
                            }
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    });
}

#[cfg(target_os = "windows")]
pub fn control_download(app: &AppHandle, id: String, action: &'static str) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        ACTIVE_DOWNLOADS.with(|map| {
            let borrowed = map.borrow();
            if let Some(op) = borrowed.get(&id) {
                unsafe {
                    match action {
                        "pause" => {
                            let _ = op.Pause();
                        }
                        "resume" => {
                            let _ = op.Resume();
                        }
                        "cancel" => {
                            let _ = op.Cancel();
                        }
                        _ => {}
                    }
                }
            } else if action == "cancel" {
                if let Some(st) = app_clone.try_state::<AppState>() {
                    if let Ok(mut store) = st.downloads.lock() {
                        if store.update_state(&id, "cancelled", None, None, None, Some(now_ms())) {
                            let _ = app_clone.emit(
                                crate::downloads::DOWNLOADS_UPDATED_EVENT,
                                &store.items,
                            );
                        }
                    }
                }
            }
        });
    })
    .map_err(|e| format!("Failed to control download: {e}"))
}

#[cfg(not(target_os = "windows"))]
pub fn control_download(_app: &AppHandle, _id: String, _action: &'static str) -> Result<(), String> {
    Err("Downloads control is only supported on Windows.".into())
}

pub fn open_tab_devtools(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "No active web tab to inspect".to_string())?;
    wv.with_webview(|platform_wv| unsafe {
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let _ = core_wv.OpenDevToolsWindow();
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn open_tab_devtools(_app: &AppHandle, _tab_id: &str) -> Result<(), String> {
    Err("Developer tools are only supported on Windows WebView2".into())
}

#[cfg(target_os = "windows")]
pub fn reload_tab_no_cache(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::HSTRING;

    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "No active web tab to reload".to_string())?;
    wv.with_webview(|platform_wv| unsafe {
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let method = HSTRING::from("Page.reload");
            let params = HSTRING::from("{\"ignoreCache\":true}");
            let handler =
                CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_res, _json| Ok(())));
            let _ = core_wv.CallDevToolsProtocolMethod(&method, &params, &handler);
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn reload_tab_no_cache(_app: &AppHandle, _tab_id: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
pub async fn call_tab_cdp(
    app: &AppHandle,
    tab_id: &str,
    method: &str,
    params_json: &str,
) -> Result<String, String> {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::HSTRING;

    if tab_id == "main" || tab_id == "par-popover" {
        return Err("Developer protocol calls are only permitted on web tabs.".into());
    }
    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "No active web tab for developer tools".to_string())?;

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let method_h = HSTRING::from(method);
    let params_h = HSTRING::from(params_json);

    wv.with_webview(move |platform_wv| unsafe {
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |hr, result_json| {
                    if let Ok(mut guard) = tx_cell.lock() {
                        if let Some(sender) = guard.take() {
                            if hr.is_ok() {
                                let _ = sender.send(Ok(result_json));
                            } else {
                                let _ = sender.send(Err(format!("CDP error: {hr:?}")));
                            }
                        }
                    }
                    Ok(())
                },
            ));
            if let Err(e) = core_wv.CallDevToolsProtocolMethod(&method_h, &params_h, &handler) {
                let _ = e;
            }
        }
    })
    .map_err(|e| e.to_string())?;

    match tokio::time::timeout(std::time::Duration::from_secs(6), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("CDP callback dropped".into()),
        Err(_) => Err("CDP call timed out".into()),
    }
}

#[cfg(not(target_os = "windows"))]
pub async fn call_tab_cdp(
    _app: &AppHandle,
    _tab_id: &str,
    _method: &str,
    _params_json: &str,
) -> Result<String, String> {
    Err("Developer tools are only supported on Windows WebView2".into())
}

#[cfg(target_os = "windows")]
pub async fn call_tab_cdp_for_session(
    app: &AppHandle,
    tab_id: &str,
    session_id: &str,
    method: &str,
    params_json: &str,
) -> Result<String, String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::{HSTRING, Interface};

    if tab_id == "main" || tab_id == "par-popover" {
        return Err("Developer protocol calls are only permitted on web tabs.".into());
    }
    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "No active web tab for developer tools".to_string())?;

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let session_h = HSTRING::from(session_id);
    let method_h = HSTRING::from(method);
    let params_h = HSTRING::from(params_json);

    wv.with_webview(move |platform_wv| unsafe {
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            match core_wv.cast::<ICoreWebView2_11>() {
                Ok(wv11) => {
                    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                        move |hr, result_json| {
                            if let Ok(mut guard) = tx_cell.lock() {
                                if let Some(sender) = guard.take() {
                                    if hr.is_ok() {
                                        let _ = sender.send(Ok(result_json));
                                    } else {
                                        let _ = sender.send(Err(format!("CDP session error: {hr:?}")));
                                    }
                                }
                            }
                            Ok(())
                        },
                    ));
                    if let Err(e) = wv11.CallDevToolsProtocolMethodForSession(
                        &session_h,
                        &method_h,
                        &params_h,
                        &handler,
                    ) {
                        let _ = e;
                    }
                }
                Err(e) => {
                    if let Ok(mut guard) = tx_cell.lock() {
                        if let Some(sender) = guard.take() {
                            let _ = sender.send(Err(format!("ICoreWebView2_11 unavailable: {e}")));
                        }
                    }
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;

    match tokio::time::timeout(std::time::Duration::from_secs(6), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("CDP session callback dropped".into()),
        Err(_) => Err("CDP session call timed out".into()),
    }
}

#[cfg(not(target_os = "windows"))]
pub async fn call_tab_cdp_for_session(
    _app: &AppHandle,
    _tab_id: &str,
    _session_id: &str,
    _method: &str,
    _params_json: &str,
) -> Result<String, String> {
    Err("Developer tools are only supported on Windows WebView2".into())
}

static PWD_TRACKER_STATUS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, bool>>> =
    std::sync::OnceLock::new();
static ISOLATED_WORLDS: std::sync::OnceLock<std::sync::Mutex<HashMap<(String, String), i64>>> =
    std::sync::OnceLock::new();

pub fn set_tab_pwd_tracker_installed(tab_id: &str, ok: bool) {
    let map = PWD_TRACKER_STATUS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.insert(tab_id.to_string(), ok);
    }
}

pub fn is_tab_pwd_tracker_installed(tab_id: &str) -> bool {
    let map = PWD_TRACKER_STATUS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    map.lock()
        .ok()
        .and_then(|g| g.get(tab_id).copied())
        .unwrap_or(false)
}

pub fn set_cached_isolated_world(tab_id: &str, frame_id: &str, ctx_id: i64) {
    let map = ISOLATED_WORLDS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.insert((tab_id.to_string(), frame_id.to_string()), ctx_id);
    }
}

pub fn get_cached_isolated_world(tab_id: &str, frame_id: &str) -> Option<i64> {
    let map = ISOLATED_WORLDS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    map.lock()
        .ok()
        .and_then(|g| g.get(&(tab_id.to_string(), frame_id.to_string())).copied())
}

pub fn remove_cached_isolated_world_by_id(tab_id: &str, ctx_id: i64) {
    let map = ISOLATED_WORLDS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.retain(|(tid, _), cid| !(tid == tab_id && *cid == ctx_id));
    }
}

pub fn clear_cached_isolated_worlds_for_tab(tab_id: &str) {
    let map = ISOLATED_WORLDS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.retain(|(tid, _), _| tid != tab_id);
    }
}

/// Returns `true` ONLY when the tab is the active live tab, no overlay (like onboarding/settings)
/// or error page is covering it, AND its WebView2 controller is actually visible on screen.
#[cfg(target_os = "windows")]
pub async fn is_tab_webview_actually_visible(app: &AppHandle, tab_id: &str) -> bool {
    let mgr_ok = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.tabs.lock().ok().map(|m| {
                !m.overlay_open
                    && m.active_live_id().as_deref() == Some(tab_id)
                    && !m.has_tab_error(tab_id)
            })
        })
        .unwrap_or(false);
    if !mgr_ok {
        return false;
    }
    let Some(wv) = app.get_webview(tab_id) else {
        return false;
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    if wv
        .with_webview(move |platform_wv| unsafe {
            let mut vis = windows_core::BOOL(0);
            let ok = platform_wv.controller().IsVisible(&mut vis).is_ok() && vis.as_bool();
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(s) = g.take() {
                    let _ = s.send(ok);
                }
            }
        })
        .is_err()
    {
        return false;
    }
    matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), rx).await,
        Ok(Ok(true))
    )
}

#[cfg(not(target_os = "windows"))]
pub async fn is_tab_webview_actually_visible(app: &AppHandle, tab_id: &str) -> bool {
    app.try_state::<AppState>()
        .and_then(|st| {
            st.tabs.lock().ok().map(|m| {
                !m.overlay_open
                    && m.active_live_id().as_deref() == Some(tab_id)
                    && !m.has_tab_error(tab_id)
            })
        })
        .unwrap_or(false)
}

/// Returns the authoritative URL of a web tab directly from WebView2 (`ICoreWebView2::Source`),
/// never trusting `window.location.href` from page JavaScript.
#[cfg(target_os = "windows")]
pub async fn get_tab_webview_url(app: &AppHandle, tab_id: &str) -> Result<String, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows_core::PWSTR;

    if tab_id == "main" || tab_id == "par-popover" {
        return Err("Cannot read URL of internal UI webview".into());
    }
    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "Tab webview is not active".to_string())?;
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    wv.with_webview(move |platform_wv| unsafe {
        let res = match platform_wv.controller().CoreWebView2() {
            Ok(core_wv) => {
                let mut raw = PWSTR::null();
                if core_wv.Source(&mut raw).is_ok() && !raw.is_null() {
                    let s = raw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(raw.0 as *const _));
                    Ok(s)
                } else {
                    Err("Failed to read WebView2 Source URL".into())
                }
            }
            Err(e) => Err(format!("CoreWebView2 unavailable: {e}")),
        };
        if let Ok(mut guard) = tx_cell.lock() {
            if let Some(sender) = guard.take() {
                let _ = sender.send(res);
            }
        }
    })
    .map_err(|e| e.to_string())?;

    match tokio::time::timeout(std::time::Duration::from_secs(3), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("URL callback dropped".into()),
        Err(_) => Err("URL lookup timed out".into()),
    }
}

#[cfg(not(target_os = "windows"))]
pub async fn get_tab_webview_url(_app: &AppHandle, _tab_id: &str) -> Result<String, String> {
    Err("WebView2 URL lookup is only supported on Windows".into())
}

#[cfg(target_os = "windows")]
pub async fn read_tab_page_source(app: &AppHandle, tab_id: &str) -> Result<String, String> {
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows_core::HSTRING;

    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "Tab webview is not active".to_string())?;
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let script = "(() => { const d = document.doctype ? '<!DOCTYPE ' + document.doctype.name + '>\\n' : ''; return (d + (document.documentElement ? document.documentElement.outerHTML : '')).slice(0, 2000000); })()";

    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Err("CoreWebView2 unavailable".into()));
                }
            }
            return;
        };
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json_str| {
            let out = match res {
                Ok(()) => serde_json::from_str::<String>(&json_str)
                    .map_err(|e| format!("Failed to decode page source: {e}")),
                Err(e) => Err(e.to_string()),
            };
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(out);
                }
            }
            Ok(())
        }));
        let hscript = HSTRING::from(script);
        let _ = core_wv.ExecuteScript(&hscript, &handler);
    });
    if let Err(e) = scheduled {
        return Err(e.to_string());
    }
    tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Reading page source timed out".to_string())?
        .map_err(|_| "Channel closed".to_string())?
}

#[cfg(not(target_os = "windows"))]
pub async fn read_tab_page_source(_app: &AppHandle, _tab_id: &str) -> Result<String, String> {
    Ok(String::new())
}

/// Returns true ONLY when the live document has a body with zero element children and zero trimmed text.
/// On script error, timeout, or missing body, returns false so the website is shown rather than hidden.
#[cfg(target_os = "windows")]
pub async fn is_live_tab_body_empty(app: &AppHandle, tab_id: &str) -> bool {
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows_core::HSTRING;

    let Some(wv) = app.get_webview(tab_id) else {
        return false;
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let script = "(() => { if (location.href.startsWith('chrome-error://')) return true; const b = document.body; if (!b) return false; const hasEl = !!(b.children && b.children.length > 0); const hasText = (b.innerText || '').trim().length > 0; return !hasEl && !hasText; })()";

    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            if let Ok(mut guard) = tx_cell.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(false);
                }
            }
            return;
        };
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json_str| {
            let empty = res.is_ok() && json_str.trim() == "true";
            if let Ok(mut guard) = tx_cell.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(empty);
                }
            }
            Ok(())
        }));
        let hscript = HSTRING::from(script);
        let _ = core_wv.ExecuteScript(&hscript, &handler);
    });

    if scheduled.is_err() {
        return false;
    }

    tokio::time::timeout(Duration::from_secs(3), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub async fn is_live_tab_body_empty(_app: &AppHandle, _tab_id: &str) -> bool {
    false
}

/// Native ICoreWebView2 Reload (or Navigate to `fallback_url` when Reload fails or the source is blank).
/// Returns Ok(true) if handled in-place, Ok(false) if the webview is gone/dead and must be recreated.
#[cfg(target_os = "windows")]
pub async fn native_reload_tab(
    app: &AppHandle,
    tab_id: &str,
    fallback_url: Option<String>,
) -> Result<bool, String> {
    use windows_core::{HSTRING, PWSTR};

    let Some(wv) = app.get_webview(tab_id) else {
        return Ok(false);
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let mut handled = false;
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let mut raw_src = PWSTR::null();
            let src = if core_wv.Source(&mut raw_src).is_ok() && !raw_src.is_null() {
                let s = raw_src.to_string().unwrap_or_default();
                windows::Win32::System::Com::CoTaskMemFree(Some(
                    raw_src.0 as *const std::ffi::c_void,
                ));
                s
            } else {
                String::new()
            };
            let need_navigate = src.is_empty() || src == "about:blank";
            if !need_navigate && core_wv.Reload().is_ok() {
                handled = true;
            } else if let Some(ref url) = fallback_url {
                if !url.is_empty() && core_wv.Navigate(&HSTRING::from(url.as_str())).is_ok() {
                    handled = true;
                }
            }
        }
        if let Ok(mut guard) = tx_cell.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(handled);
            }
        }
    });
    if scheduled.is_err() {
        return Ok(false);
    }
    Ok(tokio::time::timeout(Duration::from_secs(3), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false))
}

#[cfg(not(target_os = "windows"))]
pub async fn native_reload_tab(
    _app: &AppHandle,
    _tab_id: &str,
    _fallback_url: Option<String>,
) -> Result<bool, String> {
    Ok(false)
}

/// Native ICoreWebView2 GoBack. Returns true if WebView2 had back history and navigated back.
#[cfg(target_os = "windows")]
pub async fn native_go_back_tab(app: &AppHandle, tab_id: &str) -> bool {
    let Some(wv) = app.get_webview(tab_id) else {
        return false;
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let mut went_back = false;
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let mut can_back = windows_core::BOOL(0);
            if core_wv.CanGoBack(&mut can_back).is_ok() && can_back.as_bool() {
                if core_wv.GoBack().is_ok() {
                    went_back = true;
                }
            }
        }
        if let Ok(mut guard) = tx_cell.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(went_back);
            }
        }
    });
    if scheduled.is_err() {
        return false;
    }
    tokio::time::timeout(Duration::from_secs(3), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub async fn native_go_back_tab(_app: &AppHandle, _tab_id: &str) -> bool {
    false
}

/// Native ICoreWebView2 GoForward.
#[cfg(target_os = "windows")]
pub async fn native_go_forward_tab(app: &AppHandle, tab_id: &str) -> bool {
    let Some(wv) = app.get_webview(tab_id) else {
        return false;
    };
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let mut went_fwd = false;
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            let mut can_fwd = windows_core::BOOL(0);
            if core_wv.CanGoForward(&mut can_fwd).is_ok() && can_fwd.as_bool() {
                if core_wv.GoForward().is_ok() {
                    went_fwd = true;
                }
            }
        }
        if let Ok(mut guard) = tx_cell.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(went_fwd);
            }
        }
    });
    if scheduled.is_err() {
        return false;
    }
    tokio::time::timeout(Duration::from_secs(3), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub async fn native_go_forward_tab(_app: &AppHandle, _tab_id: &str) -> bool {
    false
}

/// Clears ONLY the cookies for `site_url` in the given tab's WebView2 profile via ICoreWebView2CookieManager.
#[cfg(target_os = "windows")]
pub async fn clear_site_cookies_for_tab(
    app: &AppHandle,
    tab_id: &str,
    site_url: &str,
) -> Result<usize, String> {
    use webview2_com::GetCookiesCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows_core::{HSTRING, Interface};

    let parsed = Url::parse(site_url).map_err(|_| "Invalid site URL".to_string())?;
    let origin = format!(
        "{}://{}/",
        parsed.scheme(),
        parsed.host_str().ok_or_else(|| "URL has no host".to_string())?
    );
    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| "Tab webview is not active".to_string())?;

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<usize, String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Err("CoreWebView2 unavailable".into()));
                }
            }
            return;
        };
        let Ok(wv2) = core_wv.cast::<ICoreWebView2_2>() else {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Err("ICoreWebView2_2 unavailable".into()));
                }
            }
            return;
        };
        let Ok(cookie_mgr) = wv2.CookieManager() else {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Err("CookieManager unavailable".into()));
                }
            }
            return;
        };
        let mgr_for_cb = cookie_mgr.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |res, list| {
            let outcome = if let Err(e) = res {
                Err(format!("GetCookies failed: {e}"))
            } else if let Some(list) = list {
                let mut count = 0u32;
                let _ = list.Count(&mut count);
                let mut deleted = 0usize;
                for i in 0..count {
                    if let Ok(cookie) = list.GetValueAtIndex(i) {
                        if mgr_for_cb.DeleteCookie(&cookie).is_ok() {
                            deleted += 1;
                        }
                    }
                }
                Ok(deleted)
            } else {
                Ok(0)
            };
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(outcome);
                }
            }
            Ok(())
        }));
        let huri = HSTRING::from(origin);
        let _ = cookie_mgr.GetCookies(&huri, &handler);
    });

    if let Err(e) = scheduled {
        return Err(e.to_string());
    }
    tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Timed out clearing site cookies".to_string())?
        .map_err(|_| "Cookie channel closed".to_string())?
}

#[cfg(not(target_os = "windows"))]
pub async fn clear_site_cookies_for_tab(
    _app: &AppHandle,
    _tab_id: &str,
    _site_url: &str,
) -> Result<usize, String> {
    Ok(0)
}

/// Lightweight cookie-less reachability probe for auto-retry banner ("{site} is back").
pub async fn probe_site_reachable(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
    else {
        return false;
    };
    match client.head(parsed.clone()).send().await {
        Ok(resp) => {
            if resp.status().as_u16() == 405 || resp.status().as_u16() == 501 {
                client.get(parsed).send().await.is_ok()
            } else {
                true
            }
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "windows")]
pub async fn read_live_tab_excerpt(
    app: &AppHandle,
    tab_id: &str,
    max_chars: usize,
) -> Option<String> {
    use webview2_com::ExecuteScriptCompletedHandler;
    use windows_core::HSTRING;

    let wv = app.get_webview(tab_id)?;
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    let tx_cell = std::sync::Mutex::new(Some(tx));
    let script = format!(
        "(() => (document.body?.innerText || '').replace(/\\s+/g, ' ').trim().slice(0, {max_chars}))()"
    );

    let scheduled = wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            if let Ok(mut guard) = tx_cell.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(None);
                }
            }
            return;
        };
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, json_str| {
            let text = if res.is_ok() {
                serde_json::from_str::<String>(&json_str)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            } else {
                None
            };
            if let Ok(mut guard) = tx_cell.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(text);
                }
            }
            Ok(())
        }));
        let hscript = HSTRING::from(script);
        let _ = core_wv.ExecuteScript(&hscript, &handler);
    });

    if scheduled.is_err() {
        return None;
    }

    tokio::time::timeout(Duration::from_secs(3), rx)
        .await
        .ok()?
        .ok()?
}

#[cfg(not(target_os = "windows"))]
pub async fn read_live_tab_excerpt(
    _app: &AppHandle,
    _tab_id: &str,
    _max_chars: usize,
) -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
pub fn apply_rounded_region_to_webview(
    wv: &tauri::Webview,
    width_logical: f64,
    height_logical: f64,
    scale: f64,
    radius_logical: f64,
    fullscreen: bool,
) {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN};

    let _ = wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();
        let mut hwnd = windows::Win32::Foundation::HWND::default();
        if controller.ParentWindow(&mut hwnd).is_err() || hwnd.0.is_null() {
            return;
        }
        if fullscreen || radius_logical <= 0.0 {
            let _ = SetWindowRgn(hwnd, Some(HRGN::default()), true);
            return;
        }
        let w = (width_logical.max(100.0) * scale).round() as i32;
        let h = (height_logical.max(100.0) * scale).round() as i32;
        let d = ((radius_logical * scale).round() as i32).max(0) * 2;
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
        if !rgn.is_invalid() {
            if SetWindowRgn(hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(rgn.into());
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn apply_rounded_region_to_webview(
    _wv: &tauri::Webview,
    _width_logical: f64,
    _height_logical: f64,
    _scale: f64,
    _radius_logical: f64,
    _fullscreen: bool,
) {
}

#[cfg(target_os = "windows")]
pub fn raise_tab_above_devtools(app: &AppHandle, tab_id: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.with_webview(|platform_wv| unsafe {
            let controller = platform_wv.controller();
            let mut hwnd = windows::Win32::Foundation::HWND::default();
            if controller.ParentWindow(&mut hwnd).is_ok() && !hwnd.0.is_null() {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        });
    }
}

#[cfg(not(target_os = "windows"))]
pub fn raise_tab_above_devtools(_app: &AppHandle, _tab_id: &str) {}
pub fn spawn_tab_webview(
    app: &AppHandle,
    tab: &TabInfo,
    viewport: ViewportRect,
    overlay_open: bool,
    zoom_level: f64,
) -> Result<(), String> {
    if tab.kind.is_internal() {
        return Ok(());
    }
    let parsed = Url::parse(&tab.url).map_err(|e| format!("Invalid URL: {e}"))?;
    if is_blocked_tab_url(&parsed) {
        return Err("Navigation to internal Par origin is blocked".into());
    }

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let nav_app = app.clone();
    let nav_tab_id = tab.id.clone();

    let title_app = app.clone();
    let title_tab_id = tab.id.clone();

    let new_win_app = app.clone();
    let new_win_opener_id = tab.id.clone();

    #[cfg(target_os = "windows")]
    let initial_webview_url = Url::parse("about:blank").unwrap_or_else(|_| parsed.clone());
    #[cfg(not(target_os = "windows"))]
    let initial_webview_url = parsed.clone();

    let mut builder = WebviewBuilder::new(&tab.id, WebviewUrl::External(initial_webview_url))
        .disable_drag_drop_handler()
        .on_navigation(move |url| {
            if url.as_str() == "about:blank" {
                return true;
            }
            if is_blocked_tab_url(url) {
                return false;
            }
            let url_str = url.to_string();
            let handle = nav_app.clone();
            let tid = nav_tab_id.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = handle.try_state::<AppState>() {
                    let (updated, target_zoom) = state
                        .tabs
                        .lock()
                        .ok()
                        .map(|mut mgr| {
                            let z = mgr.zoom_for_url(&url_str);
                            let u = mgr.update_tab_url(&tid, url_str);
                            (u, z)
                        })
                        .unwrap_or((None, 1.0));
                    if let Some(wv) = handle.get_webview(&tid) {
                        let _ = wv.set_zoom(target_zoom);
                    }
                    if let Some(tabs) = updated {
                        let _ = handle.emit(TABS_UPDATED_EVENT, tabs);
                    }
                }
            });
            true
        })
        .on_document_title_changed(move |_webview, title| {
            let handle = title_app.clone();
            let tid = title_tab_id.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = handle.try_state::<AppState>() {
                    let updated = state
                        .tabs
                        .lock()
                        .ok()
                        .and_then(|mut mgr| mgr.update_tab_title(&tid, title));
                    if let Some(tabs) = updated {
                        let _ = handle.emit(TABS_UPDATED_EVENT, tabs);
                    }
                }
            });
        })
        .on_new_window(move |url, features| {
            if is_blocked_tab_url(&url) {
                return NewWindowResponse::Deny;
            }
            if features.size().is_some() {
                return NewWindowResponse::Allow;
            }
            let url_str = url.to_string();
            let handle = new_win_app.clone();
            let opener = new_win_opener_id.clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = handle.try_state::<AppState>() {
                    let (general, tabs_cfg) = state
                        .settings
                        .lock()
                        .ok()
                        .map(|s| (s.current.general.clone(), s.current.tabs.clone()))
                        .unwrap_or_default();
                    let plan = state.tabs.lock().ok().map(|mut mgr| {
                        mgr.prepare_create_tab_with_settings(
                            &url_str,
                            Some(opener),
                            &general,
                            &tabs_cfg,
                            now_ms(),
                        )
                    });
                    if let Some(plan) = plan {
                        for hid in plan.hide_ids {
                            if let Some(wv) = handle.get_webview(&hid) {
                                let _ = wv.hide();
                            }
                        }
                        if spawn_tab_webview(
                            &handle,
                            &plan.tab,
                            plan.viewport,
                            plan.overlay_open,
                            plan.zoom_level,
                        )
                        .is_ok()
                        {
                            if let Ok(mgr) = state.tabs.lock() {
                                let _ = handle.emit(TABS_UPDATED_EVENT, mgr.list());
                            }
                        } else if let Ok(mut mgr) = state.tabs.lock() {
                            if let Some(restore_id) =
                                mgr.rollback_tab(&plan.tab.id, plan.prev_active_id.as_deref())
                            {
                                if let Some(wv) = handle.get_webview(&restore_id) {
                                    let _ = wv.show();
                                }
                            }
                        }
                    }
                }
            });
            NewWindowResponse::Deny
        });

    if let Some(state) = app.try_state::<AppState>() {
        let profile_res = state
            .workspaces
            .lock()
            .map_err(|_| "Workspace state lock poisoned".to_string())?
            .resolve_profile_id_strict(&tab.workspace_id);
        match profile_res {
            Ok(Some(profile_bytes)) => {
                builder = builder.profile_identifier(profile_bytes);
            }
            Ok(None) => {}
            Err(err) => return Err(err),
        }
    }

    let wv = main_window
        .add_child(
            builder,
            LogicalPosition::new(viewport.x, viewport.y),
            LogicalSize::new(viewport.width.max(100.0), viewport.height.max(100.0)),
        )
        .map_err(|e| format!("Failed to create tab webview: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        attach_webview2_hooks(&wv, app.clone(), tab.id.clone(), Some(parsed.to_string()));
        let scale = main_window.scale_factor().unwrap_or(1.0);
        let is_fs = main_window.is_fullscreen().unwrap_or(false);
        apply_rounded_region_to_webview(&wv, viewport.width, viewport.height, scale, 14.0, is_fs);
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(s) = state.settings.lock() {
                apply_webview2_settings_to_webview(&wv, &s.current);
            }
        }
    }

    if (zoom_level - 1.0).abs() > f64::EPSILON {
        let _ = wv.set_zoom(zoom_level);
    }

    let has_err = app
        .try_state::<AppState>()
        .and_then(|s| s.tabs.lock().ok().map(|m| m.has_tab_error(&tab.id)))
        .unwrap_or(false);
    if overlay_open || !tab.active || has_err {
        let _ = wv.hide();
    } else {
        let _ = wv.show();
    }
    Ok(())
}

impl TabManager {
    pub fn list(&self) -> Vec<TabInfo> {
        self.tabs.clone()
    }

    pub fn is_session_restored(&self) -> bool {
        self.session_restored
    }

    pub fn mark_session_restored(&mut self) {
        self.session_restored = true;
    }

    pub fn live_web_ids(&self) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|t| t.kind == TabKind::Web && !t.sleeping)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn site_zooms(&self) -> HashMap<String, f64> {
        self.site_zooms.clone()
    }

    pub fn clear_site_zoom(&mut self, site: &str) -> Vec<String> {
        self.site_zooms.remove(site);
        self.tabs
            .iter()
            .filter(|t| t.kind == TabKind::Web && !t.sleeping && site_key(&t.url) == site)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn has_active_tab(&self) -> bool {
        self.tabs.iter().any(|t| t.active)
    }

    pub fn active_live_id(&self) -> Option<String> {
        self.tabs
            .iter()
            .find(|t| t.active && t.kind == TabKind::Web && !t.sleeping)
            .map(|t| t.id.clone())
    }

    pub fn is_tab_sleeping(&self, id: &str) -> bool {
        self.tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.kind.is_internal() || t.sleeping)
            .unwrap_or(true)
    }

    pub fn zoom_for_url(&self, url: &str) -> f64 {
        *self.site_zooms.get(&site_key(url)).unwrap_or(&1.0)
    }

    pub fn to_saved_session(&self) -> SavedSession {
        let persisted: Vec<&TabInfo> = self
            .tabs
            .iter()
            .filter(|t| t.kind != TabKind::Source)
            .collect();
        let active_index = persisted.iter().position(|t| t.active).unwrap_or(0);
        let tabs = persisted
            .into_iter()
            .map(|t| SavedSessionTab {
                id: Some(t.id.clone()),
                kind: t.kind.as_str().to_string(),
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                pinned_url: t.pinned_url.clone(),
                sleeping: t.kind == TabKind::Web && (!t.active || t.sleeping || t.pinned),
                workspace_id: Some(t.workspace_id.clone()),
                group_id: t.group_id.clone(),
                icon_key: t.icon_key.clone(),
            })
            .collect();
        SavedSession {
            version: 2,
            tabs,
            active_index,
            active_workspace_id: Some(self.active_workspace_id.clone()),
            active_tab_ids: self.active_tab_by_workspace.clone(),
        }
    }

    /// Populates tabs from a saved session (all non-active web tabs and non-active pins start asleep so startup stays instant).
    /// Uses `active_ws_from_store` as the single source of truth for the active workspace, preserves per-workspace
    /// last active tabs from `session.active_tab_ids`, and routes orphaned tabs to `recovered_ws_id` asleep.
    pub fn restore_session_tabs(
        &mut self,
        session: &SavedSession,
        valid_workspaces: &HashSet<String>,
        active_ws_from_store: &str,
        recovered_ws_id: Option<&str>,
        now: u64,
    ) -> (Option<TabInfo>, bool) {
        self.session_restored = true;
        if !active_ws_from_store.is_empty() {
            self.active_workspace_id = active_ws_from_store.to_string();
        }
        if session.tabs.is_empty() {
            return (None, false);
        }

        let mut used_ids: HashSet<String> = HashSet::new();
        let mut old_to_new: HashMap<String, String> = HashMap::new();
        let mut used_recovered = false;

        for st in &session.tabs {
            let kind = TabKind::from_str(&st.kind);
            if kind == TabKind::Source {
                continue;
            }
            let id = match st.id.as_deref().filter(|s| !s.is_empty() && !used_ids.contains(*s)) {
                Some(saved_id) => {
                    if let Some(num_str) = saved_id.strip_prefix("tab-") {
                        if let Ok(n) = num_str.parse::<u64>() {
                            if n >= self.next_id {
                                self.next_id = n + 1;
                            }
                        }
                    }
                    saved_id.to_string()
                }
                None => {
                    let generated = format!("tab-{}", self.next_id);
                    self.next_id += 1;
                    generated
                }
            };
            used_ids.insert(id.clone());
            if let Some(ref orig) = st.id {
                old_to_new.insert(orig.clone(), id.clone());
            }

            let raw_ws = st
                .workspace_id
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| DEFAULT_WORKSPACE_ID.to_string());
            let (ws_id, is_orphan) = if valid_workspaces.contains(&raw_ws) {
                (raw_ws, false)
            } else if let Some(rec) = recovered_ws_id {
                used_recovered = true;
                (rec.to_string(), true)
            } else {
                (self.active_workspace_id.clone(), true)
            };

            let tab = TabInfo {
                id,
                kind,
                title: if st.title.is_empty() {
                    if kind.is_internal() {
                        internal_title(kind)
                    } else {
                        derive_title(&st.url)
                    }
                } else {
                    st.title.clone()
                },
                url: st.url.clone(),
                active: false,
                sleeping: kind == TabKind::Web,
                pinned: st.pinned && !is_orphan,
                pinned_url: if st.pinned && !is_orphan {
                    st.pinned_url.clone().or_else(|| (!st.url.is_empty()).then(|| st.url.clone()))
                } else {
                    None
                },
                workspace_id: ws_id,
                group_id: if st.pinned || is_orphan { None } else { st.group_id.clone() },
                icon_key: st.icon_key.clone(),
                playing_audio: false,
                last_active_ms: now,
            };
            self.tabs.push(tab);
        }

        // Restore per-workspace last active tab IDs
        for (ws_id, old_tid) in &session.active_tab_ids {
            if let Some(new_tid) = old_to_new.get(old_tid) {
                if self.tabs.iter().any(|t| &t.id == new_tid && &t.workspace_id == ws_id) {
                    self.active_tab_by_workspace.insert(ws_id.clone(), new_tid.clone());
                }
            }
        }

        // Pick active tab for the current active workspace
        let preferred_id = self
            .active_tab_by_workspace
            .get(&self.active_workspace_id)
            .cloned()
            .filter(|id| {
                self.tabs
                    .iter()
                    .any(|t| &t.id == id && t.workspace_id == self.active_workspace_id)
            })
            .or_else(|| {
                let idx = session.active_index.min(self.tabs.len() - 1);
                (self.tabs[idx].workspace_id == self.active_workspace_id)
                    .then(|| self.tabs[idx].id.clone())
            })
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|t| t.workspace_id == self.active_workspace_id)
                    .map(|t| t.id.clone())
            });

        let mut active_web_to_spawn = None;
        if let Some(target_id) = preferred_id {
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == target_id) {
                t.active = true;
                self.active_tab_by_workspace
                    .insert(self.active_workspace_id.clone(), t.id.clone());
                if t.kind == TabKind::Web {
                    t.sleeping = false;
                    active_web_to_spawn = Some(t.clone());
                }
            }
        }
        (active_web_to_spawn, used_recovered)
    }

    pub fn active_workspace_id(&self) -> String {
        self.active_workspace_id.clone()
    }

    pub fn set_active_workspace_id(&mut self, id: String) {
        self.active_workspace_id = id;
    }

    pub fn update_tab_icon_key(&mut self, id: &str, icon_key: String) -> Option<Vec<TabInfo>> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        if tab.icon_key.as_deref() != Some(icon_key.as_str()) {
            tab.icon_key = Some(icon_key);
            return Some(self.tabs.clone());
        }
        None
    }

    pub fn update_tab_audio(&mut self, id: &str, playing: bool) -> Option<Vec<TabInfo>> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        if tab.playing_audio != playing {
            tab.playing_audio = playing;
            return Some(self.tabs.clone());
        }
        None
    }

    pub fn update_tab_url(&mut self, id: &str, url: String) -> Option<Vec<TabInfo>> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        if tab.url != url {
            tab.url = url.clone();
            if tab.title.is_empty() || tab.title == "New Tab" {
                tab.title = derive_title(&url);
            }
            return Some(self.tabs.clone());
        }
        None
    }

    pub fn update_tab_title(&mut self, id: &str, title: String) -> Option<Vec<TabInfo>> {
        let clean = title.trim().to_string();
        if clean.is_empty() {
            return None;
        }
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        if tab.title != clean {
            tab.title = clean;
            return Some(self.tabs.clone());
        }
        None
    }

    pub fn open_internal_tab(&mut self, kind: TabKind, url: &str) -> (TabInfo, Vec<String>) {
        let now = now_ms();
        let mut hide_ids = Vec::new();
        for t in &mut self.tabs {
            if t.kind == TabKind::Web && !t.sleeping {
                hide_ids.push(t.id.clone());
            }
        }

        // Singleton for Settings and Downloads (one per app, shown in the current workspace)
        if matches!(kind, TabKind::Settings | TabKind::Downloads) {
            if let Some(pos) = self.tabs.iter().position(|t| t.kind == kind) {
                for (i, t) in self.tabs.iter_mut().enumerate() {
                    if t.active && i != pos {
                        t.last_active_ms = now;
                    }
                    t.active = i == pos;
                }
                let target = &mut self.tabs[pos];
                target.url = url.to_string();
                target.workspace_id = self.active_workspace_id.clone();
                target.last_active_ms = now;
                self.active_tab_by_workspace
                    .insert(self.active_workspace_id.clone(), target.id.clone());
                return (target.clone(), hide_ids);
            }
        }

        for t in &mut self.tabs {
            if t.active {
                t.last_active_ms = now;
            }
            t.active = false;
        }

        let id = format!("tab-{}", self.next_id);
        self.next_id += 1;
        let ws_id = self.active_workspace_id.clone();
        let tab = TabInfo {
            id: id.clone(),
            kind,
            title: internal_title(kind),
            url: url.to_string(),
            active: true,
            sleeping: false,
            pinned: false,
            pinned_url: None,
            workspace_id: ws_id.clone(),
            group_id: None,
            icon_key: None,
            playing_audio: false,
            last_active_ms: now,
        };
        self.active_tab_by_workspace.insert(ws_id, id);
        self.tabs.push(tab.clone());
        (tab, hide_ids)
    }

    pub fn prepare_create_tab(
        &mut self,
        raw_url: &str,
        opener_id: Option<String>,
    ) -> CreateTabPlan {
        self.prepare_create_tab_with_settings(
            raw_url,
            opener_id,
            &GeneralSettings::default(),
            &TabsSettings::default(),
            now_ms(),
        )
    }

    pub fn prepare_create_tab_at(
        &mut self,
        raw_url: &str,
        opener_id: Option<String>,
        now: u64,
    ) -> CreateTabPlan {
        self.prepare_create_tab_with_settings(
            raw_url,
            opener_id,
            &GeneralSettings::default(),
            &TabsSettings::default(),
            now,
        )
    }

    pub fn prepare_create_tab_with_settings(
        &mut self,
        raw_url: &str,
        opener_id: Option<String>,
        general: &GeneralSettings,
        tabs_cfg: &TabsSettings,
        now: u64,
    ) -> CreateTabPlan {
        let url_str = normalize_url_with_settings(raw_url, general);
        let id = format!("tab-{}", self.next_id);
        self.next_id += 1;

        let active_pos = self.tabs.iter().position(|t| t.active);
        let mut prev_active_id = None;
        let mut hide_ids = Vec::new();
        for t in &mut self.tabs {
            if t.active {
                prev_active_id = Some(t.id.clone());
                t.last_active_ms = now;
            }
            if t.kind == TabKind::Web && !t.sleeping {
                hide_ids.push(t.id.clone());
            }
            t.active = false;
        }

        let opener_meta = opener_id
            .as_deref()
            .and_then(|oid| self.tabs.iter().find(|t| t.id == oid))
            .map(|t| (t.workspace_id.clone(), t.group_id.clone()));

        if let Some(opener) = opener_id {
            self.openers.insert(id.clone(), opener);
        }

        let (ws_id, inherited_group) = opener_meta
            .unwrap_or_else(|| (self.active_workspace_id.clone(), None));
        let zoom_level = self.zoom_for_url(&url_str);
        let tab = TabInfo {
            id: id.clone(),
            kind: TabKind::Web,
            title: derive_title(&url_str),
            url: url_str,
            active: ws_id == self.active_workspace_id,
            sleeping: false,
            pinned: false,
            pinned_url: None,
            workspace_id: ws_id.clone(),
            group_id: inherited_group,
            icon_key: None,
            playing_audio: false,
            last_active_ms: now,
        };
        if tab.active {
            self.active_tab_by_workspace.insert(ws_id, id);
        }

        if tabs_cfg.new_tab_position == "afterCurrent" {
            if let Some(pos) = active_pos {
                self.tabs.insert((pos + 1).min(self.tabs.len()), tab.clone());
            } else {
                self.tabs.push(tab.clone());
            }
        } else {
            self.tabs.push(tab.clone());
        }

        CreateTabPlan {
            tab,
            prev_active_id,
            viewport: self.viewport,
            overlay_open: self.overlay_open,
            zoom_level,
            hide_ids,
        }
    }

    pub fn rollback_tab(&mut self, failed_id: &str, prev_active_id: Option<&str>) -> Option<String> {
        self.tabs.retain(|t| t.id != failed_id);
        self.openers.remove(failed_id);
        self.tab_errors.remove(failed_id);
        if let Some(prev_id) = prev_active_id {
            if let Some(prev) = self.tabs.iter_mut().find(|t| t.id == prev_id) {
                prev.active = true;
                if prev.kind == TabKind::Web
                    && !prev.sleeping
                    && !self.overlay_open
                    && !self.tab_errors.contains_key(&prev.id)
                {
                    return Some(prev.id.clone());
                }
            }
        }
        None
    }

    pub fn revert_wake_to_sleeping(&mut self, id: &str) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.kind == TabKind::Web) {
            t.sleeping = true;
        }
    }

    pub fn toggle_pin(&mut self, id: &str) -> Vec<TabInfo> {
        let target_ws = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| (t.workspace_id.clone(), t.pinned));
        if let Some((ws_id, currently_pinned)) = target_ws {
            if !currently_pinned {
                let pin_count = self
                    .tabs
                    .iter()
                    .filter(|t| t.workspace_id == ws_id && t.pinned)
                    .count();
                if pin_count >= 24 {
                    return self.tabs.clone();
                }
            }
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.pinned = !tab.pinned;
                if tab.pinned {
                    tab.group_id = None; // Pinned tabs cannot be in a group
                    if tab.pinned_url.is_none() && !tab.url.is_empty() {
                        tab.pinned_url = Some(tab.url.clone());
                    }
                } else {
                    tab.pinned_url = None;
                }
            }
        }
        self.tabs.clone()
    }

    pub fn update_pin_url(&mut self, id: &str) -> Vec<TabInfo> {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && t.pinned) {
            if !tab.url.is_empty() {
                tab.pinned_url = Some(tab.url.clone());
            }
        }
        self.tabs.clone()
    }

    pub fn rename_tab(&mut self, id: &str, title: String) -> Vec<TabInfo> {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.title = trimmed.to_string();
            }
        }
        self.tabs.clone()
    }

    pub fn reorder_tabs(&mut self, workspace_id: &str, ordered_ids: &[String]) -> Vec<TabInfo> {
        let mut ws_tabs: Vec<TabInfo> = Vec::new();
        let mut other_tabs: Vec<TabInfo> = Vec::new();
        for t in self.tabs.drain(..) {
            if t.workspace_id == workspace_id {
                ws_tabs.push(t);
            } else {
                other_tabs.push(t);
            }
        }
        let mut reordered = Vec::with_capacity(ws_tabs.len());
        for id in ordered_ids {
            if let Some(pos) = ws_tabs.iter().position(|t| &t.id == id) {
                reordered.push(ws_tabs.remove(pos));
            }
        }
        reordered.append(&mut ws_tabs);
        other_tabs.append(&mut reordered);
        self.tabs = other_tabs;
        self.tabs.clone()
    }

    pub fn set_tab_group(&mut self, tab_id: &str, group_id: Option<String>) -> Vec<TabInfo> {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            if tab.pinned && group_id.is_some() {
                return self.tabs.clone();
            }
            tab.group_id = group_id;
        }
        self.tabs.clone()
    }

    pub fn group_tabs(&mut self, tab_ids: &[String], group_id: &str) -> Vec<TabInfo> {
        for tab in &mut self.tabs {
            if tab_ids.iter().any(|id| id == &tab.id) && !tab.pinned {
                tab.group_id = Some(group_id.to_string());
            }
        }
        self.tabs.clone()
    }

    pub fn ungroup_tabs(&mut self, group_id: &str) -> Vec<TabInfo> {
        for tab in &mut self.tabs {
            if tab.group_id.as_deref() == Some(group_id) {
                tab.group_id = None;
            }
        }
        self.tabs.clone()
    }

    pub fn sleep_group_tabs(&mut self, group_id: &str) -> (Vec<String>, Vec<TabInfo>) {
        let mut to_close = Vec::new();
        for tab in &mut self.tabs {
            if tab.group_id.as_deref() == Some(group_id)
                && tab.kind == TabKind::Web
                && !tab.sleeping
            {
                tab.sleeping = true;
                tab.playing_audio = false;
                to_close.push(tab.id.clone());
            }
        }
        (to_close, self.tabs.clone())
    }

    pub fn close_group_tabs(&mut self, group_id: &str) -> (Vec<TabInfo>, Vec<String>, Option<String>) {
        let mut removed = Vec::new();
        let mut close_wvs = Vec::new();
        let mut had_active = false;
        let mut ws_id = self.active_workspace_id.clone();

        self.tabs.retain(|t| {
            if t.group_id.as_deref() == Some(group_id) {
                ws_id = t.workspace_id.clone();
                if t.active {
                    had_active = true;
                }
                if t.kind == TabKind::Web && !t.sleeping {
                    close_wvs.push(t.id.clone());
                }
                removed.push(t.clone());
                false
            } else {
                true
            }
        });

        let next_active = if had_active {
            self.tabs
                .iter()
                .find(|t| t.workspace_id == ws_id)
                .map(|t| t.id.clone())
        } else {
            None
        };
        (removed, close_wvs, next_active)
    }

    pub fn restore_tabs_snapshot(&mut self, mut snapshot: Vec<TabInfo>) -> Vec<TabInfo> {
        for t in &mut snapshot {
            t.active = false;
            if t.kind == TabKind::Web {
                t.sleeping = true;
            }
            if !self.tabs.iter().any(|x| x.id == t.id) {
                self.tabs.push(t.clone());
            }
        }
        self.tabs.clone()
    }

    /// Moves a tab to another workspace. If the profile changes, the caller must close its old webview
    /// and respawn it in the target workspace's profile (so it starts sleeping until switched or respawned).
    pub fn move_tab_to_workspace(
        &mut self,
        tab_id: &str,
        target_workspace_id: &str,
        profile_changed: bool,
    ) -> Option<(TabInfo, bool, Option<String>)> {
        let idx = self.tabs.iter().position(|t| t.id == tab_id)?;
        let old_ws = self.tabs[idx].workspace_id.clone();
        if old_ws == target_workspace_id {
            return None;
        }
        let was_active = self.tabs[idx].active;
        let was_live_web = self.tabs[idx].kind == TabKind::Web && !self.tabs[idx].sleeping;
        {
            let tab = &mut self.tabs[idx];
            tab.workspace_id = target_workspace_id.to_string();
            tab.group_id = None;
            tab.active = false;
            if profile_changed && tab.kind == TabKind::Web {
                tab.sleeping = true;
                tab.playing_audio = false;
            }
        }
        let moved = self.tabs[idx].clone();
        self.active_tab_by_workspace
            .insert(target_workspace_id.to_string(), moved.id.clone());

        let next_active_in_old = if was_active {
            self.tabs
                .iter()
                .find(|t| t.workspace_id == old_ws)
                .map(|t| t.id.clone())
        } else {
            None
        };
        Some((moved, was_live_web && profile_changed, next_active_in_old))
    }

    pub fn move_group_tabs_to_workspace(
        &mut self,
        group_id: &str,
        target_workspace_id: &str,
        profile_changed: bool,
    ) -> (Vec<String>, Vec<String>, Option<String>) {
        let mut close_wvs = Vec::new();
        let mut hide_wvs = Vec::new();
        let mut had_active = false;
        let mut old_ws = self.active_workspace_id.clone();

        for tab in &mut self.tabs {
            if tab.group_id.as_deref() == Some(group_id) {
                old_ws = tab.workspace_id.clone();
                if tab.active {
                    had_active = true;
                    tab.active = false;
                }
                tab.workspace_id = target_workspace_id.to_string();
                if tab.kind == TabKind::Web && !tab.sleeping {
                    if profile_changed {
                        tab.sleeping = true;
                        tab.playing_audio = false;
                        close_wvs.push(tab.id.clone());
                    } else {
                        hide_wvs.push(tab.id.clone());
                    }
                }
            }
        }
        let next_active = if had_active {
            self.tabs
                .iter()
                .find(|t| t.workspace_id == old_ws)
                .map(|t| t.id.clone())
        } else {
            None
        };
        (close_wvs, hide_wvs, next_active)
    }

    pub fn remove_workspace_tabs(&mut self, workspace_id: &str) -> Vec<String> {
        let mut close_wvs = Vec::new();
        self.tabs.retain(|t| {
            if t.workspace_id == workspace_id {
                if t.kind == TabKind::Web && !t.sleeping {
                    close_wvs.push(t.id.clone());
                }
                false
            } else {
                true
            }
        });
        self.closed_urls_by_workspace.remove(workspace_id);
        self.active_tab_by_workspace.remove(workspace_id);
        close_wvs
    }

    pub fn workspace_tab_count(&self, workspace_id: &str) -> usize {
        self.tabs
            .iter()
            .filter(|t| t.workspace_id == workspace_id && !t.kind.is_internal())
            .count()
    }

    pub fn prepare_switch_workspace(&mut self, target_workspace_id: &str, now: u64) -> SwitchPlan {
        // Remember current workspace's active tab
        if let Some(cur) = self.tabs.iter().find(|t| t.active) {
            self.active_tab_by_workspace
                .insert(cur.workspace_id.clone(), cur.id.clone());
        }
        self.active_workspace_id = target_workspace_id.to_string();

        // Pick target tab: last active in target workspace, or first tab in target workspace
        let preferred_id = self
            .active_tab_by_workspace
            .get(target_workspace_id)
            .cloned()
            .filter(|id| {
                self.tabs
                    .iter()
                    .any(|t| &t.id == id && t.workspace_id == target_workspace_id)
            })
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|t| t.workspace_id == target_workspace_id)
                    .map(|t| t.id.clone())
            });

        let target_id = match preferred_id {
            Some(id) => id,
            None => {
                // Create a Home tab in the empty workspace
                let id = format!("tab-{}", self.next_id);
                self.next_id += 1;
                self.tabs.push(TabInfo {
                    id: id.clone(),
                    kind: TabKind::Home,
                    title: internal_title(TabKind::Home),
                    url: String::new(),
                    active: false,
                    sleeping: false,
                    pinned: false,
                    pinned_url: None,
                    workspace_id: target_workspace_id.to_string(),
                    group_id: None,
                    icon_key: None,
                    playing_audio: false,
                    last_active_ms: now,
                });
                id
            }
        };

        self.prepare_switch_tab_at(&target_id, now)
    }

    pub fn tabs_in_workspace(&self, workspace_id: &str) -> Vec<TabInfo> {
        self.tabs
            .iter()
            .filter(|t| t.workspace_id == workspace_id)
            .cloned()
            .collect()
    }

    pub fn prepare_switch_tab(&mut self, id: &str) -> SwitchPlan {
        self.prepare_switch_tab_at(id, now_ms())
    }

    pub fn set_tab_error(&mut self, info: TabErrorInfo) {
        self.tab_errors.insert(info.tab_id.clone(), info);
    }

    pub fn clear_tab_error(&mut self, tab_id: &str) -> bool {
        self.tab_errors.remove(tab_id).is_some()
    }

    pub fn has_tab_error(&self, tab_id: &str) -> bool {
        self.tab_errors.contains_key(tab_id)
    }

    pub fn tab_error(&self, tab_id: &str) -> Option<TabErrorInfo> {
        self.tab_errors.get(tab_id).cloned()
    }

    pub fn convert_tab_to_home(&mut self, tab_id: &str) -> Vec<TabInfo> {
        self.tab_errors.remove(tab_id);
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            t.kind = TabKind::Home;
            t.title = internal_title(TabKind::Home);
            t.url.clear();
            t.sleeping = false;
            t.playing_audio = false;
            t.icon_key = None;
        }
        self.tabs.clone()
    }

    pub fn prepare_recreate_tab(&mut self, tab_id: &str) -> Option<(TabInfo, ViewportRect, bool, f64)> {
        self.tab_errors.remove(tab_id);
        let tab = self.tabs.iter_mut().find(|t| t.id == tab_id && t.kind == TabKind::Web)?;
        tab.sleeping = false;
        let zoom = *self.site_zooms.get(&site_key(&tab.url)).unwrap_or(&1.0);
        Some((tab.clone(), self.viewport, self.overlay_open, zoom))
    }

    pub fn prepare_switch_tab_at(&mut self, id: &str, now: u64) -> SwitchPlan {
        let mut hide_ids = Vec::new();
        let mut show_id = None;
        let mut wake_tab = None;
        let mut zoom_level = 1.0;

        for t in &mut self.tabs {
            if t.id == id {
                t.active = true;
                t.last_active_ms = now;
                self.active_tab_by_workspace
                    .insert(t.workspace_id.clone(), t.id.clone());
                if t.kind == TabKind::Web {
                    zoom_level = *self.site_zooms.get(&site_key(&t.url)).unwrap_or(&1.0);
                    if t.sleeping {
                        t.sleeping = false;
                        wake_tab = Some(t.clone());
                    } else if !self.overlay_open && !self.tab_errors.contains_key(&t.id) {
                        show_id = Some(t.id.clone());
                    }
                }
            } else {
                if t.active {
                    t.last_active_ms = now;
                }
                t.active = false;
                if t.kind == TabKind::Web && !t.sleeping {
                    hide_ids.push(t.id.clone());
                }
            }
        }

        SwitchPlan {
            hide_ids,
            show_id,
            wake_tab,
            viewport: self.viewport,
            overlay_open: self.overlay_open,
            zoom_level,
        }
    }

    pub fn prepare_navigate_active(
        &mut self,
        raw_url: &str,
        general: &GeneralSettings,
    ) -> Result<NavigatePlan, String> {
        let url_str = normalize_url_with_settings(raw_url, general);
        let parsed = Url::parse(&url_str).map_err(|e| format!("Invalid URL: {e}"))?;
        if is_blocked_tab_url(&parsed) {
            return Err("Navigation to internal Par origin is blocked".into());
        }
        let now = now_ms();
        let zoom_level = self.zoom_for_url(&url_str);

        let active_idx = self
            .tabs
            .iter()
            .position(|t| t.active)
            .ok_or_else(|| "No active tab".to_string())?;

        match self.tabs[active_idx].kind {
            TabKind::Settings | TabKind::Downloads | TabKind::Source => {
                // Typing an address in Settings, Downloads, or Source opens a new tab
                Ok(NavigatePlan::OpenNewWebTab(url_str))
            }
            TabKind::Home => {
                // Typing an address on Home navigates the same tab in-place
                let hide_ids: Vec<String> = self
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| *i != active_idx && t.kind == TabKind::Web && !t.sleeping)
                    .map(|(_, t)| t.id.clone())
                    .collect();
                let active = &mut self.tabs[active_idx];
                active.kind = TabKind::Web;
                active.url = url_str.clone();
                active.title = derive_title(&url_str);
                active.sleeping = false;
                active.last_active_ms = now;
                Ok(NavigatePlan::WakeOrSpawnWeb {
                    tab: active.clone(),
                    hide_ids,
                    viewport: self.viewport,
                    overlay_open: self.overlay_open,
                    zoom_level,
                })
            }
            TabKind::Web => {
                let active = &mut self.tabs[active_idx];
                active.url = url_str.clone();
                active.title = derive_title(&url_str);
                active.last_active_ms = now;
                if active.sleeping {
                    active.sleeping = false;
                    Ok(NavigatePlan::WakeOrSpawnWeb {
                        tab: active.clone(),
                        hide_ids: Vec::new(),
                        viewport: self.viewport,
                        overlay_open: self.overlay_open,
                        zoom_level,
                    })
                } else {
                    Ok(NavigatePlan::NavigateExisting {
                        id: active.id.clone(),
                        url: parsed,
                        zoom_level,
                    })
                }
            }
        }
    }

    pub fn remove_tab(&mut self, id: &str) -> Option<String> {
        self.remove_tab_with_policy(id, "neighbour")
    }

    pub fn remove_tab_with_policy(&mut self, id: &str, after_close: &str) -> Option<String> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let ws_id = self.tabs[idx].workspace_id.clone();
        let removed = self.tabs.remove(idx);
        if removed.kind == TabKind::Web {
            let stack = self.closed_urls_by_workspace.entry(ws_id.clone()).or_default();
            stack.push(removed.url);
            if stack.len() > 25 {
                stack.remove(0);
            }
        }
        let opener = self.openers.remove(id);
        self.openers.retain(|_, v| v != id);
        self.tab_errors.remove(id);

        if !removed.active {
            return None;
        }
        let ws_tabs: Vec<(usize, &TabInfo)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.workspace_id == ws_id)
            .collect();
        if ws_tabs.is_empty() {
            return None;
        }
        if after_close == "lastUsed" {
            return ws_tabs
                .iter()
                .max_by_key(|(_, t)| t.last_active_ms)
                .map(|(_, t)| t.id.clone());
        }
        if let Some(op_id) = opener {
            if ws_tabs.iter().any(|(_, t)| t.id == op_id) {
                return Some(op_id);
            }
        }
        if let Some((_, t)) = ws_tabs.iter().find(|(i, _)| *i >= idx) {
            Some(t.id.clone())
        } else {
            ws_tabs.last().map(|(_, t)| t.id.clone())
        }
    }

    pub fn pop_closed_url(&mut self) -> Option<String> {
        self.closed_urls_by_workspace
            .get_mut(&self.active_workspace_id)
            .and_then(|v| v.pop())
    }

    pub fn mark_sleeping(&mut self, id: &str) -> bool {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|t| t.id == id && t.kind == TabKind::Web && !t.active && !t.sleeping)
        {
            tab.sleeping = true;
            return true;
        }
        false
    }

    pub fn collect_idle_tabs_to_sleep(&mut self, now: u64) -> Option<(Vec<String>, Vec<TabInfo>)> {
        self.collect_idle_tabs_to_sleep_with_policy(now, 15, &[], &HashSet::new())
    }

    pub fn idle_sleep_candidates(&self, now: u64, sleep_after_min: u32, never_sleep: &[String]) -> Vec<String> {
        if sleep_after_min == 0 {
            return Vec::new();
        }
        let threshold_ms = (sleep_after_min as u64) * 60 * 1000;
        self.tabs
            .iter()
            .filter(|tab| {
                tab.kind == TabKind::Web
                    && !tab.active
                    && !tab.sleeping
                    && !tab.pinned
                    && now.saturating_sub(tab.last_active_ms) >= threshold_ms
                    && !never_sleep.iter().any(|p| host_matches_pattern(&tab.url, p))
            })
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn collect_idle_tabs_to_sleep_with_policy(
        &mut self,
        now: u64,
        sleep_after_min: u32,
        never_sleep: &[String],
        audio_playing_ids: &HashSet<String>,
    ) -> Option<(Vec<String>, Vec<TabInfo>)> {
        if sleep_after_min == 0 {
            return None;
        }
        let threshold_ms = (sleep_after_min as u64) * 60 * 1000;
        let mut to_close = Vec::new();
        for tab in &mut self.tabs {
            if tab.kind == TabKind::Web
                && !tab.active
                && !tab.sleeping
                && !tab.pinned
                && !audio_playing_ids.contains(&tab.id)
                && !never_sleep.iter().any(|p| host_matches_pattern(&tab.url, p))
                && now.saturating_sub(tab.last_active_ms) >= threshold_ms
            {
                tab.sleeping = true;
                to_close.push(tab.id.clone());
            }
        }
        if to_close.is_empty() {
            None
        } else {
            Some((to_close, self.tabs.clone()))
        }
    }

    pub fn set_viewport_only(&mut self, rect: ViewportRect) -> Vec<String> {
        self.viewport = rect;
        self.tabs
            .iter()
            .filter(|t| t.kind == TabKind::Web && !t.sleeping)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn viewport(&self) -> ViewportRect {
        self.viewport
    }

    pub fn tab_by_id(&self, id: &str) -> Option<TabInfo> {
        self.tabs.iter().find(|t| t.id == id).cloned()
    }

    pub fn other_tab_ids(&self, keep_id: &str) -> Vec<String> {
        let ws = self
            .tabs
            .iter()
            .find(|t| t.id == keep_id)
            .map(|t| t.workspace_id.as_str())
            .unwrap_or(&self.active_workspace_id);
        self.tabs
            .iter()
            .filter(|t| t.workspace_id == ws && t.id != keep_id && !t.pinned)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn below_tab_ids(&self, id: &str) -> Vec<String> {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return Vec::new();
        };
        let ws = self.tabs[pos].workspace_id.clone();
        self.tabs
            .iter()
            .skip(pos + 1)
            .filter(|t| t.workspace_id == ws && !t.pinned)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn set_overlay_only(&mut self, open: bool) -> (Vec<String>, Vec<String>) {
        self.overlay_open = open;
        let mut show = Vec::new();
        let mut hide = Vec::new();
        for tab in &self.tabs {
            if tab.kind == TabKind::Web && !tab.sleeping {
                if open || !tab.active || self.tab_errors.contains_key(&tab.id) {
                    hide.push(tab.id.clone());
                } else {
                    show.push(tab.id.clone());
                }
            }
        }
        (show, hide)
    }

    pub fn adjust_zoom_only(&mut self, delta: f64, reset: bool) -> (f64, Vec<String>) {
        let Some(active_url) = self
            .tabs
            .iter()
            .find(|t| t.active && t.kind == TabKind::Web)
            .map(|t| t.url.clone())
        else {
            return (1.0, Vec::new());
        };
        let key = site_key(&active_url);
        let current = *self.site_zooms.get(&key).unwrap_or(&1.0);
        let next = if reset {
            1.0
        } else {
            ((current + delta) * 100.0).round() / 100.0
        }
        .clamp(0.5, 2.5);

        if (next - 1.0).abs() < f64::EPSILON {
            self.site_zooms.remove(&key);
        } else {
            self.site_zooms.insert(key.clone(), next);
        }

        let affected_ids = self
            .tabs
            .iter()
            .filter(|t| t.kind == TabKind::Web && !t.sleeping && site_key(&t.url) == key)
            .map(|t| t.id.clone())
            .collect();
        (next, affected_ids)
    }
}
