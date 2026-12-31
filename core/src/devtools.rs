//! Native, docked Chromium DevTools host for Par (wing).
//!
//! Serves the pinned, SHA-256-verified official BSD-3-Clause Chromium DevTools frontend
//! locally over Par's `par-devtools` URI scheme inside a per-tab child webview
//! (`par-devtools-<tab_id>`), bridged directly to the inspected tab's WebView2 CDP API
//! via WebView2 WebMessages. Zero remote debugging port, zero local websocket, zero
//! internet access at runtime.

use crate::commands::AppState;
use crate::tabs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

include!(concat!(env!("OUT_DIR"), "/devtools_bundle.rs"));

pub const DEVTOOLS_STATE_EVENT: &str = "par:devtools-state";
pub const DEVTOOLS_DOCK_CHANGED_EVENT: &str = "par:devtools-dock-changed";
pub const DEVTOOLS_BOUNDS_EVENT: &str = "par:devtools-inspected-bounds";

static UNDOCK_CREATE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn undock_lock() -> &'static Mutex<()> {
    UNDOCK_CREATE_LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevToolsThemePayload {
    pub theme: String, // "dark" | "light"
    pub accent: String,
    pub ink0: String,
    pub ink1: String,
    pub ink2: String,
    pub text: String,
    pub text2: String,
    pub text3: String,
    pub line: String,
    pub corner_radius: f64,
}

impl Default for DevToolsThemePayload {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#a5d4ff".into(),
            ink0: "#0b0f17".into(),
            ink1: "#111724".into(),
            ink2: "#182032".into(),
            text: "#eef3fc".into(),
            text2: "#b4c0d4".into(),
            text3: "#7c8ba3".into(),
            line: "rgba(255,255,255,0.10)".into(),
            corner_radius: 14.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevToolsStatePayload {
    pub tab_id: String,
    pub open: bool,
    pub dock_side: String,
    pub paused: bool,
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspected_bounds: Option<DevToolsRect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevToolsRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Lazily extracted map of normalized relative path -> file bytes from the embedded stripped zip.
static BUNDLE_FILES: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();

fn get_bundle_files() -> &'static HashMap<String, Vec<u8>> {
    BUNDLE_FILES.get_or_init(|| {
        let mut map = HashMap::new();
        if DEVTOOLS_BUNDLE_ZIP.is_empty() {
            return map;
        }
        let reader = std::io::Cursor::new(DEVTOOLS_BUNDLE_ZIP);
        if let Ok(mut archive) = zip::ZipArchive::new(reader) {
            for i in 0..archive.len() {
                if let Ok(mut file) = archive.by_index(i) {
                    if file.is_dir() {
                        continue;
                    }
                    let name = file.name().replace('\\', "/").trim_start_matches('/').to_string();
                    let mut buf = Vec::with_capacity(file.size() as usize);
                    if file.read_to_end(&mut buf).is_ok() {
                        map.insert(name, buf);
                    }
                }
            }
        }
        map
    })
}

fn mime_for_path(rel: &str) -> &'static str {
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// Serves the embedded (or `PAR_DEVTOOLS_DIR` override) Chromium DevTools frontend over `par-devtools://`
/// with tightened CSP that blocks all external internet requests.
pub fn handle_devtools_protocol_request(uri: &str) -> tauri::http::Response<Vec<u8>> {
    let lower_uri = uri.to_ascii_lowercase();
    if lower_uri.contains("..") || lower_uri.contains("%2e%2e") || lower_uri.contains('\\') {
        return tauri::http::Response::builder()
            .status(403)
            .body(b"Forbidden".to_vec())
            .unwrap();
    }
    let req_path = url::Url::parse(uri)
        .ok()
        .map(|u| u.path().trim_start_matches('/').to_string())
        .unwrap_or_else(|| "devtools_app.html".to_string());
    let rel = if req_path.is_empty() {
        "devtools_app.html"
    } else {
        &req_path
    };

    if rel.contains("..") || rel.starts_with('/') || rel.contains('\\') {
        return tauri::http::Response::builder()
            .status(403)
            .body(b"Forbidden".to_vec())
            .unwrap();
    }

    #[cfg(debug_assertions)]
    let bytes_opt = get_bundle_files().get(rel).cloned().or_else(|| {
        let base_dir = std::env::var("PAR_DEVTOOLS_DIR").ok().map(PathBuf::from)?;
        std::fs::read(base_dir.join(rel)).ok()
    });
    #[cfg(not(debug_assertions))]
    let bytes_opt = get_bundle_files().get(rel).cloned();

    match bytes_opt {
        Some(mut bytes) => {
            let mime = mime_for_path(rel);
            if rel.ends_with("devtools_app.html") || rel.ends_with("inspector.html") {
                if let Ok(s) = String::from_utf8(bytes.clone()) {
                    let tightened = s
                        .replace("https://chrome-devtools-frontend.appspot.com", "")
                        .replace("https://chromeuxreport.googleapis.com", "")
                        .replace("ws://127.0.0.1:*", "");
                    bytes = tightened.into_bytes();
                }
            }
            tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .header("Cache-Control", "no-store")
                .body(bytes)
                .unwrap()
        }
        None => tauri::http::Response::builder()
            .status(404)
            .body(format!("Not found: {rel}").into_bytes())
            .unwrap(),
    }
}

pub fn bundle_info() -> Value {
    json!({
        "revision": DEVTOOLS_REVISION,
        "sha256": DEVTOOLS_SHA256,
        "embeddedBytes": DEVTOOLS_BUNDLE_ZIP.len(),
        "license": "BSD-3-Clause"
    })
}

/// Complete list of CDP events subscribed per inspected tab while DevTools is open.
/// Covers Elements, Console, Sources, Network, Performance, Memory, Application, Storage,
/// ServiceWorker, Security, Audits, Emulation, Overlay, and cross-origin OOPIF Targets.
const SUBSCRIBED_CDP_EVENTS: &[&str] = &[
    // Target / OOPIF
    "Target.attachedToTarget",
    "Target.detachedFromTarget",
    "Target.receivedMessageFromTarget",
    "Target.targetCreated",
    "Target.targetDestroyed",
    "Target.targetInfoChanged",
    // Page
    "Page.frameAttached",
    "Page.frameNavigated",
    "Page.frameDetached",
    "Page.frameStartedLoading",
    "Page.frameStoppedLoading",
    "Page.frameRequestedNavigation",
    "Page.loadEventFired",
    "Page.domContentEventFired",
    "Page.lifecycleEvent",
    "Page.navigatedWithinDocument",
    "Page.javascriptDialogOpening",
    "Page.javascriptDialogClosed",
    "Page.windowOpen",
    // Runtime & Log
    "Runtime.executionContextCreated",
    "Runtime.executionContextDestroyed",
    "Runtime.executionContextsCleared",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Runtime.exceptionRevoked",
    "Runtime.inspectRequested",
    "Log.entryAdded",
    // DOM & CSS & Overlay
    "DOM.documentUpdated",
    "DOM.setChildNodes",
    "DOM.attributeModified",
    "DOM.attributeRemoved",
    "DOM.characterDataModified",
    "DOM.childNodeCountUpdated",
    "DOM.childNodeInserted",
    "DOM.childNodeRemoved",
    "DOM.shadowRootPushed",
    "DOM.shadowRootPopped",
    "DOM.pseudoElementAdded",
    "DOM.pseudoElementRemoved",
    "CSS.styleSheetAdded",
    "CSS.styleSheetRemoved",
    "CSS.styleSheetChanged",
    "CSS.mediaQueryResultChanged",
    "CSS.fontsUpdated",
    "Overlay.inspectNodeRequested",
    "Overlay.nodeHighlightRequested",
    "Overlay.screenshotRequested",
    "Overlay.inspectModeCanceled",
    // Debugger & Profiler & HeapProfiler
    "Debugger.scriptParsed",
    "Debugger.scriptFailedToParse",
    "Debugger.paused",
    "Debugger.resumed",
    "Debugger.breakpointResolved",
    "Profiler.consoleProfileStarted",
    "Profiler.consoleProfileFinished",
    "HeapProfiler.addHeapSnapshotChunk",
    "HeapProfiler.reportHeapSnapshotProgress",
    "HeapProfiler.resetProfiles",
    "HeapProfiler.heapStatsUpdate",
    "HeapProfiler.lastSeenObjectId",
    // Network & Fetch
    "Network.requestWillBeSent",
    "Network.requestWillBeSentExtraInfo",
    "Network.responseReceived",
    "Network.responseReceivedExtraInfo",
    "Network.dataReceived",
    "Network.loadingFinished",
    "Network.loadingFailed",
    "Network.requestServedFromCache",
    "Network.resourceChangedPriority",
    "Network.webSocketCreated",
    "Network.webSocketClosed",
    "Network.webSocketFrameSent",
    "Network.webSocketFrameReceived",
    "Network.webSocketHandshakeResponseReceived",
    "Network.eventSourceMessageReceived",
    // Tracing / Performance
    "Tracing.dataCollected",
    "Tracing.tracingComplete",
    "Tracing.bufferUsage",
    "Performance.metrics",
    // Application: DOMStorage, IndexedDB, CacheStorage, Storage, ServiceWorker
    "DOMStorage.domStorageItemAdded",
    "DOMStorage.domStorageItemRemoved",
    "DOMStorage.domStorageItemUpdated",
    "DOMStorage.domStorageItemsCleared",
    "ServiceWorker.workerRegistrationUpdated",
    "ServiceWorker.workerVersionUpdated",
    "ServiceWorker.workerErrorReported",
    "Storage.cacheStorageListUpdated",
    "Storage.cacheStorageContentUpdated",
    "Storage.indexedDBListUpdated",
    "Storage.indexedDBContentUpdated",
    // Security & Audits & Emulation
    "Security.securityStateChanged",
    "Security.visibleSecurityStateChanged",
    "Audits.issueAdded",
    "Emulation.virtualTimeBudgetExpired",
];

static DEVTOOLS_EVENT_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_devtools_seq() -> u64 {
    DEVTOOLS_EVENT_SEQ.fetch_add(1, Ordering::SeqCst)
}

pub struct DevToolsSession {
    pub tab_id: String,
    pub webview_label: String,
    pub own_session_id: String,
    pub child_sessions: Arc<Mutex<HashSet<String>>>,
    pub paused_sessions: Arc<Mutex<HashSet<String>>>,
    pub dock_side: String,
    pub undocked_window: Option<String>,
    pub inspected_bounds: Option<DevToolsRect>,
    pub visible: bool,
    pub paused: Arc<AtomicBool>,
    pub closed: Arc<AtomicBool>,
    pub frontend_ready: Arc<AtomicBool>,
    pub pending_action: Arc<Mutex<Option<String>>>,
    pub pending_inspect_point: Arc<Mutex<Option<(f64, f64)>>>,
    #[cfg(target_os = "windows")]
    pub event_tokens: Vec<(String, i64)>,
}

pub struct DevToolsManager {
    pub sessions: HashMap<String, DevToolsSession>,
    pub last_theme: DevToolsThemePayload,
    pub prefs: HashMap<String, String>,
    pub prefs_path: PathBuf,
}

impl DevToolsManager {
    pub fn load(data_dir: &Path) -> Self {
        let prefs_path = data_dir.join("devtools-prefs.json");
        let prefs = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default();
        Self {
            sessions: HashMap::new(),
            last_theme: DevToolsThemePayload::default(),
            prefs,
            prefs_path,
        }
    }

