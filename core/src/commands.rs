use crate::ai::{self, awareness::{self, ChatTurnInput}, AiProviderKind, AiProviderStatus};
use crate::calendar::{self, CalendarEvent, CalendarSource, CalendarStore};
use crate::downloads::{self, DownloadItem, DownloadStore};
use crate::home::{HomeStore, HomeStoreData};
use crate::icon::{self, WindowIconHandles};
use crate::keychain;
use crate::popover::{self, PopoverActionPayload, PopoverState};
use crate::settings::{
    self, ParSettings, SettingsLoadResponse, SettingsStore, SETTINGS_CHANGED_EVENT,
};
use crate::tabs::{self, NavigatePlan, TabInfo, TabKind, TabManager, ViewportRect};
use crate::workspaces::{
    self, TabGroup, Workspace, WorkspaceAppearance, WorkspaceStatePayload, WorkspaceStore,
    WORKSPACES_UPDATED_EVENT,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::task::AbortHandle;

pub struct AppState {
    pub tabs: Mutex<TabManager>,
    pub settings: Mutex<SettingsStore>,
    pub workspaces: Mutex<WorkspaceStore>,
    pub home: Mutex<HomeStore>,
    pub calendar: Mutex<CalendarStore>,
    pub downloads: Mutex<DownloadStore>,
    pub visits: Mutex<crate::visits::VisitsStore>,
    pub last_closed_group: Mutex<Option<(TabGroup, Vec<TabInfo>)>>,
    pub active_ai_tasks: Mutex<HashMap<String, AbortHandle>>,
    pub act_tasks: Mutex<ai::act_engine::ActTaskManager>,
    pub popover: Mutex<PopoverState>,
    pub window_icons: Mutex<WindowIconHandles>,
    pub devtools: Mutex<crate::devtools::DevToolsManager>,
}

impl Default for AppState {
    fn default() -> Self {
        let settings_store = SettingsStore::load();
        let data_dir = settings_store.data_dir.clone();
        let ws_store = WorkspaceStore::load(data_dir.clone(), &settings_store.current);
        let home_store = HomeStore::load_from_dir(data_dir.clone());
        let cal_store = CalendarStore::load_from_dir(data_dir.clone());
        let dl_store = DownloadStore::load_from_dir(data_dir.clone());
        let devtools_mgr = crate::devtools::DevToolsManager::load(&data_dir);
        let visits_store = crate::visits::VisitsStore::new(data_dir);
        let mut tab_mgr = TabManager::default();
        tab_mgr.set_active_workspace_id(ws_store.file.active_workspace_id.clone());
        Self {
            tabs: Mutex::new(tab_mgr),
            settings: Mutex::new(settings_store),
            workspaces: Mutex::new(ws_store),
            home: Mutex::new(home_store),
            calendar: Mutex::new(cal_store),
            downloads: Mutex::new(dl_store),
            visits: Mutex::new(visits_store),
            last_closed_group: Mutex::new(None),
            active_ai_tasks: Mutex::new(HashMap::new()),
            act_tasks: Mutex::new(ai::act_engine::ActTaskManager::default()),
            popover: Mutex::new(PopoverState::default()),
            window_icons: Mutex::new(WindowIconHandles::default()),
            devtools: Mutex::new(devtools_mgr),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabContextInput {
    pub id: Option<String>,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContextInput {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub version: String,
    pub data_dir: String,
    pub awake_tabs: usize,
    pub sleeping_tabs: usize,
    pub total_tabs: usize,
    pub memory_mb: u64,
}

fn schedule_debounced_settings_save(app: AppHandle, seq: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        if let Some(state) = app.try_state::<AppState>() {
            let to_save = state.settings.lock().ok().and_then(|s| {
                if s.save_seq == seq {
                    Some((s.data_dir.clone(), s.current.clone()))
                } else {
                    None
                }
            });
            if let Some((dir, current)) = to_save {
                let _ = settings::save_settings_to_dir(&dir, &current);
            }
        }
    });
}

pub fn persist_session_now(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let dir = state
            .settings
            .lock()
            .ok()
            .map(|s| s.data_dir.clone())
            .unwrap_or_else(settings::par_data_dir);
        let session = state.tabs.lock().ok().map(|m| m.to_saved_session());
        if let Some(sess) = session {
            let _ = settings::save_session_to_dir(&dir, &sess);
        }
    }
}

#[cfg(target_os = "windows")]
fn current_process_memory_mb() -> u64 {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok()
        {
            return (pmc.WorkingSetSize as u64) / (1024 * 1024);
        }
    }
    0
}

#[cfg(not(target_os = "windows"))]
fn current_process_memory_mb() -> u64 {
    0
}

// --- Settings commands ---

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<SettingsLoadResponse, String> {
    let store = state.settings.lock().map_err(|_| "Lock poisoned".to_string())?;
    Ok(SettingsLoadResponse {
        settings: store.current.clone(),
        damaged_recovered: store.damaged_recovered,
        data_dir: store.data_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub async fn patch_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: serde_json::Value,
) -> Result<ParSettings, String> {
    let ai_default_patched = patch.pointer("/ai/defaultProvider").is_some();
    let (next, seq) = {
        let mut store = state.settings.lock().map_err(|_| "Lock poisoned".to_string())?;
        let next = settings::apply_settings_patch(&store.current, &patch)?;
        store.current = next.clone();
        store.save_seq += 1;
        (next, store.save_seq)
    };
    schedule_debounced_settings_save(app.clone(), seq);
    tabs::apply_webview2_settings_all(&app, &next);
    let _ = app.emit(SETTINGS_CHANGED_EVENT, &next);
    if ai_default_patched {
        let _ = app.emit("par://default-ai-changed", &next.ai.default_provider);
    }
    Ok(next)
}

#[tauri::command]
pub async fn reset_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    section: Option<String>,
) -> Result<ParSettings, String> {
    let (next, seq) = {
        let mut store = state.settings.lock().map_err(|_| "Lock poisoned".to_string())?;
        let next = settings::reset_settings_section(&store.current, section.as_deref());
        store.current = next.clone();
        store.save_seq += 1;
        (next, store.save_seq)
    };
    schedule_debounced_settings_save(app.clone(), seq);
    tabs::apply_webview2_settings_all(&app, &next);
    let _ = app.emit(SETTINGS_CHANGED_EVENT, &next);
    Ok(next)
}

#[tauri::command]
pub async fn export_settings(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let clean = {
        let store = state.settings.lock().map_err(|_| "Lock poisoned".to_string())?;
        settings::sanitize_for_export(&store.current)
    };
    settings::atomic_write_json(&PathBuf::from(path), &clean)
}

#[tauri::command]
pub async fn import_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<ParSettings, String> {
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("Could not read file: {e}"))?;
    let parsed: ParSettings =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid settings file: {e}"))?;
    let (next, seq) = {
        let mut store = state.settings.lock().map_err(|_| "Lock poisoned".to_string())?;
        // Never import custom executable paths from an external file without re-picking
        let mut clean = settings::sanitize_for_export(&parsed);
        clean.ai.binary_paths = store.current.ai.binary_paths.clone();
        store.current = clean.clone();
        store.save_seq += 1;
        (clean, store.save_seq)
    };
    schedule_debounced_settings_save(app.clone(), seq);
    tabs::apply_webview2_settings_all(&app, &next);
    let _ = app.emit(SETTINGS_CHANGED_EVENT, &next);
    Ok(next)
}

#[tauri::command]
pub async fn get_system_stats(state: State<'_, AppState>) -> Result<SystemStats, String> {
    let data_dir = state
        .settings
        .lock()
        .map(|s| s.data_dir.to_string_lossy().to_string())
        .unwrap_or_default();
    let tabs = state.tabs.lock().map(|m| m.list()).unwrap_or_default();
    let awake_tabs = tabs
        .iter()
        .filter(|t| t.kind == TabKind::Web && !t.sleeping)
        .count();
    let sleeping_tabs = tabs
        .iter()
        .filter(|t| t.kind == TabKind::Web && t.sleeping)
        .count();
    Ok(SystemStats {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir,
        awake_tabs,
        sleeping_tabs,
        total_tabs: tabs.len(),
        memory_mb: current_process_memory_mb(),
    })
}

#[tauri::command]
pub async fn clear_browsing_data(
    app: AppHandle,
    state: State<'_, AppState>,
    time_range: String,
    data_kinds: Vec<String>,
    workspace_id: Option<String>,
    scope: Option<String>,
) -> Result<(), String> {
    let data_dir = state
        .settings
        .lock()
        .ok()
        .map(|s| s.data_dir.clone())
        .unwrap_or_else(settings::par_data_dir);
    let clear_all = scope.as_deref() == Some("all");

    let target_profiles: Vec<(Option<[u8; 16]>, String)> = {
        let ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        if clear_all {
            ws.distinct_profiles()?
        } else {
            let target_ws = workspace_id.unwrap_or_else(|| ws.file.active_workspace_id.clone());
            let pid = ws.resolve_profile_id_strict(&target_ws)?;
            let pkey = ws.profile_key_for_workspace(&target_ws);
            vec![(pid, pkey)]
        }
    };

    let raw_profiles: Vec<Option<[u8; 16]>> = target_profiles.iter().map(|(p, _)| *p).collect();
    tabs::clear_webview2_browsing_data_for_profiles(&app, &raw_profiles, &time_range, &data_kinds)
        .await?;

    let clear_history = data_kinds.iter().any(|k| k == "history");
    if clear_history {
        let since_ms = crate::visits::time_range_to_since_ms(&time_range);
        if let Ok(mut vs) = state.visits.lock() {
            if clear_all {
                vs.clear_all(since_ms);
            } else {
                for (_, pkey) in &target_profiles {
                    vs.clear_for_profile(pkey, since_ms);
                }
            }
        }
        let _ = app.emit_to("main", "visits:changed", ());
    }

    if clear_all {
        workspaces::clear_all_favicons(&data_dir);
    } else {
        for (_, pkey) in &target_profiles {
            workspaces::clear_favicons_for_profile(&data_dir, pkey);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn get_site_zooms(state: State<'_, AppState>) -> Result<HashMap<String, f64>, String> {
    Ok(state
        .tabs
        .lock()
        .map(|m| m.site_zooms())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn clear_site_zoom(
    app: AppHandle,
    state: State<'_, AppState>,
    site: String,
) -> Result<HashMap<String, f64>, String> {
    let affected = state
        .tabs
        .lock()
        .map(|mut m| m.clear_site_zoom(&site))
        .unwrap_or_default();
    for id in affected {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.set_zoom(1.0);
        }
    }
    Ok(state
        .tabs
        .lock()
        .map(|m| m.site_zooms())
        .unwrap_or_default())
}

// --- AI commands ---

#[tauri::command]
pub async fn detect_ai_providers() -> Vec<AiProviderStatus> {
    ai::detect_all_providers().await
}

#[tauri::command]
pub async fn list_saved_api_key_vendors() -> Vec<String> {
    ai::cli::saved_api_key_vendors()
}

#[tauri::command]
pub async fn list_ai_models(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<ai::models::AiModelEntry>, String> {
    let data_dir = state
        .settings
        .lock()
        .ok()
        .map(|s| s.data_dir.clone())
        .unwrap_or_else(settings::par_data_dir);
    Ok(ai::models::list_ai_models(data_dir, force_refresh.unwrap_or(false)).await)
}

#[tauri::command]
pub async fn get_ai_catalog() -> Result<Vec<ai::models::AiCatalogItem>, String> {
    Ok(ai::models::ai_catalog())
}

#[tauri::command]
pub async fn test_ai_provider(
    state: State<'_, AppState>,
    provider: AiProviderKind,
    api_vendor: Option<String>,
) -> Result<String, String> {
    let pkey = format!("{provider:?}").to_ascii_lowercase();
    let opts = state
        .settings
        .lock()
        .ok()
        .map(|s| ai::AiRunOptions {
            model: s.current.ai.models.get(&pkey).cloned().filter(|v| !v.trim().is_empty()),
            effort: None,
            binary_path: s.current.ai.binary_paths.get(&pkey).cloned().filter(|v| !v.trim().is_empty()),
        })
        .unwrap_or_default();
    ai::run_prompt(
        provider,
        "Reply with exactly: Par AI connection OK.".into(),
        api_vendor,
        opts,
    )
    .await
}

#[tauri::command]
pub async fn ask_ai(
    state: State<'_, AppState>,
    provider: AiProviderKind,
    prompt: String,
    context_title: Option<String>,
    context_url: Option<String>,
    api_vendor: Option<String>,
    model: Option<String>,
    effort: Option<String>,
) -> Result<String, String> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("Prompt cannot be empty".into());
    }

    let full_prompt = match (context_title, context_url) {
        (Some(title), Some(url)) if !url.is_empty() => format!(
            "Active browser tab context:\nTitle: {title}\nURL: {url}\n\nUser request:\n{trimmed}"
        ),
        _ => trimmed.to_string(),
    };

    let pkey = format!("{provider:?}").to_ascii_lowercase();
    let opts = state
        .settings
        .lock()
        .ok()
        .map(|s| ai::AiRunOptions {
            model: model.or_else(|| s.current.ai.models.get(&pkey).cloned()).filter(|v| !v.trim().is_empty()),
            effort,
            binary_path: s.current.ai.binary_paths.get(&pkey).cloned().filter(|v| !v.trim().is_empty()),
        })
        .unwrap_or_default();

    ai::run_prompt(provider, full_prompt, api_vendor, opts).await
}

#[tauri::command]
pub async fn ask_ai_stream(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    provider: AiProviderKind,
    prompt: String,
    tabs: Vec<TabContextInput>,
    files: Vec<FileContextInput>,
    history: Option<Vec<ChatTurnInput>>,
    tell_open_tabs: Option<bool>,
    api_vendor: Option<String>,
    model: Option<String>,
    effort: Option<String>,
) -> Result<(), String> {
    let trimmed = prompt.trim().to_string();
    if trimmed.is_empty() {
        return Err("Prompt cannot be empty".into());
    }

    let ai_cfg = state
        .settings
        .lock()
        .ok()
        .map(|s| s.current.ai.clone())
        .unwrap_or_default();

    let app_clone = app.clone();
    let req_id_clone = request_id.clone();

    let handle = tauri::async_runtime::spawn(async move {
        let mut content_blocks = Vec::new();
        let max_chars = ai_cfg.page_text_limit.clamp(2000, 24000) as usize;
        let include_open_tabs = tell_open_tabs.unwrap_or(ai_cfg.tell_open_tabs);

        let attached_tab_ids: Vec<String> = tabs
            .iter()
            .filter_map(|t| t.id.clone())
            .collect();
        let mut has_attached_page = false;

        for tab in tabs {
            if tab.url.is_empty() || tab.url.starts_with("par://") {
                continue;
            }
            if ai_cfg
                .never_read_sites
                .iter()
                .any(|pat| tabs::host_matches_pattern(&tab.url, pat))
            {
                content_blocks.push(format!(
                    "<PAGE title=\"{}\" url=\"{}\" note=\"page reading disabled by user for this site\" />",
                    tab.title.replace('"', "'"),
                    tab.url
                ));
                continue;
            }

            let mut live_text = None;
            let mut was_sleeping = true;

            if let Some(tid) = tab.id.as_deref() {
                was_sleeping = app_clone
                    .try_state::<AppState>()
                    .and_then(|st| st.tabs.lock().ok().map(|m| m.is_tab_sleeping(tid)))
                    .unwrap_or(true);
                if !was_sleeping {
                    live_text = tabs::read_live_tab_excerpt(&app_clone, tid, max_chars).await;
                }
            }

            if let Some(text) = live_text {
                has_attached_page = true;
                let clipped_note = if text.chars().count() >= max_chars {
                    format!("clipped at {max_chars} chars")
                } else {
                    "full".into()
                };
                content_blocks.push(format!(
                    "<PAGE title=\"{}\" url=\"{}\" source=\"live\" scope=\"{}\">\n{}\n</PAGE>",
                    tab.title.replace('"', "'"),
                    tab.url,
                    clipped_note,
                    text
                ));
            } else if was_sleeping {
                if let Some(text) = ai::fetch_page_excerpt(&tab.url, max_chars).await {
                    has_attached_page = true;
                    content_blocks.push(format!(
                        "<PAGE title=\"{}\" url=\"{}\" source=\"sleeping-public-fetch\">\n{}\n</PAGE>",
                        tab.title.replace('"', "'"),
                        tab.url,
                        text
                    ));
                }
            }
        }

        let mut attached_file_meta = Vec::new();
        for file in files {
            let was_clipped = file.content.chars().count() > 16000;
            let clipped: String = file.content.chars().take(16000).collect();
            attached_file_meta.push((file.name.clone(), was_clipped));
            content_blocks.push(format!(
                "<FILE name=\"{}\" scope=\"{}\">\n{}\n</FILE>",
                file.name.replace('"', "'"),
                if was_clipped { "clipped" } else { "full" },
                clipped
            ));
        }

        let (all_tabs, active_zoom, active_ws_id) = app_clone
            .try_state::<AppState>()
            .and_then(|st| {
                st.tabs.lock().ok().map(|m| {
                    let ws = m.active_workspace_id();
                    let list = m.tabs_in_workspace(&ws);
                    let z = list
                        .iter()
                        .find(|t| t.active)
                        .map(|t| m.zoom_for_url(&t.url))
                        .unwrap_or(1.0);
                    (list, z, ws)
                })
            })
            .unwrap_or_default();

        let active_web_tab = all_tabs
            .iter()
            .find(|t| t.active && t.kind == TabKind::Web && !t.sleeping)
            .cloned();
        let workspace_consented = ai_cfg
            .act_consented_workspaces
            .iter()
            .any(|w| w == &active_ws_id);
        let tab_url_allowed = active_web_tab
            .as_ref()
            .map(|t| ai::act_engine::is_url_allowed_for_acting(&t.url, &ai_cfg.never_read_sites).is_ok())
            .unwrap_or(false);
        let can_act_on_page = provider == AiProviderKind::Claude
            && ai_cfg.let_par_act
            && workspace_consented
            && tab_url_allowed;

        let abilities = awareness::build_abilities_registry_with_act(
            has_attached_page,
            !attached_file_meta.is_empty(),
            include_open_tabs,
            can_act_on_page,
        );
        let pkey = format!("{provider:?}").to_ascii_lowercase();
        let chosen_model = model
            .clone()
            .or_else(|| ai_cfg.models.get(&pkey).cloned())
            .filter(|v| !v.trim().is_empty());
        let binary_path = ai_cfg
            .binary_paths
            .get(&pkey)
            .cloned()
            .filter(|v| !v.trim().is_empty());
        let run_opts = ai::AiRunOptions {
            model: chosen_model.clone(),
            effort: effort.clone().filter(|v| !v.trim().is_empty()),
            binary_path,
        };
        let system_prompt = awareness::build_system_prompt(
            provider,
            api_vendor.as_deref(),
            chosen_model.as_deref(),
            &ai_cfg,
            &abilities,
        );
        let browser_state = awareness::build_browser_state_block(
            &all_tabs,
            &attached_tab_ids,
            &attached_file_meta,
            active_zoom,
            include_open_tabs,
        );
        let history_block = awareness::format_conversation_history(
            history.as_deref().unwrap_or(&[]),
            12_000,
        );

        let mut body_parts = vec![browser_state];
        if !history_block.is_empty() {
            body_parts.push(history_block);
        }
        if !content_blocks.is_empty() {
            body_parts.push(content_blocks.join("\n\n"));
        }
        body_parts.push(format!("USER MESSAGE\n{trimmed}"));
        let full_prompt = body_parts.join("\n\n");

        let run_res = if can_act_on_page {
            if let Some(tab) = active_web_tab {
                ai::act_engine::run_claude_with_page_tools(
                    app_clone.clone(),
                    req_id_clone.clone(),
                    tab.id,
                    active_ws_id,
                    trimmed.clone(),
                    full_prompt,
                    system_prompt,
                    run_opts.model,
                    run_opts.effort,
                    run_opts.binary_path,
                    ai_cfg.never_read_sites.clone(),
                )
                .await
            } else {
                ai::run_stream(
                    app_clone.clone(),
                    req_id_clone.clone(),
                    provider,
                    full_prompt,
                    Some(system_prompt),
                    api_vendor,
                    run_opts,
                )
                .await
            }
        } else {
            ai::run_stream(
                app_clone.clone(),
                req_id_clone.clone(),
                provider,
                full_prompt,
                Some(system_prompt),
                api_vendor,
                run_opts,
            )
            .await
        };

        match run_res {
            Ok(()) => ai::emit_done(&app_clone, &req_id_clone),
            Err(err) => ai::emit_error(&app_clone, &req_id_clone, err),
        }

        if let Some(st) = app_clone.try_state::<AppState>() {
            if let Ok(mut map) = st.active_ai_tasks.lock() {
                map.remove(&req_id_clone);
            }
        }
    });

    if let Ok(mut map) = state.active_ai_tasks.lock() {
        map.insert(request_id, handle.inner().abort_handle());
    }
    Ok(())
}

#[tauri::command]
pub async fn cancel_ai(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
) -> Result<(), String> {
    if let Ok(mut act_mgr) = state.act_tasks.lock() {
        act_mgr.stop_current(&app, "Stopped by user.");
    }
    if let Ok(mut map) = state.active_ai_tasks.lock() {
        if let Some(abort_handle) = map.remove(&request_id) {
            abort_handle.abort();
            ai::emit_done(&app, &request_id);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn act_respond_approval(
    state: State<'_, AppState>,
    task_id: String,
    approved: bool,
    question_id: Option<String>,
) -> Result<(), String> {
    let task = state
        .act_tasks
        .lock()
        .ok()
        .and_then(|m| m.current.clone())
        .filter(|t| t.task_id == task_id)
        .ok_or_else(|| "No matching active task".to_string())?;
    if let Ok(mut g) = task.pending_approval.lock() {
        let matches = match (g.as_ref(), question_id.as_deref()) {
            (Some((cur_qid, _)), Some(req_qid)) => cur_qid == req_qid,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if matches {
            if let Some((_, tx)) = g.take() {
                let _ = tx.send(approved);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn act_respond_your_turn(
    state: State<'_, AppState>,
    task_id: String,
    action: String,
    question_id: Option<String>,
) -> Result<(), String> {
    let task = state
        .act_tasks
        .lock()
        .ok()
        .and_then(|m| m.current.clone())
        .filter(|t| t.task_id == task_id)
        .ok_or_else(|| "No matching active task".to_string())?;
    let mut matched = false;
    if let Ok(mut g) = task.pending_your_turn.lock() {
        let ok = match (g.as_ref(), question_id.as_deref()) {
            (Some((cur_qid, _)), Some(req_qid)) => cur_qid == req_qid,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if ok {
            if let Some((_, tx)) = g.take() {
                matched = true;
                if action == "stop" {
                    task.stopped_by_user
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = task.cancel_tx.send(true);
                }
                let _ = tx.send(action.clone());
            }
        }
    }
    if !matched && action == "stop" && question_id.is_none() {
        task.stopped_by_user
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = task.cancel_tx.send(true);
    }
    Ok(())
}

#[tauri::command]
pub async fn act_respond_choice(
    state: State<'_, AppState>,
    task_id: String,
    choice: String,
    question_id: Option<String>,
) -> Result<(), String> {
    let task = state
        .act_tasks
        .lock()
        .ok()
        .and_then(|m| m.current.clone())
        .filter(|t| t.task_id == task_id)
        .ok_or_else(|| "No matching active task".to_string())?;
    if let Ok(mut g) = task.pending_choice.lock() {
        let matches = match (g.as_ref(), question_id.as_deref()) {
            (Some((cur_qid, _)), Some(req_qid)) => cur_qid == req_qid,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if matches {
            if let Some((_, tx)) = g.take() {
                let _ = tx.send(choice);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn act_pause_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let task = state
        .act_tasks
        .lock()
        .ok()
        .and_then(|m| m.current.clone())
        .filter(|t| t.task_id == task_id)
        .ok_or_else(|| "No matching active task".to_string())?;
    task.paused.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = app.emit(
        ai::act_engine::ACT_EVENT,
        ai::act_engine::ActEventPayload {
            task_id: task.task_id.clone(),
            tab_id: task.tab_id.clone(),
            kind: "paused".into(),
            question_id: None,
            label: None,
            status: Some("paused".into()),
            reason: Some("user_paused".into()),
            message: Some("Paused.".into()),
            verb: None,
            site_url: None,
            values: None,
            options: None,
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn act_resume_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let task = state
        .act_tasks
        .lock()
        .ok()
        .and_then(|m| m.current.clone())
        .filter(|t| t.task_id == task_id)
        .ok_or_else(|| "No matching active task".to_string())?;
    // Bring task tab back to foreground if user switched away
    let _ = switch_tab(app.clone(), state.clone(), task.tab_id.clone()).await;
    ai::page_act::reset_user_touched(&app, &task.tab_id).await;
    task.paused.store(false, std::sync::atomic::Ordering::SeqCst);
    task.resume_notify.notify_waiters();
    let _ = app.emit(
        ai::act_engine::ACT_EVENT,
        ai::act_engine::ActEventPayload {
            task_id: task.task_id.clone(),
            tab_id: task.tab_id.clone(),
            kind: "resumed".into(),
            question_id: None,
            label: None,
            status: Some("running".into()),
            reason: None,
            message: None,
            verb: None,
            site_url: None,
            values: None,
            options: None,
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn act_stop_task(
    app: AppHandle,
    state: State<'_, AppState>,
    _task_id: String,
) -> Result<(), String> {
    if let Ok(mut mgr) = state.act_tasks.lock() {
        mgr.stop_current(&app, "Stopped by user.");
    }
    Ok(())
}

#[tauri::command]
pub async fn save_provider_api_key(provider: String, api_key: String) -> Result<(), String> {
    keychain::save_api_key(&provider, &api_key)
}

#[tauri::command]
pub async fn delete_provider_api_key(provider: String) -> Result<(), String> {
    keychain::delete_api_key(&provider)
}

// --- Tab commands ---

#[tauri::command]
pub async fn list_tabs(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<TabInfo>, String> {
    let needs_restore = state
        .tabs
        .lock()
        .map(|m| !m.is_session_restored() && m.list().is_empty())
        .unwrap_or(false);

    if needs_restore {
        let (dir, general, tabs_cfg) = state
            .settings
            .lock()
            .map(|s| {
                (
                    s.data_dir.clone(),
                    s.current.general.clone(),
                    s.current.tabs.clone(),
                )
            })
            .unwrap_or_else(|_| {
                (
                    settings::par_data_dir(),
                    Default::default(),
                    Default::default(),
                )
            });

        let mut spawn_web: Option<(TabInfo, ViewportRect, bool, f64)> = None;

        if general.on_start == "restore" {
            let sess = settings::load_session_from_dir(&dir);
            if !sess.tabs.is_empty() {
                let (valid_ws, active_ws_id, recovered_ws_id) = {
                    let mut ws = state
                        .workspaces
                        .lock()
                        .map_err(|_| "Lock poisoned".to_string())?;
                    let valid = ws.valid_workspace_ids();
                    let active = ws.file.active_workspace_id.clone();
                    let has_orphan = sess.tabs.iter().any(|t| {
                        let wid = t
                            .workspace_id
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(workspaces::DEFAULT_WORKSPACE_ID);
                        !valid.contains(wid)
                    });
                    let rec = if has_orphan {
                        ws.ensure_recovered_workspace().ok()
                    } else {
                        None
                    };
                    (valid, active, rec)
                };
                let mut used_recovered = false;
                if let Ok(mut mgr) = state.tabs.lock() {
                    let (active_web, rec_used) = mgr.restore_session_tabs(
                        &sess,
                        &valid_ws,
                        &active_ws_id,
                        recovered_ws_id.as_deref(),
                        tabs::now_ms(),
                    );
                    used_recovered = rec_used;
                    if let Some(active_web) = active_web {
                        let plan = mgr.prepare_switch_tab(&active_web.id);
                        let z = mgr.zoom_for_url(&active_web.url);
                        spawn_web = Some((active_web, plan.viewport, plan.overlay_open, z));
                    }
                }
                if used_recovered {
                    if let Ok(ws) = state.workspaces.lock() {
                        let _ = app.emit(WORKSPACES_UPDATED_EVENT, ws.payload());
                    }
                }
            }
        } else if general.on_start == "urls" && !general.startup_urls.is_empty() {
            if let Ok(mut mgr) = state.tabs.lock() {
                mgr.mark_session_restored();
                for (i, u) in general.startup_urls.iter().enumerate() {
                    if u.trim().is_empty() {
                        continue;
                    }
                    let plan = mgr.prepare_create_tab_with_settings(
                        u,
                        None,
                        &general,
                        &tabs_cfg,
                        tabs::now_ms(),
                    );
                    if i == 0 {
                        spawn_web = Some((plan.tab, plan.viewport, plan.overlay_open, plan.zoom_level));
                    } else {
                        mgr.revert_wake_to_sleeping(&plan.tab.id);
                    }
                }
            }
        }

        // Default to opening Home tab if nothing restored in the active workspace
        if let Ok(mut mgr) = state.tabs.lock() {
            mgr.mark_session_restored();
            let active_ws = mgr.active_workspace_id();
            if mgr.tabs_in_workspace(&active_ws).is_empty() {
                mgr.open_internal_tab(TabKind::Home, "par://home");
            }
        }

        if let Some((tab, vp, overlay, zoom)) = spawn_web {
            if tabs::spawn_tab_webview(&app, &tab, vp, overlay, zoom).is_err() {
                if let Ok(mut mgr) = state.tabs.lock() {
                    mgr.revert_wake_to_sleeping(&tab.id);
                }
            }
        }
    }

    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn open_internal_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: TabKind,
    url: String,
) -> Result<Vec<TabInfo>, String> {
    let hide_ids = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        let (_tab, hides) = mgr.open_internal_tab(kind, &url);
        hides
    };
    for id in hide_ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.hide();
        }
    }
    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn toggle_pin_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let list = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.toggle_pin(&id)
    };
    persist_session_now(&app);
    Ok(list)
}

#[tauri::command]
pub async fn create_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    typed: Option<bool>,
) -> Result<Vec<TabInfo>, String> {
    let trimmed = url.trim();
    if trimmed == "par://home" || trimmed.is_empty() {
        return open_internal_tab(app, state, TabKind::Home, "par://home".into()).await;
    }
    if trimmed.starts_with("par://settings") {
        return open_internal_tab(app, state, TabKind::Settings, trimmed.to_string()).await;
    }
    if trimmed == "par://downloads" {
        return open_internal_tab(app, state, TabKind::Downloads, "par://downloads".into()).await;
    }

    let (general, tabs_cfg) = state
        .settings
        .lock()
        .map(|s| (s.current.general.clone(), s.current.tabs.clone()))
        .unwrap_or_default();

    let plan = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.prepare_create_tab_with_settings(&url, None, &general, &tabs_cfg, tabs::now_ms())
    };

    if typed.unwrap_or(false) {
        if let Ok(mut vs) = state.visits.lock() {
            vs.mark_pending_typed(&plan.tab.id);
        }
    }

    for id in plan.hide_ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.hide();
        }
    }

    if let Err(err) = tabs::spawn_tab_webview(
        &app,
        &plan.tab,
        plan.viewport,
        plan.overlay_open,
        plan.zoom_level,
    ) {
        let restore_id = state
            .tabs
            .lock()
            .ok()
            .and_then(|mut mgr| mgr.rollback_tab(&plan.tab.id, plan.prev_active_id.as_deref()));
        if let Some(rid) = restore_id {
            if let Some(wv) = app.get_webview(&rid) {
                let _ = wv.show();
            }
        }
        return Err(err);
    }

    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn switch_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    popover::hide_popover_internal(&app, "tab-switch");
    crate::devtools::sync_devtools_active_tab(&app, Some(&id));
    let plan = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.prepare_switch_tab(&id)
    };

    for hid in plan.hide_ids {
        if let Some(wv) = app.get_webview(&hid) {
            let _ = wv.hide();
        }
    }
    if let Some(show_id) = plan.show_id {
        if let Some(wv) = app.get_webview(&show_id) {
            let _ = wv.show();
        }
    }
    if let Some(tab) = plan.wake_tab {
        if let Err(err) = tabs::spawn_tab_webview(
            &app,
            &tab,
            plan.viewport,
            plan.overlay_open,
            plan.zoom_level,
        ) {
            if let Ok(mut mgr) = state.tabs.lock() {
                mgr.revert_wake_to_sleeping(&tab.id);
            }
            return Err(err);
        }
    }

    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn navigate_active_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    typed: Option<bool>,
) -> Result<Vec<TabInfo>, String> {
    let trimmed = url.trim();
    if trimmed == "par://home" {
        return open_internal_tab(app, state, TabKind::Home, "par://home".into()).await;
    }
    if trimmed.starts_with("par://settings") {
        return open_internal_tab(app, state, TabKind::Settings, trimmed.to_string()).await;
    }
    if trimmed == "par://downloads" {
        return open_internal_tab(app, state, TabKind::Downloads, "par://downloads".into()).await;
    }

    let existing_active = {
        let mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.has_active_tab()
    };

    if !existing_active {
        return create_tab(app, state, url, typed).await;
    }

    let general = state
        .settings
        .lock()
        .map(|s| s.current.general.clone())
        .unwrap_or_default();

    let plan = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.prepare_navigate_active(&url, &general)?
    };

    let is_typed = typed.unwrap_or(false);
    match plan {
        NavigatePlan::OpenNewWebTab(normalized) => {
            return create_tab(app, state, normalized, Some(is_typed)).await;
        }
        NavigatePlan::WakeOrSpawnWeb {
            tab,
            hide_ids,
            viewport,
            overlay_open,
            zoom_level,
        } => {
            if is_typed {
                if let Ok(mut vs) = state.visits.lock() {
                    vs.mark_pending_typed(&tab.id);
                }
            }
            for hid in hide_ids {
                if let Some(wv) = app.get_webview(&hid) {
                    let _ = wv.hide();
                }
            }
            if let Err(err) = tabs::spawn_tab_webview(&app, &tab, viewport, overlay_open, zoom_level)
            {
                if let Ok(mut mgr) = state.tabs.lock() {
                    mgr.revert_wake_to_sleeping(&tab.id);
                }
                return Err(err);
            }
        }
        NavigatePlan::NavigateExisting {
            id,
            url: parsed,
            zoom_level,
        } => {
            if is_typed {
                if let Ok(mut vs) = state.visits.lock() {
                    vs.mark_pending_typed(&id);
                }
            }
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.set_zoom(zoom_level);
                wv.navigate(parsed).map_err(|e| e.to_string())?;
            }
        }
    }

    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn close_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    crate::devtools::close_native_devtools_fast(&app, &id);
    // Closing a pinned tab with Ctrl+W puts it to sleep and keeps the tile
    let pinned_info = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.tab_by_id(&id))
        .filter(|t| t.pinned);
    if let Some(pin) = pinned_info {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.close();
        }
        let next_id = {
            let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
            let ws_tabs = mgr.tabs_in_workspace(&pin.workspace_id);
            let next = if pin.active {
                ws_tabs
                    .iter()
                    .find(|t| t.id != id && !t.pinned)
                    .or_else(|| ws_tabs.iter().find(|t| t.id != id))
                    .map(|t| t.id.clone())
            } else {
                None
            };
            mgr.revert_wake_to_sleeping(&id);
            next
        };
        if let Some(nid) = next_id {
            return switch_tab(app, state, nid).await;
        }
        if pin.active {
            return open_internal_tab(app, state, TabKind::Home, "par://home".into()).await;
        }
        persist_session_now(&app);
        return Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default());
    }

    if let Some(wv) = app.get_webview(&id) {
        let _ = wv.close();
    }
    let after_close = state
        .settings
        .lock()
        .map(|s| s.current.tabs.after_close.clone())
        .unwrap_or_else(|_| "neighbour".into());
    let next_to_activate = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.remove_tab_with_policy(&id, &after_close)
    };
    if let Some(next_id) = next_to_activate {
        return switch_tab(app, state, next_id).await;
    }
    // Closing the last tab in the active workspace opens Home in that workspace
    let ws_empty = state
        .tabs
        .lock()
        .map(|m| m.tabs_in_workspace(&m.active_workspace_id()).is_empty())
        .unwrap_or(false);
    if ws_empty {
        return open_internal_tab(app, state, TabKind::Home, "par://home".into()).await;
    }
    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn reopen_closed_tab(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<TabInfo>, String> {
    let url = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.pop_closed_url()
    };
    if let Some(url) = url {
        return create_tab(app, state, url, None).await;
    }
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn sleep_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    crate::devtools::close_native_devtools_fast(&app, &id);
    let should_close = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.mark_sleeping(&id)
    };
    if should_close {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.close();
        }
    }
    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

fn viewport_rect_changed(prev: ViewportRect, next: ViewportRect) -> bool {
    (prev.x - next.x).abs() > 0.5
        || (prev.y - next.y).abs() > 0.5
        || (prev.width - next.width).abs() > 0.5
        || (prev.height - next.height).abs() > 0.5
}

#[tauri::command]
pub async fn set_viewport_rect(
    app: AppHandle,
    state: State<'_, AppState>,
    rect: ViewportRect,
) -> Result<(), String> {
    let should_hide = match state.tabs.lock() {
        Ok(mgr) => viewport_rect_changed(mgr.viewport(), rect),
        Err(_) => true,
    };
    if should_hide {
        popover::hide_popover_internal(&app, "resize");
    }
    let ids = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.set_viewport_only(rect)
    };
    let (scale, is_fs) = app
        .get_window("main")
        .map(|w| (w.scale_factor().unwrap_or(1.0), w.is_fullscreen().unwrap_or(false)))
        .unwrap_or((1.0, false));
    for id in ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.set_position(tauri::LogicalPosition::new(rect.x, rect.y));
            let _ = wv.set_size(tauri::LogicalSize::new(
                rect.width.max(100.0),
                rect.height.max(100.0),
            ));
            tabs::apply_rounded_region_to_webview(&wv, rect.width, rect.height, scale, 14.0, is_fs);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_overlay_open(
    app: AppHandle,
    state: State<'_, AppState>,
    open: bool,
) -> Result<(), String> {
    let (show_ids, hide_ids) = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.set_overlay_only(open)
    };
    for id in hide_ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.hide();
        }
    }
    for id in show_ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.show();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn adjust_zoom(
    app: AppHandle,
    state: State<'_, AppState>,
    delta: f64,
    reset: bool,
) -> Result<f64, String> {
    let (zoom, affected_ids) = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.adjust_zoom_only(delta, reset)
    };
    for id in affected_ids {
        if let Some(wv) = app.get_webview(&id) {
            let _ = wv.set_zoom(zoom);
        }
    }
    Ok(zoom)
}

#[tauri::command]
pub async fn nav_back(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active_info = state.tabs.lock().ok().and_then(|m| {
        let id = m.active_live_id()?;
        let has_err = m.has_tab_error(&id);
        Some((id, has_err))
    });
    if let Some((id, has_err)) = active_info {
        let went_back = tabs::native_go_back_tab(&app, &id).await;
        if !went_back && has_err {
            // No back history on a failed tab (e.g. cert error in a new tab): open Home in this tab
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.close();
            }
            let updated = state
                .tabs
                .lock()
                .ok()
                .map(|mut m| m.convert_tab_to_home(&id));
            let _ = app.emit_to("main", tabs::TAB_ERROR_CLEARED_EVENT, &id);
            if let Some(list) = updated {
                let _ = app.emit(tabs::TABS_UPDATED_EVENT, list);
            }
            persist_session_now(&app);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn nav_forward(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active_id = state.tabs.lock().ok().and_then(|m| m.active_live_id());
    if let Some(id) = active_id {
        let _ = tabs::native_go_forward_tab(&app, &id).await;
    }
    Ok(())
}

async fn reload_or_recreate_tab(app: &AppHandle, state: &State<'_, AppState>, id: &str) -> Result<(), String> {
    let (err_info, tab_url) = state
        .tabs
        .lock()
        .ok()
        .map(|m| (m.tab_error(id), m.tab_by_id(id).map(|t| t.url)))
        .unwrap_or((None, None));
    let browser_dead = err_info.as_ref().map(|e| e.browser_process_exited).unwrap_or(false);
    let fallback_url = err_info
        .as_ref()
        .map(|e| e.url.clone())
        .filter(|u| !u.is_empty())
        .or(tab_url);

    let need_recreate = if browser_dead {
        true
    } else {
        !tabs::native_reload_tab(app, id, fallback_url).await.unwrap_or(false)
    };

    if need_recreate {
        if let Some(wv) = app.get_webview(id) {
            let _ = wv.close();
        }
        let recreate = state
            .tabs
            .lock()
            .ok()
            .and_then(|mut m| m.prepare_recreate_tab(id));
        let _ = app.emit_to("main", tabs::TAB_ERROR_CLEARED_EVENT, id);
        if let Some((tab, viewport, overlay_open, zoom_level)) = recreate {
            tabs::spawn_tab_webview(app, &tab, viewport, overlay_open, zoom_level)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn nav_reload(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let active_id = state.tabs.lock().ok().and_then(|m| m.active_live_id());
    if let Some(id) = active_id {
        reload_or_recreate_tab(&app, &state, &id).await?;
    }
    Ok(())
}

// --- Popover & context-menu commands ---

#[tauri::command]
pub async fn open_popover(
    app: AppHandle,
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    payload: serde_json::Value,
    no_focus: Option<bool>,
    seq: Option<u64>,
    seq_epoch: Option<String>,
) -> Result<bool, String> {
    let resolved_seq = seq.or_else(|| payload.get("seq").and_then(|v| v.as_u64()));
    let resolved_epoch = seq_epoch.or_else(|| {
        payload
            .get("seqEpoch")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    });
    popover::show_popover_internal(
        &app,
        id,
        x,
        y,
        width,
        height,
        payload,
        no_focus.unwrap_or(false),
        resolved_seq,
        resolved_epoch.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn list_visits(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<Vec<crate::visits::VisitEntry>, String> {
    let pkey = {
        let ws = state.workspaces.lock().map_err(|_| "Lock poisoned".to_string())?;
        let target_ws = workspace_id.unwrap_or_else(|| ws.file.active_workspace_id.clone());
        ws.profile_key_for_workspace(&target_ws)
    };
    let mut vs = state.visits.lock().map_err(|_| "Lock poisoned".to_string())?;
    Ok(vs.list(&pkey))
}

#[tauri::command]
pub async fn record_typed_visit(
    state: State<'_, AppState>,
    _url: String,
    _title: Option<String>,
    _workspace_id: Option<String>,
) -> Result<(), String> {
    // Do not store visits before the page finishes loading: mark the active tab as pending typed.
    let active_id = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.active_live_id());
    if let Some(tid) = active_id {
        if let Ok(mut vs) = state.visits.lock() {
            vs.mark_pending_typed(&tid);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn remove_visit(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    workspace_id: Option<String>,
) -> Result<bool, String> {
    let pkey = {
        let ws = state.workspaces.lock().map_err(|_| "Lock poisoned".to_string())?;
        let target_ws = workspace_id.unwrap_or_else(|| ws.file.active_workspace_id.clone());
        ws.profile_key_for_workspace(&target_ws)
    };
    let mut vs = state.visits.lock().map_err(|_| "Lock poisoned".to_string())?;
    let removed = vs.remove_visit(&pkey, &url);
    if removed {
        vs.flush_profile(&pkey);
        let _ = app.emit_to("main", "visits:changed", ());
    }
    Ok(removed)
}

#[tauri::command]
pub async fn clear_visits(
    app: AppHandle,
    state: State<'_, AppState>,
    workspace_id: Option<String>,
    all_profiles: Option<bool>,
) -> Result<(), String> {
    let pkey = {
        let ws = state.workspaces.lock().map_err(|_| "Lock poisoned".to_string())?;
        let target_ws = workspace_id.unwrap_or_else(|| ws.file.active_workspace_id.clone());
        ws.profile_key_for_workspace(&target_ws)
    };
    let mut vs = state.visits.lock().map_err(|_| "Lock poisoned".to_string())?;
    if all_profiles.unwrap_or(false) {
        vs.clear_all(None);
    } else {
        vs.clear_for_profile(&pkey, None);
    }
    let _ = app.emit_to("main", "visits:changed", ());
    Ok(())
}

#[tauri::command]
pub async fn resize_popover(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    popover::resize_popover_internal(&app, x, y, width, height)
}

#[tauri::command]
pub async fn popover_painted(app: AppHandle, gen: u64) -> Result<(), String> {
    popover::reveal_popover_if_gen(&app, gen);
    Ok(())
}

#[tauri::command]
pub async fn close_popover(
    app: AppHandle,
    reason: Option<String>,
    seq: Option<u64>,
    seq_epoch: Option<String>,
    id: Option<String>,
) -> Result<(), String> {
    popover::hide_popover_with_seq(
        &app,
        reason.as_deref().unwrap_or("close"),
        seq,
        seq_epoch.as_deref(),
        id.as_deref(),
    );
    Ok(())
}

#[tauri::command]
pub async fn popover_select(
    app: AppHandle,
    id: String,
    action_id: String,
) -> Result<(), String> {
    popover::hide_popover_internal(&app, "select");
    let _ = app.emit_to(
        "main",
        popover::POPOVER_ACTION_EVENT,
        PopoverActionPayload { id, action_id },
    );
    Ok(())
}

#[tauri::command]
pub async fn popover_ready(state: State<'_, AppState>) -> Result<Option<serde_json::Value>, String> {
    let mut pop = state
        .popover
        .lock()
        .map_err(|_| "Popover lock poisoned".to_string())?;
    pop.ready = true;
    if pop.open {
        Ok(pop.pending_payload.clone())
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub async fn web_tab_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    tab_id: Option<String>,
) -> Result<(), String> {
    let target_id = tab_id.or_else(|| state.tabs.lock().ok().and_then(|m| m.active_live_id()));
    let Some(id) = target_id else {
        return Ok(());
    };
    let Some(wv) = app.get_webview(&id) else {
        return Ok(());
    };
    match action.as_str() {
        "reload-no-cache" => {
            let _ = wv.eval("window.location.href = window.location.href");
        }
        "stop" => {
            let _ = wv.eval("window.stop()");
        }
        "print" => {
            let _ = wv.eval("window.print()");
        }
        "copy" => {
            let _ = wv.eval("document.execCommand('copy')");
        }
        "cut" => {
            let _ = wv.eval("document.execCommand('cut')");
        }
        "paste" => {
            let _ = wv.eval("document.execCommand('paste')");
        }
        "undo" => {
            let _ = wv.eval("document.execCommand('undo')");
        }
        "select-all" => {
            let _ = wv.eval("document.execCommand('selectAll')");
        }
        _ => {}
    }
    Ok(())
}

#[tauri::command]
pub async fn duplicate_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let tab = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.tab_by_id(&id));
    if let Some(t) = tab {
        return create_tab(app, state, t.url, None).await;
    }
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn close_other_tabs(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let to_close = state
        .tabs
        .lock()
        .ok()
        .map(|m| m.other_tab_ids(&id))
        .unwrap_or_default();
    for tid in to_close {
        if let Some(wv) = app.get_webview(&tid) {
            let _ = wv.close();
        }
        if let Ok(mut mgr) = state.tabs.lock() {
            mgr.remove_tab(&tid);
        }
    }
    let _ = switch_tab(app.clone(), state.clone(), id).await;
    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn close_tabs_below(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let to_close = state
        .tabs
        .lock()
        .ok()
        .map(|m| m.below_tab_ids(&id))
        .unwrap_or_default();
    let mut active_closed = false;
    for tid in to_close {
        if let Some(wv) = app.get_webview(&tid) {
            let _ = wv.close();
        }
        if let Ok(mut mgr) = state.tabs.lock() {
            if mgr.remove_tab(&tid).is_some() {
                active_closed = true;
            }
        }
    }
    if active_closed {
        let _ = switch_tab(app.clone(), state.clone(), id).await;
    }
    persist_session_now(&app);
    Ok(state.tabs.lock().map(|m| m.list()).unwrap_or_default())
}

#[tauri::command]
pub async fn reload_tab_by_id(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    reload_or_recreate_tab(&app, &state, &id).await
}

#[tauri::command]
pub async fn open_native_devtools(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    rect: crate::devtools::DevToolsRect,
    dock_side: String,
    theme: crate::devtools::DevToolsThemePayload,
    panel: Option<String>,
    action: Option<String>,
    inspect_x: Option<f64>,
    inspect_y: Option<f64>,
) -> Result<bool, String> {
    let (dev_enabled, use_system) = state
        .settings
        .lock()
        .ok()
        .map(|s| (s.current.developer.show_developer_tools, s.current.developer.use_system_devtools))
        .unwrap_or((true, true));
    if !dev_enabled {
        return Ok(false);
    }
    let is_web = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.tab_by_id(&tab_id))
        .map(|t| t.kind == TabKind::Web && !t.sleeping)
        .unwrap_or(false);
    if !is_web {
        return Err("Developer tools work on websites.".into());
    }
    if use_system {
        tabs::open_tab_devtools(&app, &tab_id)?;
        return Ok(false);
    }
    let inspect_pt = match (inspect_x, inspect_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    crate::devtools::open_native_devtools(
        &app,
        &tab_id,
        rect,
        &dock_side,
        theme,
        panel,
        action,
        inspect_pt,
    )
    .await
}

#[tauri::command]
pub async fn close_native_devtools(app: AppHandle, tab_id: String) -> Result<(), String> {
    crate::devtools::close_native_devtools(&app, &tab_id).await
}

#[tauri::command]
pub async fn set_native_devtools_bounds(
    app: AppHandle,
    tab_id: String,
    rect: crate::devtools::DevToolsRect,
    dock_side: String,
    corner_radius: f64,
    visible: bool,
) -> Result<(), String> {
    crate::devtools::set_native_devtools_bounds(&app, &tab_id, rect, &dock_side, corner_radius, visible)
}

#[tauri::command]
pub async fn sync_devtools_theme(
    app: AppHandle,
    theme: crate::devtools::DevToolsThemePayload,
) -> Result<(), String> {
    crate::devtools::sync_devtools_theme(&app, theme);
    Ok(())
}

#[tauri::command]
pub fn get_devtools_bundle_info() -> serde_json::Value {
    crate::devtools::bundle_info()
}

#[tauri::command]
pub fn list_open_devtools(app: AppHandle) -> Vec<crate::devtools::DevToolsStatePayload> {
    crate::devtools::list_open_devtools(&app)
}

#[tauri::command]
pub async fn open_devtools(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
) -> Result<(), String> {
    let dev_enabled = state
        .settings
        .lock()
        .ok()
        .map(|s| s.current.developer.show_developer_tools)
        .unwrap_or(true);
    if !dev_enabled {
        return Ok(());
    }
    let target_id = {
        let mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        let candidate = match tab_id {
            Some(id) => mgr.tab_by_id(&id),
            None => mgr.list().into_iter().find(|t| t.active),
        };
        match candidate {
            Some(t) if t.kind == TabKind::Web && !t.sleeping => Some(t.id),
            _ => None,
        }
    };
    let Some(tid) = target_id else {
        // Silently do nothing on Home, Settings, Downloads, Source, or sleeping tabs
        return Ok(());
    };
    tabs::open_tab_devtools(&app, &tid)
}

#[tauri::command]
pub async fn reload_no_cache(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
) -> Result<(), String> {
    let target_id = {
        let mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        let candidate = match tab_id {
            Some(id) => mgr.tab_by_id(&id),
            None => mgr.list().into_iter().find(|t| t.active),
        };
        candidate
            .filter(|t| t.kind == TabKind::Web && !t.sleeping)
            .map(|t| t.id)
    };
    if let Some(tid) = target_id {
        tabs::reload_tab_no_cache(&app, &tid)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_page_source(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
) -> Result<(String, String), String> {
    let target = {
        let mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        let candidate = match tab_id {
            Some(id) => mgr.tab_by_id(&id),
            None => mgr.list().into_iter().find(|t| t.active),
        };
        candidate.filter(|t| t.kind == TabKind::Web && !t.sleeping)
    };
    let Some(tab) = target else {
        return Err("No active web page to view source for".into());
    };
    let html = tabs::read_tab_page_source(&app, &tab.id).await?;
    Ok((tab.url, html))
}

#[tauri::command]
pub async fn clear_site_cookies(
    app: AppHandle,
    tab_id: String,
    url: String,
) -> Result<usize, String> {
    tabs::clear_site_cookies_for_tab(&app, &tab_id, &url).await
}

#[tauri::command]
pub async fn probe_site_reachable(url: String) -> Result<bool, String> {
    Ok(tabs::probe_site_reachable(&url).await)
}

#[tauri::command]
pub async fn open_network_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:network"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    Ok(())
}

#[tauri::command]
pub async fn get_system_icon_sizes() -> (u32, u32) {
    icon::get_system_icon_sizes()
}

#[tauri::command]
pub async fn set_app_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    big_rgba: Vec<u8>,
    big_size: u32,
    small_rgba: Vec<u8>,
    small_size: u32,
    ico_bytes: Vec<u8>,
) -> Result<(), String> {
    let data_dir = state
        .settings
        .lock()
        .ok()
        .map(|s| s.data_dir.clone())
        .unwrap_or_else(settings::par_data_dir);
    icon::save_ico_bytes(&data_dir, &ico_bytes)?;
    icon::save_icon_rgba(&data_dir, &big_rgba, big_size, &small_rgba, small_size)?;

    #[cfg(target_os = "windows")]
    {
        let app_for_ui = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_for_ui.get_webview_window("main") {
                if let Ok(hwnd_raw) = win.hwnd() {
                    if let Some(st) = app_for_ui.try_state::<AppState>() {
                        if let Ok(mut handles) = st.window_icons.lock() {
                            let _ = icon::apply_window_hicons(
                                hwnd_raw.0,
                                &mut handles,
                                &big_rgba,
                                big_size,
                                &small_rgba,
                                small_size,
                            );
                        }
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, big_rgba, big_size, small_rgba, small_size);

    Ok(())
}

// --- Workspaces, Pinned Tabs, Tab Groups & Favicons ---

fn emit_workspaces_and_tabs(app: &AppHandle, state: &AppState) {
    if let Ok(ws) = state.workspaces.lock() {
        let _ = app.emit(WORKSPACES_UPDATED_EVENT, ws.payload());
    }
    if let Ok(mgr) = state.tabs.lock() {
        let _ = app.emit(tabs::TABS_UPDATED_EVENT, mgr.list());
    }
}

#[tauri::command]
pub async fn get_workspaces(state: State<'_, AppState>) -> Result<WorkspaceStatePayload, String> {
    let ws = state
        .workspaces
        .lock()
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(ws.payload())
}

#[tauri::command]
pub async fn create_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    icon: String,
    accent: String,
    theme: String,
    share_with_workspace_id: Option<String>,
) -> Result<WorkspaceStatePayload, String> {
    let created = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.create_workspace(name, icon, accent, theme, share_with_workspace_id)?
    };
    let _ = switch_workspace(app.clone(), state.clone(), created.id).await?;
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn duplicate_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<WorkspaceStatePayload, String> {
    let created = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.duplicate_workspace_layout(&id)?
    };
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    let _ = created;
    Ok(payload)
}

#[tauri::command]
pub async fn update_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    icon: Option<String>,
    accent: Option<String>,
    theme: Option<String>,
    background: Option<Option<String>>,
    default_model: Option<Option<String>>,
    download_folder: Option<Option<String>>,
    home_layout_id: Option<String>,
) -> Result<WorkspaceStatePayload, String> {
    let payload = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.update_workspace(
            &id,
            name,
            icon,
            accent,
            theme,
            background,
            default_model,
            download_folder,
        )?;
        if let Some(hl) = home_layout_id {
            if let Some(w) = ws.file.workspaces.iter_mut().find(|w| w.id == id) {
                w.home_layout_id = hl;
            }
            let _ = ws.save();
        }
        ws.payload()
    };
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn apply_workspace_appearance_to_all(
    app: AppHandle,
    state: State<'_, AppState>,
    accent: String,
    theme: String,
    background: Option<String>,
) -> Result<WorkspaceStatePayload, String> {
    let payload = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.apply_appearance_to_all(WorkspaceAppearance {
            accent,
            theme,
            background,
        });
        ws.payload()
    };
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn reorder_workspaces(
    app: AppHandle,
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<WorkspaceStatePayload, String> {
    let payload = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.reorder_workspaces(&ordered_ids);
        ws.payload()
    };
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn set_startup_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<WorkspaceStatePayload, String> {
    let payload = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.set_startup_workspace(workspace_id);
        ws.payload()
    };
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn switch_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<WorkspaceStatePayload, String> {
    popover::hide_popover_internal(&app, "workspace-switch");
    let target_ws: Workspace = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.set_active(&id)?
    };
    let plan = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.prepare_switch_workspace(&target_ws.id, tabs::now_ms())
    };
    crate::devtools::sync_devtools_active_tab(&app, plan.show_id.as_deref());
    for hid in plan.hide_ids {
        if let Some(wv) = app.get_webview(&hid) {
            let _ = wv.hide();
        }
    }
    if let Some(show_id) = plan.show_id {
        if let Some(wv) = app.get_webview(&show_id) {
            let _ = wv.show();
        }
    }
    if let Some(tab) = plan.wake_tab {
        if let Err(err) = tabs::spawn_tab_webview(
            &app,
            &tab,
            plan.viewport,
            plan.overlay_open,
            plan.zoom_level,
        ) {
            if let Ok(mut mgr) = state.tabs.lock() {
                mgr.revert_wake_to_sleeping(&tab.id);
            }
            return Err(err);
        }
    }
    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn delete_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<WorkspaceStatePayload, String> {
    popover::hide_popover_internal(&app, "workspace-delete");
    let (profile_action, next_active) = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.delete_workspace(&id)?
    };
    let close_wvs = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.remove_workspace_tabs(&id)
    };
    for wid in close_wvs {
        if let Some(wv) = app.get_webview(&wid) {
            let _ = wv.close();
        }
    }

    // Switch to the remaining active workspace before cleaning up the profile
    let _ = switch_workspace(app.clone(), state.clone(), next_active).await;

    let data_dir = state
        .settings
        .lock()
        .ok()
        .map(|s| s.data_dir.clone())
        .unwrap_or_else(settings::par_data_dir);
    let mut warning: Option<String> = None;

    match profile_action {
        workspaces::DeleteProfileAction::NoneShared => {}
        workspaces::DeleteProfileAction::ClearDefaultProfile => {
            workspaces::clear_favicons_for_profile(&data_dir, "default");
            if let Ok(mut vs) = state.visits.lock() {
                vs.clear_for_profile("default", None);
            }
            let kinds = vec!["cookies".into(), "cache".into(), "siteData".into()];
            if let Err(err) =
                tabs::clear_webview2_browsing_data_for_profiles(&app, &[None], "all", &kinds).await
            {
                warning = Some(format!(
                    "Workspace deleted, but default profile sign-ins could not be fully cleared ({err})."
                ));
            }
        }
        workspaces::DeleteProfileAction::RemoveIsolatedProfile(hex) => {
            workspaces::clear_favicons_for_profile(&data_dir, &hex);
            if let Ok(mut vs) = state.visits.lock() {
                vs.delete_profile_file(&hex);
            }
            let mut removed_ok = false;
            if let Some(bytes) = workspaces::parse_profile_id(&hex) {
                for attempt in 0..5u8 {
                    if attempt > 0 {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    #[cfg(any(target_os = "windows", target_os = "macos"))]
                    if app.remove_profile(bytes).await.is_ok() {
                        removed_ok = true;
                        break;
                    }
                }
            }
            if !removed_ok {
                if let Ok(mut ws) = state.workspaces.lock() {
                    let _ = ws.record_pending_profile_delete(hex);
                }
                warning = Some(
                    "Workspace deleted, but its sign-ins could not be removed yet and will be retried on next start."
                        .into(),
                );
            }
        }
    }

    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload_with_warning(warning))
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn create_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    name: String,
    color: Option<String>,
    tab_ids: Vec<String>,
) -> Result<WorkspaceStatePayload, String> {
    let group = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.create_group(workspace_id, name, color)
    };
    if !tab_ids.is_empty() {
        if let Ok(mut mgr) = state.tabs.lock() {
            mgr.group_tabs(&tab_ids, &group.id);
        }
    }
    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn update_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    color: Option<String>,
    folded: Option<bool>,
) -> Result<WorkspaceStatePayload, String> {
    let payload = {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.update_group(&id, name, color, folded)?;
        ws.payload()
    };
    let _ = app.emit(WORKSPACES_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn ungroup_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<WorkspaceStatePayload, String> {
    {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.delete_group(&id);
    }
    if let Ok(mut mgr) = state.tabs.lock() {
        mgr.ungroup_tabs(&id);
    }
    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn sleep_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let (to_close, tabs_list) = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.sleep_group_tabs(&id)
    };
    for tid in to_close {
        if let Some(wv) = app.get_webview(&tid) {
            let _ = wv.close();
        }
    }
    persist_session_now(&app);
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &tabs_list);
    Ok(tabs_list)
}

#[tauri::command]
pub async fn close_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<WorkspaceStatePayload, String> {
    let removed_group = state
        .workspaces
        .lock()
        .map_err(|_| "Lock poisoned".to_string())?
        .delete_group(&id);
    let (removed_tabs, close_wvs, next_active) = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.close_group_tabs(&id)
    };
    for tid in close_wvs {
        if let Some(wv) = app.get_webview(&tid) {
            let _ = wv.close();
        }
    }
    if let Some(g) = removed_group {
        if let Ok(mut undo) = state.last_closed_group.lock() {
            *undo = Some((g, removed_tabs));
        }
    }
    if let Some(nid) = next_active {
        let _ = switch_tab(app.clone(), state.clone(), nid).await;
    } else {
        let ws_empty = state
            .tabs
            .lock()
            .map(|m| m.tabs_in_workspace(&m.active_workspace_id()).is_empty())
            .unwrap_or(false);
        if ws_empty {
            let _ = open_internal_tab(app.clone(), state.clone(), TabKind::Home, "par://home".into()).await;
        }
    }
    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn undo_close_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<WorkspaceStatePayload, String> {
    let snapshot = state
        .last_closed_group
        .lock()
        .map_err(|_| "Lock poisoned".to_string())?
        .take();
    if let Some((group, tabs_snap)) = snapshot {
        if let Ok(mut ws) = state.workspaces.lock() {
            ws.restore_group(group);
        }
        if let Ok(mut mgr) = state.tabs.lock() {
            mgr.restore_tabs_snapshot(tabs_snap);
        }
        persist_session_now(&app);
        emit_workspaces_and_tabs(&app, &state);
    }
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn set_tab_group(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    group_id: Option<String>,
) -> Result<Vec<TabInfo>, String> {
    let list = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.set_tab_group(&tab_id, group_id)
    };
    persist_session_now(&app);
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn reorder_tabs(
    app: AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    ordered_ids: Vec<String>,
) -> Result<Vec<TabInfo>, String> {
    let list = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.reorder_tabs(&workspace_id, &ordered_ids)
    };
    persist_session_now(&app);
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn move_tab_to_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    target_workspace_id: String,
) -> Result<Vec<TabInfo>, String> {
    let old_ws = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.tab_by_id(&tab_id).map(|t| t.workspace_id))
        .ok_or_else(|| "Tab not found".to_string())?;
    let profile_changed = state
        .workspaces
        .lock()
        .ok()
        .map(|w| w.profile_key_for_workspace(&old_ws) != w.profile_key_for_workspace(&target_workspace_id))
        .unwrap_or(true);
    let moved = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.move_tab_to_workspace(&tab_id, &target_workspace_id, profile_changed)
    };
    if let Some((tab, close_old_wv, next_active)) = moved {
        if close_old_wv {
            if let Some(wv) = app.get_webview(&tab.id) {
                let _ = wv.close();
            }
        } else if let Some(wv) = app.get_webview(&tab.id) {
            let _ = wv.hide();
        }
        if let Some(nid) = next_active {
            let _ = switch_tab(app.clone(), state.clone(), nid).await;
        } else {
            let ws_empty = state
                .tabs
                .lock()
                .map(|m| m.tabs_in_workspace(&m.active_workspace_id()).is_empty())
                .unwrap_or(false);
            if ws_empty {
                let _ = open_internal_tab(app.clone(), state.clone(), TabKind::Home, "par://home".into()).await;
            }
        }
    }
    persist_session_now(&app);
    let list = state.tabs.lock().map(|m| m.list()).unwrap_or_default();
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn move_group_to_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    group_id: String,
    target_workspace_id: String,
) -> Result<WorkspaceStatePayload, String> {
    let old_ws = state
        .workspaces
        .lock()
        .ok()
        .and_then(|w| w.file.groups.iter().find(|g| g.id == group_id).map(|g| g.workspace_id.clone()))
        .ok_or_else(|| "Group not found".to_string())?;
    let profile_changed = state
        .workspaces
        .lock()
        .ok()
        .map(|w| w.profile_key_for_workspace(&old_ws) != w.profile_key_for_workspace(&target_workspace_id))
        .unwrap_or(true);
    {
        let mut ws = state
            .workspaces
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?;
        ws.move_group_to_workspace(&group_id, &target_workspace_id)?;
    }
    let (close_wvs, hide_wvs, next_active) = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.move_group_tabs_to_workspace(&group_id, &target_workspace_id, profile_changed)
    };
    for wid in close_wvs {
        if let Some(wv) = app.get_webview(&wid) {
            let _ = wv.close();
        }
    }
    for wid in hide_wvs {
        if let Some(wv) = app.get_webview(&wid) {
            let _ = wv.hide();
        }
    }
    if let Some(nid) = next_active {
        let _ = switch_tab(app.clone(), state.clone(), nid).await;
    } else {
        let ws_empty = state
            .tabs
            .lock()
            .map(|m| m.tabs_in_workspace(&m.active_workspace_id()).is_empty())
            .unwrap_or(false);
        if ws_empty {
            let _ = open_internal_tab(app.clone(), state.clone(), TabKind::Home, "par://home".into()).await;
        }
    }
    persist_session_now(&app);
    emit_workspaces_and_tabs(&app, &state);
    let payload = state
        .workspaces
        .lock()
        .map(|w| w.payload())
        .map_err(|_| "Lock poisoned".to_string())?;
    Ok(payload)
}

#[tauri::command]
pub async fn create_tab_in_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    workspace_id: String,
    group_id: Option<String>,
) -> Result<Vec<TabInfo>, String> {
    let prev_ws = state
        .tabs
        .lock()
        .ok()
        .map(|m| m.active_workspace_id())
        .unwrap_or_else(|| workspaces::DEFAULT_WORKSPACE_ID.to_string());
    if prev_ws != workspace_id {
        let _ = switch_workspace(app.clone(), state.clone(), workspace_id).await?;
    }
    let list = create_tab(app.clone(), state.clone(), url, None).await?;
    if let Some(gid) = group_id {
        if let Some(active) = list.iter().find(|t| t.active) {
            return set_tab_group(app, state, active.id.clone(), Some(gid)).await;
        }
    }
    Ok(list)
}

#[tauri::command]
pub async fn go_to_pinned_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let pinned_url = state
        .tabs
        .lock()
        .ok()
        .and_then(|m| m.tab_by_id(&id))
        .and_then(|t| t.pinned_url)
        .ok_or_else(|| "No pinned URL".to_string())?;
    let _ = switch_tab(app.clone(), state.clone(), id).await?;
    navigate_active_tab(app, state, pinned_url, None).await
}

#[tauri::command]
pub async fn update_pin_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TabInfo>, String> {
    let list = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.update_pin_url(&id)
    };
    persist_session_now(&app);
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn rename_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> Result<Vec<TabInfo>, String> {
    let list = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        mgr.rename_tab(&id, title)
    };
    persist_session_now(&app);
    let _ = app.emit(tabs::TABS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn get_favicon(
    state: State<'_, AppState>,
    workspace_id: String,
    icon_key: String,
) -> Result<Option<String>, String> {
    let data_dir = state
        .settings
        .lock()
        .ok()
        .map(|s| s.data_dir.clone())
        .unwrap_or_else(settings::par_data_dir);
    let profile_key = state
        .workspaces
        .lock()
        .ok()
        .map(|w| w.profile_key_for_workspace(&workspace_id))
        .unwrap_or_else(|| "default".into());
    Ok(workspaces::load_favicon_data_url(&data_dir, &profile_key, &icon_key))
}

// ---------- Home tiles & storage ----------

pub const CALENDAR_UPDATED_EVENT: &str = "par://calendar-updated";

#[tauri::command]
pub async fn cdp_call(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    method: String,
    params_json: String,
) -> Result<String, String> {
    let dev_enabled = state
        .settings
        .lock()
        .ok()
        .map(|s| s.current.developer.show_developer_tools)
        .unwrap_or(true);
    if !dev_enabled {
        return Err("Developer tools are turned off in Settings.".into());
    }
    let is_web = state
        .tabs
        .lock()
        .ok()
        .map(|m| {
            m.list()
                .iter()
                .any(|t| t.id == tab_id && t.kind == TabKind::Web && !t.sleeping)
        })
        .unwrap_or(false);
    if !is_web {
        return Err("Developer tools are only available on active web tabs.".into());
    }
    tabs::call_tab_cdp(&app, &tab_id, &method, &params_json).await
}

#[tauri::command]
pub async fn get_home_data(state: State<'_, AppState>) -> Result<HomeStoreData, String> {
    let store = state.home.lock().map_err(|_| "Lock poisoned".to_string())?;
    Ok(store.current.clone())
}

#[tauri::command]
pub async fn save_home_data(
    state: State<'_, AppState>,
    data: HomeStoreData,
) -> Result<(), String> {
    let mut store = state.home.lock().map_err(|_| "Lock poisoned".to_string())?;
    store.current = data;
    store.save()
}

#[tauri::command]
pub async fn export_home_data(
    state: State<'_, AppState>,
    include_private: bool,
) -> Result<String, String> {
    let store = state.home.lock().map_err(|_| "Lock poisoned".to_string())?;
    store.export_json(include_private)
}

#[tauri::command]
pub async fn import_home_data(
    state: State<'_, AppState>,
    raw: String,
) -> Result<HomeStoreData, String> {
    let mut store = state.home.lock().map_err(|_| "Lock poisoned".to_string())?;
    store.import_json(&raw)
}

// ---------- Calendar engine ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarStatePayload {
    pub sources: Vec<CalendarSource>,
    pub events: Vec<CalendarEvent>,
}

fn build_calendar_payload(store: &CalendarStore) -> CalendarStatePayload {
    CalendarStatePayload {
        sources: store.current.sources.clone(),
        events: store.all_events(),
    }
}

#[tauri::command]
pub async fn get_calendar_state(state: State<'_, AppState>) -> Result<CalendarStatePayload, String> {
    let store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
    Ok(build_calendar_payload(&store))
}

#[tauri::command]
pub async fn add_calendar_ics_url(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    url: String,
    color: String,
) -> Result<CalendarStatePayload, String> {
    // Validate and fetch FIRST so a failing link is never stored as a broken calendar
    let normalized = calendar::normalize_ics_url(&url)?;
    calendar::validate_public_https_url(&normalized)?;
    let fetched = calendar::fetch_ics_url(&normalized, None, None).await?;

    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        let added = store.add_ics_url_source(name, normalized, color)?;
        if let Some(body) = fetched.body {
            let parsed = calendar::parse_ics_with_warnings(
                &body,
                &added.id,
                &added.name,
                &added.color,
                chrono::Utc::now(),
            );
            store.current.cached_events.insert(added.id.clone(), parsed.events);
            if let Some(s) = store.current.sources.iter_mut().find(|x| x.id == added.id) {
                s.etag = fetched.etag;
                s.last_modified = fetched.last_modified;
                s.last_updated_ms = Some(calendar::now_unix_ms());
                s.last_error = if parsed.warnings.is_empty() {
                    None
                } else {
                    Some(parsed.warnings.join(" "))
                };
                s.fail_count = 0;
            }
            store.save()?;
        }
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn update_calendar_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    color: Option<String>,
    enabled: Option<bool>,
    reconnect_url: Option<String>,
) -> Result<CalendarStatePayload, String> {
    // If reconnecting an ICS URL, validate + fetch FIRST before updating credentials
    let reconnected = if let Some(raw_url) = reconnect_url {
        let normalized = calendar::normalize_ics_url(&raw_url)?;
        calendar::validate_public_https_url(&normalized)?;
        let fetched = calendar::fetch_ics_url(&normalized, None, None).await?;
        Some((normalized, fetched))
    } else {
        None
    };

    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        let (src_name, src_color) = {
            let src = store
                .current
                .sources
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or_else(|| "Calendar source not found.".to_string())?;
            if let Some(n) = name {
                if !n.trim().is_empty() {
                    src.name = n.trim().to_string();
                }
            }
            if let Some(c) = color {
                if !c.trim().is_empty() {
                    src.color = c.trim().to_string();
                }
            }
            if let Some(en) = enabled {
                src.enabled = en;
            }
            (src.name.clone(), src.color.clone())
        };

        // Propagate updated name/color to cached/local events
        if id == "local" {
            for ev in &mut store.current.local_events {
                ev.calendar_name = src_name.clone();
                ev.calendar_color = src_color.clone();
            }
        } else if let Some(evs) = store.current.cached_events.get_mut(&id) {
            for ev in evs.iter_mut() {
                ev.calendar_name = src_name.clone();
                ev.calendar_color = src_color.clone();
            }
        }

        if let Some((normalized, fetched)) = reconnected {
            keychain::save_api_key(&CalendarStore::credential_key(&id), &normalized)?;
            if let Some(body) = fetched.body {
                let parsed = calendar::parse_ics_with_warnings(
                    &body,
                    &id,
                    &src_name,
                    &src_color,
                    chrono::Utc::now(),
                );
                store.current.cached_events.insert(id.clone(), parsed.events);
                if let Some(s) = store.current.sources.iter_mut().find(|x| x.id == id) {
                    s.etag = fetched.etag;
                    s.last_modified = fetched.last_modified;
                    s.last_updated_ms = Some(calendar::now_unix_ms());
                    s.last_error = if parsed.warnings.is_empty() {
                        None
                    } else {
                        Some(parsed.warnings.join(" "))
                    };
                    s.fail_count = 0;
                }
            }
        }
        store.save()?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn add_calendar_ics_file(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    file_path: String,
    color: String,
) -> Result<CalendarStatePayload, String> {
    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.add_ics_file_source(name, file_path, color)?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn remove_calendar_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<CalendarStatePayload, String> {
    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.remove_source(&id)?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn toggle_calendar_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<CalendarStatePayload, String> {
    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        if let Some(s) = store.current.sources.iter_mut().find(|s| s.id == id) {
            s.enabled = enabled;
        }
        store.save()?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn add_local_calendar_event(
    app: AppHandle,
    state: State<'_, AppState>,
    event: CalendarEvent,
) -> Result<CalendarStatePayload, String> {
    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.add_local_event(event)?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn delete_local_calendar_event(
    app: AppHandle,
    state: State<'_, AppState>,
    event_id: String,
) -> Result<CalendarStatePayload, String> {
    let payload = {
        let mut store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.delete_local_event(&event_id)?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn refresh_calendars(app: AppHandle) -> Result<CalendarStatePayload, String> {
    refresh_all_calendars_internal(&app, true).await
}

async fn refresh_single_calendar(app: &AppHandle, cal_id: &str) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Ok(());
    };
    let meta = state.calendar.lock().ok().and_then(|s| {
        s.current
            .sources
            .iter()
            .find(|src| src.id == cal_id)
            .cloned()
    });
    let Some(src) = meta else {
        return Ok(());
    };
    if src.kind != "ics_url" {
        return Ok(());
    }
    let Some(url) = keychain::get_api_key(&CalendarStore::credential_key(&src.id)) else {
        if let Ok(mut store) = state.calendar.lock() {
            if let Some(s) = store.current.sources.iter_mut().find(|x| x.id == src.id) {
                s.last_error = Some("Calendar link missing from Credential Manager. Reconnect it.".into());
            }
            let _ = store.save();
        }
        return Ok(());
    };

    let res = calendar::fetch_ics_url(&url, src.etag.as_deref(), src.last_modified.as_deref()).await;
    if let Ok(mut store) = state.calendar.lock() {
        match res {
            Ok(fetched) => {
                let mut parse_warning: Option<String> = None;
                if let Some(body) = fetched.body {
                    let parsed = calendar::parse_ics_with_warnings(
                        &body,
                        &src.id,
                        &src.name,
                        &src.color,
                        chrono::Utc::now(),
                    );
                    if !parsed.warnings.is_empty() {
                        parse_warning = Some(parsed.warnings.join(" "));
                    }
                    store.current.cached_events.insert(src.id.clone(), parsed.events);
                }
                if let Some(s) = store.current.sources.iter_mut().find(|x| x.id == src.id) {
                    s.etag = fetched.etag;
                    s.last_modified = fetched.last_modified;
                    s.last_updated_ms = Some(calendar::now_unix_ms());
                    s.last_error = parse_warning;
                    s.fail_count = 0;
                }
                let _ = store.save();
            }
            Err(err) => {
                if let Some(s) = store.current.sources.iter_mut().find(|x| x.id == src.id) {
                    s.last_error = Some(err);
                    s.fail_count = s.fail_count.saturating_add(1);
                }
                let _ = store.save();
            }
        }
    }
    Ok(())
}

pub async fn refresh_all_calendars_internal(
    app: &AppHandle,
    force: bool,
) -> Result<CalendarStatePayload, String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err("App state unavailable".into());
    };
    let ids: Vec<String> = state
        .calendar
        .lock()
        .ok()
        .map(|s| {
            let now = calendar::now_unix_ms();
            s.current
                .sources
                .iter()
                .filter(|src| {
                    if !src.enabled || src.kind != "ics_url" {
                        return false;
                    }
                    if force || src.fail_count == 0 {
                        return true;
                    }
                    // Exponential backoff on failures: 15m * 2^(min(fail_count, 4))
                    let backoff_ms = 15 * 60 * 1000u64 * (1u64 << src.fail_count.min(4));
                    now.saturating_sub(src.last_updated_ms.unwrap_or(0)) >= backoff_ms
                })
                .map(|src| src.id.clone())
                .collect()
        })
        .unwrap_or_default();

    for id in ids {
        let _ = refresh_single_calendar(app, &id).await;
    }

    let payload = {
        let store = state.calendar.lock().map_err(|_| "Lock poisoned".to_string())?;
        build_calendar_payload(&store)
    };
    let _ = app.emit(CALENDAR_UPDATED_EVENT, &payload);
    Ok(payload)
}

// ---------- Downloads ----------

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, String> {
    let mut store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
    store.refresh_exists();
    Ok(store.items.clone())
}

#[tauri::command]
pub async fn retry_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let item = {
        let store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
        store
            .get(&id)
            .cloned()
            .ok_or_else(|| "Download entry not found.".to_string())?
    };
    if !downloads::is_retryable_state(&item.state) {
        return Err("Only failed, interrupted, or cancelled downloads can be retried.".into());
    }
    if !item.url.starts_with("http://") && !item.url.starts_with("https://") {
        return Err("Only http/https downloads can be retried.".into());
    }
    let workspace_id = match item.workspace_id.as_deref() {
        Some(ws_id) if !ws_id.is_empty() => {
            let exists = state
                .workspaces
                .lock()
                .map_err(|_| "Workspace state lock poisoned".to_string())?
                .get(ws_id)
                .is_some();
            if !exists {
                return Err("The workspace for this download no longer exists.".into());
            }
            ws_id.to_string()
        }
        _ => state
            .tabs
            .lock()
            .map_err(|_| "Lock poisoned".to_string())?
            .active_workspace_id(),
    };
    tabs::retry_download_in_webview(&app, id, item.url, workspace_id)
}

#[tauri::command]
pub async fn remove_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<DownloadItem>, String> {
    let list = {
        let mut store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.remove(&id)?;
        store.items.clone()
    };
    let _ = app.emit(downloads::DOWNLOADS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn clear_finished_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<DownloadItem>, String> {
    let list = {
        let mut store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
        store.clear_finished()?;
        store.items.clone()
    };
    let _ = app.emit(downloads::DOWNLOADS_UPDATED_EVENT, &list);
    Ok(list)
}

#[tauri::command]
pub async fn pause_download(app: AppHandle, id: String) -> Result<(), String> {
    tabs::control_download(&app, id, "pause")
}

#[tauri::command]
pub async fn resume_download(app: AppHandle, id: String) -> Result<(), String> {
    tabs::control_download(&app, id, "resume")
}

#[tauri::command]
pub async fn cancel_download(app: AppHandle, id: String) -> Result<(), String> {
    tabs::control_download(&app, id, "cancel")
}

#[tauri::command]
pub async fn open_download_file(
    state: State<'_, AppState>,
    id: String,
    confirmed_dangerous: Option<bool>,
) -> Result<(), String> {
    let item = {
        let store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
        store
            .get(&id)
            .cloned()
            .ok_or_else(|| "Download entry not found.".to_string())?
    };
    let warn_executables = state
        .settings
        .lock()
        .ok()
        .map(|s| s.current.downloads.warn_executables)
        .unwrap_or(true);
    if warn_executables
        && downloads::is_dangerous_extension(&item.file_name)
        && !confirmed_dangerous.unwrap_or(false)
    {
        return Err("DANGEROUS_CONFIRM_REQUIRED".into());
    }
    let path = PathBuf::from(&item.file_path);
    if !path.exists() {
        return Err("File was moved or deleted.".into());
    }
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows_core::{w, HSTRING};
        let path_h = HSTRING::from(item.file_path.as_str());
        let res = unsafe {
            ShellExecuteW(None, w!("open"), &path_h, None, None, SW_SHOWNORMAL)
        };
        if (res.0 as isize) <= 32 {
            return Err("Windows could not open this file.".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn reveal_download_file(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let item = {
        let store = state.downloads.lock().map_err(|_| "Lock poisoned".to_string())?;
        store
            .get(&id)
            .cloned()
            .ok_or_else(|| "Download entry not found.".to_string())?
    };
    let path = PathBuf::from(&item.file_path);
    if !path.exists() {
        return Err("File was moved or deleted.".into());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| format!("Could not show file in folder: {e}"))
}

#[tauri::command]
pub async fn open_downloads_folder(state: State<'_, AppState>) -> Result<String, String> {
    let configured = state
        .settings
        .lock()
        .ok()
        .map(|s| s.current.downloads.folder.clone())
        .unwrap_or_default();
    let dir = downloads::default_downloads_dir(&configured);
    let _ = std::fs::create_dir_all(&dir);
    let dir_str = dir.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows_core::{w, HSTRING};
        let path_h = HSTRING::from(dir_str.as_str());
        let res = unsafe {
            ShellExecuteW(None, w!("open"), &path_h, None, None, SW_SHOWNORMAL)
        };
        if (res.0 as isize) <= 32 {
            return Err("Windows could not open the Downloads folder.".into());
        }
    }
    Ok(dir_str)
}

#[cfg(test)]
mod tests {
    use super::viewport_rect_changed;
    use crate::tabs::ViewportRect;

    #[test]
    fn viewport_rect_same_is_not_changed() {
        let rect = ViewportRect {
            x: 240.0,
            y: 52.0,
            width: 1072.0,
            height: 800.0,
        };
        assert!(!viewport_rect_changed(rect, rect));
    }

    #[test]
    fn viewport_rect_subpixel_change_is_ignored() {
        let base = ViewportRect {
            x: 240.0,
            y: 52.0,
            width: 1072.0,
            height: 800.0,
        };
        let nudged = ViewportRect {
            x: 240.5,
            y: 51.5,
            width: 1072.25,
            height: 799.6,
        };
        assert!(!viewport_rect_changed(base, nudged));
    }

    #[test]
    fn viewport_rect_real_change_is_detected() {
        let base = ViewportRect {
            x: 240.0,
            y: 52.0,
            width: 1072.0,
            height: 800.0,
        };
        assert!(viewport_rect_changed(
            base,
            ViewportRect { x: 240.6, ..base }
        ));
        assert!(viewport_rect_changed(
            base,
            ViewportRect { y: 51.4, ..base }
        ));
        assert!(viewport_rect_changed(
            base,
            ViewportRect { width: 1073.0, ..base }
        ));
        assert!(viewport_rect_changed(
            base,
            ViewportRect { height: 799.0, ..base }
        ));
    }
}
