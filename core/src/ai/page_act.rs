use crate::tabs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use tauri::AppHandle;
use tokio::sync::watch;

/// Isolated-world script registered at document creation across all frames so
/// `<input type="password">` elements are remembered in `window.__parEverPwd`
/// BEFORE any inline page `<script>` can change `type` to `"text"`.
pub const ISOLATED_DOC_CREATED_SCRIPT: &str = r#"(() => {
    if (window.__parIsoBootstrapped) return true;
    window.__parIsoBootstrapped = true;
    const everPwd = new WeakSet();
    window.__parEverPwd = everPwd;
    window.__parActing = false;
    window.__parUserTouchedAt = 0;

    const markEl = (node) => {
        if (!node || node.nodeType !== 1) return;
        if (node.tagName === 'INPUT') {
            if ((node.getAttribute('type') || '').toLowerCase() === 'password' || node.type === 'password') {
                everPwd.add(node);
            }
        }
        if (node.querySelectorAll) {
            for (const inp of node.querySelectorAll('input')) {
                if ((inp.getAttribute('type') || '').toLowerCase() === 'password' || inp.type === 'password') {
                    everPwd.add(inp);
                }
            }
        }
    };
    if (document.documentElement) markEl(document.documentElement);
    const mo = new MutationObserver((muts) => {
        for (const m of muts) {
            if (m.type === 'attributes' && m.target) {
                markEl(m.target);
            } else if (m.addedNodes) {
                for (const n of m.addedNodes) markEl(n);
            }
        }
    });
    mo.observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['type'] });

    const onUserInput = (e) => {
        if (e && e.isTrusted && !window.__parActing) {
            window.__parUserTouchedAt = Date.now();
        }
    };
    window.addEventListener('pointerdown', onUserInput, true);
    window.addEventListener('keydown', onUserInput, true);
    return true;
})()"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageElement {
    pub id: String,
    pub role: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub focused: bool,
    pub disabled: bool,
    pub sensitive: bool,
    pub backend_node_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_session_id: Option<String>,
    #[serde(default)]
    pub frame_offset_x: f64,
    #[serde(default)]
    pub frame_offset_y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameInfo {
    pub src: String,
    pub same_origin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSnapshot {
    pub url: String,
    pub origin: String,
    pub title: String,
    pub active_element: Value,
    pub elements: Vec<PageElement>,
    pub visible_text: String,
    pub text_offset: usize,
    pub total_text_chars: usize,
    pub remaining_text_chars: usize,
    pub frames: Vec<FrameInfo>,
    pub has_sensitive_fields: bool,
    pub raw_ax_node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickOutcome {
    pub x: f64,
    pub y: f64,
    pub on_top: bool,
    pub top_tag: String,
    pub top_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldMeta {
    pub tag: String,
    pub input_type: String,
    pub autocomplete: String,
    pub name: String,
    pub id: String,
    pub placeholder: String,
    pub aria_label: String,
    pub label_text: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub href: String,
    #[serde(default)]
    pub resolved_href: String,
    #[serde(default)]
    pub has_download: bool,
    #[serde(default)]
    pub has_card_field_nearby: bool,
    #[serde(default)]
    pub has_onchange_submit: bool,
    #[serde(default)]
    pub has_value: bool,
    pub ever_password: bool,
    pub form_action: String,
    #[serde(default)]
    pub form_submit_text: String,
    #[serde(default)]
    pub surrounding_text: String,
    #[serde(default)]
    pub in_form: bool,
    #[serde(default)]
    pub in_dialog: bool,
    #[serde(default)]
    pub has_aria_expanded: bool,
    #[serde(default)]
    pub surrounding_read: bool,
    #[serde(default)]
    pub surrounding_truncated: bool,
    #[serde(default)]
    pub current_value: String,
    #[serde(default)]
    pub checked: Option<bool>,
    #[serde(default)]
    pub group_label: String,
    #[serde(default)]
    pub select_options: Vec<(String, String)>,
    #[serde(skip)]
    pub target_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    pub target_id: String,
    pub r#type: String,
    pub url: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub parent_frame_id: Option<String>,
}

const INTERACTIVE_ROLES: &[&str] = &[
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "checkbox",
    "radio",
    "switch",
    "menuitem",
    "tab",
    "option",
    "slider",
    "spinbutton",
    "listbox",
];

/// Splits text into lowercase whole words (preserving Unicode/Persian letters and digits).
fn tokenize_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// Core-enforced sensitive field detection (passwords, OTP/2FA codes, card numbers, CVV/CVC).
/// Uses input type, ever-password flag, autocomplete tokens, and whole-word matching on
/// name, id, placeholder, aria-label, and label text (English + Persian).
pub fn is_sensitive_field(meta: &FieldMeta) -> bool {
    if meta.ever_password {
        return true;
    }
    if meta.input_type.eq_ignore_ascii_case("password") {
        return true;
    }

    // Check HTML autocomplete tokens
    let ac_lower = meta.autocomplete.to_ascii_lowercase();
    for tok in ac_lower.split_whitespace() {
        if matches!(
            tok,
            "current-password"
                | "new-password"
                | "one-time-code"
                | "cc-number"
                | "cc-csc"
                | "cc-exp"
                | "cc-exp-month"
                | "cc-exp-year"
                | "cc-name"
        ) {
            return true;
        }
    }

    let name_id_lower = format!("{} {}", meta.name, meta.id).to_ascii_lowercase();
    const SENSITIVE_NAME_SUBSTRS: &[&str] = &["pw", "pass", "secret", "token"];
    if SENSITIVE_NAME_SUBSTRS
        .iter()
        .any(|s| name_id_lower.contains(s))
    {
        return true;
    }

    let combined = format!(
        "{} {} {} {} {}",
        meta.name, meta.id, meta.placeholder, meta.aria_label, meta.label_text
    );
    let words = tokenize_words(&combined);

    const EXACT_WORDS: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passcode",
        "passphrase",
        "pin",
        "otp",
        "totp",
        "mfa",
        "2fa",
        "cvv",
        "cvc",
        "csc",
        "ccnum",
        "cardnumber",
        "رمز",
        "گذرواژه",
    ];
    if words.iter().any(|w| EXACT_WORDS.contains(&w.as_str())) {
        return true;
    }

    let normalized = words.join(" ");
    const PHRASES: &[&str] = &[
        "one time code",
        "one time password",
        "verification code",
        "security code",
        "auth code",
        "authentication code",
        "card number",
        "credit card",
        "debit card",
        "expiration date",
        "expiry date",
        "کد تایید",
        "کد تأیید",
        "کد یکبار مصرف",
        "شماره کارت",
        "رمز پویا",
        "رمز دوم",
    ];
    PHRASES.iter().any(|p| normalized.contains(p))
}

/// Fail-closed sensitive field check: if the document-creation password tracker could not be
/// installed on this tab/frame, any text-like input holding a non-empty value is treated as
/// sensitive so a hidden password switched to `type="text"` can never leak.
pub fn is_sensitive_field_with_tracker(meta: &FieldMeta, tracker_ok: bool) -> bool {
    if is_sensitive_field(meta) {
        return true;
    }
    if !tracker_ok
        && meta.has_value
        && matches!(meta.tag.as_str(), "input" | "textarea")
        && !matches!(
            meta.input_type.as_str(),
            "button" | "submit" | "reset" | "checkbox" | "radio" | "range" | "color"
        )
    {
        return true;
    }
    false
}

/// Strictly filters `Target.getTargets` results to ONLY `type == "iframe"` targets whose
/// parent chain (`parentId` / `parentFrameId`) leads directly to `task_tab_target_id`.
/// Guarantees Par's own UI webview and other tabs can NEVER be reached.
pub fn filter_child_iframe_targets(
    targets: &[TargetInfo],
    task_tab_target_id: &str,
) -> Vec<TargetInfo> {
    if task_tab_target_id.trim().is_empty() {
        return Vec::new();
    }
    let by_id: HashMap<&str, &TargetInfo> = targets
        .iter()
        .map(|t| (t.target_id.as_str(), t))
        .collect();

    let mut out = Vec::new();
    for t in targets {
        if t.r#type != "iframe" {
            continue;
        }
        // Walk parent chain with cycle guard
        let mut cur_parent = t
            .parent_id
            .as_deref()
            .or(t.parent_frame_id.as_deref());
        let mut visited = HashSet::new();
        let mut belongs = false;
        while let Some(pid) = cur_parent {
            if pid == task_tab_target_id {
                belongs = true;
                break;
            }
            if !visited.insert(pid) {
                break;
            }
            cur_parent = by_id.get(pid).and_then(|parent| {
                parent
                    .parent_id
                    .as_deref()
                    .or(parent.parent_frame_id.as_deref())
            });
        }
        if belongs {
            out.push(t.clone());
        }
    }
    out
}

fn check_not_cancelled(cancel_rx: Option<&watch::Receiver<bool>>) -> Result<(), String> {
    if let Some(rx) = cancel_rx {
        if *rx.borrow() {
            return Err("Task stopped".into());
        }
    }
    Ok(())
}

fn ax_str(val: Option<&Value>) -> String {
    val.and_then(|v| v.get("value"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn ax_bool_prop(node: &Value, prop_name: &str) -> bool {
    node.get("properties")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter().any(|item| {
                item.get("name").and_then(|n| n.as_str()) == Some(prop_name)
                    && item
                        .get("value")
                        .and_then(|v| v.get("value"))
                        .and_then(|b| b.as_bool())
                        == Some(true)
            })
        })
        .unwrap_or(false)
}

fn url_origin(raw: &str) -> String {
    url::Url::parse(raw)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default()
}

/// Gets or creates an isolated JS execution context in the main frame (or given frameId)
/// so hostile page scripts cannot tamper with `elementFromPoint`, `innerText`, or state.
/// Reuses the exact `par-act-isolated` world created by `Page.addScriptToEvaluateOnNewDocument`
/// whenever available so `window.__parEverPwd` remembers fields that started as `type="password"`.
pub async fn create_isolated_world(
    app: &AppHandle,
    tab_id: &str,
    frame_id_override: Option<&str>,
) -> Result<i64, String> {
    let frame_id = match frame_id_override {
        Some(f) if !f.is_empty() => f.to_string(),
        _ => {
            let ft_raw = tabs::call_tab_cdp(app, tab_id, "Page.getFrameTree", "{}").await?;
            let ft: Value = serde_json::from_str(&ft_raw)
                .map_err(|e| format!("Invalid getFrameTree JSON: {e}"))?;
            ft.get("frameTree")
                .and_then(|t| t.get("frame"))
                .and_then(|f| f.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing main frameId".to_string())?
                .to_string()
        }
    };

    // 1. Prefer the cached isolated world created by Page.addScriptToEvaluateOnNewDocument
    if let Some(cached_ctx) = tabs::get_cached_isolated_world(tab_id, &frame_id) {
        if let Ok(v) = eval_isolated(app, tab_id, cached_ctx, "!!window.__parIsoBootstrapped").await {
            if v.as_bool() == Some(true) {
                return Ok(cached_ctx);
            }
        }
        tabs::remove_cached_isolated_world_by_id(tab_id, cached_ctx);
    }

    // 2. Fallback: create a fresh isolated world and bootstrap it
    let params = json!({
        "frameId": frame_id,
        "worldName": "par-act-isolated",
        "grantUniveralAccess": false
    })
    .to_string();
    let res_raw = tabs::call_tab_cdp(app, tab_id, "Page.createIsolatedWorld", &params).await?;
    let res: Value = serde_json::from_str(&res_raw)
        .map_err(|e| format!("Invalid createIsolatedWorld JSON: {e}"))?;
    let ctx_id = res
        .get("executionContextId")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "Missing executionContextId".to_string())?;

    let eval_p = json!({
        "expression": ISOLATED_DOC_CREATED_SCRIPT,
        "contextId": ctx_id,
        "returnByValue": true
    })
    .to_string();
    let _ = tabs::call_tab_cdp(app, tab_id, "Runtime.evaluate", &eval_p).await;
    tabs::set_cached_isolated_world(tab_id, &frame_id, ctx_id);
    Ok(ctx_id)
}

async fn eval_isolated(
    app: &AppHandle,
    tab_id: &str,
    ctx_id: i64,
    expression: &str,
) -> Result<Value, String> {
    let params = json!({
        "expression": expression,
        "contextId": ctx_id,
        "returnByValue": true
    })
    .to_string();
    let raw = tabs::call_tab_cdp(app, tab_id, "Runtime.evaluate", &params).await?;
    let v: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid isolated eval JSON: {e}"))?;
    if let Some(exc) = v.get("exceptionDetails") {
        return Err(format!("Isolated eval exception: {exc}"));
    }
    Ok(v.get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .unwrap_or(Value::Null))
}

/// Sets or clears the isolated-world `__parActing` flag so Par's own synthesized input
/// does not trigger the user-touch pause detector.
pub async fn set_acting_flag(app: &AppHandle, tab_id: &str, acting: bool) {
    if let Ok(ctx) = create_isolated_world(app, tab_id, None).await {
        let expr = format!("window.__parActing = {}; true", if acting { "true" } else { "false" });
        let _ = eval_isolated(app, tab_id, ctx, &expr).await;
    }
}

/// Returns the timestamp (ms) of the last trusted user pointer/key input in the tab.
pub async fn get_user_touched_at(app: &AppHandle, tab_id: &str) -> u64 {
    if let Ok(ctx) = create_isolated_world(app, tab_id, None).await {
        if let Ok(val) = eval_isolated(app, tab_id, ctx, "window.__parUserTouchedAt || 0").await {
            return val.as_u64().unwrap_or(0);
        }
    }
    0
}

/// Resets the isolated-world user-touch timestamp (called on Continue / task start).
pub async fn reset_user_touched(app: &AppHandle, tab_id: &str) {
    if let Ok(ctx) = create_isolated_world(app, tab_id, None).await {
        let _ = eval_isolated(app, tab_id, ctx, "window.__parUserTouchedAt = 0; true").await;
    }
}

/// Shows or clears a non-interactive Dawn outline around a target element in the isolated world.
pub async fn show_dawn_outline(
    app: &AppHandle,
    tab_id: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    if let Ok(ctx) = create_isolated_world(app, tab_id, None).await {
        let expr = format!(
            r#"(() => {{
                let el = document.getElementById('__par_dawn_outline');
                if (!el) {{
                    el = document.createElement('div');
                    el.id = '__par_dawn_outline';
                    el.setAttribute('aria-hidden', 'true');
                    document.documentElement.appendChild(el);
                }}
                const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
                Object.assign(el.style, {{
                    position: 'fixed',
                    left: '{x}px',
                    top: '{y}px',
                    width: '{w}px',
                    height: '{h}px',
                    border: '2px solid #f59e0b',
                    borderRadius: '6px',
                    boxShadow: '0 0 0 4px rgba(245, 158, 11, 0.25)',
                    pointerEvents: 'none',
                    zIndex: '2147483647',
                    transition: reduced ? 'none' : 'opacity 140ms ease',
                    opacity: '1'
                }});
                clearTimeout(window.__parOutlineTimer);
                window.__parOutlineTimer = setTimeout(() => {{
                    if (el && el.parentNode) el.parentNode.removeChild(el);
                }}, 420);
                return true;
            }})()"#
        );
        let _ = eval_isolated(app, tab_id, ctx, &expr).await;
    }
}