    pub fn save_prefs(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.prefs) {
            let _ = std::fs::write(&self.prefs_path, json);
        }
    }
}

/// Checks if a tab is currently paused at a debugger breakpoint in native DevTools.
/// Used by Par AI page actions so they pause gracefully and tell the user why.
pub fn is_tab_paused_in_devtools(app: &AppHandle, tab_id: &str) -> bool {
    let Some(st) = app.try_state::<AppState>() else {
        return false;
    };
    let Ok(dt) = st.devtools.lock() else {
        return false;
    };
    dt.sessions
        .get(tab_id)
        .map(|s| s.paused.load(Ordering::Relaxed))
        .unwrap_or(false)
}

pub fn devtools_wv_label(tab_id: &str) -> String {
    format!("par-devtools-{tab_id}")
}

fn undocked_win_label(tab_id: &str) -> String {
    format!("par-devtools-win-{tab_id}")
}

/// Builds the init script injected into `par-devtools-<tab_id>` before `devtools_app.html` runs.
fn build_host_init_script(
    initial_prefs: &HashMap<String, String>,
    theme: &DevToolsThemePayload,
    dock_side: &str,
    initial_panel: Option<&str>,
) -> String {
    let mut prefs_map = initial_prefs.clone();
    let ui_theme = if theme.theme == "light" { "\"default\"" } else { "\"dark\"" };
    prefs_map.insert("uiTheme".into(), ui_theme.into());
    prefs_map.insert("ui-theme".into(), ui_theme.into());
    prefs_map.insert("currentDockState".into(), format!("\"{dock_side}\""));
    prefs_map.insert("disable-paused-state-overlay".into(), "false".into());
    if let Some(panel) = initial_panel {
        prefs_map.insert("panel-selected-tab".into(), format!("\"{panel}\""));
    }
    let prefs_json = serde_json::to_string(&prefs_map).unwrap_or_else(|_| "{}".into());
    let theme_json = serde_json::to_string(theme).unwrap_or_else(|_| "{}".into());

    format!(
        r#"(() => {{
  if (globalThis.__parHostInstalled) return;
  globalThis.__parHostInstalled = true;

  const prefs = {prefs_json};
  let currentTheme = {theme_json};
  let suppressDockEmit = false;

  const post = (obj) => {{
    try {{
      window.chrome.webview.postMessage(JSON.stringify(obj));
    }} catch (e) {{
      console.error('Par DevTools host post failed:', e);
    }}
  }};

  window.addEventListener('error', (e) => {{
    post({{ kind: 'err', msg: String(e.message || e) }});
  }});
  window.addEventListener('unhandledrejection', (e) => {{
    post({{ kind: 'err', msg: String(e.reason || e) }});
  }});
  window.addEventListener('keydown', (e) => {{
    const ctrl = e.ctrlKey || e.metaKey;
    const shift = e.shiftKey;
    const alt = e.altKey;
    const k = (e.key || '').toLowerCase();
    let act = null;
    if (e.key === 'F12' && !ctrl && !shift && !alt) act = 'open-devtools';
    else if (ctrl && shift && !alt && k === 'i') act = 'open-devtools-alt';
    else if (ctrl && shift && !alt && k === 'j') act = 'open-quick-console';
    else if (ctrl && shift && !alt && k === 'c') act = 'inspect-element';
    else if (ctrl && shift && !alt && k === 'm') act = 'toggle-device-mode';
    if (act) {{
      e.preventDefault();
      e.stopPropagation();
      post({{ kind: 'shortcut', action: act }});
    }}
  }}, true);

  // Apply Par's theme CSS tokens over Chromium DevTools variables (keeps syntax/network/warnings readable)
  globalThis.__parApplyTheme = (t) => {{
    if (!t) return;
    currentTheme = t;
    const isLight = t.theme === 'light';
    const root = document.documentElement;
    if (isLight) {{
      root.classList.remove('-theme-with-dark-background');
      root.classList.remove('theme-with-dark-background');
    }} else {{
      root.classList.add('-theme-with-dark-background');
      root.classList.add('theme-with-dark-background');
    }}
    let st = document.getElementById('par-devtools-theme');
    if (!st) {{
      st = document.createElement('style');
      st.id = 'par-devtools-theme';
      (document.head || document.documentElement).appendChild(st);
    }}
    const selBg = isLight ? 'rgba(37, 99, 235, 0.14)' : 'rgba(165, 212, 255, 0.16)';
    const hoverBg = isLight ? 'rgba(15, 23, 42, 0.06)' : 'rgba(255, 255, 255, 0.06)';
    st.textContent = `
      :root, .-theme-with-dark-background, .theme-with-dark-background {{
        --sys-color-cdt-base-container: ${{t.ink0}} !important;
        --sys-color-base: ${{t.ink0}} !important;
        --sys-color-surface: ${{t.ink1}} !important;
        --sys-color-surface1: ${{t.ink1}} !important;
        --sys-color-surface2: ${{t.ink2}} !important;
        --sys-color-surface3: ${{t.ink2}} !important;
        --sys-color-surface4: ${{t.ink2}} !important;
        --sys-color-surface5: ${{t.ink2}} !important;
        --sys-color-header-container: ${{t.ink1}} !important;
        --sys-color-on-surface: ${{t.text}} !important;
        --sys-color-on-surface-subtle: ${{t.text2}} !important;
        --sys-color-on-surface-secondary: ${{t.text2}} !important;
        --sys-color-divider: ${{t.line}} !important;
        --sys-color-divider-subtle: ${{t.line}} !important;
        --sys-color-primary: ${{t.accent}} !important;
        --sys-color-primary-bright: ${{t.accent}} !important;
        --sys-color-tonal-container: ${{selBg}} !important;
        --sys-color-state-hover-on-subtle: ${{hoverBg}} !important;
        --color-background: ${{t.ink0}} !important;
        --color-background-elevation-0: ${{t.ink0}} !important;
        --color-background-elevation-1: ${{t.ink1}} !important;
        --color-background-elevation-2: ${{t.ink2}} !important;
        --color-text-primary: ${{t.text}} !important;
        --color-text-secondary: ${{t.text2}} !important;
        --color-text-disabled: ${{t.text3}} !important;
        --color-details-hairline: ${{t.line}} !important;
        --color-primary-old: ${{t.accent}} !important;
      }}
      body {{
        background: ${{t.ink0}} !important;
        color: ${{t.text}} !important;
      }}
    `;
  }};

  const applyInitialTheme = () => globalThis.__parApplyTheme(currentTheme);
  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', applyInitialTheme, {{ once: true }});
  }} else {{
    applyInitialTheme();
  }}

  // Queue messages from Rust until InspectorFrontendAPI is ready
  const pendingFromBackend = [];
  const deliver = (raw) => {{
    if (globalThis.InspectorFrontendAPI && typeof globalThis.InspectorFrontendAPI.dispatchMessage === 'function') {{
      try {{
        globalThis.InspectorFrontendAPI.dispatchMessage(raw);
      }} catch (e) {{
        post({{ kind: 'err', msg: 'dispatchMessage failed: ' + String(e) }});
      }}
      return true;
    }}
    return false;
  }};

  const flushPending = () => {{
    while (pendingFromBackend.length > 0) {{
      const next = pendingFromBackend[0];
      if (!deliver(next)) break;
      pendingFromBackend.shift();
    }}
  }};

  if (window.chrome && window.chrome.webview) {{
    window.chrome.webview.addEventListener('message', (ev) => {{
      const raw = typeof ev.data === 'string' ? ev.data : JSON.stringify(ev.data);
      // Check for internal Par host control messages (prefixed with __parCtrl)
      if (raw.startsWith('{{"__parCtrl":')) {{
        try {{
          const ctrl = JSON.parse(raw);
          if (ctrl.__parCtrl === 'theme') {{
            globalThis.__parApplyTheme(ctrl.theme);
            const desired = ctrl.theme.theme === 'light' ? '"default"' : '"dark"';
            prefs['uiTheme'] = desired;
            prefs['ui-theme'] = desired;
            return;
          }}
          if (ctrl.__parCtrl === 'showPanel' && globalThis.InspectorFrontendAPI?.showPanel) {{
            globalThis.InspectorFrontendAPI.showPanel(ctrl.panel);
            return;
          }}
          if (ctrl.__parCtrl === 'enterInspect' && globalThis.InspectorFrontendAPI?.enterInspectElementMode) {{
            globalThis.InspectorFrontendAPI.enterInspectElementMode();
            return;
          }}
          if (ctrl.__parCtrl === 'setDockSide' && ctrl.side) {{
            prefs['currentDockState'] = JSON.stringify(ctrl.side);
            suppressDockEmit = true;
            import('./ui/legacy/legacy.js')
              .then((m) => {{
                const dc = m?.DockController?.DockController?.instance?.();
                if (dc && typeof dc.setDockSide === 'function') {{
                  dc.setDockSide(ctrl.side);
                }}
              }})
              .catch(() => {{}})
              .finally(() => {{
                setTimeout(() => {{ suppressDockEmit = false; }}, 120);
              }});
            return;
          }}
          if (ctrl.__parCtrl === 'toggleDevice') {{
            // Click DevTools' real "Toggle device toolbar" button (retries briefly if toolbar is still mounting)
            let tries = 0;
            const clickDeviceBtn = () => {{
              const findBtn = (root) => {{
                if (!root) return null;
                if (root.querySelectorAll) {{
                  for (const b of root.querySelectorAll('button')) {{
                    const aria = (b.getAttribute('aria-label') || b.getAttribute('title') || '').toLowerCase();
                    if (aria.includes('toggle device toolbar') || aria.includes('device toolbar')) return b;
                  }}
                }}
                for (const ch of (root.children || [])) {{
                  const f = (ch.shadowRoot && findBtn(ch.shadowRoot)) || findBtn(ch);
                  if (f) return f;
                }}
                return null;
              }};
              const btn = findBtn(document);
              if (btn) {{
                btn.click();
                return;
              }}
              if (++tries < 25) setTimeout(clickDeviceBtn, 80);
            }};
            clickDeviceBtn();
            return;
          }}
          if (ctrl.__parCtrl === 'savedURL' && globalThis.InspectorFrontendAPI?.savedURL) {{
            globalThis.InspectorFrontendAPI.savedURL(ctrl.url, ctrl.fileSystemPath || '');
            return;
          }}
          if (ctrl.__parCtrl === 'appendedToURL' && globalThis.InspectorFrontendAPI?.appendedToURL) {{
            globalThis.InspectorFrontendAPI.appendedToURL(ctrl.url);
            return;
          }}
          if (ctrl.__parCtrl === 'canceledSaveURL' && globalThis.InspectorFrontendAPI?.canceledSaveURL) {{
            globalThis.InspectorFrontendAPI.canceledSaveURL(ctrl.url);
            return;
          }}
        }} catch {{}}
        return;
      }}
      if (!deliver(raw)) {{
        pendingFromBackend.push(raw);
      }}
    }});
  }}

  const flushTimer = setInterval(() => {{
    if (globalThis.InspectorFrontendAPI) {{
      flushPending();
      applyInitialTheme();
      if (pendingFromBackend.length === 0) clearInterval(flushTimer);
    }}
  }}, 20);

  globalThis.InspectorFrontendHost = {{
    platform: () => 'windows',
    isHostedMode: () => false,
    sendMessageToBackend: (message) => post({{ kind: 'cdp', raw: message }}),
    loadCompleted: () => {{
      flushPending();
      applyInitialTheme();
      post({{ kind: 'loadCompleted' }});
    }},
    connectionReady: () => {{
      flushPending();
      post({{ kind: 'connectionReady' }});
    }},
    bringToFront: () => post({{ kind: 'bringToFront' }}),
    closeWindow: () => post({{ kind: 'close' }}),
    setIsDocked: (isDocked, cb) => {{
      if (!suppressDockEmit) post({{ kind: 'setIsDocked', isDocked: Boolean(isDocked) }});
      if (cb) cb();
    }},
    setInspectedPageBounds: (bounds) => {{
      if (!bounds) return;
      post({{
        kind: 'inspectedPageBounds',
        x: Number(bounds.x) || 0,
        y: Number(bounds.y) || 0,
        width: Number(bounds.width) || 0,
        height: Number(bounds.height) || 0,
      }});
    }},
    inspectedURLChanged: (url) => post({{ kind: 'urlChanged', url }}),
    copyText: (text) => {{
      try {{ navigator.clipboard?.writeText(String(text ?? '')); }} catch {{}}
      post({{ kind: 'copyText', text: String(text ?? '') }});
    }},
    openInNewTab: (url) => post({{ kind: 'openTab', url: String(url ?? '') }}),
    getPreferences: (cb) => {{ if (cb) cb(Object.assign({{}}, prefs)); }},
    getSyncInformation: (cb) => {{ if (cb) cb({{ isSyncActive: false }}); }},
    setPreference: (name, value) => {{
      prefs[name] = value;
      if (name === 'currentDockState') {{
        if (!suppressDockEmit) {{
          post({{ kind: 'setPref', name: String(name), value: String(value) }});
          const clean = String(value).replace(/^"|"$/g, '');
          if (['right', 'bottom', 'left', 'undocked'].includes(clean)) {{
            post({{ kind: 'dockSide', side: clean }});
          }}
        }}
        return;
      }}
      post({{ kind: 'setPref', name: String(name), value: String(value) }});
    }},
    removePreference: (name) => {{
      delete prefs[name];
      post({{ kind: 'removePref', name: String(name) }});
    }},
    clearPreferences: () => {{
      for (const k of Object.keys(prefs)) delete prefs[k];
      post({{ kind: 'clearPrefs' }});
    }},
    getHostConfig: (cb) => {{
      if (cb) cb({{
        devToolsVeLogging: {{ enabled: false }},
        aidaAvailability: {{ enabled: false, blockedByPolicy: true, blockedByAge: false, blockedByGeo: false, disallowLogging: true }},
        devToolsConsoleInsights: {{ enabled: false }},
        devToolsFreestyler: {{ enabled: false }},
        devToolsAiAssistanceNetworkAgent: {{ enabled: false }},
        devToolsAiAssistancePerformanceAgent: {{ enabled: false }},
        devToolsAiAssistanceFileAgent: {{ enabled: false }},
        devToolsGdpProfiles: {{ enabled: false }},
        devToolsGdpProfilesAvailability: {{ enabled: false }}
      }});
    }},
    loadNetworkResource: (_url, _headers, _streamId, cb) => {{ if (cb) cb({{ statusCode: 404 }}); }},
    reattach: (cb) => {{ if (cb) cb(); }},
    readyForTest: () => {{}},
    zoomFactor: () => window.devicePixelRatio ? 1 : 1,
    initialTargetId: () => Promise.resolve(''),
    canShowSurvey: (_t, cb) => {{ if (cb) cb({{ canShowSurvey: false }}); }},
    dispatchHttpRequest: (_req, cb) => {{ if (cb) cb({{ error: 'disabled' }}); }},
    save: (url, content, forceSaveAs, isBase64) => {{
      post({{ kind: 'save', url: String(url || ''), content: String(content || ''), forceSaveAs: Boolean(forceSaveAs), isBase64: Boolean(isBase64) }});
    }},
    append: (url, content) => {{
      post({{ kind: 'append', url: String(url || ''), content: String(content || '') }});
    }},
    close: (url) => {{
      post({{ kind: 'closeSave', url: String(url || '') }});
    }},
    recordEnumeratedHistogram: () => {{}},
    recordPerformanceHistogram: () => {{}},
    recordUserMetricsAction: () => {{}},
    recordImpression: () => {{}},
    recordResize: () => {{}},
    recordClick: () => {{}},
    recordHover: () => {{}},
    recordDrag: () => {{}},
    recordChange: () => {{}},
    recordKeyDown: () => {{}},
    recordSettingAccess: () => {{}},
    recordFunctionCall: () => {{}},
    showContextMenuAtPoint: () => {{}},
    setInjectedScriptForOrigin: () => {{}},
    setWhitelistedShortcuts: () => {{}},
    setEyeDropperActive: () => {{}},
    setDevicesDiscoveryConfig: () => {{}},
    setDevicesUpdatesEnabled: () => {{}},
    setOpenNewWindowForPopups: () => {{}},
    requestFileSystems: () => {{}},
    addFileSystem: () => {{}},
    removeFileSystem: () => {{}},
    upgradeDraggedFileSystemPermissions: () => {{}},
    indexPath: () => {{}},
    stopIndexing: () => {{}},
    searchInPath: () => {{}},
    showItemInFolder: () => {{}},
    openSearchResultsInNewTab: () => {{}},
    registerPreference: () => {{}},
  }};
}})();"#
    )
}

