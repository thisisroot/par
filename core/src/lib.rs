pub mod ai;
pub mod calendar;
pub mod commands;
pub mod devtools;
pub mod downloads;
pub mod glass;
pub mod home;
pub mod icon;
pub mod keychain;
pub mod popover;
pub mod settings;
pub mod tabs;
pub mod visits;
pub mod workspaces;

use commands::AppState;
use std::collections::HashSet;
use std::time::Duration;
use tauri::{Emitter, Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_state = AppState::default();

    // Hardware acceleration is a browser-wide startup flag; must be set before any WebView2 initializes.
    #[cfg(target_os = "windows")]
    {
        if let Ok(store) = initial_state.settings.lock() {
            if !store.current.system.hardware_acceleration {
                std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
            }
        }
    }

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(initial_state)
        .register_uri_scheme_protocol("par-devtools", |_ctx, req| {
            devtools::handle_devtools_protocol_request(&req.uri().to_string())
        });

    let app = builder
        .setup(|app| {
            #[cfg(target_os = "windows")]
            if let Some(win) = app.get_webview_window("main") {
                if let Some(icon) = app.default_window_icon() {
                    let _ = win.set_icon(icon.clone());
                }
                use tauri::window::{Effect, EffectsBuilder};
                let _ = win.set_effects(EffectsBuilder::new().effect(Effect::Mica).build());
                if let Ok(hwnd_raw) = win.hwnd() {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::Graphics::Dwm::{
                        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                    };
                    let pref = DWMWCP_ROUND;
                    unsafe {
                        let _ = DwmSetWindowAttribute(
                            HWND(hwnd_raw.0),
                            DWMWA_WINDOW_CORNER_PREFERENCE,
                            &pref as *const _ as *const std::ffi::c_void,
                            std::mem::size_of_val(&pref) as u32,
                        );
                    }
                    if let Some(st) = app.try_state::<AppState>() {
                        let (follows, dir) = st
                            .settings
                            .lock()
                            .ok()
                            .map(|s| (s.current.appearance.icon_follows_color, s.data_dir.clone()))
                            .unwrap_or((true, settings::par_data_dir()));
                        if follows {
                            if let Ok(mut icons) = st.window_icons.lock() {
                                icon::apply_saved_ico_on_startup(hwnd_raw.0, &mut icons, &dir);
                            }
                        }
                    }
                }
                if let Some(main_wv) = app.get_webview("main") {
                    popover::disable_default_context_menu(&main_wv);
                    tabs::attach_main_shortcut_handler(app.handle(), &main_wv);
                }
            }

            // Retry any profile deletions that were still locked when a workspace was deleted previously
            let cleanup_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let pending = cleanup_handle
                    .try_state::<AppState>()
                    .and_then(|st| st.workspaces.lock().ok().map(|w| w.pending_profile_deletes()))
                    .unwrap_or_default();
                for hex in pending {
                    if let Some(bytes) = workspaces::parse_profile_id(&hex) {
                        #[cfg(any(target_os = "windows", target_os = "macos"))]
                        if cleanup_handle.remove_profile(bytes).await.is_ok() {
                            if let Some(st) = cleanup_handle.try_state::<AppState>() {
                                if let Ok(mut w) = st.workspaces.lock() {
                                    let _ = w.clear_pending_profile_delete(&hex);
                                }
                            }
                        }
                    }
                }
            });

            // Background visits persistence loop (batches dirty writes safely off the UI thread)
            let visits_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(4));
                loop {
                    interval.tick().await;
                    let snapshots = visits_handle
                        .try_state::<AppState>()
                        .and_then(|st| st.visits.lock().ok().map(|mut v| v.take_dirty_snapshots()))
                        .unwrap_or_default();
                    if !snapshots.is_empty() {
                        let _ = tokio::task::spawn_blocking(move || {
                            for (path, entries) in snapshots {
                                let _ = visits::write_visits_atomic(&path, &entries);
                            }
                        })
                        .await;
                    }
                }
            });

            // Automatic tab sleeper loop: respects sleep_after_min, never_sleep_sites, and keep_awake_audio
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(60));
                loop {
                    interval.tick().await;
                    let (sleep_after_min, never_sleep, keep_audio, candidates) = {
                        let Some(state) = handle.try_state::<AppState>() else {
                            continue;
                        };
                        let (min, never, audio) = state
                            .settings
                            .lock()
                            .ok()
                            .map(|s| {
                                (
                                    s.current.tabs.sleep_after_min,
                                    s.current.tabs.never_sleep_sites.clone(),
                                    s.current.tabs.keep_awake_audio,
                                )
                            })
                            .unwrap_or((15, Vec::new(), true));
                        let cands = state
                            .tabs
                            .lock()
                            .ok()
                            .map(|m| m.idle_sleep_candidates(tabs::now_ms(), min, &never))
                            .unwrap_or_default();
                        (min, never, audio, cands)
                    };

                    if candidates.is_empty() {
                        continue;
                    }

                    let mut audio_ids = HashSet::new();
                    if keep_audio {
                        for id in &candidates {
                            if tabs::is_tab_playing_audio(&handle, id).await {
                                audio_ids.insert(id.clone());
                            }
                        }
                    }

                    let work = handle.try_state::<AppState>().and_then(|state| {
                        state.tabs.lock().ok().and_then(|mut mgr| {
                            mgr.collect_idle_tabs_to_sleep_with_policy(
                                tabs::now_ms(),
                                sleep_after_min,
                                &never_sleep,
                                &audio_ids,
                            )
                        })
                    });
                    if let Some((to_close, updated_tabs)) = work {
                        for id in to_close {
                            if let Some(wv) = handle.get_webview(&id) {
                                let _ = wv.close();
                            }
                        }
                        let _ = handle.emit(tabs::TABS_UPDATED_EVENT, updated_tabs);
                    }
                }
            });

            // Background calendar refresh loop: every 15 minutes while Par is open
            let cal_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // Initial refresh 8 seconds after startup
                tokio::time::sleep(Duration::from_secs(8)).await;
                let mut interval = tokio::time::interval(Duration::from_secs(15 * 60));
                loop {
                    interval.tick().await;
                    let _ = commands::refresh_all_calendars_internal(&cal_handle, false).await;
                }
            });

            #[cfg(feature = "step-a-proof")]
            ai::step_a_proof::spawn_if_configured(app.handle().clone());

            Ok(())
        })
        .on_window_event(|win, event| {
            if win.label() == "main"
                && matches!(
                    event,
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_)
                )
            {
                popover::hide_popover_internal(win.app_handle(), "resize");
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::patch_settings,
            commands::reset_settings,
            commands::export_settings,
            commands::import_settings,
            commands::get_system_stats,
            commands::clear_browsing_data,
            commands::get_site_zooms,
            commands::clear_site_zoom,
            commands::detect_ai_providers,
            commands::list_ai_models,
            commands::get_ai_catalog,
            commands::list_saved_api_key_vendors,
            commands::test_ai_provider,
            commands::ask_ai,
            commands::ask_ai_stream,
            commands::cancel_ai,
            commands::act_respond_approval,
            commands::act_respond_your_turn,
            commands::act_respond_choice,
            commands::act_pause_task,
            commands::act_resume_task,
            commands::act_stop_task,
            commands::save_provider_api_key,
            commands::delete_provider_api_key,
            commands::list_tabs,
            commands::open_internal_tab,
            commands::toggle_pin_tab,
            commands::create_tab,
            commands::switch_tab,
            commands::navigate_active_tab,
            commands::close_tab,
            commands::reopen_closed_tab,
            commands::sleep_tab,
            commands::set_viewport_rect,
            commands::set_overlay_open,
            commands::adjust_zoom,
            commands::nav_back,
            commands::nav_forward,
            commands::nav_reload,
            commands::open_popover,
            commands::resize_popover,
            commands::close_popover,
            commands::popover_select,
            commands::popover_ready,
            commands::popover_painted,
            commands::web_tab_action,
            commands::duplicate_tab,
            commands::close_other_tabs,
            commands::close_tabs_below,
            commands::reload_tab_by_id,
            commands::open_devtools,
            commands::open_native_devtools,
            commands::close_native_devtools,
            commands::set_native_devtools_bounds,
            commands::sync_devtools_theme,
            commands::get_devtools_bundle_info,
            commands::list_open_devtools,
            commands::cdp_call,
            commands::reload_no_cache,
            commands::get_page_source,
            commands::open_network_settings,
            commands::clear_site_cookies,
            commands::probe_site_reachable,
            commands::get_system_icon_sizes,
            commands::set_app_icon,
            commands::get_workspaces,
            commands::create_workspace,
            commands::duplicate_workspace,
            commands::update_workspace,
            commands::apply_workspace_appearance_to_all,
            commands::reorder_workspaces,
            commands::switch_workspace,
            commands::set_startup_workspace,
            commands::delete_workspace,
            commands::create_tab_group,
            commands::update_tab_group,
            commands::ungroup_tab_group,
            commands::sleep_tab_group,
            commands::close_tab_group,
            commands::undo_close_tab_group,
            commands::set_tab_group,
            commands::reorder_tabs,
            commands::move_tab_to_workspace,
            commands::move_group_to_workspace,
            commands::create_tab_in_workspace,
            commands::go_to_pinned_url,
            commands::update_pin_url,
            commands::rename_tab,
            commands::get_favicon,
            commands::get_home_data,
            commands::save_home_data,
            commands::export_home_data,
            commands::import_home_data,
            commands::get_calendar_state,
            commands::add_calendar_ics_url,
            commands::add_calendar_ics_file,
            commands::update_calendar_source,
            commands::remove_calendar_source,
            commands::toggle_calendar_source,
            commands::refresh_calendars,
            commands::add_local_calendar_event,
            commands::delete_local_calendar_event,
            commands::list_downloads,
            commands::retry_download,
            commands::remove_download,
            commands::clear_finished_downloads,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::open_download_file,
            commands::reveal_download_file,
            commands::open_downloads_folder,
            commands::list_visits,
            commands::record_typed_visit,
            commands::remove_visit,
            commands::clear_visits,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Par");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            devtools::close_all_undocked_windows(app_handle);
            if let Some(state) = app_handle.try_state::<AppState>() {
                if let Ok(store) = state.settings.lock() {
                    let _ = store.flush();
                }
                if let Ok(mut v) = state.visits.lock() {
                    v.flush_all();
                }
            }
            commands::persist_session_now(app_handle);
        }
    });
}
