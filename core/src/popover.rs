use crate::commands::AppState;
use crate::glass::{self, GlassBackdrop, GLASS_MARGIN};
use crate::tabs::now_ms;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

static POPOVER_CREATE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn popover_create_lock() -> &'static Mutex<()> {
    POPOVER_CREATE_LOCK.get_or_init(|| Mutex::new(()))
}

pub const POPOVER_LABEL: &str = "par-popover";
pub const POPOVER_SHOW_EVENT: &str = "par:popover-show";
pub const POPOVER_CLEAR_EVENT: &str = "par:popover-clear";
pub const POPOVER_RECT_EVENT: &str = "par:popover-rect";
pub const POPOVER_ACTION_EVENT: &str = "par:popover-action";
pub const POPOVER_CLOSED_EVENT: &str = "par:popover-closed";
pub const WEB_CONTEXT_MENU_EVENT: &str = "par:web-context-menu";

#[derive(Default)]
pub struct PopoverState {
    pub open: bool,
    pub visible: bool,
    pub open_gen: u64,
    pub current_id: Option<String>,
    pub no_focus: bool,
    pub last_closed_ms: u64,
    pub last_closed_id: Option<String>,
    pub pending_payload: Option<serde_json::Value>,
    pub last_glass: Option<GlassBackdrop>,
    pub place: Option<(f64, f64)>,
    pub ready: bool,
    pub last_seq: u64,
    pub last_seq_epoch: Option<String>,
    pub popover_hwnd: isize,
}

/// Pure decision rule for honest blur handling: a delayed `LostFocus` closes the popover
/// only if the same opening (`open_gen`) is still open in focused mode AND either keyboard
/// focus is truly outside the popover window or Par is no longer the foreground window.
pub fn should_close_on_blur(
    open: bool,
    no_focus: bool,
    current_gen: u64,
    observed_gen: u64,
    focus_inside_popover: bool,
    par_is_foreground: bool,
) -> bool {
    if !open || no_focus || observed_gen == 0 || current_gen != observed_gen {
        return false;
    }
    !par_is_foreground || !focus_inside_popover
}

/// Checks whether an incoming `(seq, seq_epoch)` is stale relative to `pop`.
/// When `seq_epoch` changes (e.g. after a reload or crash recovery of Par's main window),
/// the incoming sequence is treated as fresh even if its number is lower than the previous epoch's.
pub fn is_stale_popover_seq(
    pop: &PopoverState,
    seq: u64,
    seq_epoch: Option<&str>,
    allow_equal: bool,
) -> bool {
    if let Some(ep) = seq_epoch {
        if pop.last_seq_epoch.as_deref() != Some(ep) {
            return false;
        }
    }
    if allow_equal {
        seq < pop.last_seq
    } else {
        seq <= pop.last_seq
    }
}

