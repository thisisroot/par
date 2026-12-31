use par_core_lib::ai::awareness::{
    build_abilities_registry, build_browser_state_block, build_system_prompt,
    format_conversation_history, ChatTurnInput,
};
use par_core_lib::ai::AiProviderKind;
use par_core_lib::settings::{
    apply_settings_patch, load_settings_from_dir, sanitize_for_export, save_settings_to_dir,
    GeneralSettings, ParSettings,
};
use par_core_lib::tabs::{normalize_url_with_settings, TabKind, TabManager};

#[test]
fn settings_save_reload_and_damaged_file_recovery() {
    let dir = std::env::temp_dir().join(format!("par-settings-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Patch + atomic save + reload
    let base = ParSettings::default();
    let patched = apply_settings_patch(
        &base,
        &serde_json::json!({
            "appearance": { "theme": "light", "textSize": 115 },
            "general": { "searchEngine": "google" }
        }),
    )
    .unwrap();
    save_settings_to_dir(&dir, &patched).unwrap();

    let (reloaded, damaged) = load_settings_from_dir(&dir);
    assert!(!damaged);
    assert_eq!(reloaded.appearance.theme, "light");
    assert_eq!(reloaded.appearance.text_size, 115);
    assert_eq!(reloaded.general.search_engine, "google");

    // Export sanitization strips binary paths
    let mut with_bin = reloaded.clone();
    with_bin
        .ai
        .binary_paths
        .insert("claude".into(), "C:\\fake\\claude.exe".into());
    let exported = sanitize_for_export(&with_bin);
    assert!(exported.ai.binary_paths.is_empty());

    // Damaged file is backed up to settings.bad.json and defaults load
    std::fs::write(dir.join("settings.json"), "{ not valid json !!!").unwrap();
    let (recovered, was_damaged) = load_settings_from_dir(&dir);
    assert!(was_damaged);
    assert!(dir.join("settings.bad.json").exists());
    assert_eq!(recovered.appearance.theme, "dark");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_engines_and_keywords_work() {
    let mut gen = GeneralSettings::default();
    gen.search_engine = "google".into();
    assert_eq!(
        normalize_url_with_settings("rust tauri", &gen),
        "https://www.google.com/search?q=rust+tauri"
    );
    assert_eq!(
        normalize_url_with_settings("yt cats", &gen),
        "https://www.youtube.com/results?search_query=cats"
    );
}

#[test]
fn internal_tabs_are_singletons_and_session_restores() {
    let mut mgr = TabManager::default();
    mgr.open_internal_tab(TabKind::Home, "par://home");
    mgr.prepare_create_tab("https://example.com", None);
    let (s1, _) = mgr.open_internal_tab(TabKind::Settings, "par://settings/general");
    let (s2, _) = mgr.open_internal_tab(TabKind::Settings, "par://settings/privacy");
    assert_eq!(s1.id, s2.id, "Settings must be a singleton tab");
    assert_eq!(s2.url, "par://settings/privacy");

    let saved = mgr.to_saved_session();
    assert_eq!(saved.tabs.len(), 3);

    let mut mgr2 = TabManager::default();
    let valid_ws: std::collections::HashSet<String> = ["personal".to_string()].into_iter().collect();
    mgr2.restore_session_tabs(&saved, &valid_ws, "personal", Some("recovered"), 5_000);
    assert_eq!(mgr2.list().len(), 3);
    assert!(mgr2.list().iter().any(|t| t.kind == TabKind::Settings && t.active));
}

#[test]
fn awareness_stage_a_reflects_real_abilities_and_history() {
    let ai_cfg = ParSettings::default().ai;
    let ab_off = build_abilities_registry(false, false, false);
    let sys_off = build_system_prompt(AiProviderKind::Claude, None, None, &ai_cfg, &ab_off);
    assert!(sys_off.contains("Par AI"));
    assert!(sys_off.contains("Claude Code"));
    assert!(sys_off.contains("conversation_only"));
    assert!(!sys_off.contains("read_attached_page_text"));

    let ab_on = build_abilities_registry(true, false, true);
    let sys_on = build_system_prompt(AiProviderKind::Claude, None, None, &ai_cfg, &ab_on);
    assert!(sys_on.contains("read_attached_page_text"));
    assert!(sys_on.contains("see_open_tabs"));

    let mut mgr = TabManager::default();
    let t1 = mgr.prepare_create_tab("https://github.com", None).tab;
    let state_txt = build_browser_state_block(&mgr.list(), &[t1.id.clone()], &[], 1.0, true);
    assert!(state_txt.contains("BROWSER STATE"));
    assert!(state_txt.contains("https://github.com"));

    let hist = format_conversation_history(
        &[
            ChatTurnInput {
                role: "user".into(),
                text: "First question".into(),
            },
            ChatTurnInput {
                role: "assistant".into(),
                text: "First answer".into(),
            },
        ],
        4000,
    );
    assert!(hist.contains("User: First question"));
    assert!(hist.contains("Par AI: First answer"));
}
