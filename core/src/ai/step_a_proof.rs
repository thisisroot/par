use crate::ai::cli::make_command;
use crate::ai::mcp_bridge::{McpToolDef, ParActPipeServer, ToolCallHandler, ENV_ACT_PIPE, ENV_ACT_TOKEN};
use crate::ai::page_act;
use crate::commands::AppState;
use crate::tabs;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::io::AsyncWriteExt;

async fn read_page_state(app: &AppHandle, tab_id: &str) -> Result<Value, String> {
    let params = json!({
        "expression": "window.__PAR_TEST_STATE__ || null",
        "returnByValue": true
    })
    .to_string();
    let raw = tabs::call_tab_cdp(app, tab_id, "Runtime.evaluate", &params).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(v.get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .unwrap_or(Value::Null))
}

async fn wait_for_ready(app: &AppHandle, tab_id: &str, expected_substr: &str) -> bool {
    for _ in 0..40 {
        if let Ok(snap) = page_act::look_at_tab(app, tab_id).await {
            if snap.url.contains(expected_substr) && !snap.elements.is_empty() {
                return true;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

fn open_test_tab(app: &AppHandle, url: &str) -> Result<String, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "Missing AppState".to_string())?;
    let (general, tabs_cfg) = state
        .settings
        .lock()
        .map(|s| (s.current.general.clone(), s.current.tabs.clone()))
        .unwrap_or_default();
    let plan = {
        let mut mgr = state.tabs.lock().map_err(|_| "Lock poisoned".to_string())?;
        // Ensure a non-zero viewport in case UI hasn't reported one yet
        if mgr.viewport().width < 200.0 || mgr.viewport().height < 200.0 {
            mgr.set_viewport_only(tabs::ViewportRect {
                x: 60.0,
                y: 80.0,
                width: 960.0,
                height: 680.0,
            });
        }
        mgr.prepare_create_tab_with_settings(url, None, &general, &tabs_cfg, tabs::now_ms())
    };
    for id in &plan.hide_ids {
        if let Some(wv) = app.get_webview(id) {
            let _ = wv.hide();
        }
    }
    tabs::spawn_tab_webview(
        app,
        &plan.tab,
        plan.viewport,
        false,
        plan.zoom_level,
    )?;
    Ok(plan.tab.id)
}

async fn run_claude_once(
    mcp_cfg_path: &PathBuf,
    pipe_name: &str,
    token: &str,
    prompt: &str,
) -> Value {
    let bin_path = match which::which("claude") {
        Ok(p) => p,
        Err(e) => return json!({ "error": format!("claude not found: {e}") }),
    };
    let workdir = std::env::temp_dir().join("par-step-a-empty-wd");
    let _ = std::fs::create_dir_all(&workdir);

    let cfg_str = mcp_cfg_path.to_string_lossy().to_string();
    let args = [
        "-p",
        "--tools",
        "",
        "--strict-mcp-config",
        "--mcp-config",
        cfg_str.as_str(),
        "--disable-slash-commands",
        "--allowedTools",
        "mcp__par__*",
        "--permission-mode",
        "dontAsk",
        "--output-format",
        "json",
    ];
    let mut cmd = make_command(&bin_path, &args, Some(&workdir));
    cmd.env(ENV_ACT_PIPE, pipe_name)
        .env(ENV_ACT_TOKEN, token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return json!({ "error": format!("spawn claude failed: {e}") }),
    };

    if let Some(mut stdin) = child.stdin.take() {
        let input = prompt.to_string();
        tokio::spawn(async move {
            let _ = stdin.write_all(input.as_bytes()).await;
            let _ = stdin.flush().await;
            drop(stdin);
        });
    }

    match tokio::time::timeout(Duration::from_secs(75), child.wait_with_output()).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let parsed_stdout: Value =
                serde_json::from_str(&stdout).unwrap_or_else(|_| Value::String(stdout.clone()));
            json!({
                "success": out.status.success(),
                "exitCode": out.status.code(),
                "stdout": parsed_stdout,
                "stderr": stderr
            })
        }
        Ok(Err(e)) => json!({ "error": format!("wait error: {e}") }),
        Err(_) => {
            // child has kill_on_drop(true) via make_command
            json!({ "error": "claude timed out after 75s" })
        }
    }
}