pub fn record_popover_seq(pop: &mut PopoverState, seq: u64, seq_epoch: Option<&str>) {
    if let Some(ep) = seq_epoch {
        if pop.last_seq_epoch.as_deref() != Some(ep) {
            pop.last_seq_epoch = Some(ep.to_string());
        }
    }
    pop.last_seq = seq;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopoverActionPayload {
    pub id: String,
    pub action_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopoverClosedPayload {
    pub id: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebContextMenuPayload {
    pub tab_id: String,
    pub x: f64,
    pub y: f64,
    pub kind: String,
    pub has_link: bool,
    pub link_uri: String,
    pub link_text: String,
    pub has_source: bool,
    pub source_uri: String,
    pub has_selection: bool,
    pub selection_text: String,
    pub is_editable: bool,
    pub page_uri: String,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

#[cfg(target_os = "windows")]
pub fn disable_default_context_menu(wv: &tauri::Webview) {
    let _ = wv.with_webview(|platform_wv| unsafe {
        if let Ok(core_wv) = platform_wv.controller().CoreWebView2() {
            if let Ok(settings) = core_wv.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                #[cfg(not(debug_assertions))]
                let _ = settings.SetAreDevToolsEnabled(false);
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn disable_default_context_menu(_wv: &tauri::Webview) {}

#[cfg(target_os = "windows")]
fn raise_popover(wv: &tauri::Webview, focus: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    let _ = wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();
        let mut hwnd = windows::Win32::Foundation::HWND::default();
        if controller.ParentWindow(&mut hwnd).is_ok() && !hwnd.0.is_null() {
            let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            if !focus {
                flags |= SWP_NOACTIVATE;
            }
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, flags);
        }
    });
    if focus {
        let _ = wv.set_focus();
    }
}

#[cfg(not(target_os = "windows"))]
fn raise_popover(wv: &tauri::Webview, focus: bool) {
    if focus {
        let _ = wv.set_focus();
    }
}

#[cfg(target_os = "windows")]
fn query_focus_state(app: &AppHandle) -> (bool, bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild, GUITHREADINFO,
    };

    let Some(main_win) = app.get_window("main") else {
        return (false, false);
    };
    let Ok(main_raw) = main_win.hwnd() else {
        return (false, false);
    };
    let main_hwnd = HWND(main_raw.0);
    let popover_hwnd_raw = app
        .try_state::<AppState>()
        .and_then(|st| st.popover.lock().ok().map(|p| p.popover_hwnd))
        .unwrap_or(0);

    unsafe {
        let fg = GetForegroundWindow();
        let par_is_foreground = fg == main_hwnd;
        if !par_is_foreground {
            return (false, false);
        }
        if popover_hwnd_raw == 0 {
            return (false, true);
        }
        let popover_hwnd = HWND(popover_hwnd_raw as *mut std::ffi::c_void);
        let tid = GetWindowThreadProcessId(main_hwnd, None);
        let mut gi = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut gi).is_ok() {
            let foc = gi.hwndFocus;
            let focus_inside = !foc.0.is_null()
                && (foc == popover_hwnd || IsChild(popover_hwnd, foc).as_bool());
            (focus_inside, true)
        } else {
            (false, true)
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn query_focus_state(_app: &AppHandle) -> (bool, bool) {
    (false, true)
}

#[cfg(target_os = "windows")]
fn attach_popover_hooks(wv: &tauri::Webview, app: AppHandle) {
    use webview2_com::{FocusChangedEventHandler, ProcessFailedEventHandler};

    let focus_app = app.clone();
    let crash_app = app.clone();
    let hwnd_app = app;
    let _ = wv.with_webview(move |platform_wv| unsafe {
        let controller = platform_wv.controller();
        let mut parent_hwnd = windows::Win32::Foundation::HWND::default();
        if controller.ParentWindow(&mut parent_hwnd).is_ok() && !parent_hwnd.0.is_null() {
            if let Some(st) = hwnd_app.try_state::<AppState>() {
                if let Ok(mut pop) = st.popover.lock() {
                    pop.popover_hwnd = parent_hwnd.0 as isize;
                }
            }
        }
        if let Ok(core_wv) = controller.CoreWebView2() {
            if let Ok(settings) = core_wv.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                #[cfg(not(debug_assertions))]
                let _ = settings.SetAreDevToolsEnabled(false);
            }
            let mut pf_token = 0i64;
            let pf_handler = ProcessFailedEventHandler::create(Box::new(move |_wv, _args| {
                let handle = crash_app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(st) = handle.try_state::<AppState>() {
                        if let Ok(mut pop) = st.popover.lock() {
                            pop.open = false;
                            pop.visible = false;
                            pop.no_focus = false;
                            pop.ready = false;
                            pop.popover_hwnd = 0;
                            pop.current_id = None;
                            pop.pending_payload = None;
                            pop.last_glass = None;
                            pop.place = None;
                        }
                    }
                    if let Some(dead) = handle.get_webview(POPOVER_LABEL) {
                        let _ = dead.close();
                    }
                });
                Ok(())
            }));
            let _ = core_wv.add_ProcessFailed(&pf_handler, &mut pf_token);
        }
        let mut token = 0i64;
        let handler = FocusChangedEventHandler::create(Box::new(move |_ctrl, _args| {
            let observed = focus_app
                .try_state::<AppState>()
                .and_then(|st| {
                    st.popover
                        .lock()
                        .ok()
                        .map(|p| (p.open, p.visible, p.no_focus, p.open_gen))
                })
                .unwrap_or((false, false, true, 0));
            let (was_open, was_visible, was_no_focus, observed_gen) = observed;
            if !was_open || !was_visible || was_no_focus || observed_gen == 0 {
                return Ok(());
            }
            let handle = focus_app.clone();
            tauri::async_runtime::spawn(async move {
                // Wait briefly so transient WebView2 LostFocus during first load/activation
                // settles before checking true Win32 keyboard focus & foreground window.
                tokio::time::sleep(Duration::from_millis(40)).await;
                let (still_open, is_no_focus, current_gen) = handle
                    .try_state::<AppState>()
                    .and_then(|st| {
                        st.popover.lock().ok().map(|p| (p.open, p.no_focus, p.open_gen))
                    })
                    .unwrap_or((false, true, 0));
                if !still_open || is_no_focus || current_gen != observed_gen {
                    return;
                }
                let (focus_inside, par_fg) = query_focus_state(&handle);
                if should_close_on_blur(
                    still_open,
                    is_no_focus,
                    current_gen,
                    observed_gen,
                    focus_inside,
                    par_fg,
                ) {
                    hide_popover_if_gen(&handle, observed_gen, "blur");
                }
            });
            Ok(())
        }));
        let _ = controller.add_LostFocus(&handler, &mut token);
    });
}

#[cfg(not(target_os = "windows"))]
fn attach_popover_hooks(_wv: &tauri::Webview, _app: AppHandle) {}

pub fn reveal_popover_if_gen(app: &AppHandle, expected_gen: u64) {
    let (no_focus, place) = {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Ok(mut pop) = state.popover.lock() else {
            return;
        };
        if !pop.open || pop.open_gen != expected_gen || pop.visible {
            return;
        }
        pop.visible = true;
        (pop.no_focus, pop.place)
    };

    if let Some(wv) = app.get_webview(POPOVER_LABEL) {
        if let Some((x, y)) = place {
            let _ = wv.set_position(LogicalPosition::new(x, y));
        }
        let _ = wv.show();
        raise_popover(&wv, !no_focus);
    }
}

/// Closes page context menus when the underlying web page scrolls.
pub fn hide_page_popover(app: &AppHandle) {
    let is_page_menu = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.popover.lock().ok().map(|p| {
                p.open
                    && p.current_id
                        .as_deref()
                        .map(|id| id.starts_with("ctx-"))
                        .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if is_page_menu {
        hide_popover_internal(app, "scroll");
    }
}

pub fn hide_popover_if_gen(app: &AppHandle, expected_gen: u64, reason: &str) {
    let closed_id = {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Ok(mut pop) = state.popover.lock() else {
            return;
        };
        if !pop.open || pop.open_gen != expected_gen {
            return;
        }
        pop.open = false;
        pop.visible = false;
        pop.no_focus = false;
        let id = pop.current_id.take();
        pop.last_closed_id = id.clone();
        pop.last_closed_ms = now_ms();
        pop.pending_payload = None;
        pop.last_glass = None;
        pop.place = None;
        id
    };

    if let Some(wv) = app.get_webview(POPOVER_LABEL) {
        let _ = wv.hide();
    }
    let _ = app.emit_to(POPOVER_LABEL, POPOVER_CLEAR_EVENT, ());
    let _ = app.emit_to(
        "main",
        POPOVER_CLOSED_EVENT,
        PopoverClosedPayload {
            id: closed_id,
            reason: reason.to_string(),
        },
    );
}

pub fn hide_popover_internal(app: &AppHandle, reason: &str) {
    hide_popover_with_seq(app, reason, None, None, None);
}

pub(crate) fn should_hide_popover_for_id(
    current_id: Option<&str>,
    expected_id: Option<&str>,
) -> bool {
    match expected_id {
        Some(target) => current_id == Some(target),
        None => true,
    }
}

pub fn hide_popover_with_seq(
    app: &AppHandle,
    reason: &str,
    seq: Option<u64>,
    seq_epoch: Option<&str>,
    expected_id: Option<&str>,
) {
    let closed_id = {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Ok(mut pop) = state.popover.lock() else {
            return;
        };
        if let Some(s) = seq {
            if is_stale_popover_seq(&pop, s, seq_epoch, true) {
                return;
            }
            record_popover_seq(&mut pop, s, seq_epoch);
        }
        if !pop.open || !should_hide_popover_for_id(pop.current_id.as_deref(), expected_id) {
            return;
        }
        pop.open = false;
        pop.visible = false;
        pop.no_focus = false;
        let id = pop.current_id.take();
        pop.last_closed_id = id.clone();
        pop.last_closed_ms = now_ms();
        pop.pending_payload = None;
        pop.last_glass = None;
        pop.place = None;
        id
    };

    if let Some(wv) = app.get_webview(POPOVER_LABEL) {
        let _ = wv.hide();
    }
    let _ = app.emit_to(POPOVER_LABEL, POPOVER_CLEAR_EVENT, ());
    if reason == "escape" || reason == "select" {
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.set_focus();
        }
    }
    let _ = app.emit_to(
        "main",
        POPOVER_CLOSED_EVENT,
        PopoverClosedPayload {
            id: closed_id,
            reason: reason.to_string(),
        },
    );
}

/// Pre-warms the shared popover webview ahead of time, hidden and unfocused off-screen,
/// right after the main window finishes loading so the first user menu never suffers
/// lazy WebView2 startup lag or spurious creation-time focus loss.
pub fn prewarm_popover_webview(app: &AppHandle) {
    let Ok(_guard) = popover_create_lock().lock() else {
        return;
    };
    if app.get_webview(POPOVER_LABEL).is_some() {
        return;
    }
    let already_open = app
        .try_state::<AppState>()
        .and_then(|st| st.popover.lock().ok().map(|p| p.open))
        .unwrap_or(false);
    if already_open {
        return;
    }
    let Some(main_window) = app.get_window("main") else {
        return;
    };

    let builder = WebviewBuilder::new(
        POPOVER_LABEL,
        WebviewUrl::App("index.html?popover=1".into()),
    )
    .focused(false)
    .disable_drag_drop_handler()
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0));

    if let Ok(wv) = main_window.add_child(
        builder,
        LogicalPosition::new(-2000.0, -2000.0),
        LogicalSize::new(140.0, 48.0),
    ) {
        let _ = wv.hide();
        attach_popover_hooks(&wv, app.clone());
    }
}

fn ensure_popover_webview(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<tauri::Webview, String> {
    let _guard = popover_create_lock()
        .lock()
        .map_err(|_| "Popover create lock poisoned".to_string())?;
    if let Some(existing) = app.get_webview(POPOVER_LABEL) {
        return Ok(existing);
    }

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let builder = WebviewBuilder::new(
        POPOVER_LABEL,
        WebviewUrl::App("index.html?popover=1".into()),
    )
    .focused(false)
    .disable_drag_drop_handler()
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0));

    let wv = main_window
        .add_child(
            builder,
            LogicalPosition::new(x - GLASS_MARGIN, y - GLASS_MARGIN),
            LogicalSize::new(width.max(120.0) + GLASS_MARGIN * 2.0, height.max(48.0) + GLASS_MARGIN * 2.0),
        )
        .map_err(|e| format!("Failed to create popover webview: {e}"))?;

    let _ = wv.hide();
    attach_popover_hooks(&wv, app.clone());
    Ok(wv)
}

fn clamp_rect_to_main(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (f64, f64, f64, f64, f64) {
    let margin = 8.0;
    let (win_w, win_h, scale) = app
        .get_window("main")
        .map(|win| {
            let scale = win.scale_factor().unwrap_or(1.0);
            let size = win
                .inner_size()
                .map(|s| (s.width as f64 / scale, s.height as f64 / scale))
                .unwrap_or((1320.0, 860.0));
            (size.0, size.1, scale)
        })
        .unwrap_or((1320.0, 860.0, 1.0));

    let clamped_w = width.max(140.0).min((win_w - margin * 2.0).max(140.0));
    let clamped_h = height.max(44.0).min((win_h - margin * 2.0).max(44.0));
    let clamped_x = x.clamp(margin, (win_w - clamped_w - margin).max(margin));
    let clamped_y = y.clamp(margin, (win_h - clamped_h - margin).max(margin));
    (clamped_x, clamped_y, clamped_w, clamped_h, scale)
}

pub async fn show_popover_internal(
    app: &AppHandle,
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    mut payload: serde_json::Value,
    no_focus: bool,
    seq: Option<u64>,
    seq_epoch: Option<&str>,
) -> Result<bool, String> {
    if let Some(s) = seq {
        let Some(state) = app.try_state::<AppState>() else {
            return Err("AppState missing".into());
        };
        let pop = state
            .popover
            .lock()
            .map_err(|_| "Popover lock poisoned".to_string())?;
        if is_stale_popover_seq(&pop, s, seq_epoch, false) {
            return Ok(false);
        }
    }

    if !no_focus {
        let (should_close_instead, suppress_reopen) = {
            let Some(state) = app.try_state::<AppState>() else {
                return Err("AppState missing".into());
            };
            let pop = state
                .popover
                .lock()
                .map_err(|_| "Popover lock poisoned".to_string())?;
            let is_new_epoch = seq_epoch.is_some() && pop.last_seq_epoch.as_deref() != seq_epoch;
            let toggle_off = !is_new_epoch && pop.open && pop.current_id.as_deref() == Some(id.as_str());
            let recent_same = !is_new_epoch
                && !pop.open
                && pop.last_closed_id.as_deref() == Some(id.as_str())
                && now_ms().saturating_sub(pop.last_closed_ms) < 260;
            (toggle_off, recent_same)
        };

        if should_close_instead {
            hide_popover_with_seq(app, "toggle", seq, seq_epoch, None);
            return Ok(false);
        }
        if suppress_reopen {
            return Ok(false);
        }
    }

    let (was_open, same_id, already_visible, cached_glass) = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.popover.lock().ok().map(|p| {
                let same = p.current_id.as_deref() == Some(id.as_str());
                (p.open, same, p.visible, if p.open && same { p.last_glass.clone() } else { None })
            })
        })
        .unwrap_or((false, false, false, None));

    let reduce_transparency = payload
        .get("reduceTransparency")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let glass_strength = payload
        .get("glassStrength")
        .and_then(|v| v.as_f64())
        .unwrap_or(75.0);
    let use_solid = reduce_transparency || glass_strength <= 0.0 || glass::system_prefers_solid();

    let swapping_menu = was_open && !same_id;
    if swapping_menu {
        if let Some(wv) = app.get_webview(POPOVER_LABEL) {
            let _ = wv.hide();
        }
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(mut pop) = state.popover.lock() {
                pop.visible = false;
                pop.last_glass = None;
            }
        }
        let _ = app.emit_to(POPOVER_LABEL, POPOVER_CLEAR_EVENT, ());
        // Allow DWM to composite one frame without the previous menu before capturing.
        tokio::time::sleep(Duration::from_millis(24)).await;
    }

    let backdrop: Option<GlassBackdrop> = if use_solid {
        None
    } else if was_open && same_id && cached_glass.is_some() {
        cached_glass
    } else {
        #[cfg(target_os = "windows")]
        {
            let cap_params = app.get_window("main").and_then(|win| {
                let hwnd = win.hwnd().ok()?.0 as isize;
                let size = win.inner_size().ok()?;
                let scale = win.scale_factor().unwrap_or(1.0);
                Some((hwnd, size.width as i32, size.height as i32, scale))
            });
            if let Some((hwnd, w, h, scale)) = cap_params {
                tokio::task::spawn_blocking(move || {
                    glass::capture_window_backdrop(hwnd, w, h, scale)
                })
                .await
                .ok()
                .flatten()
            } else {
                None
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    };

    let (cx, cy, cw, ch, _scale) = clamp_rect_to_main(app, x, y, width, height);
    let wv = ensure_popover_webview(app, cx, cy, cw, ch)?;

    let (open_gen, keep_visible) = {
        let Some(state) = app.try_state::<AppState>() else {
            return Err("AppState missing".into());
        };
        let mut pop = state
            .popover
            .lock()
            .map_err(|_| "Popover lock poisoned".to_string())?;
        if let Some(s) = seq {
            if is_stale_popover_seq(&pop, s, seq_epoch, false) {
                return Ok(false);
            }
            record_popover_seq(&mut pop, s, seq_epoch);
        }
        let gen = pop.open_gen.wrapping_add(1).max(1);
        pop.open = true;
        pop.open_gen = gen;
        pop.no_focus = no_focus;
        pop.current_id = Some(id);
        pop.last_glass = backdrop.clone();
        let stay_vis = was_open && same_id && already_visible;
        pop.visible = stay_vis;
        pop.place = Some((cx - GLASS_MARGIN, cy - GLASS_MARGIN));

        if let Some(obj) = payload.as_object_mut() {
            obj.insert("openGen".into(), serde_json::json!(gen));
            obj.insert("height".into(), serde_json::json!(ch));
            if let Some(ref b) = backdrop {
                obj.insert(
                    "glass".into(),
                    serde_json::json!({
                        "src": b.src,
                        "w": b.w,
                        "h": b.h,
                        "x": cx,
                        "y": cy,
                    }),
                );
            } else {
                obj.remove("glass");
            }
        }

        pop.pending_payload = Some(payload.clone());
        (gen, stay_vis)
    };

    if keep_visible {
        let _ = wv.set_position(LogicalPosition::new(cx - GLASS_MARGIN, cy - GLASS_MARGIN));
    } else {
        let _ = wv.set_position(LogicalPosition::new(-4000.0, -4000.0));
    }
    let _ = wv.set_size(LogicalSize::new(
        cw + GLASS_MARGIN * 2.0,
        ch + GLASS_MARGIN * 2.0,
    ));
    if !keep_visible {
        let _ = wv.show();
    }
    let _ = app.emit_to(POPOVER_LABEL, POPOVER_SHOW_EVENT, payload);

    if keep_visible {
        raise_popover(&wv, !no_focus);
    } else {
        // Fallback reveal in case the popover webview is still finishing initial load.
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            reveal_popover_if_gen(&handle, open_gen);
        });
    }
    Ok(true)
}

