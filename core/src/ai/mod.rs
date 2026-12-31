pub mod act_engine;
pub mod awareness;
pub mod cli;
pub mod mcp_bridge;
pub mod models;
pub mod page_act;
#[cfg(feature = "step-a-proof")]
pub mod step_a_proof;

use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const AI_STREAM_EVENT: &str = "par:ai-stream";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderKind {
    Claude,
    Codex,
    Gemini,
    Ollama,
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderStatus {
    pub id: AiProviderKind,
    pub name: String,
    pub installed: bool,
    pub signed_in: bool,
    pub version: Option<String>,
    pub binary_path: Option<String>,
    pub auth_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStreamEvent {
    pub request_id: String,
    pub kind: String,
    pub text: Option<String>,
    pub error: Option<String>,
}

pub fn emit_delta(app: &AppHandle, request_id: &str, chunk: String) {
    if chunk.is_empty() {
        return;
    }
    let _ = app.emit(
        AI_STREAM_EVENT,
        AiStreamEvent {
            request_id: request_id.to_string(),
            kind: "delta".into(),
            text: Some(chunk),
            error: None,
        },
    );
}

pub fn emit_done(app: &AppHandle, request_id: &str) {
    let _ = app.emit(
        AI_STREAM_EVENT,
        AiStreamEvent {
            request_id: request_id.to_string(),
            kind: "done".into(),
            text: None,
            error: None,
        },
    );
}

pub fn emit_error(app: &AppHandle, request_id: &str, err: String) {
    let _ = app.emit(
        AI_STREAM_EVENT,
        AiStreamEvent {
            request_id: request_id.to_string(),
            kind: "error".into(),
            text: None,
            error: Some(err),
        },
    );
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Every AI CLI or backend sits behind this trait so flag/output changes stay isolated.
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> AiProviderKind;
    fn detect(&self) -> BoxFuture<'_, AiProviderStatus>;
    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>>;
    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>>;
}

#[derive(Debug, Clone, Default)]
pub struct AiRunOptions {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub binary_path: Option<String>,
}

fn build_provider(
    kind: AiProviderKind,
    api_vendor: Option<String>,
    opts: AiRunOptions,
) -> Box<dyn AiProvider> {
    match kind {
        AiProviderKind::Claude => Box::new(cli::ClaudeProvider { opts }),
        AiProviderKind::Codex => Box::new(cli::CodexProvider { opts }),
        AiProviderKind::Gemini => Box::new(cli::GeminiProvider),
        AiProviderKind::Ollama => Box::new(cli::OllamaProvider { opts }),
        AiProviderKind::Api => Box::new(cli::ApiKeyProvider {
            preferred_vendor: api_vendor,
            opts,
        }),
    }
}

fn timeout_status(kind: AiProviderKind) -> AiProviderStatus {
    let name = match kind {
        AiProviderKind::Claude => "Claude Code",
        AiProviderKind::Codex => "Codex CLI",
        AiProviderKind::Gemini => "Gemini CLI",
        AiProviderKind::Ollama => "Ollama (Local)",
        AiProviderKind::Api => "Direct API Key",
    };
    AiProviderStatus {
        id: kind,
        name: name.into(),
        installed: false,
        signed_in: false,
        version: None,
        binary_path: None,
        auth_hint: "Check timed out after 5s".into(),
    }
}

pub async fn detect_all_providers() -> Vec<AiProviderStatus> {
    let kinds = [
        AiProviderKind::Claude,
        AiProviderKind::Codex,
        AiProviderKind::Gemini,
        AiProviderKind::Ollama,
        AiProviderKind::Api,
    ];

    let checks = kinds.into_iter().map(|kind| async move {
        let provider = build_provider(kind, None, AiRunOptions::default());
        match tokio::time::timeout(Duration::from_secs(5), provider.detect()).await {
            Ok(status) => status,
            Err(_) => timeout_status(kind),
        }
    });

    join_all(checks).await
}

pub async fn run_prompt(
    kind: AiProviderKind,
    input: String,
    api_vendor: Option<String>,
    opts: AiRunOptions,
) -> Result<String, String> {
    build_provider(kind, api_vendor, opts).prompt(input).await
}

pub async fn run_stream(
    app: AppHandle,
    request_id: String,
    kind: AiProviderKind,
    input: String,
    system_prompt: Option<String>,
    api_vendor: Option<String>,
    opts: AiRunOptions,
) -> Result<(), String> {
    build_provider(kind, api_vendor, opts)
        .stream(app, request_id, input, system_prompt)
        .await
}

/// Fetches public HTML for a sleeping tab URL and extracts readable plain text for AI context.
pub async fn fetch_page_excerpt(url: &str, max_chars: usize) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Par/0.1")
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !ct.contains("text/") && !ct.contains("html") && !ct.contains("json") && !ct.contains("xml")
    {
        return None;
    }
    let body = resp.text().await.ok()?;
    let cleaned = if ct.contains("html") || body.trim_start().starts_with('<') {
        strip_html_to_text(&body)
    } else {
        body
    };
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max_chars).collect())
}

fn strip_html_to_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut out = String::with_capacity(html.len().min(32768));
    let mut i = 0;
    let mut in_tag = false;
    let mut last_space = true;

    while i < bytes.len() {
        if !in_tag && bytes[i] == b'<' {
            let mut skipped_block = false;
            for tag in ["<script", "<style", "<noscript", "<svg"] {
                if lower_bytes[i..].starts_with(tag.as_bytes()) {
                    let close = format!("</{}", &tag[1..]);
                    if let Some(pos) = lower[i..].find(&close) {
                        i += pos + close.len();
                        if let Some(gt) = html[i..].find('>') {
                            i += gt + 1;
                        }
                        skipped_block = true;
                        break;
                    }
                }
            }
            if skipped_block {
                continue;
            }
            in_tag = true;
            if !last_space {
                out.push(' ');
                last_space = true;
            }
            i += 1;
            continue;
        }
        if in_tag {
            if bytes[i] == b'>' {
                in_tag = false;
            }
            i += 1;
            continue;
        }
        let ch = html[i..].chars().next().unwrap_or(' ');
        i += ch.len_utf8();
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
        if out.len() > 40_000 {
            break;
        }
    }

    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}