#[cfg(target_os = "windows")]
fn post_to_devtools(app: &AppHandle, wv_label: &str, msg: String) {
    use windows_core::HSTRING;
    if let Some(wv) = app.get_webview(wv_label) {
        let _ = wv.with_webview(move |platform_wv| unsafe {
            if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
                let h = HSTRING::from(msg);
                let _ = core_wv.PostWebMessageAsString(&h);
            }
        });
    }
}

#[cfg(not(target_os = "windows"))]
fn post_to_devtools(_app: &AppHandle, _wv_label: &str, _msg: String) {}

/// Unbounded CDP call for native DevTools: no 6s timeout, preserves exact CDP error JSON,
/// supports `CallDevToolsProtocolMethodForSession` for OOPIF / worker sessions.
#[cfg(target_os = "windows")]
async fn call_tab_cdp_raw(
    app: &AppHandle,
    tab_id: &str,
    method: &str,
    params_json: &str,
    session_id: Option<&str>,
) -> Result<String, Value> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::{Interface, HSTRING};

    if tab_id == "main" || tab_id == "par-popover" || tab_id.starts_with("par-devtools-") {
        return Err(json!({ "code": -32000, "message": "Developer tools work on websites." }));
    }

    let wv = app.get_webview(tab_id).ok_or_else(|| {
        json!({ "code": -32000, "message": format!("Webview {tab_id} not found") })
    })?;

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, Value>>();
    let tx_cell = Arc::new(Mutex::new(Some(tx)));
    let method_h = HSTRING::from(method);
    let params_h = HSTRING::from(params_json);
    let sid_opt = session_id.filter(|s| !s.is_empty()).map(|s| s.to_string());

    wv.with_webview(move |platform_wv| unsafe {
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(s) = g.take() {
                    let _ = s.send(Err(json!({ "code": -32000, "message": "CoreWebView2 missing" })));
                }
            }
            return;
        };

        let tx_cb = tx_cell.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                if let Ok(mut g) = tx_cb.lock() {
                    if let Some(sender) = g.take() {
                        if hr.is_ok() {
                            let _ = sender.send(Ok(result_json));
                        } else {
                            let err_val = serde_json::from_str::<Value>(&result_json)
                                .ok()
                                .and_then(|v| {
                                    if v.get("code").is_some() && v.get("message").is_some() {
                                        Some(v)
                                    } else {
                                        v.get("error").cloned()
                                    }
                                })
                                .unwrap_or_else(|| {
                                    json!({
                                        "code": -32000,
                                        "message": if result_json.is_empty() {
                                            format!("WebView2 CDP HRESULT {hr:?}")
                                        } else {
                                            result_json
                                        }
                                    })
                                });
                            let _ = sender.send(Err(err_val));
                        }
                    }
                }
                Ok(())
            },
        ));

        let call_res = if let Some(sid) = sid_opt {
            match core_wv.cast::<ICoreWebView2_11>() {
                Ok(wv11) => {
                    let sid_h = HSTRING::from(&sid);
                    wv11.CallDevToolsProtocolMethodForSession(&sid_h, &method_h, &params_h, &handler)
                }
                Err(e) => Err(e),
            }
        } else {
            core_wv.CallDevToolsProtocolMethod(&method_h, &params_h, &handler)
        };

        if let Err(e) = call_res {
            if let Ok(mut g) = tx_cell.lock() {
                if let Some(sender) = g.take() {
                    let _ = sender.send(Err(json!({
                        "code": -32000,
                        "message": format!("CallDevToolsProtocolMethod failed: {e}")
                    })));
                }
            }
        }
    })
    .map_err(|e| json!({ "code": -32000, "message": e.to_string() }))?;

    rx.await
        .unwrap_or_else(|_| Err(json!({ "code": -32000, "message": "CDP callback dropped" })))
}