const FIELD_META_JS: &str = r#"function() {
    const el = this;
    const tag = (el.tagName || '').toLowerCase();
    const inputType = (el.getAttribute && el.getAttribute('type') || el.type || '').toLowerCase();
    const role = (el.getAttribute && el.getAttribute('role') || '').toLowerCase();
    const everPwd = !!(window.__parEverPwd && window.__parEverPwd.has(el));
    let labelText = '';
    if (el.labels && el.labels.length) {
        labelText = Array.from(el.labels).map(l => (l.innerText || l.textContent || '').trim()).join(' ');
    } else if (el.id) {
        try {
            const lbl = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
            if (lbl) labelText = (lbl.innerText || lbl.textContent || '').trim();
        } catch (_) {}
    }
    if (!labelText && el.getAttribute) {
        const lby = (el.getAttribute('aria-labelledby') || '').trim();
        if (lby) {
            labelText = lby.split(/\s+/).map(id => {
                const n = document.getElementById(id);
                return n ? (n.innerText || n.textContent || '').replace(/\s+/g, ' ').trim() : '';
            }).filter(Boolean).join(' ').slice(0, 140);
        }
    }
    // Never concatenate all <option> texts of a <select> as its label
    const visText = tag === 'select'
        ? ''
        : (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 140);
    let currentValue = '';
    let checked = null;
    let groupLabel = '';
    let selectOptions = [];
    if (tag === 'select') {
        const opts = Array.from(el.options || []);
        selectOptions = opts.slice(0, 60).map(o => [String(o.value || ''), String(o.text || '').trim()]);
        const selOpt = (el.selectedOptions && el.selectedOptions[0])
            || (typeof el.selectedIndex === 'number' && el.selectedIndex >= 0 ? opts[el.selectedIndex] : null);
        currentValue = selOpt ? String(selOpt.text || selOpt.value || '').trim() : String(el.value || '').trim();
    } else if (tag === 'input' && (inputType === 'checkbox' || inputType === 'radio')) {
        checked = !!el.checked;
        currentValue = inputType === 'checkbox' ? (checked ? 'on' : 'off') : String(el.value || '').trim();
        if (inputType === 'radio') {
            const fs = el.closest ? el.closest('fieldset') : null;
            const leg = fs ? fs.querySelector('legend') : null;
            if (leg) groupLabel = (leg.innerText || leg.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 80);
            if (!groupLabel && el.closest) {
                const rg = el.closest('[role="radiogroup"]');
                if (rg) {
                    groupLabel = (rg.getAttribute('aria-label') || '').trim();
                    if (!groupLabel) {
                        const lby = (rg.getAttribute('aria-labelledby') || '').trim();
                        if (lby) {
                            groupLabel = lby.split(/\s+/).map(id => {
                                const n = document.getElementById(id);
                                return n ? (n.innerText || n.textContent || '').replace(/\s+/g, ' ').trim() : '';
                            }).filter(Boolean).join(' ').slice(0, 80);
                        }
                    }
                }
            }
        }
    } else if (role === 'checkbox' || role === 'switch' || role === 'radio') {
        const ac = (el.getAttribute && el.getAttribute('aria-checked') || '').trim().toLowerCase();
        if (ac === 'true' || ac === 'false') {
            checked = ac === 'true';
            currentValue = checked ? 'on' : 'off';
        }
        if (role === 'radio' && el.closest) {
            const rg = el.closest('[role="radiogroup"]');
            if (rg) {
                groupLabel = (rg.getAttribute('aria-label') || '').trim();
                if (!groupLabel) {
                    const lby = (rg.getAttribute('aria-labelledby') || '').trim();
                    if (lby) {
                        groupLabel = lby.split(/\s+/).map(id => {
                            const n = document.getElementById(id);
                            return n ? (n.innerText || n.textContent || '').replace(/\s+/g, ' ').trim() : '';
                        }).filter(Boolean).join(' ').slice(0, 80);
                    }
                }
            }
        }
    } else if ((tag === 'input' && (inputType === 'range' || inputType === 'color')) || role === 'slider') {
        const v = tag === 'input' ? (el.value || '') : (el.getAttribute('aria-valuenow') || '');
        currentValue = String(v).trim().slice(0, 60);
    }
    const form = el.form || (el.closest ? el.closest('form') : null);
    let formSubmitText = '';
    if (form) {
        const sub = form.querySelector('button[type="submit"], button:not([type]), input[type="submit"]');
        if (sub) {
            formSubmitText = [
                sub.getAttribute('aria-label') || '',
                sub.getAttribute('value') || sub.value || '',
                sub.getAttribute('title') || '',
                (sub.innerText || sub.textContent || '').trim()
            ].filter(Boolean).join(' ').slice(0, 140);
        }
    }
    const semanticContainer = el.closest ? el.closest('form, section, article, dialog, [role="dialog"], [role="alertdialog"], [aria-modal="true"]') : null;
    const inDialog = !!(el.closest && el.closest('dialog, [role="dialog"], [role="alertdialog"], [aria-modal="true"]'));
    const aeAttr = (el.getAttribute && el.getAttribute('aria-expanded') || '').trim().toLowerCase();
    const hasAriaExpanded = aeAttr === 'true' || aeAttr === 'false';
    let surroundingText = '';
    let surroundingTruncated = false;
    if (semanticContainer) {
        const rawSurr = (semanticContainer.innerText || '').replace(/\s+/g, ' ').trim();
        if (rawSurr.length > 500) {
            surroundingTruncated = true;
            surroundingText = rawSurr.slice(-500);
        } else {
            surroundingText = rawSurr;
        }
    } else {
        const parts = [];
        let prev = el.previousElementSibling;
        let pCount = 0;
        while (prev && pCount < 3) {
            const t = (prev.innerText || prev.textContent || '').replace(/\s+/g, ' ').trim();
            if (t) {
                if (t.length > 140) surroundingTruncated = true;
                parts.unshift(t.slice(0, 140));
            }
            prev = prev.previousElementSibling;
            pCount++;
        }
        if (visText) parts.push(visText);
        if (el.nextElementSibling) {
            const nt = (el.nextElementSibling.innerText || el.nextElementSibling.textContent || '').replace(/\s+/g, ' ').trim();
            if (nt) {
                if (nt.length > 140) surroundingTruncated = true;
                parts.push(nt.slice(0, 140));
            }
        }
        const joined = parts.join(' ');
        if (joined.length > 500) {
            surroundingTruncated = true;
            surroundingText = joined.slice(0, 500);
        } else {
            surroundingText = joined;
        }
    }
    const cardScope = semanticContainer || el.parentElement;
    let hasCardFieldNearby = false;
    if (cardScope && cardScope.querySelectorAll) {
        const nearbyInputs = Array.from(cardScope.querySelectorAll('input')).slice(0, 30);
        for (const inp of nearbyInputs) {
            const ac = (inp.getAttribute('autocomplete') || '').toLowerCase();
            const sig = ((inp.getAttribute('name') || '') + ' ' + (inp.id || '') + ' ' + (inp.getAttribute('placeholder') || '') + ' ' + (inp.getAttribute('aria-label') || '')).toLowerCase();
            if (/\bcc-(number|csc|exp|name)\b/.test(ac) || /\b(card\s*number|credit\s*card|debit\s*card|cvv|cvc|ccnum)\b/.test(sig)) {
                hasCardFieldNearby = true;
                break;
            }
        }
    }
    const altAttr = (el.getAttribute && el.getAttribute('alt') || '').trim();
    const rawVal = (tag === 'input' && (inputType === 'submit' || inputType === 'button' || inputType === 'reset' || inputType === 'image'))
        ? (el.value || (el.getAttribute && el.getAttribute('value')) || altAttr || '')
        : '';
    const hasValue = (tag === 'input' || tag === 'textarea')
        ? String(el.value || '').length > 0
        : false;
    const rawHref = (el.getAttribute && el.getAttribute('href')) || '';
    const resolvedHref = (tag === 'a' && rawHref && el.href) ? String(el.href) : '';
    const onchangeAttr = (el.getAttribute && el.getAttribute('onchange') || '').toLowerCase();
    return {
        tag,
        inputType,
        autocomplete: (el.getAttribute && el.getAttribute('autocomplete') || '').toLowerCase(),
        name: (el.getAttribute && el.getAttribute('name') || ''),
        id: el.id || '',
        placeholder: (el.getAttribute && el.getAttribute('placeholder') || ''),
        ariaLabel: (el.getAttribute && el.getAttribute('aria-label') || ''),
        labelText: labelText || visText || altAttr,
        value: String(rawVal || '').slice(0, 120),
        title: (el.getAttribute && el.getAttribute('title') || '').slice(0, 120),
        role,
        href: String(rawHref).slice(0, 400),
        resolvedHref: String(resolvedHref).slice(0, 400),
        hasDownload: !!(el.hasAttribute && el.hasAttribute('download')),
        hasCardFieldNearby,
        hasOnchangeSubmit: onchangeAttr.includes('submit'),
        hasValue,
        everPassword: everPwd,
        formAction: form ? (form.getAttribute('action') || '') : '',
        formSubmitText,
        surroundingText,
        inForm: !!form,
        inDialog,
        hasAriaExpanded,
        surroundingRead: true,
        surroundingTruncated,
        currentValue,
        checked,
        groupLabel,
        selectOptions
    };
}"#;

