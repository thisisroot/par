use par_core_lib::ai::cli::{
    ensure_gemini_deny_policy, gemini_has_selected_auth, run_cli_path_stdin, ByteLineBuffer,
    Utf8StreamDecoder,
};
use par_core_lib::tabs::{is_blocked_tab_url, normalize_url, TabManager, SLEEP_AFTER_MS};
use url::Url;

#[test]
fn url_and_search_parsing_handles_special_chars_and_local_hosts() {
    // Bug 9: special characters encoded properly
    let csharp = normalize_url("C# tutorial");
    assert!(csharp.starts_with("https://duckduckgo.com/?q="));
    assert!(csharp.contains("C%23"), "expected %23 in {csharp}");

    let att = normalize_url("AT&T plans");
    assert!(att.contains("AT%26T"), "expected %26 in {att}");

    let cpp = normalize_url("C++");
    assert!(cpp.contains("C%2B%2B"), "expected %2B%2B in {cpp}");

    // Bug 10: localhost, IPs, host:port default to http://
    assert_eq!(normalize_url("localhost:3000"), "http://localhost:3000");
    assert_eq!(normalize_url("localhost"), "http://localhost");
    assert_eq!(
        normalize_url("127.0.0.1:8080/api"),
        "http://127.0.0.1:8080/api"
    );
    assert_eq!(normalize_url("[::1]:5173"), "http://[::1]:5173");
    assert_eq!(normalize_url("devbox:9000"), "http://devbox:9000");

    // Non-TLD file/tech names like node.js should be searched, not treated as a domain
    let nodejs = normalize_url("node.js");
    assert!(
        nodejs.starts_with("https://duckduckgo.com/?q="),
        "expected search for node.js, got {nodejs}"
    );

    // Real domains get https://
    assert_eq!(normalize_url("example.com"), "https://example.com");
    assert_eq!(normalize_url("docs.rs/tauri"), "https://docs.rs/tauri");

    // Persian text searches cleanly
    let persian = normalize_url("سلام دنیا");
    assert!(persian.starts_with("https://duckduckgo.com/?q="));
    assert!(
        persian.contains("%D8%B3%D9%84%D8%A7%D9%85"),
        "expected percent-encoded Persian in {persian}"
    );
}

#[test]
fn blocked_internal_origins_are_rejected() {
    assert!(is_blocked_tab_url(
        &Url::parse("http://tauri.localhost/index.html").unwrap()
    ));
    assert!(is_blocked_tab_url(
        &Url::parse("https://sub.tauri.localhost/").unwrap()
    ));
    assert!(is_blocked_tab_url(
        &Url::parse("tauri://localhost").unwrap()
    ));
    assert!(is_blocked_tab_url(&Url::parse("par://settings").unwrap()));
    assert!(!is_blocked_tab_url(
        &Url::parse("https://example.com").unwrap()
    ));
}

#[test]
fn sleep_timer_updates_when_leaving_active_tab() {
    let mut mgr = TabManager::default();
    let p1 = mgr.prepare_create_tab_at("https://example.com", None, 1_000);
    let t1 = p1.tab.id;

    // User reads tab 1 for 20 minutes, then opens tab 2 at t = 20m
    let twenty_min = 20 * 60 * 1000;
    let _p2 = mgr.prepare_create_tab_at("https://rust-lang.org", None, 1_000 + twenty_min);

    // 1 minute later, tab 1 must NOT sleep yet (it was only left 1 minute ago)
    assert!(
        mgr.collect_idle_tabs_to_sleep(1_000 + twenty_min + 60_000)
            .is_none(),
        "tab 1 should not sleep 1 minute after leaving it"
    );

    // After SLEEP_AFTER_MS (15m) from leaving, tab 1 should sleep
    let slept = mgr
        .collect_idle_tabs_to_sleep(1_000 + twenty_min + SLEEP_AFTER_MS)
        .expect("tab 1 should sleep 15m after leaving");
    assert_eq!(slept.0, vec![t1]);
}