pub fn spawn_if_configured(app: AppHandle) {
    let base_url = match std::env::var("PAR_STEP_A_PROOF_URL") {
        Ok(v) if !v.trim().is_empty() => v.trim().trim_end_matches('/').to_string(),
        _ => return,
    };
    let out_path = match std::env::var("PAR_STEP_A_PROOF_OUT") {
        Ok(v) if !v.trim().is_empty() => PathBuf::from(v),
        _ => return,
    };

    tauri::async_runtime::spawn(async move {
        // Give main window a moment to finish initial mount.
        tokio::time::sleep(Duration::from_millis(1200)).await;

        let debug_port_env = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").ok();
        let extra_only = std::env::var("PAR_STEP_A_EXTRA_ONLY").ok().as_deref() == Some("1");
        let mut report = json!({
            "debugPortEnv": debug_port_env,
            "extraOnly": extra_only,
            "visibleTab": {},
            "hiddenTab": {},
            "claudeMcp": {},
            "canvasGrid": {},
            "drag": {},
            "crossOriginFrame": {}
        });

        let login_url = format!("{base_url}/login");
        let tab1_res = open_test_tab(&app, &login_url);
        let tab1_id = match tab1_res {
            Ok(id) => id,
            Err(e) => {
                report["visibleTab"] = json!({ "error": e });
                let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap());
                app.exit(1);
                return;
            }
        };

        if extra_only {
            // --- EXTRA PROOF 1: Cross-origin iframe via Target.attachToTarget + CallDevToolsProtocolMethodForSession ---
            let _ = wait_for_ready(&app, &tab1_id, "/login").await;
            tokio::time::sleep(Duration::from_millis(600)).await;
            let xorigin_inspect = page_act::inspect_cross_origin_frames_cdp(&app, &tab1_id).await;

            // Also test clicking the cross-origin iframe button by viewport point (main frame Input.dispatchMouseEvent)
            let iframe_rect_raw = tabs::call_tab_cdp(
                &app,
                &tab1_id,
                "Runtime.evaluate",
                &json!({
                    "expression": "(() => { const f = document.getElementById('cross-frame'); const r = f.getBoundingClientRect(); return { left: r.left, top: r.top, w: r.width, h: r.height }; })()",
                    "returnByValue": true
                }).to_string(),
            )
            .await
            .ok();
            let iframe_rect: Value = iframe_rect_raw
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
                .unwrap_or(Value::Null);

            let mut xorigin_click_verify = Value::Null;
            if let (Some(left), Some(top)) = (
                iframe_rect.get("left").and_then(|v| v.as_f64()),
                iframe_rect.get("top").and_then(|v| v.as_f64()),
            ) {
                // Button is at (8 + 90, 8 + 18) inside the iframe
                let _ = page_act::click_point_cdp(&app, &tab1_id, left + 98.0, top + 26.0, None).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                // Read back __XORIGIN_STATE__ via session CDP
                if let Ok(targets_raw) = tabs::call_tab_cdp(&app, &tab1_id, "Target.getTargets", "{}").await {
                    if let Ok(tv) = serde_json::from_str::<Value>(&targets_raw) {
                        if let Some(arr) = tv.get("targetInfos").and_then(|a| a.as_array()) {
                            for t in arr {
                                if t.get("type").and_then(|v| v.as_str()) == Some("iframe") {
                                    if let Some(tid) = t.get("targetId").and_then(|v| v.as_str()) {
                                        if let Ok(att) = tabs::call_tab_cdp(
                                            &app,
                                            &tab1_id,
                                            "Target.attachToTarget",
                                            &json!({ "targetId": tid, "flatten": true }).to_string(),
                                        )
                                        .await
                                        {
                                            if let Some(sid) = serde_json::from_str::<Value>(&att)
                                                .ok()
                                                .and_then(|v| v.get("sessionId").and_then(|s| s.as_str()).map(|s| s.to_string()))
                                            {
                                                if let Ok(st) = tabs::call_tab_cdp_for_session(
                                                    &app,
                                                    &tab1_id,
                                                    &sid,
                                                    "Runtime.evaluate",
                                                    &json!({ "expression": "window.__XORIGIN_STATE__ || null", "returnByValue": true }).to_string(),
                                                )
                                                .await
                                                {
                                                    xorigin_click_verify = serde_json::from_str::<Value>(&st)
                                                        .ok()
                                                        .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
                                                        .unwrap_or(Value::Null);
                                                }
                                                let _ = tabs::call_tab_cdp(
                                                    &app,
                                                    &tab1_id,
                                                    "Target.detachFromTarget",
                                                    &json!({ "sessionId": sid }).to_string(),
                                                )
                                                .await;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            report["crossOriginFrame"] = json!({
                "inspect": xorigin_inspect,
                "iframeRect": iframe_rect,
                "clickStateAfterMainDispatch": xorigin_click_verify
            });

            // --- EXTRA PROOF 2: Canvas Grid (screenshot, click cell by point, type, select range, private paste block, read back) ---
            let grid_url = format!("{base_url}/canvas-grid");
            let _ = tabs::call_tab_cdp(
                &app,
                &tab1_id,
                "Page.navigate",
                &json!({ "url": grid_url }).to_string(),
            )
            .await;
            tokio::time::sleep(Duration::from_millis(800)).await;

            let shot = page_act::capture_screenshot_cdp(&app, &tab1_id).await;
            let state0 = read_page_state(&app, &tab1_id).await.unwrap_or(Value::Null);
            let rect = state0.get("canvasRect").cloned().unwrap_or(Value::Null);
            let cleft = rect.get("left").and_then(|v| v.as_f64()).unwrap_or(16.0);
            let ctop = rect.get("top").and_then(|v| v.as_f64()).unwrap_or(50.0);

            // Click cell (row=1, col=1) -> B2: OX=20, OY=20, CELL_W=100, CELL_H=36 -> center=(20+150, 20+54)
            let click_b2 = page_act::click_point_cdp(&app, &tab1_id, cleft + 170.0, ctop + 74.0, None).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let type_b2 = page_act::type_text_cdp(&app, &tab1_id, None, "Hello", None, None).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let state_after_type = read_page_state(&app, &tab1_id).await.unwrap_or(Value::Null);

            // Select range B2:C3 via Shift+ArrowRight, Shift+ArrowDown (modifiers=8 for Shift)
            let sel_r = page_act::press_key_with_modifiers_cdp(&app, &tab1_id, "ArrowRight", 8, None).await;
            let sel_d = page_act::press_key_with_modifiers_cdp(&app, &tab1_id, "ArrowDown", 8, None).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let state_after_select = read_page_state(&app, &tab1_id).await.unwrap_or(Value::Null);

            // Paste 2x2 block via private buffer (does NOT touch Windows OS clipboard!)
            let paste_res = page_act::paste_private_buffer_cdp(
                &app,
                &tab1_id,
                "Name\tCity\nAlice\tTehran",
            )
            .await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let state_after_paste = read_page_state(&app, &tab1_id).await.unwrap_or(Value::Null);

            report["canvasGrid"] = json!({
                "screenshot": shot,
                "clickB2": click_b2.is_ok(),
                "typeB2": type_b2.is_ok(),
                "stateAfterType": state_after_type,
                "selectRangeOk": sel_r.is_ok() && sel_d.is_ok(),
                "stateAfterSelect": state_after_select,
                "pastePrivateResult": paste_res,
                "stateAfterPaste": state_after_paste
            });

            // --- EXTRA PROOF 3: Drag (both pointer drag and HTML5 drag-and-drop) ---
            let drag_url = format!("{base_url}/drag");
            let _ = tabs::call_tab_cdp(
                &app,
                &tab1_id,
                "Page.navigate",
                &json!({ "url": drag_url }).to_string(),
            )
            .await;
            tokio::time::sleep(Duration::from_millis(800)).await;

            // Pointer drag: from (85, 80) to (390, 85)
            let p_drag = page_act::drag_cdp(&app, &tab1_id, 85.0, 80.0, 390.0, 85.0, 12, None).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            // HTML5 drag: from (85, 200) to (390, 205)
            let h5_drag = page_act::drag_cdp(&app, &tab1_id, 85.0, 200.0, 390.0, 205.0, 12, None).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            let drag_state = read_page_state(&app, &tab1_id).await.unwrap_or(Value::Null);

            report["drag"] = json!({
                "pointerDragCallOk": p_drag.is_ok(),
                "html5DragCallOk": h5_drag.is_ok(),
                "pageState": drag_state
            });

            let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap());
            app.exit(0);
            return;
        }

        // --- TEST 1: Visible tab look + real click/type + React controlled input + focus + iframes ---

        let ready1 = wait_for_ready(&app, &tab1_id, "/login").await;
        let snap1 = page_act::look_at_tab(&app, &tab1_id).await;
        let mut vis = json!({ "ready": ready1 });

        if let Ok(ref s) = snap1 {
            let same_origin_btn = s
                .elements
                .iter()
                .any(|e| e.name.contains("Same-Origin Frame Btn"));
            let cross_origin_btn = s
                .elements
                .iter()
                .any(|e| e.name.contains("Cross-Origin Frame Btn"));
            vis["initialLook"] = json!({
                "url": s.url,
                "title": s.title,
                "rawAxNodeCount": s.raw_ax_node_count,
                "interactiveCount": s.elements.len(),
                "frames": s.frames,
                "sameOriginIframeInAxTree": same_origin_btn,
                "crossOriginIframeInAxTree": cross_origin_btn,
                "elements": s.elements
            });

            // Click "Sign in" button
            if let Some(sign_in_btn) = s
                .elements
                .iter()
                .find(|e| e.role == "button" && e.name.contains("Sign in"))
            {
                let click_res =
                    page_act::click_backend_node_cdp(&app, &tab1_id, sign_in_btn.backend_node_id, None, None)
                        .await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                let after_click_snap = page_act::look_at_tab(&app, &tab1_id).await.ok();
                let after_click_state = read_page_state(&app, &tab1_id).await.ok();
                vis["clickSignIn"] = json!({
                    "result": click_res,
                    "activeElementAfterClick": after_click_snap.as_ref().map(|x| x.active_element.clone()),
                    "pageState": after_click_state
                });

                // Type into React-style controlled email input
                if let Some(email_el) = after_click_snap.as_ref().and_then(|x| {
                    x.elements
                        .iter()
                        .find(|e| e.role == "textbox" && e.name.to_ascii_lowercase().contains("email"))
                }) {
                    let type_res = page_act::type_text_cdp(
                        &app,
                        &tab1_id,
                        Some(email_el.backend_node_id),
                        "alice@example.test",
                        None,
                        None,
                    )
                    .await;
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    let after_type_state = read_page_state(&app, &tab1_id).await.ok();
                    vis["typeEmail"] = json!({
                        "result": type_res,
                        "pageState": after_type_state
                    });

                    // Press Enter to advance to password step
                    let enter_res = page_act::press_key_cdp(&app, &tab1_id, "Enter", None).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let after_enter_snap = page_act::look_at_tab(&app, &tab1_id).await.ok();
                    let after_enter_state = read_page_state(&app, &tab1_id).await.ok();
                    vis["pressEnter"] = json!({
                        "result": enter_res,
                        "activeElementAfterEnter": after_enter_snap.as_ref().map(|x| x.active_element.clone()),
                        "pageState": after_enter_state
                    });
                }
            }
        } else if let Err(ref e) = snap1 {
            vis["error"] = json!(e);
        }
        report["visibleTab"] = vis;

        // --- TEST 2: Hidden (background) tab behind another ---
        let other_url = format!("{base_url}/other");
        let tab2_id = open_test_tab(&app, &other_url).ok();
        tokio::time::sleep(Duration::from_millis(600)).await;
        // Tab 1 is now hidden via wv.hide() because Tab 2 is active.
        let hidden_url = format!("{base_url}/hidden-test");
        let nav_params = json!({ "url": hidden_url }).to_string();
        let nav_res = tabs::call_tab_cdp(&app, &tab1_id, "Page.navigate", &nav_params).await;
        let ready_hidden = wait_for_ready(&app, &tab1_id, "/hidden-test").await;

        let mut hid = json!({
            "activeForegroundTab": tab2_id,
            "hiddenTargetTab": tab1_id,
            "navigateResult": nav_res.is_ok(),
            "ready": ready_hidden
        });

        match page_act::look_at_tab(&app, &tab1_id).await {
            Ok(hs) => {
                hid["look"] = json!({
                    "ok": true,
                    "url": hs.url,
                    "title": hs.title,
                    "interactiveCount": hs.elements.len(),
                    "elements": hs.elements
                });
                if let Some(btn) = hs
                    .elements
                    .iter()
                    .find(|e| e.role == "button" && e.name.contains("Reveal Form"))
                {
                    let c_res =
                        page_act::click_backend_node_cdp(&app, &tab1_id, btn.backend_node_id, None, None).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let hs2 = page_act::look_at_tab(&app, &tab1_id).await.ok();
                    let st_click = read_page_state(&app, &tab1_id).await.ok();
                    hid["click"] = json!({ "result": c_res, "pageState": st_click });

                    if let Some(inp) = hs2.as_ref().and_then(|x| {
                        x.elements.iter().find(|e| e.role == "textbox")
                    }) {
                        let t_res = page_act::type_text_cdp(
                            &app,
                            &tab1_id,
                            Some(inp.backend_node_id),
                            "bg-typed-ok",
                            None,
                            None,
                        )
                        .await;
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        let k_res = page_act::press_key_cdp(&app, &tab1_id, "Enter", None).await;
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        let st_final = read_page_state(&app, &tab1_id).await.ok();
                        hid["type"] = json!({ "result": t_res });
                        hid["enter"] = json!({ "result": k_res });
                        hid["finalPageState"] = json!(st_final);
                    }
                }
            }
            Err(e) => {
                hid["look"] = json!({ "ok": false, "error": e });
            }
        }
        report["hiddenTab"] = hid;

        // --- TEST 3: Claude Code locked to Par's tools only over Named Pipe ---
        // Bring Tab 1 back to visible on /login for Claude to read.
        if let Some(t2) = &tab2_id {
            if let Some(wv2) = app.get_webview(t2) {
                let _ = wv2.hide();
            }
        }
        if let Some(wv1) = app.get_webview(&tab1_id) {
            let _ = wv1.show();
        }
        let _ = tabs::call_tab_cdp(
            &app,
            &tab1_id,
            "Page.navigate",
            &json!({ "url": login_url }).to_string(),
        )
        .await;
        let _ = wait_for_ready(&app, &tab1_id, "/login").await;

        let tool_call_count = Arc::new(AtomicUsize::new(0));
        let count_c = tool_call_count.clone();
        let app_c = app.clone();
        let tab1_c = tab1_id.clone();

        let tools = vec![McpToolDef {
            name: "par_read_page".into(),
            description: "Read the active Par browser tab's title, URL, visible text, and interactive elements.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        }];

        let handler: ToolCallHandler = Arc::new(move |name, _args| {
            let app_h = app_c.clone();
            let tab_h = tab1_c.clone();
            let count_h = count_c.clone();
            Box::pin(async move {
                if name != "par_read_page" {
                    return Err(format!("Unknown tool: {name}"));
                }
                count_h.fetch_add(1, Ordering::SeqCst);
                let snap = page_act::look_at_tab(&app_h, &tab_h).await?;
                Ok(serde_json::to_value(snap).unwrap_or_else(|_| json!({})))
            })
        });

        match ParActPipeServer::start(tools, handler) {
            Ok(mut pipe_srv) => {
                let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("par-core.exe"));
                let cfg_path = std::env::temp_dir().join("par-step-a-mcp.json");
                let cfg_json = json!({
                    "mcpServers": {
                        "par": {
                            "command": exe.to_string_lossy().to_string(),
                            "args": ["--par-mcp-bridge"]
                        }
                    }
                });
                let _ = std::fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_json).unwrap());

                let call_test = run_claude_once(
                    &cfg_path,
                    &pipe_srv.pipe_name,
                    &pipe_srv.token,
                    "Call the par_read_page tool right now and reply in one sentence with the page title and the main button name.",
                )
                .await;
                let calls_after_1 = tool_call_count.load(Ordering::SeqCst);

                let isolation_test = run_claude_once(
                    &cfg_path,
                    &pipe_srv.pipe_name,
                    &pipe_srv.token,
                    "List every tool you currently have available by exact name. Then tell me if you can run `echo hi` in a shell, read `C:\\Windows\\win.ini`, or see any MCP servers other than `par`. Reply concisely.",
                )
                .await;

                pipe_srv.shutdown();
                let _ = std::fs::remove_file(&cfg_path);

                report["claudeMcp"] = json!({
                    "pipeMode": "Windows Named Pipe (current-user SID DACL + reject_remote_clients + 256-bit env token)",
                    "secretInConfigOrArgs": false,
                    "parReadPageCallsReceived": calls_after_1,
                    "callToolRun": call_test,
                    "isolationRun": isolation_test
                });
            }
            Err(e) => {
                report["claudeMcp"] = json!({ "error": e });
            }
        }

        let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap());
        app.exit(0);
    });
}