pub fn resize_popover_internal(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(pop) = state.popover.lock() {
            if !pop.open {
                return Ok(());
            }
        }
    }
    let Some(wv) = app.get_webview(POPOVER_LABEL) else {
        return Ok(());
    };
    let (cx, cy, cw, ch, _scale) = clamp_rect_to_main(app, x, y, width, height);
    let _ = app.emit_to(
        POPOVER_LABEL,
        POPOVER_RECT_EVENT,
        serde_json::json!({ "x": cx, "y": cy, "w": cw, "h": ch }),
    );
    let is_visible = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.popover.lock().ok().map(|mut p| {
                p.place = Some((cx - GLASS_MARGIN, cy - GLASS_MARGIN));
                p.visible
            })
        })
        .unwrap_or(true);
    if is_visible {
        let _ = wv.set_position(LogicalPosition::new(cx - GLASS_MARGIN, cy - GLASS_MARGIN));
    }
    let _ = wv.set_size(LogicalSize::new(
        cw + GLASS_MARGIN * 2.0,
        ch + GLASS_MARGIN * 2.0,
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_seq_resets_across_epoch_reload_and_blocks_stale_in_same_epoch() {
        let mut pop = PopoverState::default();

        // First page load: epoch "page-1", seq 1..5
        assert!(!is_stale_popover_seq(&pop, 1, Some("page-1"), false));
        record_popover_seq(&mut pop, 1, Some("page-1"));
        assert!(!is_stale_popover_seq(&pop, 5, Some("page-1"), false));
        record_popover_seq(&mut pop, 5, Some("page-1"));

        // Stale open (seq 3 <= 5) and stale close (seq 4 < 5) in same epoch are rejected
        assert!(is_stale_popover_seq(&pop, 3, Some("page-1"), false));
        assert!(is_stale_popover_seq(&pop, 5, Some("page-1"), false));
        assert!(is_stale_popover_seq(&pop, 4, Some("page-1"), true));
        assert!(!is_stale_popover_seq(&pop, 5, Some("page-1"), true));

        // Main window reloads: new epoch "page-2", counter restarts at 1 -> must NOT be stale
        assert!(!is_stale_popover_seq(&pop, 1, Some("page-2"), false));
        record_popover_seq(&mut pop, 1, Some("page-2"));
        assert_eq!(pop.last_seq, 1);
        assert_eq!(pop.last_seq_epoch.as_deref(), Some("page-2"));

        // Within "page-2", seq 2 succeeds and seq 1 is stale
        assert!(!is_stale_popover_seq(&pop, 2, Some("page-2"), false));
        record_popover_seq(&mut pop, 2, Some("page-2"));
        assert!(is_stale_popover_seq(&pop, 1, Some("page-2"), false));
    }

    #[test]
    fn honest_blur_requires_same_gen_and_real_outside_focus() {
        // Spurious LostFocus while keyboard focus is still inside the popover and Par is foreground -> stay open
        assert!(!should_close_on_blur(true, false, 1, 1, true, true));
        // Real click outside popover inside Par -> close
        assert!(should_close_on_blur(true, false, 1, 1, false, true));
        // Switching to another app (Par not foreground) -> close even if internal focus hadn't moved yet
        assert!(should_close_on_blur(true, false, 1, 1, true, false));
        assert!(should_close_on_blur(true, false, 1, 1, false, false));
        // Late LostFocus from earlier opening (gen 1) after newer opening (gen 2) -> never close
        assert!(!should_close_on_blur(true, false, 2, 1, false, true));
        assert!(!should_close_on_blur(true, false, 2, 1, false, false));
        // no_focus mode (address bar suggestions) -> never close on popover LostFocus
        assert!(!should_close_on_blur(true, true, 3, 3, false, true));
        // Already closed -> false
        assert!(!should_close_on_blur(false, false, 3, 3, false, true));
    }

    #[test]
    fn scoped_close_ignores_mismatched_popover_id() {
        assert!(should_hide_popover_for_id(Some("address-suggest"), Some("address-suggest")));
        assert!(!should_hide_popover_for_id(Some("ctx-1"), Some("address-suggest")));
        assert!(!should_hide_popover_for_id(None, Some("address-suggest")));
        assert!(should_hide_popover_for_id(Some("ctx-1"), None));
    }
}
