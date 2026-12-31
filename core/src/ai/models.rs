use crate::ai::AiProviderKind;
use crate::keychain;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelEntry {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub maker: String,
    pub provider: AiProviderKind,
    #[serde(default)]
    pub api_vendor: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effort_levels: Vec<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
    #[serde(default)]
    pub overflow: bool,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCatalogItem {
    pub id: String,
    pub name: String,
    pub tool: String,
    pub summary: String,
    pub plan_note: String,
    pub plan_url: String,
    pub coming_soon: bool,
    pub primary: bool,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUpdateInfo {
    pub provider_id: String,
    pub name: String,
    pub current_version: String,
    pub latest_version: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ModelsCacheFile {
    pub updated_ms: u64,
    #[serde(default)]
    pub fingerprint: String,
    pub models: Vec<AiModelEntry>,
}

fn current_tools_fingerprint() -> String {
    let has_claude = which::which("claude").is_ok() as u8;
    let has_codex = which::which("codex").is_ok() as u8;
    let has_ollama = which::which("ollama").is_ok() as u8;
    let has_k_anth = keychain::get_api_key("anthropic").is_some() as u8;
    let has_k_oai = keychain::get_api_key("openai").is_some() as u8;
    let has_k_gem = keychain::get_api_key("gemini").is_some() as u8;
    format!("c{has_claude}-x{has_codex}-o{has_ollama}-ka{has_k_anth}-ko{has_k_oai}-kg{has_k_gem}")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn ai_catalog() -> Vec<AiCatalogItem> {
    vec![
        AiCatalogItem {
            id: "claude".into(),
            name: "Claude".into(),
            tool: "Claude Code by Anthropic".into(),
            summary: "Deep reasoning and clean writing through Anthropic's CLI.".into(),
            plan_note: "Needs a paid Claude plan (or use an Anthropic API key).".into(),
            plan_url: "https://claude.ai/pricing".into(),
            coming_soon: false,
            primary: true,
            install_hint: "winget install Anthropic.ClaudeCode".into(),
        },
        AiCatalogItem {
            id: "codex".into(),
            name: "ChatGPT".into(),
            tool: "Codex CLI".into(),
            summary: "Fast everyday answers and reasoning through OpenAI's CLI.".into(),
            plan_note: "Needs a ChatGPT plan or OpenAI API access.".into(),
            plan_url: "https://chatgpt.com/pricing".into(),
            coming_soon: false,
            primary: true,
            install_hint: "winget install OpenAI.Codex".into(),
        },
        AiCatalogItem {
            id: "gemini".into(),
            name: "Gemini".into(),
            tool: "Antigravity CLI".into(),
            summary: "Google moved personal accounts from Gemini CLI to Antigravity CLI.".into(),
            plan_note: "Works with free and Google AI plans. Google may review prompts (see terms).".into(),
            plan_url: "https://antigravity.google/terms".into(),
            coming_soon: true, // Stays Coming soon until real `agy` tool-lock gate test passes
            primary: true,
            install_hint: "irm https://antigravity.google/cli/install.ps1 | iex".into(),
        },
        AiCatalogItem {
            id: "ollama".into(),
            name: "On this PC".into(),
            tool: "Ollama".into(),
            summary: "Private offline models running locally on your computer.".into(),
            plan_note: "Free and offline. Uses your computer's memory.".into(),
            plan_url: "https://ollama.com".into(),
            coming_soon: false,
            primary: true,
            install_hint: "winget install Ollama.Ollama".into(),
        },
        AiCatalogItem {
            id: "api".into(),
            name: "API key".into(),
            tool: "Anthropic, OpenAI, or Gemini API".into(),
            summary: "Connect directly with your own API key stored in Windows Credential Manager.".into(),
            plan_note: "Pay-as-you-go directly with your chosen provider.".into(),
            plan_url: "https://console.anthropic.com".into(),
            coming_soon: false,
            primary: true,
            install_hint: "Paste your key in Setup".into(),
        },
        AiCatalogItem {
            id: "copilot".into(),
            name: "GitHub Copilot".into(),
            tool: "Copilot CLI".into(),
            summary: "GitHub Copilot models through the official CLI.".into(),
            plan_note: "Needs a GitHub Copilot plan.".into(),
            plan_url: "https://github.com/features/copilot/plans".into(),
            coming_soon: true,
            primary: false,
            install_hint: "winget install GitHub.Copilot".into(),
        },
        AiCatalogItem {
            id: "grok".into(),
            name: "Grok".into(),
            tool: "Grok Build".into(),
            summary: "xAI models through Grok Build CLI.".into(),
            plan_note: "Needs an xAI account or plan.".into(),
            plan_url: "https://x.ai".into(),
            coming_soon: true,
            primary: false,
            install_hint: "irm https://x.ai/cli/unified/install.ps1 | iex".into(),
        },
        AiCatalogItem {
            id: "openrouter".into(),
            name: "OpenRouter".into(),
            tool: "Web API".into(),
            summary: "Access many models with one account.".into(),
            plan_note: "Pay-as-you-go on OpenRouter.".into(),
            plan_url: "https://openrouter.ai".into(),
            coming_soon: true,
            primary: false,
            install_hint: "Sign in in browser".into(),
        },
    ]
}

fn spawn_hidden_cmd(program: &str) -> Command {
    let resolved = which::which(program)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.to_string());
    #[cfg(windows)]
    {
        let lower = resolved.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(&resolved);
            cmd.creation_flags(CREATE_NO_WINDOW);
            return cmd;
        }
        let mut cmd = Command::new(&resolved);
        cmd.creation_flags(CREATE_NO_WINDOW);
        return cmd;
    }
    #[cfg(not(windows))]
    {
        Command::new(&resolved)
    }
}

fn normalize_default_model_label(slug: &str, raw_name: &str, raw_desc: &str) -> (String, String, bool) {
    let lower_name = raw_name.trim().to_ascii_lowercase();
    let is_def = slug.eq_ignore_ascii_case("default") || lower_name.starts_with("default");
    if !is_def {
        return (raw_name.to_string(), raw_desc.to_string(), false);
    }
    let desc = raw_desc.trim();
    for sep in [" · ", " — ", " - ", " | ", "·", "—"] {
        if let Some((head, tail)) = desc.split_once(sep) {
            let h = head.trim();
            if !h.is_empty() && h.len() <= 40 {
                return (h.to_string(), tail.trim().to_string(), true);
            }
        }
    }
    if !desc.is_empty() && desc.len() <= 40 {
        return (desc.to_string(), String::new(), true);
    }
    (raw_name.to_string(), raw_desc.to_string(), true)
}

async fn query_claude_models() -> Vec<AiModelEntry> {
    if which::which("claude").is_err() {
        return Vec::new();
    }
    let mut cmd = spawn_hidden_cmd("claude");
    cmd.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let req = "{\"type\":\"control_request\",\"request_id\":\"par-init\",\"request\":{\"subtype\":\"initialize\"}}\n";
        let _ = stdin.write_all(req.as_bytes()).await;
        let _ = stdin.flush().await;
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return Vec::new();
    };

    let mut reader = BufReader::new(stdout).lines();
    let mut out = Vec::new();
    let res = tokio::time::timeout(Duration::from_secs(6), async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                let models_arr = val
                    .pointer("/response/response/models")
                    .or_else(|| val.pointer("/response/models"))
                    .or_else(|| val.get("models"))
                    .and_then(|v| v.as_array());
                if let Some(arr) = models_arr {
                    for m in arr {
                        let slug = m
                            .get("value")
                            .or_else(|| m.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if slug.is_empty() {
                            continue;
                        }
                        let raw_name = m
                            .get("displayName")
                            .or_else(|| m.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(&slug)
                            .to_string();
                        let raw_desc = m
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let (name, desc, is_default) = normalize_default_model_label(&slug, &raw_name, &raw_desc);
                        let efforts: Vec<String> = m
                            .get("supportedEffortLevels")
                            .and_then(|v| v.as_array())
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default();
                        out.push(AiModelEntry {
                            id: format!("claude:{slug}"),
                            slug,
                            name,
                            maker: "Claude".into(),
                            provider: AiProviderKind::Claude,
                            api_vendor: None,
                            description: desc,
                            effort_levels: efforts,
                            default_effort: Some("high".into()),
                            overflow: false,
                            is_default,
                        });
                    }
                    break;
                }
            }
        }
    })
    .await;
    let _ = res;
    let _ = child.kill().await;
    out
}

