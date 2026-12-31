use par_core_lib::ai::cli::{format_gemini_cli_error, GEMINI_MOVED_TO_ANTIGRAVITY_MSG};
use par_core_lib::settings::ParSettings;
use par_core_lib::tabs::{probe_site_reachable, TabErrorInfo, TabKind, TabManager};
use std::collections::HashSet;

#[test]
fn gemini_deprecation_error_maps_to_plain_antigravity_message() {
    let raw1 = "Error: This client is no longer supported for Gemini Code Assist for individuals.";
    assert_eq!(
        format_gemini_cli_error(raw1).as_deref(),
        Some(GEMINI_MOVED_TO_ANTIGRAVITY_MSG)
    );

    let raw2 = "Please migrate to the Antigravity suite to continue.";
    assert_eq!(
        format_gemini_cli_error(raw2).as_deref(),
        Some(GEMINI_MOVED_TO_ANTIGRAVITY_MSG)
    );

    assert_eq!(format_gemini_cli_error("network timeout"), None);
}

#[test]
fn failed_tab_stays_hidden_on_switch_overlay_and_rollback_until_cleared() {
    let mut mgr = TabManager::default();
    let p1 = mgr.prepare_create_tab("https://test.test/", None);
    let p2 = mgr.prepare_create_tab("https://example.com/", None);

    mgr.set_tab_error(TabErrorInfo {
        tab_id: p1.tab.id.clone(),
        url: "https://test.test/".into(),
        status: "HOST_NAME_NOT_RESOLVED".into(),
        err_code: Some("ERR_NAME_NOT_RESOLVED".into()),
        http_status_code: 0,
        is_cert_error: false,
        is_crash: false,
        is_post: false,
        browser_process_exited: false,
        timestamp_ms: 1000,
    });

    // Switching back to failed tab p1 must NOT show its native webview
    let sw1 = mgr.prepare_switch_tab(&p1.tab.id);
    assert_eq!(sw1.show_id, None, "failed tab webview must stay hidden");

    // Closing an overlay must also keep failed tab webview hidden
    let (show_ids, _) = mgr.set_overlay_only(false);
    assert!(!show_ids.contains(&p1.tab.id));

    // Rollback to a failed previous tab must NOT show its webview
    let p3 = mgr.prepare_create_tab("https://third.test/", None);
    assert_eq!(mgr.rollback_tab(&p3.tab.id, Some(&p1.tab.id)), None);

    // Switching to healthy tab p2 shows p2 normally
    let sw2 = mgr.prepare_switch_tab(&p2.tab.id);
    assert_eq!(sw2.show_id.as_deref(), Some(p2.tab.id.as_str()));

    // Clearing error on p1 allows its webview to show again
    assert!(mgr.clear_tab_error(&p1.tab.id));
    let sw3 = mgr.prepare_switch_tab(&p1.tab.id);
    assert_eq!(sw3.show_id.as_deref(), Some(p1.tab.id.as_str()));
}

#[test]
fn source_tabs_are_never_saved_or_restored() {
    let mut mgr = TabManager::default();
    let _w = mgr.prepare_create_tab("https://example.com/", None);
    let _s = mgr.open_internal_tab(TabKind::Source, "par://source/https://example.com/".into());

    let saved = mgr.to_saved_session();
    assert!(
        saved.tabs.iter().all(|t| t.kind != "source"),
        "source tabs must not be written to session.json"
    );

    // Also verify restore skips legacy source entries
    let mut legacy = saved.clone();
    legacy.tabs.push(par_core_lib::settings::SavedSessionTab {
        id: Some("tab-src-99".into()),
        kind: "source".into(),
        url: "par://source/https://example.com/".into(),
        title: "Page source (as shown now)".into(),
        pinned: false,
        pinned_url: None,
        sleeping: false,
        workspace_id: Some("personal".into()),
        group_id: None,
        icon_key: None,
    });
    let mut mgr2 = TabManager::default();
    let mut valid = HashSet::new();
    valid.insert("personal".to_string());
    let _ = mgr2.restore_session_tabs(&legacy, &valid, "personal", None, 2000);
    assert!(mgr2.list().iter().all(|t| t.kind != TabKind::Source));
}

#[test]
fn convert_tab_to_home_and_recreate_tab_clear_errors() {
    let mut mgr = TabManager::default();
    let p1 = mgr.prepare_create_tab("https://wrong.host.badssl.com/", None);
    mgr.set_tab_error(TabErrorInfo {
        tab_id: p1.tab.id.clone(),
        url: "https://wrong.host.badssl.com/".into(),
        status: "CERTIFICATE_COMMON_NAME_IS_INCORRECT".into(),
        err_code: Some("ERR_CERT_COMMON_NAME_INVALID".into()),
        http_status_code: 0,
        is_cert_error: true,
        is_crash: false,
        is_post: false,
        browser_process_exited: false,
        timestamp_ms: 1000,
    });

    let list = mgr.convert_tab_to_home(&p1.tab.id);
    assert!(!mgr.has_tab_error(&p1.tab.id));
    let t = list.iter().find(|x| x.id == p1.tab.id).unwrap();
    assert_eq!(t.kind, TabKind::Home);
    assert!(t.url.is_empty());

    let p2 = mgr.prepare_create_tab("https://example.com/", None);
    mgr.set_tab_error(TabErrorInfo {
        tab_id: p2.tab.id.clone(),
        url: "https://example.com/".into(),
        status: "PROCESS_FAILED".into(),
        err_code: Some("BROWSER_PROCESS_EXITED".into()),
        http_status_code: 0,
        is_cert_error: false,
        is_crash: true,
        is_post: false,
        browser_process_exited: true,
        timestamp_ms: 1001,
    });
    let rec = mgr.prepare_recreate_tab(&p2.tab.id);
    assert!(rec.is_some());
    assert!(!mgr.has_tab_error(&p2.tab.id));
}

#[test]
fn probe_site_reachable_returns_false_for_closed_port() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(!rt.block_on(probe_site_reachable("http://127.0.0.1:59998/")));
}

#[test]
fn default_settings_enable_error_game_and_developer_shortcuts() {
    let s = ParSettings::default();
    assert!(s.general.game_on_error_pages);
    assert!(s.developer.show_developer_tools);
    assert_eq!(s.shortcuts.get("open-devtools").map(String::as_str), Some("F12"));
    assert_eq!(
        s.shortcuts.get("open-devtools-alt").map(String::as_str),
        Some("Ctrl+Shift+I")
    );
    assert_eq!(s.shortcuts.get("view-source").map(String::as_str), Some("Ctrl+U"));
    assert_eq!(
        s.shortcuts.get("reload-no-cache").map(String::as_str),
        Some("Ctrl+Shift+R")
    );
}