#[cfg(not(target_os = "windows"))]
async fn call_tab_cdp_raw(
    _app: &AppHandle,
    _tab_id: &str,
    _method: &str,
    _params_json: &str,
    _session_id: Option<&str>,
) -> Result<String, Value> {
    Err(json!({ "code": -32000, "message": "Unsupported platform" }))
}

/// Dispatches a CDP method on the tab's WebView2 in strict arrival order (no Tokio task spawn
/// before `with_webview`), posting the reply asynchronously when WebView2 completes it.
#[cfg(target_os = "windows")]
fn dispatch_tab_cdp_ordered(
    app: AppHandle,
    tab_id: &str,
    wv_label: String,
    req_id: Option<Value>,
    method: String,
    params_json: String,
    target_session_id: String,
    reply_session_id: Option<String>,
    closed_flag: Arc<AtomicBool>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::{Interface, HSTRING};

    if closed_flag.load(Ordering::Relaxed) {
        return;
    }

    let send_err = |app_e: &AppHandle, wvl_e: &str, id_e: Option<Value>, rsid: Option<String>, msg: String| {
        if let Some(id_v) = id_e {
            let mut resp = json!({
                "id": id_v,
                "error": { "code": -32000, "message": msg }
            });
            if let Some(s) = rsid {
                resp["sessionId"] = Value::String(s);
            }
            post_to_devtools(app_e, wvl_e, resp.to_string());
        }
    };

    let Some(wv) = app.get_webview(tab_id) else {
        send_err(&app, &wv_label, req_id, reply_session_id, format!("Webview {tab_id} not found"));
        return;
    };

    let app_cb = app.clone();
    let wvl_cb = wv_label.clone();
    let req_id_cb = req_id.clone();
    let reply_sid_cb = reply_session_id.clone();
    let closed_cb = closed_flag.clone();

    let method_h = HSTRING::from(method);
    let params_h = HSTRING::from(params_json);
    let sid_h = HSTRING::from(target_session_id);

    let res = wv.with_webview(move |platform_wv| unsafe {
        if closed_cb.load(Ordering::Relaxed) {
            return;
        }
        let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
            send_err(&app_cb, &wvl_cb, req_id_cb, reply_sid_cb, "CoreWebView2 missing".into());
            return;
        };
        let Ok(wv11) = core_wv.cast::<ICoreWebView2_11>() else {
            send_err(&app_cb, &wvl_cb, req_id_cb, reply_sid_cb, "ICoreWebView2_11 unavailable".into());
            return;
        };

        let app_done = app_cb.clone();
        let wvl_done = wvl_cb.clone();
        let id_done = req_id_cb.clone();
        let rsid_done = reply_sid_cb.clone();
        let closed_done = closed_cb.clone();

        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |hr, result_json| {
                if closed_done.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let Some(id_v) = id_done.clone() else {
                    return Ok(());
                };
                let mut resp = if hr.is_ok() {
                    let res_val: Value =
                        serde_json::from_str(&result_json).unwrap_or_else(|_| json!({}));
                    json!({ "id": id_v, "result": res_val })
                } else {
                    let err_val = serde_json::from_str::<Value>(&result_json)
                        .ok()
                        .and_then(|v| {
                            if v.get("code").is_some() && v.get("message").is_some() {
                                Some(v)
                            } else {
                                v.get("error").cloned()
                            }
                        })
                        .unwrap_or_else(|| {
                            json!({
                                "code": -32000,
                                "message": if result_json.is_empty() {
                                    format!("WebView2 CDP HRESULT {hr:?}")
                                } else {
                                    result_json
                                }
                            })
                        });
                    json!({ "id": id_v, "error": err_val })
                };
                if let Some(s) = rsid_done.clone() {
                    resp["sessionId"] = Value::String(s);
                }
                post_to_devtools(&app_done, &wvl_done, resp.to_string());
                Ok(())
            },
        ));

        if let Err(e) = wv11.CallDevToolsProtocolMethodForSession(&sid_h, &method_h, &params_h, &handler) {
            send_err(
                &app_cb,
                &wvl_cb,
                req_id_cb,
                reply_sid_cb,
                format!("CallDevToolsProtocolMethodForSession failed: {e}"),
            );
        }
    });

    if let Err(e) = res {
        send_err(&app, &wv_label, req_id, reply_session_id, e.to_string());
    }
}

#[cfg(not(target_os = "windows"))]
fn dispatch_tab_cdp_ordered(
    _app: AppHandle,
    _tab_id: &str,
    _wv_label: String,
    _req_id: Option<Value>,
    _method: String,
    _params_json: String,
    _target_session_id: String,
    _reply_session_id: Option<String>,
    _closed_flag: Arc<AtomicBool>,
) {}