async fn query_codex_models() -> Vec<AiModelEntry> {
    if which::which("codex").is_err() {
        return Vec::new();
    }
    let mut cmd = spawn_hidden_cmd("codex");
    cmd.args(["debug", "models"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(6), cmd.output()).await else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let Some(arr) = val.get("models").and_then(|v| v.as_array()).or_else(|| val.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for m in arr {
        let vis = m.get("visibility").and_then(|v| v.as_str()).unwrap_or("list");
        if vis != "list" {
            continue;
        }
        let slug = m
            .get("slug")
            .or_else(|| m.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if slug.is_empty() {
            continue;
        }
        let name = m
            .get("display_name")
            .or_else(|| m.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(&slug)
            .to_string();
        let desc = m
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let efforts: Vec<String> = m
            .get("supported_reasoning_levels")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        x.as_str()
                            .or_else(|| x.get("effort").and_then(|e| e.as_str()))
                            .map(String::from)
                    })
                    .filter(|s| matches!(s.as_str(), "minimal" | "low" | "medium" | "high" | "xhigh" | "max"))
                    .collect()
            })
            .unwrap_or_default();
        let default_effort = m
            .get("default_reasoning_level")
            .and_then(|v| v.as_str())
            .map(String::from);
        out.push(AiModelEntry {
            id: format!("codex:{slug}"),
            slug,
            name,
            maker: "ChatGPT".into(),
            provider: AiProviderKind::Codex,
            api_vendor: None,
            description: desc,
            effort_levels: efforts,
            default_effort,
            overflow: false,
            is_default: false,
        });
    }
    out
}