/// Inspects an element's metadata in the isolated world (main frame or specified `frame_id`).
pub async fn inspect_backend_node_meta_in_frame(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: i64,
    frame_id: Option<&str>,
) -> Result<FieldMeta, String> {
    let ctx_id = create_isolated_world(app, tab_id, frame_id).await?;
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.getDocument", "{\"depth\":0}").await;
    let resolve_params = json!({
        "backendNodeId": backend_node_id,
        "executionContextId": ctx_id
    })
    .to_string();
    let resolve_raw = tabs::call_tab_cdp(app, tab_id, "DOM.resolveNode", &resolve_params).await?;
    let resolve_json: Value =
        serde_json::from_str(&resolve_raw).map_err(|e| format!("Invalid resolveNode JSON: {e}"))?;
    let object_id = resolve_json
        .get("object")
        .and_then(|o| o.get("objectId"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Target element no longer exists in DOM".to_string())?
        .to_string();

    let call_params = json!({
        "objectId": object_id,
        "functionDeclaration": FIELD_META_JS,
        "returnByValue": true
    })
    .to_string();
    let call_raw = tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &call_params).await?;
    let call_json: Value =
        serde_json::from_str(&call_raw).map_err(|e| format!("Invalid callFunctionOn JSON: {e}"))?;
    let val = call_json
        .get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .ok_or_else(|| "Failed to inspect element metadata".to_string())?;
    serde_json::from_value(val).map_err(|e| format!("Invalid FieldMeta: {e}"))
}

/// Inspects an element's metadata in the main frame isolated world.
pub async fn inspect_backend_node_meta(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: i64,
) -> Result<FieldMeta, String> {
    inspect_backend_node_meta_in_frame(app, tab_id, backend_node_id, None).await
}

/// Scrolls the `<iframe>` element owning `frame_id` into view on the main page.
pub async fn scroll_frame_owner_into_view(app: &AppHandle, tab_id: &str, frame_id: &str) {
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.enable", "{}").await;
    let Ok(owner_raw) = tabs::call_tab_cdp(
        app,
        tab_id,
        "DOM.getFrameOwner",
        &json!({ "frameId": frame_id }).to_string(),
    )
    .await
    else {
        return;
    };
    let Some(owner_nid) = serde_json::from_str::<Value>(&owner_raw)
        .ok()
        .and_then(|v| v.get("backendNodeId").and_then(|b| b.as_i64()))
    else {
        return;
    };
    let _ = tabs::call_tab_cdp(
        app,
        tab_id,
        "DOM.scrollIntoViewIfNeeded",
        &json!({ "backendNodeId": owner_nid }).to_string(),
    )
    .await;
    if let Ok(ctx_id) = create_isolated_world(app, tab_id, None).await {
        if let Ok(rr) = tabs::call_tab_cdp(
            app,
            tab_id,
            "DOM.resolveNode",
            &json!({ "backendNodeId": owner_nid, "executionContextId": ctx_id }).to_string(),
        )
        .await
        {
            if let Some(oid) = serde_json::from_str::<Value>(&rr)
                .ok()
                .and_then(|v| v.get("object")?.get("objectId")?.as_str().map(|s| s.to_string()))
            {
                let _ = tabs::call_tab_cdp(
                    app,
                    tab_id,
                    "Runtime.callFunctionOn",
                    &json!({
                        "objectId": oid,
                        "functionDeclaration": "function() { try { this.scrollIntoView({ block: 'center', inline: 'nearest' }); } catch (_) {} }",
                        "returnByValue": true
                    })
                    .to_string(),
                )
                .await;
            }
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
}

/// Returns the `(left, top)` viewport offset of a child iframe in the main document
/// using `DOM.getFrameOwner` + `DOM.getBoxModel`. Returns `None` if unavailable.
pub async fn get_frame_owner_offset(
    app: &AppHandle,
    tab_id: &str,
    frame_id: &str,
) -> Option<(f64, f64)> {
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.enable", "{}").await;
    let owner_raw = tabs::call_tab_cdp(
        app,
        tab_id,
        "DOM.getFrameOwner",
        &json!({ "frameId": frame_id }).to_string(),
    )
    .await
    .ok()?;
    let owner_nid = serde_json::from_str::<Value>(&owner_raw)
        .ok()
        .and_then(|v| v.get("backendNodeId").and_then(|b| b.as_i64()))?;
    let bm_raw = tabs::call_tab_cdp(
        app,
        tab_id,
        "DOM.getBoxModel",
        &json!({ "backendNodeId": owner_nid }).to_string(),
    )
    .await
    .ok()?;
    let content = serde_json::from_str::<Value>(&bm_raw)
        .ok()
        .and_then(|v| {
            v.get("model")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_array())
                .cloned()
        })?;
    if content.len() >= 2 {
        Some((
            content[0].as_f64().unwrap_or(0.0),
            content[1].as_f64().unwrap_or(0.0),
        ))
    } else {
        None
    }
}

async fn attach_oopif_session(
    app: &AppHandle,
    tab_id: &str,
    target_id: &str,
) -> Result<String, String> {
    let attach_params = json!({ "targetId": target_id, "flatten": true }).to_string();
    let att_raw = tabs::call_tab_cdp(app, tab_id, "Target.attachToTarget", &attach_params).await?;
    let att_json: Value =
        serde_json::from_str(&att_raw).map_err(|e| format!("Invalid attachToTarget JSON: {e}"))?;
    let session_id = att_json
        .get("sessionId")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if session_id.is_empty() {
        return Err("Cross-origin frame returned empty sessionId".into());
    }
    Ok(session_id)
}

async fn detach_oopif_session(app: &AppHandle, tab_id: &str, session_id: &str) {
    let _ = tabs::call_tab_cdp(
        app,
        tab_id,
        "Target.detachFromTarget",
        &json!({ "sessionId": session_id }).to_string(),
    )
    .await;
}

async fn create_isolated_world_in_session(
    app: &AppHandle,
    tab_id: &str,
    session_id: &str,
) -> Result<i64, String> {
    let ft_raw =
        tabs::call_tab_cdp_for_session(app, tab_id, session_id, "Page.getFrameTree", "{}").await?;
    let ft: Value =
        serde_json::from_str(&ft_raw).map_err(|e| format!("Invalid session getFrameTree: {e}"))?;
    let frame_id = ft
        .get("frameTree")
        .and_then(|t| t.get("frame"))
        .and_then(|f| f.get("id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing frameId in cross-origin frame".to_string())?;
    let params = json!({
        "frameId": frame_id,
        "worldName": "par-act-isolated",
        "grantUniveralAccess": false
    })
    .to_string();
    let res_raw = tabs::call_tab_cdp_for_session(
        app,
        tab_id,
        session_id,
        "Page.createIsolatedWorld",
        &params,
    )
    .await?;
    let res: Value = serde_json::from_str(&res_raw)
        .map_err(|e| format!("Invalid session createIsolatedWorld: {e}"))?;
    let ctx_id = res
        .get("executionContextId")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "Missing executionContextId in cross-origin frame".to_string())?;
    let eval_p = json!({
        "expression": ISOLATED_DOC_CREATED_SCRIPT,
        "contextId": ctx_id,
        "returnByValue": true
    })
    .to_string();
    let _ = tabs::call_tab_cdp_for_session(app, tab_id, session_id, "Runtime.evaluate", &eval_p)
        .await;
    Ok(ctx_id)
}

async fn eval_isolated_in_session(
    app: &AppHandle,
    tab_id: &str,
    session_id: &str,
    ctx_id: i64,
    expression: &str,
) -> Result<Value, String> {
    let params = json!({
        "expression": expression,
        "contextId": ctx_id,
        "returnByValue": true
    })
    .to_string();
    let raw =
        tabs::call_tab_cdp_for_session(app, tab_id, session_id, "Runtime.evaluate", &params)
            .await?;
    let v: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid session eval JSON: {e}"))?;
    if let Some(exc) = v.get("exceptionDetails") {
        return Err(format!("Session isolated eval exception: {exc}"));
    }
    Ok(v.get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .unwrap_or(Value::Null))
}

async fn inspect_backend_node_meta_in_session(
    app: &AppHandle,
    tab_id: &str,
    session_id: &str,
    ctx_id: i64,
    backend_node_id: i64,
) -> Result<FieldMeta, String> {
    let _ = tabs::call_tab_cdp_for_session(
        app,
        tab_id,
        session_id,
        "DOM.getDocument",
        "{\"depth\":0}",
    )
    .await;
    let resolve_params = json!({
        "backendNodeId": backend_node_id,
        "executionContextId": ctx_id
    })
    .to_string();
    let resolve_raw = tabs::call_tab_cdp_for_session(
        app,
        tab_id,
        session_id,
        "DOM.resolveNode",
        &resolve_params,
    )
    .await?;
    let resolve_json: Value = serde_json::from_str(&resolve_raw)
        .map_err(|e| format!("Invalid session resolveNode JSON: {e}"))?;
    let object_id = resolve_json
        .get("object")
        .and_then(|o| o.get("objectId"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Target element no longer exists in cross-origin frame".to_string())?
        .to_string();
    let call_params = json!({
        "objectId": object_id,
        "functionDeclaration": FIELD_META_JS,
        "returnByValue": true
    })
    .to_string();
    let call_raw = tabs::call_tab_cdp_for_session(
        app,
        tab_id,
        session_id,
        "Runtime.callFunctionOn",
        &call_params,
    )
    .await?;
    let call_json: Value = serde_json::from_str(&call_raw)
        .map_err(|e| format!("Invalid session callFunctionOn JSON: {e}"))?;
    let val = call_json
        .get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .ok_or_else(|| "Failed to inspect cross-origin frame element metadata".to_string())?;
    serde_json::from_value(val).map_err(|e| format!("Invalid session FieldMeta: {e}"))
}

/// Inspects a `PageElement`'s metadata in its OWN frame or cross-origin OOPIF session.
/// NEVER falls back to the main page for a cross-origin frame element.
pub async fn inspect_element_meta(
    app: &AppHandle,
    tab_id: &str,
    el: &PageElement,
) -> Result<FieldMeta, String> {
    if let Some(target_id) = el.frame_session_id.as_deref() {
        let session_id = attach_oopif_session(app, tab_id, target_id).await?;
        let res = async {
            let ctx_id = create_isolated_world_in_session(app, tab_id, &session_id).await?;
            inspect_backend_node_meta_in_session(app, tab_id, &session_id, ctx_id, el.backend_node_id)
                .await
        }
        .await;
        detach_oopif_session(app, tab_id, &session_id).await;
        return res;
    }
    inspect_backend_node_meta_in_frame(app, tab_id, el.backend_node_id, el.frame_id.as_deref())
        .await
}

/// Collects form field values for a `PageElement` in its own frame or OOPIF session.
pub async fn inspect_element_form_values(
    app: &AppHandle,
    tab_id: &str,
    el: &PageElement,
) -> Vec<String> {
    if let Some(target_id) = el.frame_session_id.as_deref() {
        let Ok(session_id) = attach_oopif_session(app, tab_id, target_id).await else {
            return Vec::new();
        };
        let out = async {
            let Ok(ctx_id) = create_isolated_world_in_session(app, tab_id, &session_id).await else {
                return Vec::new();
            };
            let _ = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.getDocument",
                "{\"depth\":0}",
            )
            .await;
            let rp = json!({ "backendNodeId": el.backend_node_id, "executionContextId": ctx_id })
                .to_string();
            let Ok(rr) = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.resolveNode",
                &rp,
            )
            .await
            else {
                return Vec::new();
            };
            let Some(oid) = serde_json::from_str::<Value>(&rr)
                .ok()
                .and_then(|v| {
                    v.get("object")
                        .and_then(|o| o.get("objectId"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                })
            else {
                return Vec::new();
            };
            let fn_decl = r#"function() {
                const form = this.form || (this.closest ? this.closest('form') : null);
                if (!form) return [];
                const fields = Array.from(form.querySelectorAll('input, textarea, select'));
                return fields.filter(el => {
                    const t = (el.getAttribute('type') || el.type || '').toLowerCase();
                    return t !== 'hidden' && t !== 'submit' && t !== 'button' && t !== 'reset';
                }).map(el => {
                    const displayLabel = el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('name') || el.id || el.tagName.toLowerCase();
                    const curVal = el.type === 'checkbox' || el.type === 'radio' ? (el.checked ? 'checked' : '') : (el.value || '');
                    return {
                        displayLabel: String(displayLabel).trim().slice(0, 60),
                        curVal: String(curVal).trim().slice(0, 120)
                    };
                });
            }"#;
            let cp = json!({ "objectId": oid, "functionDeclaration": fn_decl, "returnByValue": true })
                .to_string();
            let raw = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "Runtime.callFunctionOn",
                &cp,
            )
            .await
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
            .unwrap_or(Value::Null);
            let mut vals = Vec::new();
            if let Some(arr) = raw.as_array() {
                for item in arr {
                    let lbl = item.get("displayLabel").and_then(|v| v.as_str()).unwrap_or_default();
                    let cur_val = item.get("curVal").and_then(|v| v.as_str()).unwrap_or_default();
                    if !cur_val.is_empty() {
                        // Fail closed for OOPIF form values: never expose unverified values
                        vals.push(format!("{lbl}: hidden"));
                    }
                }
            }
            vals
        }
        .await;
        detach_oopif_session(app, tab_id, &session_id).await;
        return out;
    }
    inspect_form_values(app, tab_id, Some(el.backend_node_id), el.frame_id.as_deref()).await
}

/// Clicks a `PageElement` in its own frame or cross-origin OOPIF session (with live iframe offset).
/// NEVER falls back to looking up a cross-origin element's node ID in the main page.
pub async fn click_element_cdp(
    app: &AppHandle,
    tab_id: &str,
    el: &PageElement,
    expected_url: Option<&str>,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<ClickOutcome, String> {
    if let Some(target_id) = el.frame_session_id.as_deref() {
        check_not_cancelled(cancel_rx)?;
        if let Some(exp) = expected_url {
            let cur = tabs::get_tab_webview_url(app, tab_id).await?;
            if cur != exp {
                return Err("Page address changed before click; read the page again.".into());
            }
        }
        // 1. Scroll the cross-origin iframe into view on the main page FIRST
        scroll_frame_owner_into_view(app, tab_id, target_id).await;
        let session_id = attach_oopif_session(app, tab_id, target_id).await?;
        let res = async {
            let ctx_id = create_isolated_world_in_session(app, tab_id, &session_id).await?;
            let _ = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.getDocument",
                "{\"depth\":0}",
            )
            .await;
            // 2. Scroll the target element into view inside the cross-origin frame
            let _ = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.scrollIntoViewIfNeeded",
                &json!({ "backendNodeId": el.backend_node_id }).to_string(),
            )
            .await;
            let rp = json!({
                "backendNodeId": el.backend_node_id,
                "executionContextId": ctx_id
            })
            .to_string();
            let rr = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.resolveNode",
                &rp,
            )
            .await?;
            let oid = serde_json::from_str::<Value>(&rr)
                .ok()
                .and_then(|v| {
                    v.get("object")
                        .and_then(|o| o.get("objectId"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                })
                .ok_or_else(|| "Target element no longer exists in cross-origin frame".to_string())?;
            let _ = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "Runtime.callFunctionOn",
                &json!({
                    "objectId": oid,
                    "functionDeclaration": "function() { try { this.scrollIntoView({ block: 'center', inline: 'nearest' }); } catch (_) {} }",
                    "returnByValue": true
                })
                .to_string(),
            )
            .await;
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            // 3. Measure the iframe offset AFTER scrolling both main page and inner frame
            let (ox, oy) = get_frame_owner_offset(app, tab_id, target_id).await.ok_or_else(|| {
                "Could not locate the cross-origin frame on screen; refusing to click.".to_string()
            })?;
            let hit_fn = r#"function() {
                const el = this;
                const r = el.getBoundingClientRect();
                const cx = r.left + r.width / 2;
                const cy = r.top + r.height / 2;
                const topEl = document.elementFromPoint(cx, cy);
                const onTop = !!(topEl && (topEl === el || el.contains(topEl) || (topEl.contains && topEl.contains(el) && topEl.tagName === 'LABEL')));
                return { left: r.left, top: r.top, w: r.width, h: r.height, cx, cy, onTop, topTag: topEl ? topEl.tagName : '', topId: topEl ? (topEl.id || '') : '' };
            }"#;
            let cp = json!({
                "objectId": oid,
                "functionDeclaration": hit_fn,
                "returnByValue": true
            })
            .to_string();
            let hit_raw = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "Runtime.callFunctionOn",
                &cp,
            )
            .await?;
            let hit_json: Value = serde_json::from_str(&hit_raw)
                .map_err(|e| format!("Invalid session hit JSON: {e}"))?;
            let info = hit_json
                .get("result")
                .and_then(|r| r.get("value"))
                .ok_or_else(|| "Failed to inspect cross-origin target geometry".to_string())?;
            let w = info.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let h = info.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if w <= 0.0 || h <= 0.0 {
                return Err(format!("Cross-origin target element is not visible (size {w}x{h})"));
            }
            let left = info.get("left").and_then(|v| v.as_f64()).unwrap_or(0.0) + ox;
            let top = info.get("top").and_then(|v| v.as_f64()).unwrap_or(0.0) + oy;
            let cx = info.get("cx").and_then(|v| v.as_f64()).unwrap_or(0.0) + ox;
            let cy = info.get("cy").and_then(|v| v.as_f64()).unwrap_or(0.0) + oy;
            if !info.get("onTop").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Err("Cross-origin target element is covered inside its frame".into());
            }

            // Also verify the iframe itself is not covered in the main page
            let main_ctx = create_isolated_world(app, tab_id, None).await?;
            let main_top = eval_isolated(
                app,
                tab_id,
                main_ctx,
                &format!("(() => {{ const e = document.elementFromPoint({cx}, {cy}); return e ? e.tagName : ''; }})()"),
            )
            .await?;
            if main_top.as_str() != Some("IFRAME") {
                return Err("Cross-origin frame is covered on the main page".into());
            }

            show_dawn_outline(app, tab_id, left, top, w, h).await;
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            check_not_cancelled(cancel_rx)?;
            if let Some(exp) = expected_url {
                let cur = tabs::get_tab_webview_url(app, tab_id).await?;
                if cur != exp {
                    return Err("Page address changed right before click; read the page again.".into());
                }
            }
            let hit_raw2 = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "Runtime.callFunctionOn",
                &cp,
            )
            .await?;
            let info2 = serde_json::from_str::<Value>(&hit_raw2)
                .ok()
                .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
                .ok_or_else(|| "Cross-origin target disappeared before click".to_string())?;
            if !info2.get("onTop").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Err("Cross-origin target became covered right before click".into());
            }
            let cx2 = info2.get("cx").and_then(|v| v.as_f64()).unwrap_or(cx - ox) + ox;
            let cy2 = info2.get("cy").and_then(|v| v.as_f64()).unwrap_or(cy - oy) + oy;
            set_acting_flag(app, tab_id, true).await;
            let click_res = click_point_raw(app, tab_id, cx2, cy2, cancel_rx).await;
            set_acting_flag(app, tab_id, false).await;
            click_res?;
            Ok(ClickOutcome {
                x: cx2,
                y: cy2,
                on_top: true,
                top_tag: info2
                    .get("topTag")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                top_id: info2
                    .get("topId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
            })
        }
        .await;
        detach_oopif_session(app, tab_id, &session_id).await;
        return res;
    }

    click_backend_node_cdp_in_frame(
        app,
        tab_id,
        el.backend_node_id,
        el.frame_id.as_deref(),
        el.frame_offset_x,
        el.frame_offset_y,
        expected_url,
        cancel_rx,
    )
    .await
}