#[test]
fn closing_active_tab_selects_opener_or_neighbour() {
    let mut mgr = TabManager::default();
    let t1 = mgr.prepare_create_tab("https://one.example", None).tab.id;
    let t2 = mgr.prepare_create_tab("https://two.example", None).tab.id;
    let t3 = mgr.prepare_create_tab("https://three.example", None).tab.id;

    // Switch to middle tab t2, then close it -> should pick right neighbour t3
    mgr.prepare_switch_tab(&t2);
    assert_eq!(mgr.remove_tab(&t2), Some(t3.clone()));

    // Open t4 with opener t1, then close t4 -> should jump back to opener t1 (not t3)
    let t4 = mgr
        .prepare_create_tab("https://four.example", Some(t1.clone()))
        .tab
        .id;
    assert_eq!(mgr.remove_tab(&t4), Some(t1.clone()));

    // Switch to last tab t3 and close it -> should pick left neighbour t1
    mgr.prepare_switch_tab(&t3);
    assert_eq!(mgr.remove_tab(&t3), Some(t1));
}

#[test]
fn rollback_and_wake_failure_preserve_consistent_state() {
    let mut mgr = TabManager::default();
    let t1 = mgr.prepare_create_tab("https://one.example", None).tab.id;
    let plan = mgr.prepare_create_tab("https://two.example", None);

    // Rollback failed new tab -> t1 becomes active again
    let restored = mgr.rollback_tab(&plan.tab.id, plan.prev_active_id.as_deref());
    assert_eq!(restored, Some(t1.clone()));
    assert!(mgr.list().iter().any(|t| t.id == t1 && t.active));

    // Wake failure reverts tab back to sleeping
    let t2 = mgr.prepare_create_tab("https://two.example", None).tab.id;
    assert!(mgr.mark_sleeping(&t1));
    let switch = mgr.prepare_switch_tab(&t1);
    assert!(switch.wake_tab.is_some());
    mgr.revert_wake_to_sleeping(&t1);
    assert!(mgr.is_tab_sleeping(&t1));
    assert!(!mgr.is_tab_sleeping(&t2));
}

#[test]
fn per_site_zoom_updates_only_matching_site() {
    let mut mgr = TabManager::default();
    let t1 = mgr.prepare_create_tab("https://example.com/a", None).tab.id;
    let t2 = mgr.prepare_create_tab("https://other.org/x", None).tab.id;
    let t3 = mgr.prepare_create_tab("https://example.com/b", None).tab.id;

    // Active tab is t3 (example.com/b). Zooming in should affect t1 and t3, not t2.
    let (zoom, affected) = mgr.adjust_zoom_only(0.2, false);
    assert!((zoom - 1.2).abs() < 1e-6);
    assert_eq!(affected, vec![t1.clone(), t3.clone()]);
    assert!((mgr.zoom_for_url("https://example.com/c") - 1.2).abs() < 1e-6);
    assert!((mgr.zoom_for_url("https://other.org/x") - 1.0).abs() < 1e-6);
    let _ = t2;
}

#[test]
fn utf8_stream_decoder_never_breaks_multibyte_chars_at_any_boundary() {
    let sample = "سلام بر دنیای زیبا 🪶 مرحبا بالعالم 🚀 Zażółć gęślą jaźń ✨ 👩‍💻";
    let bytes = sample.as_bytes();

    // Split at every single byte offset (2-chunk split)
    for split in 0..=bytes.len() {
        let mut dec = Utf8StreamDecoder::default();
        let mut out = String::new();
        out.push_str(&dec.push(&bytes[..split]));
        out.push_str(&dec.push(&bytes[split..]));
        out.push_str(&dec.finish());
        assert_eq!(out, sample, "mismatch at split={split}");
    }

    // Feed 1 byte at a time
    let mut dec = Utf8StreamDecoder::default();
    let mut out = String::new();
    for b in bytes {
        out.push_str(&dec.push(&[*b]));
    }
    out.push_str(&dec.finish());
    assert_eq!(out, sample);

    // ByteLineBuffer with multi-byte JSON lines split 1 byte at a time
    let json_lines = "{\"c\":\"سلام\"}\n{\"c\":\"🪶\"}\n";
    let mut lbuf = ByteLineBuffer::default();
    let mut collected = Vec::new();
    for b in json_lines.as_bytes() {
        collected.extend(lbuf.push(&[*b]));
    }
    if let Some(last) = lbuf.finish() {
        collected.push(last);
    }
    assert_eq!(collected, vec!["{\"c\":\"سلام\"}", "{\"c\":\"🪶\"}"]);
}