async fn query_ollama_models() -> Vec<AiModelEntry> {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let Ok(resp) = client.get("http://127.0.0.1:11434/api/tags").send().await else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let Some(arr) = val.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|m| {
            let name = m.get("name").and_then(|v| v.as_str())?.to_string();
            Some(AiModelEntry {
                id: format!("ollama:{name}"),
                slug: name.clone(),
                name,
                maker: "On this PC".into(),
                provider: AiProviderKind::Ollama,
                api_vendor: None,
                description: "Local Ollama model".into(),
                effort_levels: Vec::new(),
                default_effort: None,
                overflow: false,
                is_default: false,
            })
        })
        .collect()
}

async fn query_api_key_models() -> Vec<AiModelEntry> {
    let mut out = Vec::new();
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
    else {
        return out;
    };

    if let Some(key) = keychain::get_api_key("anthropic") {
        if let Ok(resp) = client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                    for (idx, m) in arr.iter().enumerate() {
                        if let Some(id) = m.get("id").and_then(|v| v.as_str()) {
                            let name = m
                                .get("display_name")
                                .and_then(|v| v.as_str())
                                .unwrap_or(id);
                            out.push(AiModelEntry {
                                id: format!("api:anthropic:{id}"),
                                slug: id.to_string(),
                                name: name.to_string(),
                                maker: "Anthropic API".into(),
                                provider: AiProviderKind::Api,
                                api_vendor: Some("anthropic".into()),
                                description: String::new(),
                                effort_levels: Vec::new(),
                                default_effort: None,
                                overflow: idx >= 12,
                                is_default: false,
                            });
                        }
                    }
                }
            }
        }
    }

    if let Some(key) = keychain::get_api_key("openai") {
        if let Ok(resp) = client
            .get("https://api.openai.com/v1/models")
            .bearer_auth(key)
            .send()
            .await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                    for (idx, m) in arr
                        .iter()
                        .filter(|m| {
                            m.get("id")
                                .and_then(|v| v.as_str())
                                .map(|id| id.starts_with("gpt-") || id.starts_with("o3") || id.starts_with("o4"))
                                .unwrap_or(false)
                        })
                        .enumerate()
                    {
                        if let Some(id) = m.get("id").and_then(|v| v.as_str()) {
                            out.push(AiModelEntry {
                                id: format!("api:openai:{id}"),
                                slug: id.to_string(),
                                name: id.to_string(),
                                maker: "OpenAI API".into(),
                                provider: AiProviderKind::Api,
                                api_vendor: Some("openai".into()),
                                description: String::new(),
                                effort_levels: Vec::new(),
                                default_effort: None,
                                overflow: idx >= 12,
                                is_default: false,
                            });
                        }
                    }
                }
            }
        }
    }

    if let Some(key) = keychain::get_api_key("gemini") {
        if let Ok(resp) = client
            .get("https://generativelanguage.googleapis.com/v1beta/models")
            .query(&[("key", key.as_str())])
            .send()
            .await
        {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                    for (idx, m) in arr
                        .iter()
                        .filter(|m| {
                            m.get("supportedGenerationMethods")
                                .and_then(|v| v.as_array())
                                .map(|methods| methods.iter().any(|x| x.as_str() == Some("generateContent")))
                                .unwrap_or(false)
                        })
                        .enumerate()
                    {
                        if let Some(raw_name) = m.get("name").and_then(|v| v.as_str()) {
                            let slug = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                            let display = m
                                .get("displayName")
                                .and_then(|v| v.as_str())
                                .unwrap_or(slug);
                            out.push(AiModelEntry {
                                id: format!("api:gemini:{slug}"),
                                slug: slug.to_string(),
                                name: display.to_string(),
                                maker: "Gemini API".into(),
                                provider: AiProviderKind::Api,
                                api_vendor: Some("gemini".into()),
                                description: String::new(),
                                effort_levels: Vec::new(),
                                default_effort: None,
                                overflow: idx >= 12,
                                is_default: false,
                            });
                        }
                    }
                }
            }
        }
    }

    out
}