/// Attaches a brand-new flattened CDP session (`Target.attachToTarget`) on the inspected tab so
/// DevTools has its own isolated domain/context/target state separate from Par's root session.
async fn attach_isolated_devtools_session(app: &AppHandle, tab_id: &str) -> Result<String, String> {
    let info_raw = tokio::time::timeout(
        Duration::from_secs(2),
        call_tab_cdp_raw(app, tab_id, "Target.getTargetInfo", "{}", None),
    )
    .await
    .map_err(|_| "Timed out reading tab target info".to_string())?
    .map_err(|e| format!("Target.getTargetInfo failed: {e}"))?;

    let info_val: Value =
        serde_json::from_str(&info_raw).map_err(|e| format!("Invalid getTargetInfo JSON: {e}"))?;
    let target_id = info_val
        .get("targetInfo")
        .and_then(|t| t.get("targetId"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Target.getTargetInfo missing targetId".to_string())?
        .to_string();

    let attach_params = json!({
        "targetId": target_id,
        "flatten": true
    })
    .to_string();
    let attach_raw = tokio::time::timeout(
        Duration::from_secs(2),
        call_tab_cdp_raw(app, tab_id, "Target.attachToTarget", &attach_params, None),
    )
    .await
    .map_err(|_| "Timed out attaching isolated DevTools session".to_string())?
    .map_err(|e| format!("Target.attachToTarget failed: {e}"))?;

    let attach_val: Value =
        serde_json::from_str(&attach_raw).map_err(|e| format!("Invalid attachToTarget JSON: {e}"))?;
    let session_id = attach_val
        .get("sessionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Target.attachToTarget missing sessionId".to_string())?
        .to_string();

    Ok(session_id)
}

#[cfg(target_os = "windows")]
async fn subscribe_tab_events(
    app: &AppHandle,
    tab_id: &str,
    wv_label: String,
    own_session_id: String,
    child_sessions: Arc<Mutex<HashSet<String>>>,
    paused_sessions: Arc<Mutex<HashSet<String>>>,
    paused_flag: Arc<AtomicBool>,
    closed_flag: Arc<AtomicBool>,
) -> Result<Vec<(String, i64)>, String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DevToolsProtocolEventReceivedEventArgs2;
    use webview2_com::DevToolsProtocolEventReceivedEventHandler;
    use windows_core::{Interface, HSTRING, PWSTR};

    let wv = app
        .get_webview(tab_id)
        .ok_or_else(|| format!("Tab webview {tab_id} not found"))?;
    let (tx, rx) = tokio::sync::oneshot::channel::<Vec<(String, i64)>>();
    let tx_cell = Mutex::new(Some(tx));
    let app_for_cb = app.clone();
    let tid_for_cb = tab_id.to_string();

    wv.with_webview(move |platform_wv| unsafe {
        let mut tokens = Vec::new();
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            for &ev_name in SUBSCRIBED_CDP_EVENTS {
                let ev_h = HSTRING::from(ev_name);
                if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_h) {
                    let app_c = app_for_cb.clone();
                    let wvl_c = wv_label.clone();
                    let ev_s = ev_name.to_string();
                    let tid_c = tid_for_cb.clone();
                    let own_sid_c = own_session_id.clone();
                    let children_c = child_sessions.clone();
                    let paused_set_c = paused_sessions.clone();
                    let paused_c = paused_flag.clone();
                    let closed_c = closed_flag.clone();
                    let mut tok = 0i64;
                    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                        move |_sender, args| {
                            if closed_c.load(Ordering::Relaxed) {
                                return Ok(());
                            }
                            let Some(args) = args else { return Ok(()); };
                            let session_id = args
                                .cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>()
                                .ok()
                                .and_then(|a2| {
                                    let mut sraw = PWSTR::null();
                                    if a2.SessionId(&mut sraw).is_ok() && !sraw.is_null() {
                                        let s = sraw.to_string().unwrap_or_default();
                                        windows::Win32::System::Com::CoTaskMemFree(Some(
                                            sraw.0 as *const std::ffi::c_void,
                                        ));
                                        if s.is_empty() { None } else { Some(s) }
                                    } else {
                                        None
                                    }
                                });

                            // Session isolation: ONLY accept events from our own session or its child sessions.
                            // Drop all events from Par's root session (None) or any unrelated session.
                            let Some(ev_sid) = session_id else {
                                return Ok(());
                            };
                            let is_own = ev_sid == own_sid_c;
                            let is_child = !is_own
                                && children_c
                                    .lock()
                                    .map(|set| set.contains(&ev_sid))
                                    .unwrap_or(false);
                            if !is_own && !is_child {
                                return Ok(());
                            }

                            let mut raw = PWSTR::null();
                            let params_json = if args.ParameterObjectAsJson(&mut raw).is_ok() && !raw.is_null() {
                                let s = raw.to_string().unwrap_or_else(|_| "{}".into());
                                windows::Win32::System::Com::CoTaskMemFree(Some(
                                    raw.0 as *const std::ffi::c_void,
                                ));
                                s
                            } else {
                                "{}".into()
                            };

                            let params_val: Value =
                                serde_json::from_str(&params_json).unwrap_or_else(|_| json!({}));

                            if ev_s == "Target.attachedToTarget" {
                                if let Some(csid) = params_val.get("sessionId").and_then(|v| v.as_str()) {
                                    if !csid.is_empty() && csid != own_sid_c {
                                        if let Ok(mut set) = children_c.lock() {
                                            set.insert(csid.to_string());
                                        }
                                    }
                                }
                            } else if ev_s == "Target.detachedFromTarget" {
                                if let Some(csid) = params_val.get("sessionId").and_then(|v| v.as_str()) {
                                    if let Ok(mut set) = children_c.lock() {
                                        set.remove(csid);
                                    }
                                    if let Ok(mut pset) = paused_set_c.lock() {
                                        pset.remove(csid);
                                        paused_c.store(!pset.is_empty(), Ordering::Relaxed);
                                    }
                                }
                            } else if ev_s == "Debugger.paused" {
                                let now_paused = paused_set_c
                                    .lock()
                                    .map(|mut pset| {
                                        pset.insert(ev_sid.clone());
                                        !pset.is_empty()
                                    })
                                    .unwrap_or(true);
                                paused_c.store(now_paused, Ordering::Relaxed);
                                let _ = app_c.emit_to("main", DEVTOOLS_STATE_EVENT, DevToolsStatePayload {
                                    tab_id: tid_c.clone(),
                                    open: true,
                                    dock_side: String::new(),
                                    paused: now_paused,
                                    seq: next_devtools_seq(),
                                    inspected_bounds: None,
                                });
                            } else if ev_s == "Debugger.resumed" {
                                let now_paused = paused_set_c
                                    .lock()
                                    .map(|mut pset| {
                                        pset.remove(&ev_sid);
                                        !pset.is_empty()
                                    })
                                    .unwrap_or(false);
                                paused_c.store(now_paused, Ordering::Relaxed);
                                let _ = app_c.emit_to("main", DEVTOOLS_STATE_EVENT, DevToolsStatePayload {
                                    tab_id: tid_c.clone(),
                                    open: true,
                                    dock_side: String::new(),
                                    paused: now_paused,
                                    seq: next_devtools_seq(),
                                    inspected_bounds: None,
                                });
                            }

                            let mut payload = json!({
                                "method": ev_s,
                                "params": params_val,
                            });
                            // Strip own_session_id so frontend sees its main target without sessionId;
                            // keep sessionId intact for child OOPIF/worker sessions.
                            if !is_own {
                                payload["sessionId"] = Value::String(ev_sid);
                            }
                            post_to_devtools(&app_c, &wvl_c, payload.to_string());
                            Ok(())
                        },
                    ));
                    if receiver.add_DevToolsProtocolEventReceived(&handler, &mut tok).is_ok() {
                        tokens.push((ev_name.to_string(), tok));
                    }
                }
            }
        }
        if let Ok(mut g) = tx_cell.lock() {
            if let Some(s) = g.take() {
                let _ = s.send(tokens);
            }
        }
    })
    .map_err(|e| e.to_string())?;

    rx.await.map_err(|_| "Event subscription dropped".to_string())
}

#[cfg(target_os = "windows")]
fn unsubscribe_tab_events(app: &AppHandle, tab_id: &str, tokens: Vec<(String, i64)>) {
    use windows_core::HSTRING;
    if tokens.is_empty() {
        return;
    }
    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.with_webview(move |platform_wv| unsafe {
            if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
                for (ev_name, tok) in tokens {
                    let ev_h = HSTRING::from(ev_name);
                    if let Ok(receiver) = core_wv.GetDevToolsProtocolEventReceiver(&ev_h) {
                        let _ = receiver.remove_DevToolsProtocolEventReceived(tok);
                    }
                }
            }
        });
    }
}

