use par_core_lib::icon::{save_icon_rgba, saved_icon_rgba_path};
use par_core_lib::settings::{
    load_session_from_dir, save_session_to_dir, ParSettings, SavedSession, SavedSessionTab,
};
use par_core_lib::tabs::TabManager;
use par_core_lib::workspaces::{
    clear_favicons_for_profile, favicon_key_for_url, generate_profile_id_hex,
    load_favicon_data_url, load_workspaces_from_dir, parse_profile_id, save_favicon_png,
    DeleteProfileAction, WorkspaceStore, DEFAULT_WORKSPACE_ID,
};
use std::collections::{HashMap, HashSet};

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "par-ws-test-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn v1_session_migrates_to_personal_with_backup_and_broken_session_recovers() {
    let dir = temp_test_dir("migrate");
    // Realistic v1 3-tab session
    let v1_json = r#"{
        "version": 1,
        "activeIndex": 1,
        "tabs": [
            { "kind": "home", "url": "", "title": "Home", "pinned": false, "sleeping": false },
            { "kind": "web", "url": "https://github.com/thisisroot/par", "title": "Par", "pinned": false, "sleeping": false },
            { "kind": "web", "url": "https://example.com/", "title": "Example", "pinned": true, "sleeping": false }
        ]
    }"#;
    std::fs::write(dir.join("session.json"), v1_json).unwrap();

    let migrated = load_session_from_dir(&dir);
    assert_eq!(migrated.version, 2);
    assert_eq!(migrated.tabs.len(), 3);
    assert!(dir.join("session.v1.bak.json").exists(), "v1 backup must exist");
    for t in &migrated.tabs {
        assert_eq!(t.workspace_id.as_deref(), Some(DEFAULT_WORKSPACE_ID));
    }
    assert_eq!(
        migrated.tabs[2].pinned_url.as_deref(),
        Some("https://example.com/")
    );

    let mut mgr = TabManager::default();
    let valid_ws: HashSet<String> = [DEFAULT_WORKSPACE_ID.to_string()].into_iter().collect();
    let (spawn, used_rec) =
        mgr.restore_session_tabs(&migrated, &valid_ws, DEFAULT_WORKSPACE_ID, Some("recovered"), 10_000);
    assert!(!used_rec);
    assert!(spawn.is_some(), "active non-pinned web tab should wake");
    assert_eq!(mgr.list().len(), 3);
    // Pinned tab must restore asleep so startup stays fast
    assert!(mgr.list()[2].pinned);
    assert!(mgr.list()[2].sleeping);

    // Broken session.json recovers cleanly
    std::fs::write(dir.join("session.json"), "{broken json!!!").unwrap();
    let empty = load_session_from_dir(&dir);
    assert!(empty.tabs.is_empty());
    assert!(dir.join("session.bad.json").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn workspaces_store_profiles_sharing_deletion_and_corruption_recovery() {
    let dir = temp_test_dir("store");
    let settings = ParSettings::default();
    let mut store = WorkspaceStore::load(dir.clone(), &settings);
    assert!(!store.damaged_recovered);
    assert_eq!(store.file.workspaces.len(), 1);
    assert_eq!(store.file.workspaces[0].id, DEFAULT_WORKSPACE_ID);
    assert_eq!(store.file.workspaces[0].profile_id, None);

    // Separate accounts workspace gets a valid 16-byte hex profile_id
    let work = store
        .create_workspace("Work".into(), "briefcase".into(), "#7ce8c8".into(), "dark".into(), None)
        .unwrap();
    let work_pid = work.profile_id.clone().expect("Work should have own profile");
    assert!(parse_profile_id(&work_pid).is_some());

    // Shared accounts workspace shares Work's profile_id
    let work2 = store
        .create_workspace(
            "Work 2".into(),
            "code".into(),
            "#f4b97c".into(),
            "light".into(),
            Some(work.id.clone()),
        )
        .unwrap();
    assert_eq!(work2.profile_id.as_deref(), Some(work_pid.as_str()));

    // Duplicate layout without accounts gets a NEW distinct profile_id
    let dup = store.duplicate_workspace_layout(&work.id).unwrap();
    assert_ne!(dup.profile_id.as_deref(), Some(work_pid.as_str()));
    assert!(dup.profile_id.is_some());

    // Deleting Work keeps the shared profile because Work 2 still uses it
    let (removed_act, _) = store.delete_workspace(&work.id).unwrap();
    assert_eq!(removed_act, DeleteProfileAction::NoneShared, "shared profile must not be removed yet");

    // Deleting Work 2 now returns the unshared profile for deletion
    let (removed_act2, _) = store.delete_workspace(&work2.id).unwrap();
    assert_eq!(removed_act2, DeleteProfileAction::RemoveIsolatedProfile(work_pid.clone()));

    // Sharing Personal (profileId = None) must detect shared default profile
    let personal_share = store
        .create_workspace(
            "Personal 2".into(),
            "star".into(),
            "#a5d4ff".into(),
            "dark".into(),
            Some(DEFAULT_WORKSPACE_ID.into()),
        )
        .unwrap();
    assert_eq!(personal_share.profile_id, None);
    let (share_del_act, _) = store.delete_workspace(&personal_share.id).unwrap();
    assert_eq!(share_del_act, DeleteProfileAction::NoneShared);

    // Deleting Personal when NOT shared returns ClearDefaultProfile
    let (personal_del_act, _) = store.delete_workspace(DEFAULT_WORKSPACE_ID).unwrap();
    assert_eq!(personal_del_act, DeleteProfileAction::ClearDefaultProfile);

    // Cannot delete the last remaining workspace (dup)
    assert!(store.delete_workspace(&dup.id).is_err());

    // Corrupted workspaces.json recovers to Personal
    std::fs::write(dir.join("workspaces.json"), "not valid json").unwrap();
    let (wf, damaged, read_only) = load_workspaces_from_dir(&dir, &settings);
    assert!(damaged);
    assert!(!read_only);
    assert!(dir.join("workspaces.bad.json").exists());
    assert_eq!(wf.workspaces[0].id, DEFAULT_WORKSPACE_ID);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_ascii_profile_fail_closed_orphans_active_tab_ids_and_rgba_icon() {
    // 1. Non-ASCII 32-byte string must NOT panic in parse_profile_id
    let non_ascii_32_bytes = "éééééééééééééééé"; // 16 x 2 = 32 bytes
    assert_eq!(non_ascii_32_bytes.len(), 32);
    assert_eq!(parse_profile_id(non_ascii_32_bytes), None);

    // 2. Fail closed on invalid profile_id
    let dir = temp_test_dir("fail-closed");
    let settings = ParSettings::default();
    let mut store = WorkspaceStore::load(dir.clone(), &settings);
    let mut broken = store
        .create_workspace("Broken".into(), "code".into(), "#7ce8c8".into(), "dark".into(), None)
        .unwrap();
    broken.profile_id = Some("not-a-valid-hex-profile".into());
    store.file.workspaces.iter_mut().find(|w| w.id == broken.id).unwrap().profile_id =
        broken.profile_id.clone();
    assert!(store.resolve_profile_id_strict(&broken.id).is_err());
    assert!(store.resolve_profile_id_strict(DEFAULT_WORKSPACE_ID).unwrap().is_none());

    // 3. Pending profile delete persistence
    store.record_pending_profile_delete("abcdef0123456789abcdef0123456789".into()).unwrap();
    let reloaded_store = WorkspaceStore::load(dir.clone(), &settings);
    assert_eq!(
        reloaded_store.pending_profile_deletes(),
        vec!["abcdef0123456789abcdef0123456789".to_string()]
    );

    // 4. Orphaned tabs route to isolated "recovered" workspace asleep + active_tab_ids preserved
    let mut active_tab_ids = HashMap::new();
    active_tab_ids.insert(DEFAULT_WORKSPACE_ID.to_string(), "tab-99".to_string());
    let sess = SavedSession {
        version: 2,
        tabs: vec![
            SavedSessionTab {
                id: Some("tab-10".into()),
                kind: "web".into(),
                url: "https://a.example.com".into(),
                title: "A".into(),
                pinned: false,
                pinned_url: None,
                sleeping: true,
                workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
                group_id: None,
                icon_key: None,
            },
            SavedSessionTab {
                id: Some("tab-99".into()),
                kind: "web".into(),
                url: "https://b.example.com".into(),
                title: "B".into(),
                pinned: false,
                pinned_url: None,
                sleeping: true,
                workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
                group_id: None,
                icon_key: None,
            },
            SavedSessionTab {
                id: Some("tab-orphan".into()),
                kind: "web".into(),
                url: "https://secret.work.example".into(),
                title: "Work Secret".into(),
                pinned: false,
                pinned_url: None,
                sleeping: false,
                workspace_id: Some("ws-deleted-long-ago".into()),
                group_id: None,
                icon_key: None,
            },
        ],
        active_index: 0,
        active_workspace_id: Some("ws-deleted-long-ago".into()),
        active_tab_ids,
    };
    let valid: HashSet<String> = [DEFAULT_WORKSPACE_ID.to_string()].into_iter().collect();
    let mut mgr = TabManager::default();
    let (spawn, used_rec) =
        mgr.restore_session_tabs(&sess, &valid, DEFAULT_WORKSPACE_ID, Some("recovered"), 5000);
    assert!(used_rec, "orphan tab must trigger recovered workspace");
    assert_eq!(mgr.active_workspace_id(), DEFAULT_WORKSPACE_ID, "store active workspace wins over session");
    assert_eq!(spawn.as_ref().map(|t| t.id.as_str()), Some("tab-99"), "preserved active_tab_ids must win");
    let orphan = mgr.list().into_iter().find(|t| t.id == "tab-orphan").unwrap();
    assert_eq!(orphan.workspace_id, "recovered");
    assert!(orphan.sleeping, "orphaned tab must start asleep");

    // 5. RGBA startup icon save
    let big = vec![255u8; 32 * 32 * 4];
    let small = vec![128u8; 16 * 16 * 4];
    save_icon_rgba(&dir, &big, 32, &small, 16).unwrap();
    assert!(saved_icon_rgba_path(&dir).exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pins_max_24_groups_undo_and_100_tabs_across_5_workspaces() {
    let mut mgr = TabManager::default();

    // 5 workspaces x 20 web tabs = 100 tabs saved, only 1 awake on restore
    let mut saved_tabs = Vec::new();
    for w in 0..5 {
        let ws_id = if w == 0 {
            DEFAULT_WORKSPACE_ID.to_string()
        } else {
            format!("ws-{w}")
        };
        for t in 0..20 {
            saved_tabs.push(SavedSessionTab {
                id: None,
                kind: "web".into(),
                url: format!("https://site{w}-{t}.example.com/"),
                title: format!("Site {w}-{t}"),
                pinned: t < 2,
                pinned_url: (t < 2).then(|| format!("https://site{w}-{t}.example.com/")),
                sleeping: !(w == 0 && t == 2),
                workspace_id: Some(ws_id.clone()),
                group_id: None,
                icon_key: None,
            });
        }
    }
    let session = SavedSession {
        version: 2,
        tabs: saved_tabs,
        active_index: 2,
        active_workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
        active_tab_ids: Default::default(),
    };
    let dir = temp_test_dir("scale100");
    save_session_to_dir(&dir, &session).unwrap();
    let reloaded = load_session_from_dir(&dir);
    let valid_ws: HashSet<String> = (0..5)
        .map(|w| if w == 0 { DEFAULT_WORKSPACE_ID.to_string() } else { format!("ws-{w}") })
        .collect();
    let _ = mgr.restore_session_tabs(&reloaded, &valid_ws, DEFAULT_WORKSPACE_ID, Some("recovered"), 20_000);
    assert_eq!(mgr.list().len(), 100);
    let awake_count = mgr.list().iter().filter(|t| !t.sleeping).count();
    assert_eq!(awake_count, 1, "Only the single active tab should be awake at startup");

    // Grouping + close group + undo restore
    let ws0_unpinned: Vec<String> = mgr
        .tabs_in_workspace(DEFAULT_WORKSPACE_ID)
        .into_iter()
        .filter(|t| !t.pinned)
        .take(3)
        .map(|t| t.id)
        .collect();
    mgr.group_tabs(&ws0_unpinned, "grp-1");
    let (closed, _, _) = mgr.close_group_tabs("grp-1");
    assert_eq!(closed.len(), 3);
    assert_eq!(mgr.list().len(), 97);
    mgr.restore_tabs_snapshot(closed);
    assert_eq!(mgr.list().len(), 100);

    // Pinning clears group_id and respects 24-pin limit
    let mut pin_mgr = TabManager::default();
    for i in 0..26 {
        let plan = pin_mgr.prepare_create_tab(&format!("https://p{i}.example.com"), None);
        pin_mgr.set_tab_group(&plan.tab.id, Some("grp-x".into()));
        pin_mgr.toggle_pin(&plan.tab.id);
    }
    let pinned_count = pin_mgr.list().iter().filter(|t| t.pinned).count();
    assert_eq!(pinned_count, 24, "Max 24 pinned tabs per workspace");
    assert!(pin_mgr
        .list()
        .iter()
        .filter(|t| t.pinned)
        .all(|t| t.group_id.is_none()));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn favicon_cache_is_isolated_per_profile_and_size_limited() {
    let dir = temp_test_dir("favicons");
    let key = favicon_key_for_url("https://github.com/thisisroot/par").unwrap();
    assert_eq!(key, "github.com");

    let p1 = generate_profile_id_hex();
    let p2 = generate_profile_id_hex();
    assert_ne!(p1, p2);

    let fake_png = b"\x89PNG\r\n\x1a\nfake";
    let url1 = save_favicon_png(&dir, &p1, &key, fake_png).unwrap();
    assert!(url1.starts_with("data:image/png;base64,"));
    save_favicon_png(&dir, &p2, &key, fake_png).unwrap();

    // Oversized icon rejected
    let too_big = vec![0u8; 70_000];
    assert!(save_favicon_png(&dir, &p1, &key, &too_big).is_err());

    // Clearing p1 removes p1's icon without touching p2
    clear_favicons_for_profile(&dir, &p1);
    assert!(load_favicon_data_url(&dir, &p1, &key).is_none());
    assert!(load_favicon_data_url(&dir, &p2, &key).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn active_pinned_tab_wakes_with_saved_url_while_other_pins_stay_asleep() {
    let mut active_tab_ids = HashMap::new();
    active_tab_ids.insert(DEFAULT_WORKSPACE_ID.to_string(), "tab-pin-1".to_string());
    active_tab_ids.insert("ws-work".to_string(), "tab-work-pin".to_string());

    let session = SavedSession {
        version: 2,
        tabs: vec![
            SavedSessionTab {
                id: Some("tab-pin-1".into()),
                kind: "web".into(),
                url: "https://mail.example.com/inbox/thread/42".into(),
                title: "Thread 42".into(),
                pinned: true,
                pinned_url: Some("https://mail.example.com/".into()),
                sleeping: false,
                workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
                group_id: None,
                icon_key: None,
            },
            SavedSessionTab {
                id: Some("tab-pin-2".into()),
                kind: "web".into(),
                url: "https://chat.example.com/room/1".into(),
                title: "Chat".into(),
                pinned: true,
                pinned_url: Some("https://chat.example.com/".into()),
                sleeping: true,
                workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
                group_id: None,
                icon_key: None,
            },
            SavedSessionTab {
                id: Some("tab-regular".into()),
                kind: "web".into(),
                url: "https://docs.example.com/".into(),
                title: "Docs".into(),
                pinned: false,
                pinned_url: None,
                sleeping: true,
                workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
                group_id: None,
                icon_key: None,
            },
            SavedSessionTab {
                id: Some("tab-work-pin".into()),
                kind: "web".into(),
                url: "https://work.example.com/board/9".into(),
                title: "Board 9".into(),
                pinned: true,
                pinned_url: Some("https://work.example.com/".into()),
                sleeping: true,
                workspace_id: Some("ws-work".into()),
                group_id: None,
                icon_key: None,
            },
        ],
        active_index: 0,
        active_workspace_id: Some(DEFAULT_WORKSPACE_ID.into()),
        active_tab_ids,
    };

    let valid_ws: HashSet<String> = [DEFAULT_WORKSPACE_ID.to_string(), "ws-work".to_string()]
        .into_iter()
        .collect();

    // 1. Restore with active pinned tab in default workspace: wakes with saved url, second pin stays asleep.
    let mut mgr = TabManager::default();
    let (spawn, _) = mgr.restore_session_tabs(
        &session,
        &valid_ws,
        DEFAULT_WORKSPACE_ID,
        Some("recovered"),
        10_000,
    );
    let spawned = spawn.expect("active pinned tab must wake on restore");
    assert_eq!(spawned.id, "tab-pin-1");
    assert_eq!(spawned.url, "https://mail.example.com/inbox/thread/42");
    assert!(!spawned.sleeping);
    let pin1 = mgr.tab_by_id("tab-pin-1").unwrap();
    assert!(pin1.active && !pin1.sleeping);
    let pin2 = mgr.tab_by_id("tab-pin-2").unwrap();
    assert!(!pin2.active && pin2.sleeping, "non-active pin must stay asleep");
    let work_pin = mgr.tab_by_id("tab-work-pin").unwrap();
    assert!(work_pin.sleeping, "pin in inactive workspace must stay asleep");

    // 2. Switching to a workspace whose last active tab is a sleeping pin wakes it with saved url.
    let ws_plan = mgr.prepare_switch_workspace("ws-work", 11_000);
    let woken_work = ws_plan
        .wake_tab
        .expect("switching to workspace with sleeping active pin must wake it");
    assert_eq!(woken_work.id, "tab-work-pin");
    assert_eq!(woken_work.url, "https://work.example.com/board/9");
    assert!(!mgr.tab_by_id("tab-work-pin").unwrap().sleeping);

    // 3. Closing an active regular tab so a sleeping pin becomes next active wakes that pin.
    let _ = mgr.prepare_switch_workspace(DEFAULT_WORKSPACE_ID, 12_000);
    let _ = mgr.prepare_switch_tab_at("tab-regular", 13_000);
    mgr.revert_wake_to_sleeping("tab-pin-1");
    let next_id = mgr
        .remove_tab_with_policy("tab-regular", "neighbour")
        .expect("neighbour pin should be selected");
    let wake_plan = mgr.prepare_switch_tab_at(&next_id, 14_000);
    let woken_pin = wake_plan
        .wake_tab
        .expect("activating sleeping pin after tab close must wake it");
    assert!(woken_pin.pinned);
    assert!(!mgr.tab_by_id(&next_id).unwrap().sleeping);

    // 4. Restore with a chosen startup workspace ("ws-work") whose active tab is pinned.
    let mut mgr_startup = TabManager::default();
    let (startup_spawn, _) = mgr_startup.restore_session_tabs(
        &session,
        &valid_ws,
        "ws-work",
        Some("recovered"),
        15_000,
    );
    let startup_tab = startup_spawn.expect("startup workspace active pin must wake");
    assert_eq!(startup_tab.id, "tab-work-pin");
    assert_eq!(startup_tab.url, "https://work.example.com/board/9");
    assert!(mgr_startup.tab_by_id("tab-pin-1").unwrap().sleeping);
}