pub async fn list_ai_models(data_dir: PathBuf, force_refresh: bool) -> Vec<AiModelEntry> {
    let cache_path = data_dir.join("ai-models-cache.json");
    let fp = current_tools_fingerprint();
    if !force_refresh {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(cached) = serde_json::from_str::<ModelsCacheFile>(&raw) {
                if cached.fingerprint == fp
                    && now_ms().saturating_sub(cached.updated_ms) < CACHE_TTL_MS
                    && !cached.models.is_empty()
                {
                    return cached
                        .models
                        .into_iter()
                        .map(|mut m| {
                            if !m.is_default && (m.slug.eq_ignore_ascii_case("default") || m.name.trim().to_ascii_lowercase().starts_with("default")) {
                                let (name, desc, is_def) = normalize_default_model_label(&m.slug, &m.name, &m.description);
                                m.name = name;
                                m.description = desc;
                                m.is_default = is_def;
                            }
                            m
                        })
                        .collect();
                }
            }
        }
    }

    let (claude, codex, ollama, api) = futures_util::join!(
        query_claude_models(),
        query_codex_models(),
        query_ollama_models(),
        query_api_key_models()
    );

    let mut combined = Vec::new();
    combined.extend(claude);
    combined.extend(codex);
    combined.extend(ollama);
    combined.extend(api);

    // If all dynamic queries failed, keep the last good cache only if fingerprint still matches
    if combined.is_empty() {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(cached) = serde_json::from_str::<ModelsCacheFile>(&raw) {
                if cached.fingerprint == fp {
                    return cached.models;
                }
            }
        }
    } else {
        let _ = fs::create_dir_all(&data_dir);
        let cache = ModelsCacheFile {
            updated_ms: now_ms(),
            fingerprint: fp,
            models: combined.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&cache) {
            let _ = fs::write(&cache_path, json);
        }
    }

    combined
}