/// Handles an incoming WebMessage JSON string from the DevTools frontend webview.
fn handle_frontend_message(app: AppHandle, tab_id: String, wv_label: String, raw_msg: String) {
    let Ok(msg) = serde_json::from_str::<Value>(&raw_msg) else {
        return;
    };
    let kind = msg.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    match kind {
        "cdp" => {
            let Some(cdp_raw) = msg.get("raw").and_then(|v| v.as_str()) else {
                return;
            };
            let Ok(req) = serde_json::from_str::<Value>(cdp_raw) else {
                return;
            };
            let id = req.get("id").cloned();
            let method = req
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let params_str = req
                .get("params")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "{}".into());
            let child_session_id = req
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            let session_lookup = app.try_state::<AppState>().and_then(|st| {
                st.devtools.lock().ok().and_then(|dt| {
                    dt.sessions
                        .get(&tab_id)
                        .map(|s| (s.own_session_id.clone(), s.closed.clone()))
                })
            });
            let Some((own_sid, closed_flag)) = session_lookup else {
                return;
            };

            let target_sid = child_session_id.clone().unwrap_or(own_sid);
            dispatch_tab_cdp_ordered(
                app,
                &tab_id,
                wv_label,
                id,
                method,
                params_str,
                target_sid,
                child_session_id,
                closed_flag,
            );
        }
        "loadCompleted" | "connectionReady" => {
            let (first_ready, pend_act, pend_pt, own_sid_opt) = app
                .try_state::<AppState>()
                .and_then(|st| {
                    st.devtools.lock().ok().and_then(|dt| {
                        dt.sessions.get(&tab_id).map(|s| {
                            let was_ready = s.frontend_ready.swap(true, Ordering::SeqCst);
                            let act = s.pending_action.lock().ok().and_then(|mut g| g.take());
                            let pt = s.pending_inspect_point.lock().ok().and_then(|mut g| g.take());
                            (!was_ready, act, pt, Some(s.own_session_id.clone()))
                        })
                    })
                })
                .unwrap_or((false, None, None, None));
            let _ = first_ready;
            if let Some(act) = pend_act {
                if act == "inspect" {
                    post_to_devtools(&app, &wv_label, json!({ "__parCtrl": "enterInspect" }).to_string());
                } else if act == "device" {
                    post_to_devtools(&app, &wv_label, json!({ "__parCtrl": "toggleDevice" }).to_string());
                }
            }
            if let (Some((ix, iy)), Some(own_sid)) = (pend_pt, own_sid_opt) {
                let app_c = app.clone();
                let tid_c = tab_id.clone();
                let wvl_c = wv_label.clone();
                tauri::async_runtime::spawn(async move {
                    inspect_node_at_point(&app_c, &tid_c, &wvl_c, &own_sid, ix, iy).await;
                });
            }
        }
        "inspectedPageBounds" => {
            let rect = DevToolsRect {
                x: msg.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
                y: msg.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
                width: msg.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0),
                height: msg.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0),
            };
            let dock_side = app
                .try_state::<AppState>()
                .and_then(|st| {
                    st.devtools.lock().ok().and_then(|mut dt| {
                        dt.sessions.get_mut(&tab_id).map(|s| {
                            s.inspected_bounds = Some(rect.clone());
                            s.dock_side.clone()
                        })
                    })
                })
                .unwrap_or_else(|| "right".into());
            let _ = app.emit_to(
                "main",
                DEVTOOLS_BOUNDS_EVENT,
                json!({
                    "tabId": tab_id,
                    "x": rect.x,
                    "y": rect.y,
                    "width": rect.width,
                    "height": rect.height,
                    "dockSide": dock_side
                }),
            );
            if dock_side != "undocked" {
                tabs::raise_tab_above_devtools(&app, &tab_id);
            }
        }
        "shortcut" => {
            if let Some(act) = msg.get("action").and_then(|v| v.as_str()) {
                let _ = app.emit(tabs::SHORTCUT_EVENT, act.to_string());
            }
        }
        "close" => {
            let app_c = app.clone();
            let tid_c = tab_id.clone();
            tauri::async_runtime::spawn(async move {
                let _ = close_native_devtools(&app_c, &tid_c).await;
            });
        }
        "dockSide" => {
            if let Some(side) = msg.get("side").and_then(|v| v.as_str()) {
                let side_s = side.to_string();
                let _ = app.emit_to(
                    "main",
                    DEVTOOLS_DOCK_CHANGED_EVENT,
                    json!({ "tabId": tab_id, "dockSide": side_s }),
                );
            }
        }
        "setIsDocked" => {
            let is_docked = msg.get("isDocked").and_then(|v| v.as_bool()).unwrap_or(true);
            let side = if !is_docked {
                "undocked".to_string()
            } else {
                // Never hardcode "right": read the actual docked side from currentDockState pref
                app.try_state::<AppState>()
                    .and_then(|st| {
                        st.devtools.lock().ok().and_then(|dt| {
                            dt.prefs
                                .get("currentDockState")
                                .map(|v| v.trim_matches('"').to_string())
                                .filter(|s| matches!(s.as_str(), "right" | "bottom" | "left"))
                        })
                    })
                    .unwrap_or_else(|| "right".to_string())
            };
            let _ = app.emit_to(
                "main",
                DEVTOOLS_DOCK_CHANGED_EVENT,
                json!({ "tabId": tab_id, "dockSide": side }),
            );
        }
        "setPref" => {
            if let (Some(k), Some(v)) = (
                msg.get("name").and_then(|v| v.as_str()),
                msg.get("value").and_then(|v| v.as_str()),
            ) {
                if let Some(st) = app.try_state::<AppState>() {
                    if let Ok(mut dt) = st.devtools.lock() {
                        dt.prefs.insert(k.to_string(), v.to_string());
                        dt.save_prefs();
                    }
                }
            }
        }
        "removePref" => {
            if let Some(k) = msg.get("name").and_then(|v| v.as_str()) {
                if let Some(st) = app.try_state::<AppState>() {
                    if let Ok(mut dt) = st.devtools.lock() {
                        dt.prefs.remove(k);
                        dt.save_prefs();
                    }
                }
            }
        }
        "clearPrefs" => {
            if let Some(st) = app.try_state::<AppState>() {
                if let Ok(mut dt) = st.devtools.lock() {
                    dt.prefs.clear();
                    dt.save_prefs();
                }
            }
        }
        "openTab" => {
            if let Some(url) = msg.get("url").and_then(|v| v.as_str()) {
                if url.starts_with("http://") || url.starts_with("https://") {
                    let _ = app.emit_to("main", "par:devtools-open-url", json!({ "url": url }));
                }
            }
        }
        "save" => {
            let url_key = msg.get("url").and_then(|v| v.as_str()).unwrap_or("export.txt").to_string();
            let content = msg.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let default_name = url::Url::parse(&url_key)
                .ok()
                .and_then(|u| u.path_segments().and_then(|s| s.last()).map(|x| x.to_string()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "devtools-export.txt".to_string());
            let app_c = app.clone();
            let wvl_c = wv_label.clone();
            use tauri_plugin_dialog::DialogExt;
            app.dialog()
                .file()
                .set_file_name(&default_name)
                .save_file(move |file_path| {
                    if let Some(fp) = file_path.and_then(|p| p.into_path().ok()) {
                        if std::fs::write(&fp, content.as_bytes()).is_ok() {
                            post_to_devtools(
                                &app_c,
                                &wvl_c,
                                json!({
                                    "__parCtrl": "savedURL",
                                    "url": url_key,
                                    "fileSystemPath": fp.to_string_lossy()
                                })
                                .to_string(),
                            );
                            return;
                        }
                    }
                    post_to_devtools(
                        &app_c,
                        &wvl_c,
                        json!({ "__parCtrl": "canceledSaveURL", "url": url_key }).to_string(),
                    );
                });
        }
        _ => {}
    }
}