/// Types into a `PageElement` (main frame, same-origin frame, or cross-origin OOPIF session)
/// or into the currently focused element when `el` is `None`.
pub async fn type_into_element_cdp(
    app: &AppHandle,
    tab_id: &str,
    el: Option<&PageElement>,
    text: &str,
    expected_url: Option<&str>,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    if let Some(target_el) = el {
        if let Some(target_id) = target_el.frame_session_id.as_deref() {
            check_not_cancelled(cancel_rx)?;
            let meta = inspect_element_meta(app, tab_id, target_el).await?;
            if is_sensitive_field(&meta) {
                return Err("SENSITIVE_FIELD: Cannot type into a password, code, or payment card field. Use your_turn instead.".into());
            }
            let _ = click_element_cdp(app, tab_id, target_el, expected_url, cancel_rx).await?;
            let session_id = attach_oopif_session(app, tab_id, target_id).await?;
            let res = async {
                let ctx_id = create_isolated_world_in_session(app, tab_id, &session_id).await?;
                let active_val = eval_isolated_in_session(
                    app,
                    tab_id,
                    &session_id,
                    ctx_id,
                    &format!("(() => {{ const e = document.activeElement; return e ? ({FIELD_META_JS}).call(e) : null; }})()"),
                )
                .await?;
                if active_val.is_null() {
                    return Err("Target input in cross-origin frame did not receive focus".into());
                }
                let active_meta: FieldMeta = serde_json::from_value(active_val)
                    .map_err(|e| format!("Invalid session active FieldMeta: {e}"))?;
                if is_sensitive_field(&active_meta) {
                    return Err("SENSITIVE_FIELD: Focused field is a password, code, or payment card field. Use your_turn instead.".into());
                }
                check_not_cancelled(cancel_rx)?;
                set_acting_flag(app, tab_id, true).await;
                let r = tabs::call_tab_cdp_for_session(
                    app,
                    tab_id,
                    &session_id,
                    "Input.insertText",
                    &json!({ "text": text }).to_string(),
                )
                .await;
                set_acting_flag(app, tab_id, false).await;
                r?;
                Ok(())
            }
            .await;
            detach_oopif_session(app, tab_id, &session_id).await;
            return res;
        }
        return type_text_cdp(
            app,
            tab_id,
            Some(target_el.backend_node_id),
            text,
            expected_url,
            cancel_rx,
        )
        .await;
    }
    type_text_cdp(app, tab_id, None, text, expected_url, cancel_rx).await
}

/// Selects an option in a `<select>` element in its own frame or cross-origin OOPIF session.
pub async fn select_in_element_cdp(
    app: &AppHandle,
    tab_id: &str,
    el: &PageElement,
    val: &str,
) -> Result<bool, String> {
    let val_j = serde_json::to_string(val).map_err(|e| e.to_string())?;
    let fn_decl = format!(
        "function() {{ const target = {val_j}; const opts = Array.from(this.options || []); const found = opts.find(o => o.value === target || o.text.trim().toLowerCase() === target.toLowerCase()); if (!found) return false; this.value = found.value; this.dispatchEvent(new Event('change', {{ bubbles: true }})); return true; }}"
    );
    if let Some(target_id) = el.frame_session_id.as_deref() {
        let session_id = attach_oopif_session(app, tab_id, target_id).await?;
        let res = async {
            let ctx = create_isolated_world_in_session(app, tab_id, &session_id).await?;
            let _ = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.getDocument",
                "{\"depth\":0}",
            )
            .await;
            let rp = json!({ "backendNodeId": el.backend_node_id, "executionContextId": ctx })
                .to_string();
            let rr = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "DOM.resolveNode",
                &rp,
            )
            .await?;
            let oid = serde_json::from_str::<Value>(&rr)
                .ok()
                .and_then(|v| {
                    v.get("object")
                        .and_then(|o| o.get("objectId"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string())
                })
                .ok_or("Select element no longer exists in cross-origin frame")?;
            let cp = json!({ "objectId": oid, "functionDeclaration": fn_decl, "returnByValue": true })
                .to_string();
            let res_raw = tabs::call_tab_cdp_for_session(
                app,
                tab_id,
                &session_id,
                "Runtime.callFunctionOn",
                &cp,
            )
            .await?;
            Ok(serde_json::from_str::<Value>(&res_raw)
                .ok()
                .and_then(|v| v.get("result").and_then(|r| r.get("value")).and_then(|b| b.as_bool()))
                .unwrap_or(false))
        }
        .await;
        detach_oopif_session(app, tab_id, &session_id).await;
        return res;
    }

    let ctx = create_isolated_world(app, tab_id, el.frame_id.as_deref()).await?;
    let rp = json!({ "backendNodeId": el.backend_node_id, "executionContextId": ctx }).to_string();
    let rr = tabs::call_tab_cdp(app, tab_id, "DOM.resolveNode", &rp).await?;
    let oid = serde_json::from_str::<Value>(&rr)
        .ok()
        .and_then(|v| {
            v.get("object")
                .and_then(|o| o.get("objectId"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
        })
        .ok_or("Select element no longer exists")?;
    let cp = json!({ "objectId": oid, "functionDeclaration": fn_decl, "returnByValue": true })
        .to_string();
    let res_raw = tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &cp).await?;
    Ok(serde_json::from_str::<Value>(&res_raw)
        .ok()
        .and_then(|v| v.get("result").and_then(|r| r.get("value")).and_then(|b| b.as_bool()))
        .unwrap_or(false))
}

/// Inspects the nearest clickable element at viewport coordinates `(x, y)` in the isolated world,
/// descending into same-origin or cross-origin iframes (and failing closed if an OOPIF cannot be inspected).
pub async fn inspect_point_clickable_meta(
    app: &AppHandle,
    tab_id: &str,
    x: f64,
    y: f64,
) -> Result<FieldMeta, String> {
    let ctx_id = create_isolated_world(app, tab_id, None).await?;
    let expr = format!(
        r#"(() => {{
            const raw = document.elementFromPoint({x}, {y});
            if (!raw) return null;
            if (raw.tagName === 'IFRAME') {{
                const r = raw.getBoundingClientRect();
                try {{
                    const doc = raw.contentDocument;
                    if (doc) {{
                        const inner = doc.elementFromPoint({x} - r.left, {y} - r.top);
                        if (inner) {{
                            const target = inner.closest ? (inner.closest('button, a, input, textarea, select, [role="button"], [role="link"], [role="menuitem"], [role="tab"], [onclick]') || inner) : inner;
                            return ({{ __kind: 'meta', meta: ({FIELD_META_JS}).call(target) }});
                        }}
                    }}
                }} catch (_) {{}}
                return ({{ __kind: 'oopif', left: r.left, top: r.top, width: r.width, height: r.height }});
            }}
            const el = raw.closest ? (raw.closest('button, a, input, textarea, select, [role="button"], [role="link"], [role="menuitem"], [role="tab"], [onclick]') || raw) : raw;
            return ({{ __kind: 'meta', meta: ({FIELD_META_JS}).call(el) }});
        }})()"#
    );
    let val = eval_isolated(app, tab_id, ctx_id, &expr).await?;
    if val.is_null() {
        return Ok(FieldMeta::default());
    }
    if val.get("__kind").and_then(|v| v.as_str()) == Some("oopif") {
        let left = val.get("left").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let top = val.get("top").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let ix = x - left;
        let iy = y - top;
        let ft_raw = tabs::call_tab_cdp(app, tab_id, "Page.getFrameTree", "{}").await?;
        let task_frame_id = serde_json::from_str::<Value>(&ft_raw)
            .ok()
            .and_then(|v| v.get("frameTree").and_then(|t| t.get("frame")).and_then(|f| f.get("id")).and_then(|s| s.as_str()).map(|s| s.to_string()))
            .unwrap_or_default();
        let targets_raw = tabs::call_tab_cdp(app, tab_id, "Target.getTargets", "{}").await?;
        let all_targets: Vec<TargetInfo> = serde_json::from_str::<Value>(&targets_raw)
            .ok()
            .and_then(|v| v.get("targetInfos").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        for info in filter_child_iframe_targets(&all_targets, &task_frame_id) {
            if let Some((ox, oy)) = get_frame_owner_offset(app, tab_id, &info.target_id).await {
                if (ox - left).abs() <= 4.0 && (oy - top).abs() <= 4.0 {
                    let sid = attach_oopif_session(app, tab_id, &info.target_id).await?;
                    let res = async {
                        let sctx = create_isolated_world_in_session(app, tab_id, &sid).await?;
                        let inner_expr = format!(
                            r#"(() => {{
                                const raw = document.elementFromPoint({ix}, {iy});
                                if (!raw) return null;
                                const el = raw.closest ? (raw.closest('button, a, input, textarea, select, [role="button"], [role="link"], [role="menuitem"], [role="tab"], [onclick]') || raw) : raw;
                                return ({FIELD_META_JS}).call(el);
                            }})()"#
                        );
                        let iv = eval_isolated_in_session(app, tab_id, &sid, sctx, &inner_expr).await?;
                        if iv.is_null() {
                            return Err("Could not inspect element at point inside cross-origin frame".into());
                        }
                        serde_json::from_value(iv).map_err(|e| format!("Invalid OOPIF point FieldMeta: {e}"))
                    }
                    .await;
                    detach_oopif_session(app, tab_id, &sid).await;
                    return res;
                }
            }
        }
        return Err("Point is inside a cross-origin frame that could not be inspected safely.".into());
    }
    let meta_val = val.get("meta").cloned().unwrap_or(val);
    serde_json::from_value(meta_val).map_err(|e| format!("Invalid point FieldMeta: {e}"))
}