#[cfg(windows)]
#[test]
fn fake_cmd_cli_receives_100k_special_chars_via_stdin_without_injection() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let tmp_dir = std::env::temp_dir().join(format!(
            "par-fake-cli-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let marker = tmp_dir.join("INJECTED.txt");
        let _ = std::fs::remove_file(&marker);

        // Fake .cmd CLI that simply echoes raw UTF-8 stdin to stdout using node
        let fake_cmd = tmp_dir.join("fake-cli.cmd");
        let cmd_body = "@echo off\r\nnode -e \"process.stdin.pipe(process.stdout)\"\r\n";
        std::fs::write(&fake_cmd, cmd_body).expect("write fake-cli.cmd");

        let dangerous_prefix = format!(
            "Page title: \"Hello\" & echo INJECTED > \"{}\" & %USERNAME%\nLine 2: | < > ^ !\nPersian: سلام 🪶\n",
            marker.display()
        );
        let padding = "A".repeat(100_000);
        let payload = format!("{dangerous_prefix}{padding}");

        let result = run_cli_path_stdin(&fake_cmd, &["--constant"], None, payload.clone())
            .await
            .expect("fake .cmd CLI should succeed");

        assert!(
            !marker.exists(),
            "command injection occurred: marker file was created!"
        );
        assert_eq!(result.len(), payload.len(), "100k+ payload was truncated");
        assert_eq!(result, payload, "stdin payload did not arrive unchanged");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    });
}

#[test]
fn gemini_auth_detection_requires_selected_method_or_env() {
    // Credentials file alone without settings.json selectedType is NOT ready (exits 41)
    assert!(!gemini_has_selected_auth(None, true, false));
    assert!(!gemini_has_selected_auth(Some("{}"), true, false));
    assert!(!gemini_has_selected_auth(
        Some(r#"{"security":{"auth":{}}}"#),
        true,
        false
    ));

    // OAuth selectedType requires oauth_creds.json
    let oauth_cfg = r#"{"security":{"auth":{"selectedType":"oauth-personal"}}}"#;
    assert!(!gemini_has_selected_auth(Some(oauth_cfg), false, false));
    assert!(gemini_has_selected_auth(Some(oauth_cfg), true, false));

    // Legacy selectedAuthType or API key / Vertex env vars
    assert!(gemini_has_selected_auth(
        Some(r#"{"selectedAuthType":"gemini-api-key"}"#),
        false,
        false
    ));
    assert!(gemini_has_selected_auth(None, false, true));
}

#[test]
fn gemini_deny_all_policy_file_is_valid_and_accepted_by_cli() {
    let tmp = std::env::temp_dir().join(format!("par-gemini-policy-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    std::env::set_var("PAR_DATA_DIR", &tmp);

    let policy_path = ensure_gemini_deny_policy().expect("policy file created");
    let raw = std::fs::read_to_string(&policy_path).expect("read policy");
    assert!(!raw.starts_with('\u{FEFF}'), "policy TOML must not have UTF-8 BOM");
    assert!(raw.contains("toolName = \"*\""));
    assert!(raw.contains("decision = \"deny\""));
    assert!(raw.contains("priority = 999"));

    if let Ok(gemini_bin) = which::which("gemini") {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let policy_str = policy_path.to_string_lossy().to_string();
        let out = rt.block_on(async {
            run_cli_path_stdin(
                &gemini_bin,
                &["--policy", &policy_str, "-o", "text"],
                Some(&tmp),
                "hi".into(),
            )
            .await
        });
        let msg = match out {
            Ok(s) => s,
            Err(e) => e,
        };
        assert!(
            !msg.contains("Policy file error"),
            "Gemini rejected policy file: {msg}"
        );
        assert!(
            !msg.contains("Approval mode overridden"),
            "Unexpected approval mode override warning: {msg}"
        );
    }

    std::env::remove_var("PAR_DATA_DIR");
    let _ = std::fs::remove_dir_all(&tmp);
}