/// Opens (or focuses / switches panel in) native DevTools for a web tab.
pub async fn open_native_devtools(
    app: &AppHandle,
    tab_id: &str,
    rect: DevToolsRect,
    dock_side: &str,
    theme: DevToolsThemePayload,
    panel: Option<String>,
    action: Option<String>,
    inspect_point: Option<(f64, f64)>,
) -> Result<bool, String> {
    if tab_id == "main" || tab_id == "par-popover" || tab_id.starts_with("par-devtools-") {
        return Err("Developer tools work on websites.".into());
    }
    if app.get_webview(tab_id).is_none() {
        return Err("Developer tools work on websites.".into());
    }

    // Store latest theme
    let (already_open, prefs_snapshot) = {
        let state = app.state::<AppState>();
        let mut dt = state.devtools.lock().map_err(|_| "DevTools lock poisoned")?;
        dt.last_theme = theme.clone();
        (dt.sessions.contains_key(tab_id), dt.prefs.clone())
    };

    let wv_label = devtools_wv_label(tab_id);

    if already_open {
        // Update bounds/visibility and dispatch optional panel/action/theme
        set_native_devtools_bounds(app, tab_id, rect, dock_side, theme.corner_radius, true)?;
        post_to_devtools(
            app,
            &wv_label,
            json!({ "__parCtrl": "theme", "theme": theme }).to_string(),
        );
        if let Some(p) = panel {
            post_to_devtools(
                app,
                &wv_label,
                json!({ "__parCtrl": "showPanel", "panel": p }).to_string(),
            );
        }
        if let Some(act) = action.as_deref() {
            if act == "inspect" {
                post_to_devtools(app, &wv_label, json!({ "__parCtrl": "enterInspect" }).to_string());
            } else if act == "device" {
                post_to_devtools(app, &wv_label, json!({ "__parCtrl": "toggleDevice" }).to_string());
            }
        }
        if let Some((ix, iy)) = inspect_point {
            let own_sid = {
                let state = app.state::<AppState>();
                state
                    .devtools
                    .lock()
                    .ok()
                    .and_then(|dt| dt.sessions.get(tab_id).map(|s| s.own_session_id.clone()))
            };
            if let Some(sid) = own_sid {
                inspect_node_at_point(app, tab_id, &wv_label, &sid, ix, iy).await;
            }
        }
        return Ok(true);
    }

    let own_session_id = attach_isolated_devtools_session(app, tab_id).await?;
    let child_sessions = Arc::new(Mutex::new(HashSet::new()));
    let paused_sessions = Arc::new(Mutex::new(HashSet::new()));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let closed_flag = Arc::new(AtomicBool::new(false));
    let frontend_ready = Arc::new(AtomicBool::new(false));
    let pending_action = Arc::new(Mutex::new(action.clone()));
    let pending_inspect_point = Arc::new(Mutex::new(inspect_point));

    #[cfg(target_os = "windows")]
    let event_tokens = subscribe_tab_events(
        app,
        tab_id,
        wv_label.clone(),
        own_session_id.clone(),
        child_sessions.clone(),
        paused_sessions.clone(),
        paused_flag.clone(),
        closed_flag.clone(),
    )
    .await?;

    let init_script = build_host_init_script(
        &prefs_snapshot,
        &theme,
        dock_side,
        panel.as_deref(),
    );

    let url_str = format!("http://par-devtools.localhost/devtools_app.html?can_dock=true&dockSide={dock_side}");

    let target_window = if dock_side == "undocked" {
        ensure_undocked_window(app, tab_id)?
    } else {
        app.get_window("main")
            .ok_or_else(|| "Main window not found".to_string())?
    };

    let (pos, size) = if dock_side == "undocked" {
        let s = target_window
            .inner_size()
            .map(|sz| {
                let sf = target_window.scale_factor().unwrap_or(1.0);
                let w = (sz.width as f64 / sf).max(980.0);
                let h = (sz.height as f64 / sf).max(680.0);
                LogicalSize::new(w, h)
            })
            .unwrap_or_else(|_| LogicalSize::new(980.0, 680.0));
        (LogicalPosition::new(0.0, 0.0), s)
    } else {
        (
            LogicalPosition::new(rect.x, rect.y),
            LogicalSize::new(rect.width.max(320.0), rect.height.max(180.0)),
        )
    };

    // Start on about:blank so init script, WebMessage listener, and offline blocker
    // are 100% attached BEFORE navigating to devtools_app.html (zero startup race).
    let blank_url: url::Url = "about:blank".parse().unwrap();
    let builder = WebviewBuilder::new(wv_label.clone(), WebviewUrl::External(blank_url))
        .disable_drag_drop_handler()
        .background_color(if theme.theme == "light" {
            tauri::window::Color(246, 248, 252, 255)
        } else {
            tauri::window::Color(11, 15, 23, 255)
        });

    let wv = target_window
        .add_child(builder, pos, size)
        .map_err(|e| format!("Failed to create DevTools webview: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        use webview2_com::{
            AddScriptToExecuteOnDocumentCreatedCompletedHandler,
            WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
        };
        use windows_core::{Interface, HSTRING, PWSTR};

        let app_msg = app.clone();
        let tid_msg = tab_id.to_string();
        let wvl_msg = wv_label.clone();
        let script_h = HSTRING::from(init_script);
        let nav_url_h = HSTRING::from(url_str);

        let _ = wv.with_webview(move |platform_wv| unsafe {
            let Ok(core_wv) = platform_wv.controller().CoreWebView2() else {
                return;
            };
            if let Ok(settings) = core_wv.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(true);
                let _ = settings.SetAreDevToolsEnabled(false);
                let _ = settings.SetIsStatusBarEnabled(false);
            }

            // Offline isolation: block all non-par-devtools external network requests with real 403
            let all_filter = HSTRING::from("*");
            let _ = core_wv.AddWebResourceRequestedFilter(
                &all_filter,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
            let env_opt = core_wv
                .cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2>()
                .ok()
                .and_then(|wv2| wv2.Environment().ok());
            let mut res_tok = 0i64;
            let res_handler = WebResourceRequestedEventHandler::create(Box::new(
                move |_wv, args| {
                    let Some(args) = args else { return Ok(()); };
                    let Ok(req) = args.Request() else { return Ok(()); };
                    let mut uri_raw = PWSTR::null();
                    if req.Uri(&mut uri_raw).is_ok() && !uri_raw.is_null() {
                        let uri = uri_raw.to_string().unwrap_or_default();
                        windows::Win32::System::Com::CoTaskMemFree(Some(
                            uri_raw.0 as *const std::ffi::c_void,
                        ));
                        let allowed = uri.starts_with("http://par-devtools.localhost/")
                            || uri.starts_with("https://par-devtools.localhost/")
                            || uri.starts_with("par-devtools://")
                            || uri.starts_with("data:")
                            || uri.starts_with("blob:")
                            || uri.starts_with("about:");
                        if !allowed {
                            if let Some(ref env) = env_opt {
                                if let Ok(resp) = env.CreateWebResourceResponse(
                                    None,
                                    403,
                                    &HSTRING::from("Forbidden"),
                                    &HSTRING::from("Content-Type: text/plain"),
                                ) {
                                    let _ = args.SetResponse(&resp);
                                }
                            }
                        }
                    }
                    Ok(())
                },
            ));
            let _ = core_wv.add_WebResourceRequested(&res_handler, &mut res_tok);

            // Bidirectional WebMessage channel exclusively bound to this tab_id
            let accel_app = app_msg.clone();
            let mut msg_tok = 0i64;
            let msg_handler = WebMessageReceivedEventHandler::create(Box::new(
                move |_wv, args| {
                    let Some(args) = args else { return Ok(()); };
                    let mut raw = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut raw).is_ok() && !raw.is_null() {
                        let msg = raw.to_string().unwrap_or_default();
                        windows::Win32::System::Com::CoTaskMemFree(Some(
                            raw.0 as *const std::ffi::c_void,
                        ));
                        handle_frontend_message(
                            app_msg.clone(),
                            tid_msg.clone(),
                            wvl_msg.clone(),
                            msg,
                        );
                    }
                    Ok(())
                },
            ));
            let _ = core_wv.add_WebMessageReceived(&msg_handler, &mut msg_tok);

            // Attach shortcut handler inside DevTools webview so F12 / Ctrl+Shift+I/J/C/M work when focused
            {
                use webview2_com::Microsoft::Web::WebView2::Win32::{
                    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
                    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
                };
                use webview2_com::AcceleratorKeyPressedEventHandler;
                use windows::Win32::UI::Input::KeyboardAndMouse::{
                    GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
                };
                let mut acc_tok = 0i64;
                let acc_handler = AcceleratorKeyPressedEventHandler::create(Box::new(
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
                                    let action = if vk == 0x7B && !ctrl && !shift && !alt {
                                        Some("open-devtools")
                                    } else if ctrl && shift && !alt && vk == 0x49 {
                                        Some("open-devtools-alt")
                                    } else if ctrl && shift && !alt && vk == 0x4A {
                                        Some("open-quick-console")
                                    } else if ctrl && shift && !alt && vk == 0x43 {
                                        Some("inspect-element")
                                    } else if ctrl && shift && !alt && vk == 0x4D {
                                        Some("toggle-device-mode")
                                    } else {
                                        None
                                    };
                                    if let Some(act) = action {
                                        let _ = args.SetHandled(true);
                                        let _ = accel_app.emit(tabs::SHORTCUT_EVENT, act.to_string());
                                    }
                                }
                            }
                        }
                        Ok(())
                    },
                ));
                let _ = platform_wv.controller().add_AcceleratorKeyPressed(&acc_handler, &mut acc_tok);
            }

            // Inject InspectorFrontendHost BEFORE navigating to devtools_app.html
            let core_wv_nav = core_wv.clone();
            let nav_done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                move |_, _| {
                    let _ = core_wv_nav.Navigate(&nav_url_h);
                    Ok(())
                },
            ));
            let _ = core_wv.AddScriptToExecuteOnDocumentCreated(&script_h, &nav_done);
        });
    }

    if dock_side != "undocked" {
        let scale = target_window.scale_factor().unwrap_or(1.0);
        tabs::apply_rounded_region_to_webview(
            &wv,
            size.width,
            size.height,
            scale,
            theme.corner_radius,
            false,
        );
        tabs::raise_tab_above_devtools(app, tab_id);
    } else {
        let _ = wv.show();
        let _ = target_window.show();
        let _ = target_window.set_focus();
    }

    {
        let state = app.state::<AppState>();
        let mut dt = state.devtools.lock().map_err(|_| "DevTools lock poisoned")?;
        dt.sessions.insert(
            tab_id.to_string(),
            DevToolsSession {
                tab_id: tab_id.to_string(),
                webview_label: wv_label.clone(),
                own_session_id,
                child_sessions,
                paused_sessions,
                dock_side: dock_side.to_string(),
                undocked_window: if dock_side == "undocked" {
                    Some(undocked_win_label(tab_id))
                } else {
                    None
                },
                inspected_bounds: None,
                visible: true,
                paused: paused_flag,
                closed: closed_flag,
                frontend_ready,
                pending_action,
                pending_inspect_point,
                #[cfg(target_os = "windows")]
                event_tokens,
            },
        );
    }

    let _ = app.emit_to(
        "main",
        DEVTOOLS_STATE_EVENT,
        DevToolsStatePayload {
            tab_id: tab_id.to_string(),
            open: true,
            dock_side: dock_side.to_string(),
            paused: false,
            seq: next_devtools_seq(),
            inspected_bounds: None,
        },
    );

    Ok(true)
}

async fn inspect_node_at_point(
    app: &AppHandle,
    tab_id: &str,
    wv_label: &str,
    own_session_id: &str,
    x: f64,
    y: f64,
) {
    let sid = Some(own_session_id);
    let _ = call_tab_cdp_raw(app, tab_id, "DOM.enable", "{}", sid).await;
    let _ = call_tab_cdp_raw(app, tab_id, "Overlay.enable", "{}", sid).await;
    let params = json!({
        "x": x.round() as i64,
        "y": y.round() as i64,
        "includeUserAgentShadowDOM": false,
        "ignorePointerEventsNone": false
    });
    if let Ok(res_str) = call_tab_cdp_raw(
        app,
        tab_id,
        "DOM.getNodeForLocation",
        &params.to_string(),
        sid,
    )
    .await
    {
        if let Ok(v) = serde_json::from_str::<Value>(&res_str) {
            if let Some(backend_id) = v.get("backendNodeId").and_then(|n| n.as_i64()) {
                let ev = json!({
                    "method": "Overlay.inspectNodeRequested",
                    "params": { "backendNodeId": backend_id }
                });
                post_to_devtools(app, wv_label, ev.to_string());
            }
        }
    }
}

fn ensure_undocked_window(app: &AppHandle, tab_id: &str) -> Result<tauri::Window, String> {
    let _guard = undock_lock().lock().map_err(|_| "Undock lock poisoned")?;
    let win_label = undocked_win_label(tab_id);
    if let Some(w) = app.get_window(&win_label) {
        return Ok(w);
    }
    let w = tauri::window::WindowBuilder::new(app, &win_label)
        .title("Developer tools — Par")
        .inner_size(980.0, 680.0)
        .min_inner_size(420.0, 320.0)
        .build()
        .map_err(|e| format!("Failed to create undocked DevTools window: {e}"))?;

    let app_c = app.clone();
    let tid_c = tab_id.to_string();
    let wl_c = win_label.clone();
    w.on_window_event(move |ev| match ev {
        tauri::WindowEvent::Resized(sz) => {
            if let Some(win) = app_c.get_window(&wl_c) {
                let sf = win.scale_factor().unwrap_or(1.0);
                if let Some(wv) = app_c.get_webview(&devtools_wv_label(&tid_c)) {
                    let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
                    let _ = wv.set_size(LogicalSize::new(
                        (sz.width as f64 / sf).max(320.0),
                        (sz.height as f64 / sf).max(200.0),
                    ));
                }
            }
        }
        tauri::WindowEvent::CloseRequested { .. } => {
            let app_h = app_c.clone();
            let tid_h = tid_c.clone();
            tauri::async_runtime::spawn(async move {
                let _ = close_native_devtools(&app_h, &tid_h).await;
            });
        }
        _ => {}
    });

    Ok(w)
}

/// Reparents an existing live DevTools child WebView2 into or out of an undocked window
/// without reloading it (preserves Console, Network, and Breakpoint state!).
#[cfg(target_os = "windows")]
fn reparent_devtools_webview(
    app: &AppHandle,
    wv_label: &str,
    target_window: &tauri::Window,
) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    let raw_hwnd = target_window
        .hwnd()
        .map_err(|e| format!("Target HWND unavailable: {e}"))?
        .0 as isize;
    let Some(wv) = app.get_webview(wv_label) else {
        return Ok(());
    };
    wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();
        let _ = controller.SetParentWindow(HWND(raw_hwnd as *mut std::ffi::c_void));
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
fn reparent_devtools_webview(
    _app: &AppHandle,
    _wv_label: &str,
    _target_window: &tauri::Window,
) -> Result<(), String> {
    Ok(())
}