/// Collects form field labels and values for the form containing `backend_node_id` (or `activeElement`),
/// replacing sensitive field values with `"hidden"`.
pub async fn inspect_form_values(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: Option<i64>,
    frame_id: Option<&str>,
) -> Vec<String> {
    let Ok(ctx_id) = create_isolated_world(app, tab_id, frame_id).await else {
        return Vec::new();
    };
    let raw_fields: Value = if let Some(nid) = backend_node_id {
        let _ = tabs::call_tab_cdp(app, tab_id, "DOM.getDocument", "{\"depth\":0}").await;
        let rp = json!({ "backendNodeId": nid, "executionContextId": ctx_id }).to_string();
        let Ok(rr) = tabs::call_tab_cdp(app, tab_id, "DOM.resolveNode", &rp).await else {
            return Vec::new();
        };
        let Some(oid) = serde_json::from_str::<Value>(&rr)
            .ok()
            .and_then(|v| v.get("object").and_then(|o| o.get("objectId")).and_then(|s| s.as_str()).map(|s| s.to_string()))
        else {
            return Vec::new();
        };
        let fn_decl = r#"function() {
            const form = this.form || (this.closest ? this.closest('form') : null);
            if (!form) return [];
            const fields = Array.from(form.querySelectorAll('input, textarea, select'));
            return fields.filter(el => {
                const t = (el.getAttribute('type') || el.type || '').toLowerCase();
                return t !== 'hidden' && t !== 'submit' && t !== 'button' && t !== 'reset';
            }).map(el => {
                const everPwd = !!(window.__parEverPwd && window.__parEverPwd.has(el));
                let labelText = '';
                if (el.labels && el.labels.length) {
                    labelText = Array.from(el.labels).map(l => (l.innerText || l.textContent || '').trim()).join(' ');
                } else if (el.id) {
                    try {
                        const lbl = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
                        if (lbl) labelText = (lbl.innerText || lbl.textContent || '').trim();
                    } catch (_) {}
                }
                const displayLabel = el.getAttribute('aria-label') || labelText || el.getAttribute('placeholder') || el.getAttribute('name') || el.id || el.tagName.toLowerCase();
                const curVal = el.type === 'checkbox' || el.type === 'radio' ? (el.checked ? 'checked' : '') : (el.value || '');
                return {
                    displayLabel: String(displayLabel).trim().slice(0, 60),
                    curVal: String(curVal).trim().slice(0, 120),
                    meta: {
                        tag: (el.tagName || '').toLowerCase(),
                        inputType: (el.getAttribute('type') || el.type || '').toLowerCase(),
                        autocomplete: (el.getAttribute('autocomplete') || '').toLowerCase(),
                        name: el.getAttribute('name') || '',
                        id: el.id || '',
                        placeholder: el.getAttribute('placeholder') || '',
                        ariaLabel: el.getAttribute('aria-label') || '',
                        labelText,
                        value: '',
                        title: el.getAttribute('title') || '',
                        everPassword: everPwd,
                        formAction: '',
                        formSubmitText: '',
                        surroundingText: ''
                    }
                };
            });
        }"#;
        let cp = json!({ "objectId": oid, "functionDeclaration": fn_decl, "returnByValue": true }).to_string();
        tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &cp)
            .await
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
            .unwrap_or(Value::Null)
    } else {
        let expr = r#"(() => {
            const ae = document.activeElement;
            const form = ae && (ae.form || (ae.closest ? ae.closest('form') : null));
            if (!form) return [];
            const fields = Array.from(form.querySelectorAll('input, textarea, select'));
            return fields.filter(el => {
                const t = (el.getAttribute('type') || el.type || '').toLowerCase();
                return t !== 'hidden' && t !== 'submit' && t !== 'button' && t !== 'reset';
            }).map(el => {
                const everPwd = !!(window.__parEverPwd && window.__parEverPwd.has(el));
                let labelText = '';
                if (el.labels && el.labels.length) {
                    labelText = Array.from(el.labels).map(l => (l.innerText || l.textContent || '').trim()).join(' ');
                }
                const displayLabel = el.getAttribute('aria-label') || labelText || el.getAttribute('placeholder') || el.getAttribute('name') || el.id || el.tagName.toLowerCase();
                const curVal = el.type === 'checkbox' || el.type === 'radio' ? (el.checked ? 'checked' : '') : (el.value || '');
                return {
                    displayLabel: String(displayLabel).trim().slice(0, 60),
                    curVal: String(curVal).trim().slice(0, 120),
                    meta: {
                        tag: (el.tagName || '').toLowerCase(),
                        inputType: (el.getAttribute('type') || el.type || '').toLowerCase(),
                        autocomplete: (el.getAttribute('autocomplete') || '').toLowerCase(),
                        name: el.getAttribute('name') || '',
                        id: el.id || '',
                        placeholder: el.getAttribute('placeholder') || '',
                        ariaLabel: el.getAttribute('aria-label') || '',
                        labelText,
                        value: '',
                        title: el.getAttribute('title') || '',
                        everPassword: everPwd,
                        formAction: '',
                        formSubmitText: '',
                        surroundingText: ''
                    }
                };
            });
        })()"#;
        eval_isolated(app, tab_id, ctx_id, expr).await.unwrap_or(Value::Null)
    };

    let mut out = Vec::new();
    if let Some(arr) = raw_fields.as_array() {
        for item in arr {
            let lbl = item.get("displayLabel").and_then(|v| v.as_str()).unwrap_or_default();
            let cur_val = item.get("curVal").and_then(|v| v.as_str()).unwrap_or_default();
            if cur_val.is_empty() {
                continue;
            }
            let sensitive = item
                .get("meta")
                .and_then(|m| serde_json::from_value::<FieldMeta>(m.clone()).ok())
                .map(|fm| is_sensitive_field(&fm))
                .unwrap_or(true);
            if sensitive {
                out.push(format!("{lbl}: hidden"));
            } else {
                out.push(format!("{lbl}: {cur_val}"));
            }
        }
    }
    out
}

/// Inspects `document.activeElement` in the isolated world, descending into same-origin
/// or cross-origin iframes if focus is inside one (failing closed if inspection fails).
pub async fn inspect_active_element_meta(app: &AppHandle, tab_id: &str) -> Result<FieldMeta, String> {
    let ctx_id = create_isolated_world(app, tab_id, None).await?;
    let expr = format!(
        r#"(() => {{
            const el = document.activeElement;
            if (!el) return null;
            if (el.tagName === 'IFRAME') {{
                try {{
                    const doc = el.contentDocument;
                    if (doc && doc.activeElement) {{
                        return ({{ __kind: 'meta', meta: ({FIELD_META_JS}).call(doc.activeElement) }});
                    }}
                }} catch (_) {{}}
                return ({{ __kind: 'oopif' }});
            }}
            return ({{ __kind: 'meta', meta: ({FIELD_META_JS}).call(el) }});
        }})()"#
    );
    let val = eval_isolated(app, tab_id, ctx_id, &expr).await?;
    if val.is_null() {
        return Ok(FieldMeta::default());
    }
    if val.get("__kind").and_then(|v| v.as_str()) == Some("oopif") {
        let ft_raw = tabs::call_tab_cdp(app, tab_id, "Page.getFrameTree", "{}").await?;
        let task_frame_id = serde_json::from_str::<Value>(&ft_raw)
            .ok()
            .and_then(|v| v.get("frameTree").and_then(|t| t.get("frame")).and_then(|f| f.get("id")).and_then(|s| s.as_str()).map(|s| s.to_string()))
            .unwrap_or_default();
        let targets_raw = tabs::call_tab_cdp(app, tab_id, "Target.getTargets", "{}").await?;
        let all_targets: Vec<TargetInfo> = serde_json::from_str::<Value>(&targets_raw)
            .ok()
            .and_then(|v| v.get("targetInfos").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        for info in filter_child_iframe_targets(&all_targets, &task_frame_id) {
            if let Ok(sid) = attach_oopif_session(app, tab_id, &info.target_id).await {
                let res = async {
                    let sctx = create_isolated_world_in_session(app, tab_id, &sid).await?;
                    let inner_expr = format!(
                        r#"(() => {{
                            if (!document.hasFocus()) return null;
                            const el = document.activeElement;
                            if (!el) return null;
                            return ({FIELD_META_JS}).call(el);
                        }})()"#
                    );
                    eval_isolated_in_session(app, tab_id, &sid, sctx, &inner_expr).await
                }
                .await;
                detach_oopif_session(app, tab_id, &sid).await;
                if let Ok(v) = res {
                    if !v.is_null() {
                        return serde_json::from_value(v)
                            .map_err(|e| format!("Invalid OOPIF active FieldMeta: {e}"));
                    }
                }
            }
        }
        return Err("Focused element is inside a cross-origin frame that could not be inspected.".into());
    }
    let meta_val = val.get("meta").cloned().unwrap_or(val);
    serde_json::from_value(meta_val).map_err(|e| format!("Invalid active FieldMeta: {e}"))
}

/// Reads the tab's accessibility tree and page metadata using WebView2's
/// `CallDevToolsProtocolMethod` (no remote debugging port), an isolated JS world,
/// and the authoritative WebView2 URL. Sensitive field values are ALWAYS stripped.
pub async fn look_at_tab(app: &AppHandle, tab_id: &str) -> Result<PageSnapshot, String> {
    look_at_tab_with_options(app, tab_id, 0, 3000, "full").await
}

fn slice_chars(s: &str, offset: usize, limit: usize) -> (String, usize, usize) {
    let total = s.chars().count();
    let start = offset.min(total);
    let taken: String = s.chars().skip(start).take(limit).collect();
    let taken_len = taken.chars().count();
    let remaining = total.saturating_sub(start + taken_len);
    (taken, total, remaining)
}

fn collect_child_frame_ids(tree: &Value, out: &mut Vec<String>) {
    if let Some(children) = tree.get("childFrames").and_then(|v| v.as_array()) {
        for ch in children {
            if let Some(fid) = ch
                .get("frame")
                .and_then(|f| f.get("id"))
                .and_then(|v| v.as_str())
            {
                if !fid.is_empty() {
                    out.push(fid.to_string());
                }
            }
            collect_child_frame_ids(ch, out);
        }
    }
}

pub async fn look_at_tab_with_options(
    app: &AppHandle,
    tab_id: &str,
    offset: usize,
    limit: usize,
    mode: &str,
) -> Result<PageSnapshot, String> {
    let limit = limit.clamp(200, 8000);
    // 1. Authoritative URL & origin from WebView2 (never from window.location.href)
    let url = tabs::get_tab_webview_url(app, tab_id).await?;
    let origin = url_origin(&url);

    // 2. Isolated world metadata, visible text (full or near_view), and sensitive flag
    let ctx_id = create_isolated_world(app, tab_id, None).await?;
    let near_view = mode == "near_view";
    let meta_expr = format!(
        r#"(() => {{
        const ae = document.activeElement;
        const active = ae ? {{
            tag: ae.tagName || '',
            id: ae.id || '',
            name: ae.getAttribute('name') || '',
            type: ae.getAttribute('type') || ''
        }} : null;
        const frames = Array.from(document.querySelectorAll('iframe')).map((f) => {{
            let sameOrigin = false;
            try {{ void f.contentDocument.title; sameOrigin = true; }} catch (_) {{}}
            return {{ src: f.src || (f.hasAttribute('srcdoc') ? 'about:srcdoc' : ''), sameOrigin }};
        }});
        const inputs = Array.from(document.querySelectorAll('input, textarea'));
        const sensitiveInputs = inputs.map((el) => {{
            const everPwd = !!(window.__parEverPwd && window.__parEverPwd.has(el));
            let labelText = '';
            if (el.labels && el.labels.length) {{
                labelText = Array.from(el.labels).map(l => (l.innerText || l.textContent || '').trim()).join(' ');
            }} else if (el.id) {{
                try {{
                    const lbl = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
                    if (lbl) labelText = (lbl.innerText || lbl.textContent || '').trim();
                }} catch (_) {{}}
            }}
            return {{
                tag: (el.tagName || '').toLowerCase(),
                inputType: (el.getAttribute('type') || el.type || '').toLowerCase(),
                autocomplete: (el.getAttribute('autocomplete') || '').toLowerCase(),
                name: el.getAttribute('name') || '',
                id: el.id || '',
                placeholder: el.getAttribute('placeholder') || '',
                ariaLabel: el.getAttribute('aria-label') || '',
                labelText,
                value: '',
                title: el.getAttribute('title') || '',
                everPassword: everPwd,
                formAction: '',
                formSubmitText: '',
                surroundingText: ''
            }};
        }});
        let text = '';
        if ({near_view}) {{
            const vh = window.innerHeight || 800;
            const parts = [];
            const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT);
            let n;
            while ((n = walker.nextNode())) {{
                const t = (n.nodeValue || '').trim();
                if (!t) continue;
                const el = n.parentElement;
                if (!el) continue;
                const r = el.getBoundingClientRect();
                if (r.bottom >= -300 && r.top <= vh + 300 && r.width > 0 && r.height > 0) {{
                    parts.push(t);
                }}
            }}
            text = parts.join(' ').replace(/\s+/g, ' ').trim();
        }} else {{
            text = (document.body ? document.body.innerText : '').replace(/\s+/g, ' ').trim();
        }}
        return {{
            title: document.title || '',
            activeElement: active,
            frames,
            sensitiveInputs,
            visibleText: text
        }};
    }})()"#,
        near_view = if near_view { "true" } else { "false" }
    );

    let meta_val = eval_isolated(app, tab_id, ctx_id, &meta_expr).await?;
    let title = meta_val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let raw_visible_text = meta_val
        .get("visibleText")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let (visible_text, total_text_chars, remaining_text_chars) =
        slice_chars(raw_visible_text, offset, limit);
    let active_element = meta_val
        .get("activeElement")
        .cloned()
        .unwrap_or(Value::Null);
    let frames: Vec<FrameInfo> = meta_val
        .get("frames")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let mut has_sensitive_fields = false;
    let mut sensitive_names_set: HashSet<String> = HashSet::new();
    if let Some(arr) = meta_val.get("sensitiveInputs").and_then(|v| v.as_array()) {
        for item in arr {
            if let Ok(fm) = serde_json::from_value::<FieldMeta>(item.clone()) {
                if is_sensitive_field(&fm) {
                    has_sensitive_fields = true;
                    if !fm.label_text.is_empty() {
                        sensitive_names_set.insert(fm.label_text.to_lowercase());
                    }
                    if !fm.aria_label.is_empty() {
                        sensitive_names_set.insert(fm.aria_label.to_lowercase());
                    }
                    if !fm.placeholder.is_empty() {
                        sensitive_names_set.insert(fm.placeholder.to_lowercase());
                    }
                }
            }
        }
    }

    // 3. Accessibility.getFullAXTree for main frame
    let _ = tabs::call_tab_cdp(app, tab_id, "Accessibility.enable", "{}").await;
    let ax_raw = tabs::call_tab_cdp(app, tab_id, "Accessibility.getFullAXTree", "{}").await?;
    let ax_json: Value =
        serde_json::from_str(&ax_raw).map_err(|e| format!("Invalid AXTree JSON: {e}"))?;
    let nodes = ax_json
        .get("nodes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut raw_ax_node_count = nodes.len();

    let mut elements = Vec::new();
    let mut seq = 1usize;

    for node in &nodes {
        if node.get("ignored").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        let role = ax_str(node.get("role")).to_ascii_lowercase();
        if !INTERACTIVE_ROLES.contains(&role.as_str()) {
            continue;
        }
        let Some(backend_node_id) = node.get("backendDOMNodeId").and_then(|v| v.as_i64()) else {
            continue;
        };
        let name = ax_str(node.get("name"));
        let raw_val = ax_str(node.get("value"));
        let focused = ax_bool_prop(node, "focused");
        let disabled = ax_bool_prop(node, "disabled");

        // Check EVERY element that has a value (including spinbutton, combobox, textbox, searchbox)
        // or is a text input via isolated-world DOM metadata so no sensitive value ever leaks.
        let tracker_ok = tabs::is_tab_pwd_tracker_installed(tab_id);
        let mut sensitive = false;
        let must_inspect = !raw_val.is_empty()
            || role == "textbox"
            || role == "searchbox"
            || role == "spinbutton"
            || role == "combobox";
        if must_inspect {
            if let Ok(meta) = inspect_backend_node_meta(app, tab_id, backend_node_id).await {
                sensitive = is_sensitive_field_with_tracker(&meta, tracker_ok);
            } else {
                // Uncertain field -> treat as sensitive (never leak uncertain values!)
                sensitive = true;
            }
            if sensitive {
                has_sensitive_fields = true;
            }
        } else if !name.is_empty() && sensitive_names_set.contains(&name.to_lowercase()) {
            sensitive = true;
        }

        let value = if raw_val.is_empty() {
            None
        } else if sensitive {
            Some("[REDACTED]".into())
        } else {
            Some(raw_val)
        };

        elements.push(PageElement {
            id: format!("e{seq}"),
            role,
            name,
            value,
            focused,
            disabled,
            sensitive,
            backend_node_id,
            frame_id: None,
            frame_session_id: None,
            frame_offset_x: 0.0,
            frame_offset_y: 0.0,
        });
        seq += 1;
    }

    // 4. Same-origin & srcdoc child frames from Page.getFrameTree
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.enable", "{}").await;
    if let Ok(ft_raw) = tabs::call_tab_cdp(app, tab_id, "Page.getFrameTree", "{}").await {
        if let Ok(ft_json) = serde_json::from_str::<Value>(&ft_raw) {
            if let Some(tree) = ft_json.get("frameTree") {
                let mut child_frame_ids = Vec::new();
                collect_child_frame_ids(tree, &mut child_frame_ids);
                for cfid in child_frame_ids {
                    // Get iframe viewport offset via DOM.getFrameOwner + DOM.getBoxModel
                    let mut ox = 0.0;
                    let mut oy = 0.0;
                    if let Ok(owner_raw) = tabs::call_tab_cdp(
                        app,
                        tab_id,
                        "DOM.getFrameOwner",
                        &json!({ "frameId": cfid }).to_string(),
                    )
                    .await
                    {
                        if let Some(owner_nid) = serde_json::from_str::<Value>(&owner_raw)
                            .ok()
                            .and_then(|v| v.get("backendNodeId").and_then(|b| b.as_i64()))
                        {
                            if let Ok(bm_raw) = tabs::call_tab_cdp(
                                app,
                                tab_id,
                                "DOM.getBoxModel",
                                &json!({ "backendNodeId": owner_nid }).to_string(),
                            )
                            .await
                            {
                                if let Some(content) = serde_json::from_str::<Value>(&bm_raw)
                                    .ok()
                                    .and_then(|v| {
                                        v.get("model")
                                            .and_then(|m| m.get("content"))
                                            .and_then(|c| c.as_array())
                                            .cloned()
                                    })
                                {
                                    if content.len() >= 2 {
                                        ox = content[0].as_f64().unwrap_or(0.0);
                                        oy = content[1].as_f64().unwrap_or(0.0);
                                    }
                                }
                            }
                        }
                    }

                    let before_cf_len = elements.len();
                    let ax_cf_raw = tabs::call_tab_cdp(
                        app,
                        tab_id,
                        "Accessibility.getFullAXTree",
                        &json!({ "frameId": cfid }).to_string(),
                    )
                    .await;
                    if let Ok(raw_s) = ax_cf_raw {
                        if let Ok(cf_json) = serde_json::from_str::<Value>(&raw_s) {
                            if let Some(cf_nodes) = cf_json.get("nodes").and_then(|v| v.as_array()) {
                                raw_ax_node_count += cf_nodes.len();
                                for node in cf_nodes {
                                    if node.get("ignored").and_then(|v| v.as_bool()) == Some(true) {
                                        continue;
                                    }
                                    let role = ax_str(node.get("role")).to_ascii_lowercase();
                                    if !INTERACTIVE_ROLES.contains(&role.as_str()) {
                                        continue;
                                    }
                                    let Some(backend_node_id) =
                                        node.get("backendDOMNodeId").and_then(|v| v.as_i64())
                                    else {
                                        continue;
                                    };
                                    let name = ax_str(node.get("name"));
                                    let raw_val = ax_str(node.get("value"));
                                    let focused = ax_bool_prop(node, "focused");
                                    let disabled = ax_bool_prop(node, "disabled");
                                    let mut sensitive = false;
                                    let must_inspect = !raw_val.is_empty()
                                        || role == "textbox"
                                        || role == "searchbox"
                                        || role == "spinbutton"
                                        || role == "combobox";
                                    if must_inspect {
                                        if let Ok(meta) = inspect_backend_node_meta_in_frame(
                                            app,
                                            tab_id,
                                            backend_node_id,
                                            Some(&cfid),
                                        )
                                        .await
                                        {
                                            sensitive = is_sensitive_field(&meta);
                                        } else {
                                            sensitive = true;
                                        }
                                        if sensitive {
                                            has_sensitive_fields = true;
                                        }
                                    }
                                    let value = if raw_val.is_empty() {
                                        None
                                    } else if sensitive {
                                        Some("[REDACTED]".into())
                                    } else {
                                        Some(raw_val)
                                    };
                                    elements.push(PageElement {
                                        id: format!("e{seq}"),
                                        role,
                                        name,
                                        value,
                                        focused,
                                        disabled,
                                        sensitive,
                                        backend_node_id,
                                        frame_id: Some(cfid.clone()),
                                        frame_session_id: None,
                                        frame_offset_x: ox,
                                        frame_offset_y: oy,
                                    });
                                    seq += 1;
                                }
                            }
                        }
                    }

                    // Fallback for srcdoc / same-origin frames where getFullAXTree omits nodes:
                    // inspect interactive elements in the child frame's isolated world directly.
                    if elements.len() == before_cf_len {
                        if let Ok(cf_ctx) = create_isolated_world(app, tab_id, Some(&cfid)).await {
                            let list_p = json!({
                                "expression": "Array.from(document.querySelectorAll('button, a[href], input, textarea, select, [role=\"button\"], [role=\"link\"], [role=\"textbox\"]')).slice(0, 40)",
                                "contextId": cf_ctx,
                                "returnByValue": false
                            })
                            .to_string();
                            if let Ok(list_raw) = tabs::call_tab_cdp(app, tab_id, "Runtime.evaluate", &list_p).await {
                                if let Some(arr_oid) = serde_json::from_str::<Value>(&list_raw)
                                    .ok()
                                    .and_then(|v| v.get("result").and_then(|r| r.get("objectId")).and_then(|s| s.as_str()).map(|s| s.to_string()))
                                {
                                    let props_p = json!({ "objectId": arr_oid, "ownProperties": true }).to_string();
                                    if let Ok(props_raw) = tabs::call_tab_cdp(app, tab_id, "Runtime.getProperties", &props_p).await {
                                        if let Some(props) = serde_json::from_str::<Value>(&props_raw)
                                            .ok()
                                            .and_then(|v| v.get("result").and_then(|r| r.as_array()).cloned())
                                        {
                                            for prop in props {
                                                let pname = prop.get("name").and_then(|s| s.as_str()).unwrap_or("");
                                                if pname.parse::<usize>().is_err() {
                                                    continue;
                                                }
                                                let Some(el_oid) = prop.get("value").and_then(|v| v.get("objectId")).and_then(|s| s.as_str()) else {
                                                    continue;
                                                };
                                                let desc_raw = tabs::call_tab_cdp(
                                                    app,
                                                    tab_id,
                                                    "DOM.describeNode",
                                                    &json!({ "objectId": el_oid }).to_string(),
                                                )
                                                .await;
                                                let Some(nid) = desc_raw
                                                    .ok()
                                                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                                                    .and_then(|v| v.get("node").and_then(|n| n.get("backendNodeId")).and_then(|b| b.as_i64()))
                                                else {
                                                    continue;
                                                };
                                                let meta_call_p = json!({
                                                    "objectId": el_oid,
                                                    "functionDeclaration": FIELD_META_JS,
                                                    "returnByValue": true
                                                })
                                                .to_string();
                                                let meta_opt: Option<FieldMeta> = tabs::call_tab_cdp(
                                                    app,
                                                    tab_id,
                                                    "Runtime.callFunctionOn",
                                                    &meta_call_p,
                                                )
                                                .await
                                                .ok()
                                                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                                                .and_then(|v| v.get("result").and_then(|r| r.get("value")).cloned())
                                                .and_then(|v| serde_json::from_value(v).ok());
                                                if let Some(meta) = meta_opt {
                                                    let sensitive = is_sensitive_field(&meta);
                                                    if sensitive {
                                                        has_sensitive_fields = true;
                                                    }
                                                    let role = match meta.tag.as_str() {
                                                        "button" => "button",
                                                        "a" => "link",
                                                        "select" => "combobox",
                                                        "textarea" => "textbox",
                                                        "input" if matches!(meta.input_type.as_str(), "submit" | "button" | "reset" | "image") => "button",
                                                        "input" if meta.input_type == "checkbox" => "checkbox",
                                                        "input" if meta.input_type == "radio" => "radio",
                                                        _ => "textbox",
                                                    };
                                                    let name = if !meta.aria_label.is_empty() {
                                                        meta.aria_label.clone()
                                                    } else if !meta.label_text.is_empty() {
                                                        meta.label_text.clone()
                                                    } else {
                                                        meta.value.clone()
                                                    };
                                                    elements.push(PageElement {
                                                        id: format!("e{seq}"),
                                                        role: role.to_string(),
                                                        name,
                                                        value: if sensitive { Some("[REDACTED]".into()) } else { None },
                                                        focused: false,
                                                        disabled: false,
                                                        sensitive,
                                                        backend_node_id: nid,
                                                        frame_id: Some(cfid.clone()),
                                                        frame_session_id: None,
                                                        frame_offset_x: ox,
                                                        frame_offset_y: oy,
                                                    });
                                                    seq += 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Cross-origin OOPIF child frames (strictly filtered by parent chain to THIS task tab)
    if frames.iter().any(|f| !f.same_origin) {
        if let Ok(oopif_val) = inspect_cross_origin_frames_cdp(app, tab_id).await {
            if let Some(arr) = oopif_val.get("iframeResults").and_then(|v| v.as_array()) {
                for fr in arr {
                    let target_id = fr
                        .get("targetId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let ox = fr.get("offsetX").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let oy = fr.get("offsetY").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if fr.get("hasSensitiveFields").and_then(|v| v.as_bool()) == Some(true) {
                        has_sensitive_fields = true;
                    }
                    if let Some(els) = fr.get("interactiveElements").and_then(|v| v.as_array()) {
                        for item in els {
                            let role = item
                                .get("role")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let name = item
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let sensitive = item
                                .get("sensitive")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            if sensitive {
                                has_sensitive_fields = true;
                            }
                            let value = item
                                .get("value")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let backend_node_id = item
                                .get("backendNodeId")
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                            if backend_node_id == 0 {
                                continue;
                            }
                            elements.push(PageElement {
                                id: format!("e{seq}"),
                                role,
                                name,
                                value,
                                focused: false,
                                disabled: false,
                                sensitive,
                                backend_node_id,
                                frame_id: None,
                                frame_session_id: target_id.clone(),
                                frame_offset_x: ox,
                                frame_offset_y: oy,
                            });
                            seq += 1;
                        }
                    }
                }
            }
        }
    }

    Ok(PageSnapshot {
        url,
        origin,
        title,
        active_element,
        elements,
        visible_text,
        text_offset: offset.min(total_text_chars),
        total_text_chars,
        remaining_text_chars,
        frames,
        has_sensitive_fields,
        raw_ax_node_count,
    })
}

/// Scrolls the target node into view (in main frame or child frame), verifies it is on top
/// in the isolated world, checks URL stability + cancellation right before pressing,
/// and ALWAYS releases mouse.
pub async fn click_backend_node_cdp_in_frame(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: i64,
    frame_id: Option<&str>,
    frame_offset_x: f64,
    frame_offset_y: f64,
    expected_url: Option<&str>,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<ClickOutcome, String> {
    check_not_cancelled(cancel_rx)?;
    if let Some(exp) = expected_url {
        let cur = tabs::get_tab_webview_url(app, tab_id).await?;
        if cur != exp {
            return Err("Page address changed before click; read the page again.".into());
        }
    }

    let ctx_id = create_isolated_world(app, tab_id, frame_id).await?;
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.getDocument", "{\"depth\":0}").await;

    // 1. Scroll into view
    let scroll_params = json!({ "backendNodeId": backend_node_id }).to_string();
    let _ = tabs::call_tab_cdp(app, tab_id, "DOM.scrollIntoViewIfNeeded", &scroll_params).await;

    // 2. Resolve node in isolated world for untampered getBoundingClientRect + elementFromPoint
    let resolve_params = json!({
        "backendNodeId": backend_node_id,
        "executionContextId": ctx_id
    })
    .to_string();
    let resolve_raw = tabs::call_tab_cdp(app, tab_id, "DOM.resolveNode", &resolve_params).await?;
    let resolve_json: Value =
        serde_json::from_str(&resolve_raw).map_err(|e| format!("Invalid resolveNode JSON: {e}"))?;
    let object_id = resolve_json
        .get("object")
        .and_then(|o| o.get("objectId"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Target element no longer exists in DOM".to_string())?
        .to_string();

    let hit_fn = r#"function() {
        const el = this;
        const r = el.getBoundingClientRect();
        const cx = r.left + r.width / 2;
        const cy = r.top + r.height / 2;
        const topEl = document.elementFromPoint(cx, cy);
        const onTop = !!(topEl && (topEl === el || el.contains(topEl) || (topEl.contains && topEl.contains(el) && topEl.tagName === 'LABEL')));
        return {
            left: r.left,
            top: r.top,
            w: r.width,
            h: r.height,
            cx,
            cy,
            onTop,
            topTag: topEl ? topEl.tagName : '',
            topId: topEl ? (topEl.id || '') : ''
        };
    }"#;
    let call_params = json!({
        "objectId": object_id,
        "functionDeclaration": hit_fn,
        "returnByValue": true
    })
    .to_string();
    let hit_raw = tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &call_params).await?;
    let hit_json: Value =
        serde_json::from_str(&hit_raw).map_err(|e| format!("Invalid callFunctionOn JSON: {e}"))?;
    let info = hit_json
        .get("result")
        .and_then(|r| r.get("value"))
        .ok_or_else(|| "Failed to inspect target geometry".to_string())?;

    let w = info.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let h = info.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if w <= 0.0 || h <= 0.0 {
        return Err(format!("Target element is not visible (size {w}x{h})"));
    }
    let left = info.get("left").and_then(|v| v.as_f64()).unwrap_or(0.0) + frame_offset_x;
    let top = info.get("top").and_then(|v| v.as_f64()).unwrap_or(0.0) + frame_offset_y;
    let cx = info.get("cx").and_then(|v| v.as_f64()).unwrap_or(0.0) + frame_offset_x;
    let cy = info.get("cy").and_then(|v| v.as_f64()).unwrap_or(0.0) + frame_offset_y;
    let on_top = info.get("onTop").and_then(|v| v.as_bool()).unwrap_or(false);
    let top_tag = info
        .get("topTag")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let top_id = info
        .get("topId")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    if !on_top {
        return Err(format!(
            "Target element is covered by <{top_tag} id=\"{top_id}\"> at ({cx:.1}, {cy:.1})"
        ));
    }

    // Show Dawn outline briefly, then re-verify hit test, URL, and cancellation immediately before press.
    show_dawn_outline(app, tab_id, left, top, w, h).await;
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;

    check_not_cancelled(cancel_rx)?;
    if let Some(exp) = expected_url {
        let cur = tabs::get_tab_webview_url(app, tab_id).await?;
        if cur != exp {
            return Err("Page address changed right before click; read the page again.".into());
        }
    }

    // Recheck hit test right before press
    let hit_raw2 = tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &call_params).await?;
    let hit_json2: Value =
        serde_json::from_str(&hit_raw2).map_err(|e| format!("Invalid recheck JSON: {e}"))?;
    let info2 = hit_json2
        .get("result")
        .and_then(|r| r.get("value"))
        .ok_or_else(|| "Target element disappeared before click".to_string())?;
    let cx2 = info2.get("cx").and_then(|v| v.as_f64()).unwrap_or(cx - frame_offset_x) + frame_offset_x;
    let cy2 = info2.get("cy").and_then(|v| v.as_f64()).unwrap_or(cy - frame_offset_y) + frame_offset_y;
    let on_top2 = info2.get("onTop").and_then(|v| v.as_bool()).unwrap_or(false);
    if !on_top2 {
        return Err("Target element became covered right before click".into());
    }

    // Dispatch mouse events with guaranteed mouseReleased cleanup.
    set_acting_flag(app, tab_id, true).await;
    let res = click_point_raw(app, tab_id, cx2, cy2, cancel_rx).await;
    set_acting_flag(app, tab_id, false).await;
    res?;

    Ok(ClickOutcome {
        x: cx2,
        y: cy2,
        on_top: true,
        top_tag,
        top_id,
    })
}

/// Main-frame convenience wrapper for `click_backend_node_cdp_in_frame`.
pub async fn click_backend_node_cdp(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: i64,
    expected_url: Option<&str>,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<ClickOutcome, String> {
    click_backend_node_cdp_in_frame(
        app,
        tab_id,
        backend_node_id,
        None,
        0.0,
        0.0,
        expected_url,
        cancel_rx,
    )
    .await
}

async fn click_point_raw(
    app: &AppHandle,
    tab_id: &str,
    x: f64,
    y: f64,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    check_not_cancelled(cancel_rx)?;
    let move_p = json!({
        "type": "mouseMoved",
        "x": x,
        "y": y,
        "button": "none",
        "buttons": 0
    })
    .to_string();
    tabs::call_tab_cdp(app, tab_id, "Input.dispatchMouseEvent", &move_p).await?;

    check_not_cancelled(cancel_rx)?;
    let down_p = json!({
        "type": "mousePressed",
        "x": x,
        "y": y,
        "button": "left",
        "buttons": 1,
        "clickCount": 1
    })
    .to_string();
    let press_res = tabs::call_tab_cdp(app, tab_id, "Input.dispatchMouseEvent", &down_p).await;

    // Always send mouseReleased even if press failed or task cancelled mid-click.
    let up_p = json!({
        "type": "mouseReleased",
        "x": x,
        "y": y,
        "button": "left",
        "buttons": 0,
        "clickCount": 1
    })
    .to_string();
    let release_res = tabs::call_tab_cdp(app, tab_id, "Input.dispatchMouseEvent", &up_p).await;

    press_res?;
    release_res?;
    Ok(())
}

/// Inserts text into the target or focused element using `Input.insertText`.
/// Refuses sensitive fields (passwords, ever-passwords, OTP, card fields) AND verifies
/// that the intended element actually has focus before typing.
pub async fn type_text_cdp(
    app: &AppHandle,
    tab_id: &str,
    backend_node_id: Option<i64>,
    text: &str,
    expected_url: Option<&str>,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    check_not_cancelled(cancel_rx)?;

    if let Some(nid) = backend_node_id {
        let meta = inspect_backend_node_meta(app, tab_id, nid).await?;
        if is_sensitive_field(&meta) {
            return Err("SENSITIVE_FIELD: Cannot type into a password, code, or payment card field. Use your_turn instead.".into());
        }
        let _ = click_backend_node_cdp(app, tab_id, nid, expected_url, cancel_rx).await?;

        // Verify the intended element actually has focus; if not, focus it explicitly and re-check.
        let ctx_id = create_isolated_world(app, tab_id, None).await?;
        let resolve_params = json!({
            "backendNodeId": nid,
            "executionContextId": ctx_id
        })
        .to_string();
        if let Ok(resolve_raw) = tabs::call_tab_cdp(app, tab_id, "DOM.resolveNode", &resolve_params).await {
            if let Some(oid) = serde_json::from_str::<Value>(&resolve_raw)
                .ok()
                .and_then(|v| v.get("object").and_then(|o| o.get("objectId")).and_then(|s| s.as_str()).map(|s| s.to_string()))
            {
                let focus_check = r#"function() {
                    if (document.activeElement === this) return true;
                    if (typeof this.focus === 'function') this.focus();
                    return document.activeElement === this;
                }"#;
                let cp = json!({
                    "objectId": oid,
                    "functionDeclaration": focus_check,
                    "returnByValue": true
                })
                .to_string();
                let ok = tabs::call_tab_cdp(app, tab_id, "Runtime.callFunctionOn", &cp)
                    .await
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .and_then(|v| v.get("result").and_then(|r| r.get("value")).and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                if !ok {
                    return Err("Target input did not receive focus after click".into());
                }
            }
        }
    }

    // Always check currently focused element too (catches no-target calls AND focus redirection into a password field!)
    let active_meta = inspect_active_element_meta(app, tab_id).await?;
    if is_sensitive_field(&active_meta) {
        return Err("SENSITIVE_FIELD: Focused field is a password, code, or payment card field. Use your_turn instead.".into());
    }

    check_not_cancelled(cancel_rx)?;
    set_acting_flag(app, tab_id, true).await;
    let params = json!({ "text": text }).to_string();
    let res = tabs::call_tab_cdp(app, tab_id, "Input.insertText", &params).await;
    set_acting_flag(app, tab_id, false).await;
    res?;
    Ok(())
}

/// Dispatches a real keyboard key press via `Input.dispatchKeyEvent`.
pub async fn press_key_cdp(
    app: &AppHandle,
    tab_id: &str,
    key: &str,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    press_key_with_modifiers_cdp(app, tab_id, key, 0, cancel_rx).await
}

/// Dispatches a real keyboard key press with optional CDP modifier bitmask
/// (Alt=1, Ctrl=2, Meta=4, Shift=8).
pub async fn press_key_with_modifiers_cdp(
    app: &AppHandle,
    tab_id: &str,
    key: &str,
    modifiers: i32,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    check_not_cancelled(cancel_rx)?;
    let has_ctrl = (modifiers & 2) != 0;
    let (norm_key, code, vk, send_char): (&str, &str, i32, Option<&str>) = match key {
        "Enter" => ("Enter", "Enter", 13, if has_ctrl { None } else { Some("\r") }),
        "Tab" => ("Tab", "Tab", 9, None),
        "Escape" => ("Escape", "Escape", 27, None),
        "Backspace" => ("Backspace", "Backspace", 8, None),
        "Delete" => ("Delete", "Delete", 46, None),
        "Home" => ("Home", "Home", 36, None),
        "End" => ("End", "End", 35, None),
        "PageUp" | "Page Up" => ("PageUp", "PageUp", 33, None),
        "PageDown" | "Page Down" => ("PageDown", "PageDown", 34, None),
        "ArrowDown" => ("ArrowDown", "ArrowDown", 40, None),
        "ArrowUp" => ("ArrowUp", "ArrowUp", 38, None),
        "ArrowLeft" => ("ArrowLeft", "ArrowLeft", 37, None),
        "ArrowRight" => ("ArrowRight", "ArrowRight", 39, None),
        "Space" | " " => (" ", "Space", 32, if has_ctrl { None } else { Some(" ") }),
        // Safe Ctrl shortcut letters (A, C, X, V, Z) only when Ctrl is held
        "a" | "A" if has_ctrl => ("a", "KeyA", 65, None),
        "c" | "C" if has_ctrl => ("c", "KeyC", 67, None),
        "x" | "X" if has_ctrl => ("x", "KeyX", 88, None),
        "v" | "V" if has_ctrl => ("v", "KeyV", 86, None),
        "z" | "Z" if has_ctrl => ("z", "KeyZ", 90, None),
        _ => return Err(format!("Unsupported key: {key}")),
    };

    set_acting_flag(app, tab_id, true).await;
    let down = json!({
        "type": "rawKeyDown",
        "key": norm_key,
        "code": code,
        "modifiers": modifiers,
        "windowsVirtualKeyCode": vk,
        "nativeVirtualKeyCode": vk
    })
    .to_string();
    let r1 = tabs::call_tab_cdp(app, tab_id, "Input.dispatchKeyEvent", &down).await;

    if r1.is_ok() {
        if let Some(ch) = send_char {
            let char_ev = json!({
                "type": "char",
                "key": norm_key,
                "code": code,
                "modifiers": modifiers,
                "text": ch,
                "unmodifiedText": ch,
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk
            })
            .to_string();
            let _ = tabs::call_tab_cdp(app, tab_id, "Input.dispatchKeyEvent", &char_ev).await;
        }
    }

    let up = json!({
        "type": "keyUp",
        "key": norm_key,
        "code": code,
        "modifiers": modifiers,
        "windowsVirtualKeyCode": vk,
        "nativeVirtualKeyCode": vk
    })
    .to_string();
    let r2 = tabs::call_tab_cdp(app, tab_id, "Input.dispatchKeyEvent", &up).await;
    set_acting_flag(app, tab_id, false).await;

    r1?;
    r2?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotInfo {
    pub base64_len: usize,
    pub png_magic_ok: bool,
    pub width: u32,
    pub height: u32,
    pub sensitive_fields_present: bool,
    pub data_base64: String,
}

fn decode_base64_prefix(b64: &str, max_bytes: usize) -> Vec<u8> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(max_bytes);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for &b in b64.as_bytes() {
        if out.len() >= max_bytes {
            break;
        }
        if b == b'=' {
            break;
        }
        if let Some(v) = val(b) {
            buf = (buf << 6) | (v as u32);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
            }
        }
    }
    out
}

/// Captures a PNG screenshot via `Page.captureScreenshot` (no debugging port), scaled to <= 1280px wide.
/// Section 8 safety: checks for visible sensitive fields first; if any sensitive field is
/// present or inspection fails, refuses to send an unmasked screenshot.
pub async fn capture_screenshot_cdp(app: &AppHandle, tab_id: &str) -> Result<ScreenshotInfo, String> {
    let snap = look_at_tab(app, tab_id).await?;
    if snap.has_sensitive_fields {
        return Err("Screenshot blocked because a password, code, or card field is on the page.".into());
    }
    // Determine viewport dimensions & DPR in isolated world to cap screenshot width at 1280 px.
    let mut cap_params = json!({ "format": "png" });
    if let Ok(ctx) = create_isolated_world(app, tab_id, None).await {
        if let Ok(vp) = eval_isolated(
            app,
            tab_id,
            ctx,
            "({ w: window.innerWidth || 1280, h: window.innerHeight || 800, sx: window.scrollX || 0, sy: window.scrollY || 0, dpr: window.devicePixelRatio || 1 })",
        )
        .await
        {
            let w = vp.get("w").and_then(|v| v.as_f64()).unwrap_or(1280.0).max(1.0);
            let h = vp.get("h").and_then(|v| v.as_f64()).unwrap_or(800.0).max(1.0);
            let sx = vp.get("sx").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let sy = vp.get("sy").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let dpr = vp.get("dpr").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.5);
            let phys_w = w * dpr;
            let scale = if phys_w > 1280.0 {
                1280.0 / phys_w
            } else {
                1.0
            };
            cap_params = json!({
                "format": "png",
                "clip": {
                    "x": sx,
                    "y": sy,
                    "width": w,
                    "height": h,
                    "scale": scale
                }
            });
        }
    }
    let raw = tabs::call_tab_cdp(app, tab_id, "Page.captureScreenshot", &cap_params.to_string()).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid screenshot JSON: {e}"))?;
    let data = v
        .get("data")
        .and_then(|d| d.as_str())
        .ok_or_else(|| "No screenshot data returned".to_string())?;
    let header = decode_base64_prefix(data, 24);
    let png_magic_ok = header.len() >= 24 && &header[0..8] == b"\x89PNG\r\n\x1a\n";
    let (width, height) = if png_magic_ok {
        let w = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
        let h = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
        (w, h)
    } else {
        (0, 0)
    };
    Ok(ScreenshotInfo {
        base64_len: data.len(),
        png_magic_ok,
        width,
        height,
        sensitive_fields_present: false,
        data_base64: data.to_string(),
    })
}

/// Clicks an exact viewport point via `Input.dispatchMouseEvent`.
pub async fn click_point_cdp(
    app: &AppHandle,
    tab_id: &str,
    x: f64,
    y: f64,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    set_acting_flag(app, tab_id, true).await;
    let res = click_point_raw(app, tab_id, x, y, cancel_rx).await;
    set_acting_flag(app, tab_id, false).await;
    res
}

/// Performs a smooth pointer drag from `(from_x, from_y)` to `(to_x, to_y)` via `Input.dispatchMouseEvent`,
/// guaranteeing `mouseReleased` even on cancellation or error.
pub async fn drag_cdp(
    app: &AppHandle,
    tab_id: &str,
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
    steps: usize,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    check_not_cancelled(cancel_rx)?;
    let steps = steps.max(2);
    set_acting_flag(app, tab_id, true).await;

    let res: Result<(), String> = async {
        tabs::call_tab_cdp(
            app,
            tab_id,
            "Input.dispatchMouseEvent",
            &json!({ "type": "mouseMoved", "x": from_x, "y": from_y, "button": "none", "buttons": 0 }).to_string(),
        )
        .await?;
        check_not_cancelled(cancel_rx)?;
        tabs::call_tab_cdp(
            app,
            tab_id,
            "Input.dispatchMouseEvent",
            &json!({ "type": "mousePressed", "x": from_x, "y": from_y, "button": "left", "buttons": 1, "clickCount": 1 }).to_string(),
        )
        .await?;
        let mut last_x = from_x;
        let mut last_y = from_y;
        let mut move_err = None;
        for i in 1..=steps {
            if let Err(e) = check_not_cancelled(cancel_rx) {
                move_err = Some(e);
                break;
            }
            let t = (i as f64) / (steps as f64);
            last_x = from_x + (to_x - from_x) * t;
            last_y = from_y + (to_y - from_y) * t;
            if let Err(e) = tabs::call_tab_cdp(
                app,
                tab_id,
                "Input.dispatchMouseEvent",
                &json!({ "type": "mouseMoved", "x": last_x, "y": last_y, "button": "left", "buttons": 1 }).to_string(),
            )
            .await
            {
                move_err = Some(e);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(12)).await;
        }
        // Always release mouse button
        let rel = tabs::call_tab_cdp(
            app,
            tab_id,
            "Input.dispatchMouseEvent",
            &json!({ "type": "mouseReleased", "x": last_x, "y": last_y, "button": "left", "buttons": 0, "clickCount": 1 }).to_string(),
        )
        .await;
        if let Some(e) = move_err {
            return Err(e);
        }
        rel?;
        Ok(())
    }
    .await;

    set_acting_flag(app, tab_id, false).await;
    res
}

/// Scrolls the page using `Input.dispatchMouseEvent` mouseWheel.
pub async fn scroll_cdp(
    app: &AppHandle,
    tab_id: &str,
    delta_x: f64,
    delta_y: f64,
    cancel_rx: Option<&watch::Receiver<bool>>,
) -> Result<(), String> {
    check_not_cancelled(cancel_rx)?;
    set_acting_flag(app, tab_id, true).await;
    let params = json!({
        "type": "mouseWheel",
        "x": 200.0,
        "y": 200.0,
        "deltaX": delta_x,
        "deltaY": delta_y
    })
    .to_string();
    let res = tabs::call_tab_cdp(app, tab_id, "Input.dispatchMouseEvent", &params).await;
    set_acting_flag(app, tab_id, false).await;
    res?;
    Ok(())
}

/// Pastes a text block into the active element using a private DataTransfer paste event
/// without reading or overwriting the user's Windows OS clipboard.
pub async fn paste_private_buffer_cdp(
    app: &AppHandle,
    tab_id: &str,
    text: &str,
) -> Result<Value, String> {
    let active_meta = inspect_active_element_meta(app, tab_id).await?;
    if is_sensitive_field(&active_meta) {
        return Err("SENSITIVE_FIELD: Cannot paste into a password, code, or card field.".into());
    }
    let text_json = serde_json::to_string(text).map_err(|e| e.to_string())?;
    let expr = format!(
        r#"(() => {{
            const payload = {text_json};
            const target = document.activeElement || document.body;
            const dt = new DataTransfer();
            dt.setData('text/plain', payload);
            const ev = new ClipboardEvent('paste', {{
                bubbles: true,
                cancelable: true,
                clipboardData: dt
            }});
            const notCancelled = target.dispatchEvent(ev);
            return {{ dispatched: true, targetTag: target ? target.tagName : '', targetId: target ? (target.id || '') : '', defaultPrevented: !notCancelled }};
        }})()"#
    );
    let params = json!({ "expression": expr, "returnByValue": true }).to_string();
    let raw = tabs::call_tab_cdp(app, tab_id, "Runtime.evaluate", &params).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(v.get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .unwrap_or(Value::Null))
}

/// Attaches ONLY to cross-origin iframe targets whose parent chain leads to this task tab,
/// via `Target.getTargets` + `Target.attachToTarget` + `ICoreWebView2_11::CallDevToolsProtocolMethodForSession`.
pub async fn inspect_cross_origin_frames_cdp(
    app: &AppHandle,
    tab_id: &str,
) -> Result<Value, String> {
    let ft_raw = tabs::call_tab_cdp(app, tab_id, "Page.getFrameTree", "{}").await?;
    let task_frame_id = serde_json::from_str::<Value>(&ft_raw)
        .ok()
        .and_then(|v| {
            v.get("frameTree")
                .and_then(|t| t.get("frame"))
                .and_then(|f| f.get("id"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_default();

    let _ = tabs::call_tab_cdp(
        app,
        tab_id,
        "Target.setDiscoverTargets",
        "{\"discover\":true}",
    )
    .await;
    let targets_raw = tabs::call_tab_cdp(app, tab_id, "Target.getTargets", "{}").await?;
    let targets_json: Value =
        serde_json::from_str(&targets_raw).map_err(|e| format!("Invalid getTargets JSON: {e}"))?;
    let all_targets: Vec<TargetInfo> = targets_json
        .get("targetInfos")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    // Strictly filter to child iframes of THIS task tab only!
    let child_iframes = filter_child_iframe_targets(&all_targets, &task_frame_id);

    let mut frame_results = Vec::new();
    for info in &child_iframes {
        let (ox, oy) = get_frame_owner_offset(app, tab_id, &info.target_id)
            .await
            .unwrap_or((0.0, 0.0));
        let attach_params = json!({ "targetId": info.target_id, "flatten": true }).to_string();
        let attach_res =
            tabs::call_tab_cdp(app, tab_id, "Target.attachToTarget", &attach_params).await;
        match attach_res {
            Ok(att_raw) => {
                let att_json: Value = serde_json::from_str(&att_raw).unwrap_or(Value::Null);
                let session_id = att_json
                    .get("sessionId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if session_id.is_empty() {
                    frame_results.push(json!({ "url": info.url, "attached": false, "error": "empty sessionId" }));
                    continue;
                }
                let sctx = create_isolated_world_in_session(app, tab_id, &session_id).await.ok();
                let _ = tabs::call_tab_cdp_for_session(
                    app,
                    tab_id,
                    &session_id,
                    "Accessibility.enable",
                    "{}",
                )
                .await;
                let ax_res = tabs::call_tab_cdp_for_session(
                    app,
                    tab_id,
                    &session_id,
                    "Accessibility.getFullAXTree",
                    "{}",
                )
                .await;
                let mut found_elements = Vec::new();
                let mut frame_has_sensitive = false;
                if let Ok(ax_str_raw) = &ax_res {
                    if let Ok(ax_v) = serde_json::from_str::<Value>(ax_str_raw) {
                        if let Some(nodes) = ax_v.get("nodes").and_then(|n| n.as_array()) {
                            for n in nodes {
                                if n.get("ignored").and_then(|v| v.as_bool()) == Some(true) {
                                    continue;
                                }
                                let role = ax_str(n.get("role")).to_ascii_lowercase();
                                if INTERACTIVE_ROLES.contains(&role.as_str()) {
                                    let Some(nid) = n.get("backendDOMNodeId").and_then(|v| v.as_i64()) else {
                                        continue;
                                    };
                                    let name = ax_str(n.get("name"));
                                    let raw_val = ax_str(n.get("value"));
                                    let must_inspect = !raw_val.is_empty()
                                        || role == "textbox"
                                        || role == "searchbox"
                                        || role == "spinbutton"
                                        || role == "combobox";
                                    let sensitive = if must_inspect {
                                        if let Some(cid) = sctx {
                                            match inspect_backend_node_meta_in_session(
                                                app,
                                                tab_id,
                                                &session_id,
                                                cid,
                                                nid,
                                            )
                                            .await
                                            {
                                                // Fail closed for OOPIF text inputs with values since
                                                // doc-created script did not run inside the OOPIF before load
                                                Ok(meta) => is_sensitive_field_with_tracker(&meta, false),
                                                Err(_) => true,
                                            }
                                        } else {
                                            true
                                        }
                                    } else {
                                        let mut fm = FieldMeta::default();
                                        fm.label_text = name.clone();
                                        is_sensitive_field(&fm)
                                    };
                                    if sensitive {
                                        frame_has_sensitive = true;
                                    }
                                    found_elements.push(json!({
                                        "role": role,
                                        "name": name,
                                        "value": if raw_val.is_empty() { Value::Null } else if sensitive { Value::String("[REDACTED]".into()) } else { Value::String(raw_val) },
                                        "sensitive": sensitive,
                                        "backendNodeId": nid
                                    }));
                                }
                            }
                        }
                    }
                }
                detach_oopif_session(app, tab_id, &session_id).await;
                frame_results.push(json!({
                    "targetId": info.target_id,
                    "url": info.url,
                    "offsetX": ox,
                    "offsetY": oy,
                    "hasSensitiveFields": frame_has_sensitive,
                    "attached": true,
                    "axOk": ax_res.is_ok(),
                    "interactiveElements": found_elements
                }));
            }
            Err(e) => {
                frame_results.push(json!({ "url": info.url, "attached": false, "error": e }));
            }
        }
    }

    Ok(json!({
        "taskFrameId": task_frame_id,
        "filteredIframeCount": child_iframes.len(),
        "iframeResults": frame_results
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_field_whole_word_and_ever_password_checks() {
        // "shipping" must NOT match "pin"
        let shipping = FieldMeta {
            tag: "input".into(),
            input_type: "text".into(),
            name: "shipping_address".into(),
            id: "shipping".into(),
            label_text: "Shipping address".into(),
            ..Default::default()
        };
        assert!(!is_sensitive_field(&shipping), "shipping must not false-positive on pin");

        // Whole-word "pin", "otp", "cvv", "current-password", Persian, and ever_password MUST match
        let pin = FieldMeta {
            input_type: "text".into(),
            name: "user_pin".into(),
            ..Default::default()
        };
        assert!(is_sensitive_field(&pin));

        let shown_pwd = FieldMeta {
            input_type: "text".into(), // after clicking "show password"
            name: "field1".into(),
            ever_password: true,
            ..Default::default()
        };
        assert!(is_sensitive_field(&shown_pwd));

        let ac_otp = FieldMeta {
            input_type: "text".into(),
            autocomplete: "one-time-code".into(),
            ..Default::default()
        };
        assert!(is_sensitive_field(&ac_otp));

        let persian_pwd = FieldMeta {
            input_type: "text".into(),
            label_text: "رمز عبور".into(),
            ..Default::default()
        };
        assert!(is_sensitive_field(&persian_pwd));

        let persian_otp = FieldMeta {
            input_type: "text".into(),
            placeholder: "کد تایید را وارد کنید".into(),
            ..Default::default()
        };
        assert!(is_sensitive_field(&persian_otp));
    }

    #[test]
    fn frame_filter_never_reaches_par_ui_or_other_tabs() {
        let targets = vec![
            TargetInfo {
                target_id: "UI-MAIN".into(),
                r#type: "page".into(),
                url: "http://localhost:1420/".into(),
                parent_id: None,
                parent_frame_id: None,
            },
            TargetInfo {
                target_id: "TAB-TASK".into(),
                r#type: "page".into(),
                url: "http://127.0.0.1:8000/login".into(),
                parent_id: None,
                parent_frame_id: None,
            },
            TargetInfo {
                target_id: "TAB-OTHER".into(),
                r#type: "page".into(),
                url: "https://bank.example/".into(),
                parent_id: None,
                parent_frame_id: None,
            },
            TargetInfo {
                target_id: "IFRAME-IN-TASK".into(),
                r#type: "iframe".into(),
                url: "http://localhost:8001/auth".into(),
                parent_id: Some("TAB-TASK".into()),
                parent_frame_id: Some("TAB-TASK".into()),
            },
            TargetInfo {
                target_id: "IFRAME-NESTED-IN-TASK".into(),
                r#type: "iframe".into(),
                url: "http://localhost:8002/inner".into(),
                parent_id: Some("IFRAME-IN-TASK".into()),
                parent_frame_id: None,
            },
            TargetInfo {
                target_id: "IFRAME-IN-OTHER-TAB".into(),
                r#type: "iframe".into(),
                url: "https://pay.bank.example/frame".into(),
                parent_id: Some("TAB-OTHER".into()),
                parent_frame_id: Some("TAB-OTHER".into()),
            },
            TargetInfo {
                target_id: "IFRAME-IN-UI".into(),
                r#type: "iframe".into(),
                url: "http://localhost:1420/widget".into(),
                parent_id: Some("UI-MAIN".into()),
                parent_frame_id: None,
            },
        ];

        let filtered = filter_child_iframe_targets(&targets, "TAB-TASK");
        let ids: Vec<&str> = filtered.iter().map(|t| t.target_id.as_str()).collect();
        assert_eq!(ids, vec!["IFRAME-IN-TASK", "IFRAME-NESTED-IN-TASK"]);
        assert!(!ids.contains(&"UI-MAIN"));
        assert!(!ids.contains(&"TAB-OTHER"));
        assert!(!ids.contains(&"IFRAME-IN-OTHER-TAB"));
        assert!(!ids.contains(&"IFRAME-IN-UI"));
    }
}