/// Updates bounds, dock side (including live undock/redock reparenting), rounded corners, and visibility.
pub fn set_native_devtools_bounds(
    app: &AppHandle,
    tab_id: &str,
    rect: DevToolsRect,
    dock_side: &str,
    corner_radius: f64,
    visible: bool,
) -> Result<(), String> {
    // Atomically transition dock_side & undocked_window under lock so concurrent bounds calls
    // can never race to create duplicate undocked windows.
    let (wv_label, prev_side, prev_undocked) = {
        let state = app.state::<AppState>();
        let mut dt = state.devtools.lock().map_err(|_| "DevTools lock poisoned")?;
        let Some(sess) = dt.sessions.get_mut(tab_id) else {
            return Ok(());
        };
        let prev_side = sess.dock_side.clone();
        let prev_undocked = sess.undocked_window.clone();
        sess.dock_side = dock_side.to_string();
        sess.visible = visible;
        if dock_side == "undocked" {
            sess.undocked_window = Some(undocked_win_label(tab_id));
        } else {
            sess.undocked_window = None;
        }
        (sess.webview_label.clone(), prev_side, prev_undocked)
    };

    let Some(wv) = app.get_webview(&wv_label) else {
        return Ok(());
    };

    // Handle dock <-> undock live reparenting without losing Console/Network/Breakpoint state
    if prev_side != dock_side {
        if dock_side == "undocked" {
            let win = ensure_undocked_window(app, tab_id)?;
            reparent_devtools_webview(app, &wv_label, &win)?;
            let sf = win.scale_factor().unwrap_or(1.0);
            if let Ok(sz) = win.inner_size() {
                let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
                let _ = wv.set_size(LogicalSize::new(
                    (sz.width as f64 / sf).max(320.0),
                    (sz.height as f64 / sf).max(200.0),
                ));
            }
            let _ = wv.show();
            let _ = win.set_focus();
        } else if prev_side == "undocked" {
            if let Some(main_win) = app.get_window("main") {
                reparent_devtools_webview(app, &wv_label, &main_win)?;
            }
            if let Some(wl) = prev_undocked {
                if let Some(old_win) = app.get_window(&wl) {
                    let _ = old_win.destroy();
                }
            }
            post_to_devtools(
                app,
                &wv_label,
                json!({ "__parCtrl": "setDockSide", "side": dock_side }).to_string(),
            );
        } else {
            // Docked side changed (e.g. AI panel forcing bottom or returning to right/left)
            post_to_devtools(
                app,
                &wv_label,
                json!({ "__parCtrl": "setDockSide", "side": dock_side }).to_string(),
            );
        }
    }

    if dock_side != "undocked" {
        if visible {
            let w = rect.width.max(320.0);
            let h = rect.height.max(180.0);
            let _ = wv.set_position(LogicalPosition::new(rect.x, rect.y));
            let _ = wv.set_size(LogicalSize::new(w, h));
            let scale = app
                .get_window("main")
                .and_then(|win| win.scale_factor().ok())
                .unwrap_or(1.0);
            tabs::apply_rounded_region_to_webview(&wv, w, h, scale, corner_radius, false);
            let _ = wv.show();
            tabs::raise_tab_above_devtools(app, tab_id);
        } else {
            let _ = wv.hide();
        }
    }

    Ok(())
}

/// Returns all currently open native DevTools sessions so a reloaded main UI hydrates cleanly.
pub fn list_open_devtools(app: &AppHandle) -> Vec<DevToolsStatePayload> {
    let Some(state) = app.try_state::<AppState>() else {
        return Vec::new();
    };
    let Ok(dt) = state.devtools.lock() else {
        return Vec::new();
    };
    let seq = next_devtools_seq();
    dt.sessions
        .values()
        .map(|s| DevToolsStatePayload {
            tab_id: s.tab_id.clone(),
            open: true,
            dock_side: s.dock_side.clone(),
            paused: s.paused.load(Ordering::Relaxed),
            seq,
            inspected_bounds: s.inspected_bounds.clone(),
        })
        .collect()
}

/// Destroys all undocked DevTools windows on app exit so none are orphaned.
pub fn close_all_undocked_windows(app: &AppHandle) {
    let labels: Vec<String> = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.devtools.lock().ok().map(|dt| {
                dt.sessions
                    .values()
                    .filter_map(|s| s.undocked_window.clone())
                    .collect()
            })
        })
        .unwrap_or_default();
    for wl in labels {
        if let Some(win) = app.get_window(&wl) {
            let _ = win.destroy();
        }
    }
}

/// Syncs Par's active theme & accent color live to all open native DevTools webviews.
pub fn sync_devtools_theme(app: &AppHandle, theme: DevToolsThemePayload) {
    let labels: Vec<String> = {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Ok(mut dt) = state.devtools.lock() else {
            return;
        };
        dt.last_theme = theme.clone();
        dt.sessions
            .values()
            .map(|s| s.webview_label.clone())
            .collect()
    };
    let msg = json!({ "__parCtrl": "theme", "theme": theme }).to_string();
    for label in labels {
        post_to_devtools(app, &label, msg.clone());
    }
}

/// Hides all docked DevTools webviews except `active_tab_id` (called on tab/workspace switch).
pub fn sync_devtools_active_tab(app: &AppHandle, active_tab_id: Option<&str>) {
    let items: Vec<(String, String, bool)> = {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Ok(dt) = state.devtools.lock() else {
            return;
        };
        dt.sessions
            .values()
            .filter(|s| s.dock_side != "undocked")
            .map(|s| {
                let show = active_tab_id.map(|a| a == s.tab_id).unwrap_or(false);
                (s.tab_id.clone(), s.webview_label.clone(), show)
            })
            .collect()
    };
    for (tid, label, show) in items {
        if let Some(wv) = app.get_webview(&label) {
            if show {
                let _ = wv.show();
                tabs::raise_tab_above_devtools(app, &tid);
            } else {
                let _ = wv.hide();
            }
        }
    }
}

/// Non-blocking close for `close_tab` / `sleep_tab`: destroys DevTools views immediately and
/// runs the 1-second-capped session detach in the background so a crashed tab NEVER hangs close.
pub fn close_native_devtools_fast(app: &AppHandle, tab_id: &str) {
    let sess_opt = app
        .try_state::<AppState>()
        .and_then(|st| st.devtools.lock().ok().and_then(|mut dt| dt.sessions.remove(tab_id)));
    let Some(sess) = sess_opt else {
        return;
    };
    teardown_devtools_session_views(app, tab_id, &sess);
    let child_sids: Vec<String> = sess
        .child_sessions
        .lock()
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    let own_sid = sess.own_session_id;
    let app_d = app.clone();
    let tid_d = tab_id.to_string();
    tauri::async_runtime::spawn(async move {
        let _ = tokio::time::timeout(Duration::from_secs(1), async move {
            for csid in child_sids {
                let p = json!({ "sessionId": csid }).to_string();
                let _ = call_tab_cdp_raw(&app_d, &tid_d, "Target.detachFromTarget", &p, None).await;
            }
            let p = json!({ "sessionId": own_sid }).to_string();
            let _ = call_tab_cdp_raw(&app_d, &tid_d, "Target.detachFromTarget", &p, None).await;
        })
        .await;
    });
}

fn teardown_devtools_session_views(app: &AppHandle, tab_id: &str, sess: &DevToolsSession) {
    sess.closed.store(true, Ordering::Relaxed);

    #[cfg(target_os = "windows")]
    unsubscribe_tab_events(app, tab_id, sess.event_tokens.clone());

    if let Some(wv) = app.get_webview(&sess.webview_label) {
        let _ = wv.close();
    }
    if let Some(ref wl) = sess.undocked_window {
        if let Some(win) = app.get_window(wl) {
            let _ = win.destroy();
        }
    }

    let _ = app.emit_to(
        "main",
        DEVTOOLS_STATE_EVENT,
        DevToolsStatePayload {
            tab_id: tab_id.to_string(),
            open: false,
            dock_side: sess.dock_side.clone(),
            paused: false,
            seq: next_devtools_seq(),
            inspected_bounds: None,
        },
    );
}

/// Cleanly closes native DevTools for a tab: detaches its isolated CDP session (capped at 1 s
/// total so a crashed/unresponsive tab can never hang close), unsubscribes all WebView2 event
/// tokens, and destroys the DevTools child webview and undocked window.
pub async fn close_native_devtools(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    let sess_opt = {
        let state = app.state::<AppState>();
        let mut dt = state.devtools.lock().map_err(|_| "DevTools lock poisoned")?;
        dt.sessions.remove(tab_id)
    };
    let Some(sess) = sess_opt else {
        return Ok(());
    };

    teardown_devtools_session_views(app, tab_id, &sess);

    // Detach the isolated session (and any child sessions if still attached) within a 1-second total budget.
    let child_sids: Vec<String> = sess
        .child_sessions
        .lock()
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    let own_sid = sess.own_session_id;
    let app_d = app.clone();
    let tid_d = tab_id.to_string();
    let _ = tokio::time::timeout(Duration::from_secs(1), async move {
        for csid in child_sids {
            let p = json!({ "sessionId": csid }).to_string();
            let _ = call_tab_cdp_raw(&app_d, &tid_d, "Target.detachFromTarget", &p, None).await;
        }
        let p = json!({ "sessionId": own_sid }).to_string();
        let _ = call_tab_cdp_raw(&app_d, &tid_d, "Target.detachFromTarget", &p, None).await;
    })
    .await;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_handler_blocks_path_traversal() {
        let resp = handle_devtools_protocol_request("http://par-devtools.localhost/../../etc/passwd");
        assert_eq!(resp.status(), 403);
    }

    #[test]
    fn lockfile_metadata_is_embedded() {
        let info = bundle_info();
        assert_eq!(info["revision"], "1739871");
        assert_eq!(info["license"], "BSD-3-Clause");
        assert_eq!(
            info["sha256"],
            "52b5f9f1b1b7900be9d6cabb9ac6a2d917f811e79b17c1ddaa9b55725b014092"
        );
    }
}
