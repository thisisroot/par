use super::{emit_delta, AiProvider, AiProviderKind, AiProviderStatus, AiRunOptions, BoxFuture};
use crate::keychain;
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Incrementally decodes UTF-8 byte chunks without breaking multi-byte characters at chunk boundaries.
#[derive(Default)]
pub struct Utf8StreamDecoder {
    pending: Vec<u8>,
}

impl Utf8StreamDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::new();
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(valid) => {
                    out.push_str(valid);
                    self.pending.clear();
                    break;
                }
                Err(err) => {
                    let valid_up_to = err.valid_up_to();
                    if valid_up_to > 0 {
                        if let Ok(prefix) = std::str::from_utf8(&self.pending[..valid_up_to]) {
                            out.push_str(prefix);
                        }
                        self.pending.drain(..valid_up_to);
                    }
                    if let Some(invalid_len) = err.error_len() {
                        out.push('\u{FFFD}');
                        self.pending.drain(..invalid_len);
                    } else {
                        break;
                    }
                }
            }
        }
        out
    }

    pub fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            return String::new();
        }
        let s = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending.clear();
        s
    }
}

/// Buffers raw bytes and yields complete `\n`-terminated UTF-8 lines.
#[derive(Default)]
pub struct ByteLineBuffer {
    buf: Vec<u8>,
}

impl ByteLineBuffer {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = self.buf.drain(..=pos).collect();
            let trimmed = String::from_utf8_lossy(&line_bytes).trim().to_string();
            if !trimmed.is_empty() {
                lines.push(trimmed);
            }
        }
        lines
    }

    pub fn finish(&mut self) -> Option<String> {
        if self.buf.is_empty() {
            return None;
        }
        let s = String::from_utf8_lossy(&self.buf).trim().to_string();
        self.buf.clear();
        if s.is_empty() { None } else { Some(s) }
    }
}

/// RAII Windows Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE so cancelling a `.cmd`
/// CLI kills the entire process tree (cmd.exe + child processes).
#[cfg(windows)]
struct ProcessTreeGuard {
    handle: isize,
}

#[cfg(windows)]
impl ProcessTreeGuard {
    fn assign_child(child: &tokio::process::Child) -> Option<Self> {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        let raw_proc = child.raw_handle()?;
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok.is_err() {
                let _ = CloseHandle(job);
                return None;
            }
            if AssignProcessToJobObject(job, HANDLE(raw_proc)).is_err() {
                let _ = CloseHandle(job);
                return None;
            }
            Some(Self {
                handle: job.0 as isize,
            })
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessTreeGuard {
    fn drop(&mut self) {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut c_void));
            }
        }
    }
}

#[cfg(not(windows))]
struct ProcessTreeGuard;

#[cfg(not(windows))]
impl ProcessTreeGuard {
    fn assign_child(_child: &tokio::process::Child) -> Option<Self> {
        None
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn par_ai_base_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PAR_DATA_DIR") {
        let p = PathBuf::from(dir);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(home_dir)?;
    Some(base.join("dev.par.browser"))
}

fn ensure_ai_sandbox_workdir() -> Option<PathBuf> {
    let dir = par_ai_base_dir()?.join("ai-sandbox");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// Writes a Gemini CLI Policy Engine TOML file that denies every built-in and MCP tool
/// at User policy tier (priority 4.999) in all approval modes, including untrusted folders.
pub fn ensure_gemini_deny_policy() -> Result<PathBuf, String> {
    let base = par_ai_base_dir().ok_or_else(|| "Could not resolve Par data directory".to_string())?;
    std::fs::create_dir_all(&base).map_err(|e| format!("Failed to create Par data dir: {e}"))?;
    let path = base.join("par-gemini-deny-all.toml");
    const POLICY_TOML: &str = "[[rule]]\ntoolName = \"*\"\ndecision = \"deny\"\npriority = 999\ndenyMessage = \"Tools are disabled in Par AI.\"\n";
    std::fs::write(&path, POLICY_TOML.as_bytes())
        .map_err(|e| format!("Failed to write Gemini deny-all policy: {e}"))?;
    Ok(path)
}

/// Returns true only when Gemini CLI has a configured auth method (env var or selectedType in settings.json).
pub fn gemini_has_selected_auth(
    settings_json: Option<&str>,
    has_oauth_creds: bool,
    has_env: bool,
) -> bool {
    if has_env {
        return true;
    }
    let Some(raw) = settings_json else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let selected = val
        .get("security")
        .and_then(|s| s.get("auth"))
        .and_then(|a| a.get("selectedType"))
        .and_then(|v| v.as_str())
        .or_else(|| val.get("selectedAuthType").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match selected {
        Some(kind) if kind.to_ascii_lowercase().contains("oauth") => has_oauth_creds,
        Some(_) => true,
        None => false,
    }
}

/// Builds a command using ONLY constant arguments; prompts are always piped via stdin.
pub fn make_command(bin_path: &Path, args: &[&str], workdir: Option<&Path>) -> Command {
    #[cfg(windows)]
    let mut cmd = {
        let ext = bin_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        let mut cmd = if ext == "cmd" || ext == "bat" {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(bin_path);
            c
        } else {
            Command::new(bin_path)
        };
        cmd.args(args);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.kill_on_drop(true);
        cmd
    };

    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = Command::new(bin_path);
        cmd.args(args);
        cmd.kill_on_drop(true);
        cmd
    };

    if let Some(dir) = workdir {
        cmd.current_dir(dir);
    }
    cmd
}

async fn read_version(bin_path: &Path) -> Option<String> {
    let output = tokio::time::timeout(
        Duration::from_secs(4),
        make_command(bin_path, &["--version"], None).output(),
    )
    .await
    .ok()?
    .ok()?;
    let raw = if !output.stdout.is_empty() {
        String::from_utf8_lossy(&output.stdout).to_string()
    } else {
        String::from_utf8_lossy(&output.stderr).to_string()
    };
    raw.lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn path_exists_any(candidates: &[&str]) -> bool {
    let Some(home) = home_dir() else {
        return false;
    };
    candidates.iter().any(|rel| home.join(rel).exists())
}

/// Runs a CLI binary with constant arguments, sending `stdin_input` over stdin and returning stdout.
pub async fn run_cli_path_stdin(
    bin_path: &Path,
    args: &[&str],
    workdir: Option<&Path>,
    stdin_input: String,
) -> Result<String, String> {
    let mut cmd = make_command(bin_path, args, workdir);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start {}: {e}", bin_path.display()))?;
    let _job_guard = ProcessTreeGuard::assign_child(&child);

    if let Some(mut stdin) = child.stdin.take() {
        tokio::spawn(async move {
            let _ = stdin.write_all(stdin_input.as_bytes()).await;
            let _ = stdin.flush().await;
            drop(stdin);
        });
    }

    let out = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Wait error on {}: {e}", bin_path.display()))?;

    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

    if out.status.success() {
        if !stdout.is_empty() {
            Ok(stdout)
        } else {
            Ok("(No text output returned)".into())
        }
    } else if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!(
            "{} exited with status {}",
            bin_path.display(),
            out.status
        ))
    }
}

async fn run_cli_stdin(
    bin_name: &str,
    args: &[&str],
    workdir: Option<&Path>,
    stdin_input: String,
) -> Result<String, String> {
    let bin_path = which::which(bin_name)
        .map_err(|_| format!("`{bin_name}` CLI was not found on PATH"))?;
    run_cli_path_stdin(&bin_path, args, workdir, stdin_input).await
}

async fn stream_cli_stdin(
    app: &AppHandle,
    request_id: &str,
    bin_name: &str,
    args: &[&str],
    workdir: Option<&Path>,
    stdin_input: String,
) -> Result<(), String> {
    let bin_path = which::which(bin_name)
        .map_err(|_| format!("`{bin_name}` CLI was not found on PATH"))?;

    let mut cmd = make_command(&bin_path, args, workdir);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start {bin_name}: {e}"))?;
    let _job_guard = ProcessTreeGuard::assign_child(&child);

    if let Some(mut stdin) = child.stdin.take() {
        tokio::spawn(async move {
            let _ = stdin.write_all(stdin_input.as_bytes()).await;
            let _ = stdin.flush().await;
            drop(stdin);
        });
    }

    let mut stdout = child.stdout.take().ok_or("Missing stdout pipe")?;
    let mut stderr = child.stderr.take().ok_or("Missing stderr pipe")?;

    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).trim().to_string()
    });

    let mut buf = [0u8; 2048];
    let mut decoder = Utf8StreamDecoder::default();
    let mut emitted_any = false;
    loop {
        let n = stdout
            .read(&mut buf)
            .await
            .map_err(|e| format!("Read error from {bin_name}: {e}"))?;
        if n == 0 {
            break;
        }
        let chunk = decoder.push(&buf[..n]);
        if !chunk.is_empty() {
            emitted_any = true;
            emit_delta(app, request_id, chunk);
        }
    }
    let tail = decoder.finish();
    if !tail.is_empty() {
        emitted_any = true;
        emit_delta(app, request_id, tail);
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Wait error on {bin_name}: {e}"))?;
    let err_text = stderr_task.await.unwrap_or_default();

    if status.success() {
        if !emitted_any {
            emit_delta(app, request_id, "(No text output returned)".into());
        }
        Ok(())
    } else if !err_text.is_empty() {
        Err(err_text)
    } else {
        Err(format!("{bin_name} exited with status {status}"))
    }
}

pub struct ClaudeProvider {
    pub opts: AiRunOptions,
}
impl AiProvider for ClaudeProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Claude
    }

    fn detect(&self) -> BoxFuture<'_, AiProviderStatus> {
        Box::pin(async {
            let binary = which::which("claude").ok();
            let installed = binary.is_some();
            let version = match &binary {
                Some(path) => read_version(path).await,
                None => None,
            };
            let signed_in = installed
                && (path_exists_any(&[".claude/.credentials.json"])
                    || std::env::var("ANTHROPIC_API_KEY")
                        .map(|v| !v.trim().is_empty())
                        .unwrap_or(false));
            AiProviderStatus {
                id: AiProviderKind::Claude,
                name: "Claude Code".into(),
                installed,
                signed_in,
                version,
                binary_path: binary.map(|p| p.to_string_lossy().to_string()),
                auth_hint: if !installed {
                    "Install with: npm i -g @anthropic-ai/claude-code".into()
                } else if !signed_in {
                    "Run `claude` in your terminal to sign in".into()
                } else {
                    "Signed in and ready".into()
                },
            }
        })
    }

    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>> {
        let opts = self.opts.clone();
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let bin = opts.binary_path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("claude");
            let mut args: Vec<String> = vec![
                "-p".into(),
                "--tools".into(),
                "".into(),
                "--strict-mcp-config".into(),
                "--disable-slash-commands".into(),
                "--setting-sources".into(),
                "".into(),
                "--no-session-persistence".into(),
            ];
            if let Some(m) = opts.model.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("--model".into());
                args.push(m.to_string());
            }
            if let Some(ef) = opts.effort.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("--effort".into());
                args.push(ef.to_string());
            }
            let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            run_cli_stdin(bin, &arg_refs, wd.as_deref(), input).await
        })
    }

    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>> {
        let opts = self.opts.clone();
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let bin = opts.binary_path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("claude");
            let mut args: Vec<String> = vec![
                "-p".into(),
                "--tools".into(),
                "".into(),
                "--strict-mcp-config".into(),
                "--disable-slash-commands".into(),
                "--setting-sources".into(),
                "".into(),
                "--no-session-persistence".into(),
            ];
            if let Some(m) = opts.model.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("--model".into());
                args.push(m.to_string());
            }
            if let Some(ef) = opts.effort.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("--effort".into());
                args.push(ef.to_string());
            }
            let sys_owned = system_prompt.unwrap_or_default();
            if !sys_owned.is_empty() {
                args.push("--system-prompt".into());
                args.push(sys_owned);
            }
            let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            stream_cli_stdin(&app, &request_id, bin, &arg_refs, wd.as_deref(), input).await
        })
    }
}

pub struct CodexProvider {
    pub opts: AiRunOptions,
}
impl AiProvider for CodexProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Codex
    }

    fn detect(&self) -> BoxFuture<'_, AiProviderStatus> {
        Box::pin(async {
            let binary = which::which("codex").ok();
            let installed = binary.is_some();
            let version = match &binary {
                Some(path) => read_version(path).await,
                None => None,
            };
            let signed_in = installed
                && (path_exists_any(&[".codex/auth.json"])
                    || std::env::var("OPENAI_API_KEY")
                        .map(|v| !v.trim().is_empty())
                        .unwrap_or(false));
            AiProviderStatus {
                id: AiProviderKind::Codex,
                name: "Codex CLI".into(),
                installed,
                signed_in,
                version,
                binary_path: binary.map(|p| p.to_string_lossy().to_string()),
                auth_hint: if !installed {
                    "Install with: npm i -g @openai/codex".into()
                } else if !signed_in {
                    "Run `codex login` in your terminal to sign in".into()
                } else {
                    "Signed in and ready".into()
                },
            }
        })
    }

    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>> {
        let opts = self.opts.clone();
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let bin = opts.binary_path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("codex");
            let mut args: Vec<String> = vec![
                "exec".into(),
                "--skip-git-repo-check".into(),
                "--sandbox".into(),
                "read-only".into(),
                "--ephemeral".into(),
            ];
            if let Some(m) = opts.model.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("-m".into());
                args.push(m.to_string());
            }
            if let Some(ef) = opts.effort.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("-c".into());
                args.push(format!("model_reasoning_effort=\"{ef}\""));
            }
            args.push("-".into());
            let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            run_cli_stdin(bin, &arg_refs, wd.as_deref(), input).await
        })
    }

    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>> {
        let opts = self.opts.clone();
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let bin = opts.binary_path.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("codex");
            let input = match system_prompt {
                Some(sys) if !sys.is_empty() => format!("{sys}\n\n{input}"),
                _ => input,
            };
            let mut args: Vec<String> = vec![
                "exec".into(),
                "--skip-git-repo-check".into(),
                "--sandbox".into(),
                "read-only".into(),
                "--ephemeral".into(),
            ];
            if let Some(m) = opts.model.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("-m".into());
                args.push(m.to_string());
            }
            if let Some(ef) = opts.effort.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("-c".into());
                args.push(format!("model_reasoning_effort=\"{ef}\""));
            }
            args.push("-".into());
            let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            stream_cli_stdin(&app, &request_id, bin, &arg_refs, wd.as_deref(), input).await
        })
    }
}

pub const GEMINI_MOVED_TO_ANTIGRAVITY_MSG: &str =
    "Google moved personal accounts to Antigravity. Your plan is fine, it just needs the new tool.";

/// Detects Google's Gemini Code Assist deprecation error and converts it to a plain user-facing message.
pub fn format_gemini_cli_error(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("no longer supported for gemini code assist")
        || lower.contains("migrate to the antigravity suite")
    {
        Some(GEMINI_MOVED_TO_ANTIGRAVITY_MSG.to_string())
    } else {
        None
    }
}

pub struct GeminiProvider;
impl AiProvider for GeminiProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Gemini
    }

    fn detect(&self) -> BoxFuture<'_, AiProviderStatus> {
        Box::pin(async {
            let binary = which::which("gemini").ok();
            let installed = binary.is_some();
            let version = match &binary {
                Some(path) => read_version(path).await,
                None => None,
            };
            // Personal Google accounts moved to Antigravity (`agy`). Keep Gemini CLI unselectable
            // ("Coming soon") until the real `agy` tool-denial gate test passes.
            AiProviderStatus {
                id: AiProviderKind::Gemini,
                name: "Gemini".into(),
                installed,
                signed_in: false,
                version,
                binary_path: binary.map(|p| p.to_string_lossy().to_string()),
                auth_hint: "Google moved personal accounts to Antigravity. Your plan is fine, it just needs the new tool. Setup is coming to Par soon. Until then you can use a Gemini API key.".into(),
            }
        })
    }

    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let policy = ensure_gemini_deny_policy()?;
            let policy_str = policy.to_string_lossy().to_string();
            match run_cli_stdin("gemini", &["--policy", &policy_str, "-o", "text"], wd.as_deref(), input).await {
                Ok(out) => {
                    if let Some(plain) = format_gemini_cli_error(&out) {
                        Err(plain)
                    } else {
                        Ok(out)
                    }
                }
                Err(err) => {
                    if let Some(plain) = format_gemini_cli_error(&err) {
                        Err(plain)
                    } else {
                        Err(err)
                    }
                }
            }
        })
    }

    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let wd = ensure_ai_sandbox_workdir();
            let policy = ensure_gemini_deny_policy()?;
            let policy_str = policy.to_string_lossy().to_string();
            let input = match system_prompt {
                Some(sys) if !sys.is_empty() => format!("{sys}\n\n{input}"),
                _ => input,
            };
            match stream_cli_stdin(&app, &request_id, "gemini", &["--policy", &policy_str, "-o", "text"], wd.as_deref(), input).await {
                Ok(()) => Ok(()),
                Err(err) => {
                    if let Some(plain) = format_gemini_cli_error(&err) {
                        Err(plain)
                    } else {
                        Err(err)
                    }
                }
            }
        })
    }
}

pub struct OllamaProvider {
    pub opts: AiRunOptions,
}
impl AiProvider for OllamaProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Ollama
    }

    fn detect(&self) -> BoxFuture<'_, AiProviderStatus> {
        Box::pin(async {
            let binary = which::which("ollama").ok();
            let installed = binary.is_some();
            let version = match &binary {
                Some(path) => read_version(path).await,
                None => None,
            };
            let running = if let Ok(client) = reqwest::Client::builder()
                .timeout(Duration::from_secs(2))
                .build()
            {
                client
                    .get("http://127.0.0.1:11434/api/tags")
                    .send()
                    .await
                    .map(|r| r.status().is_success())
                    .unwrap_or(false)
            } else {
                false
            };
            AiProviderStatus {
                id: AiProviderKind::Ollama,
                name: "Ollama (Local)".into(),
                installed: installed || running,
                signed_in: running,
                version,
                binary_path: binary.map(|p| p.to_string_lossy().to_string()),
                auth_hint: if running {
                    "Ollama server is running on localhost:11434".into()
                } else if installed {
                    "Installed, but Ollama server is not running".into()
                } else {
                    "Optional: install Ollama from ollama.com for offline local models".into()
                },
            }
        })
    }

    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let client = reqwest::Client::new();
            let model = pick_ollama_model(&client).await;
            let resp = client
                .post("http://127.0.0.1:11434/api/chat")
                .json(&serde_json::json!({
                    "model": model,
                    "stream": false,
                    "messages": [{ "role": "user", "content": input }]
                }))
                .send()
                .await
                .map_err(|e| {
                    format!(
                        "Could not reach Ollama at 127.0.0.1:11434: {}",
                        e.without_url()
                    )
                })?;
            if !resp.status().is_success() {
                return Err(format!("Ollama returned HTTP {}", resp.status()));
            }
            let val: serde_json::Value =
                resp.json().await.map_err(|e| e.without_url().to_string())?;
            Ok(val["message"]["content"]
                .as_str()
                .unwrap_or("(No text output returned)")
                .to_string())
        })
    }

    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let client = reqwest::Client::new();
            let model = pick_ollama_model(&client).await;

            let resp = client
                .post("http://127.0.0.1:11434/api/chat")
                .json(&serde_json::json!({
                    "model": model,
                    "stream": true,
                    "messages": if let Some(ref sys) = system_prompt { serde_json::json!([{ "role": "system", "content": sys }, { "role": "user", "content": input }]) } else { serde_json::json!([{ "role": "user", "content": input }]) }
                }))
                .send()
                .await
                .map_err(|e| {
                    format!(
                        "Could not reach Ollama at 127.0.0.1:11434: {}",
                        e.without_url()
                    )
                })?;

            if !resp.status().is_success() {
                return Err(format!("Ollama returned HTTP {}", resp.status()));
            }

            let mut byte_stream = resp.bytes_stream();
            let mut lines = ByteLineBuffer::default();
            while let Some(chunk) = byte_stream.next().await {
                let bytes = chunk.map_err(|e| e.without_url().to_string())?;
                for line in lines.push(&bytes) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                        if let Some(content) = val["message"]["content"].as_str() {
                            emit_delta(&app, &request_id, content.to_string());
                        }
                    }
                }
            }
            if let Some(line) = lines.finish() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                    if let Some(content) = val["message"]["content"].as_str() {
                        emit_delta(&app, &request_id, content.to_string());
                    }
                }
            }
            Ok(())
        })
    }
}

async fn pick_ollama_model(client: &reqwest::Client) -> String {
    match client.get("http://127.0.0.1:11434/api/tags").send().await {
        Ok(r) => r
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v["models"][0]["name"].as_str().map(String::from))
            .unwrap_or_else(|| "llama3.2".into()),
        Err(_) => "llama3.2".into(),
    }
}

pub struct ApiKeyProvider {
    pub preferred_vendor: Option<String>,
    pub opts: AiRunOptions,
}

impl AiProvider for ApiKeyProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Api
    }

    fn detect(&self) -> BoxFuture<'_, AiProviderStatus> {
        Box::pin(async {
            let saved = saved_api_key_vendors();
            let has_any = !saved.is_empty();
            AiProviderStatus {
                id: AiProviderKind::Api,
                name: "Direct API Key".into(),
                installed: true,
                signed_in: has_any,
                version: None,
                binary_path: None,
                auth_hint: if has_any {
                    format!("Saved keys: {}", saved.join(", "))
                } else {
                    "Save an Anthropic, OpenAI, or Gemini API key in Windows Credential Manager"
                        .into()
                },
            }
        })
    }

    fn prompt(&self, input: String) -> BoxFuture<'_, Result<String, String>> {
        let vendor = self.preferred_vendor.clone();
        Box::pin(async move { call_direct_api(&input, vendor.as_deref()).await })
    }

    fn stream(
        &self,
        app: AppHandle,
        request_id: String,
        input: String,
        system_prompt: Option<String>,
    ) -> BoxFuture<'_, Result<(), String>> {
        let vendor = self.preferred_vendor.clone();
        let model_override = self.opts.model.clone();
        Box::pin(async move {
            stream_direct_api(
                &app,
                &request_id,
                &input,
                system_prompt.as_deref(),
                vendor.as_deref(),
                model_override.as_deref(),
            )
            .await
        })
    }
}

pub fn saved_api_key_vendors() -> Vec<String> {
    ["anthropic", "openai", "gemini"]
        .into_iter()
        .filter(|v| keychain::has_api_key(v))
        .map(String::from)
        .collect()
}

fn select_vendor_and_key(preferred: Option<&str>) -> Option<(&'static str, String)> {
    if let Some(pref) = preferred {
        let norm = pref.trim().to_ascii_lowercase();
        for v in ["anthropic", "openai", "gemini"] {
            if norm == v {
                if let Some(k) = keychain::get_api_key(v) {
                    return Some((v, k));
                }
            }
        }
    }
    for v in ["anthropic", "openai", "gemini"] {
        if let Some(k) = keychain::get_api_key(v) {
            return Some((v, k));
        }
    }
    None
}

async fn call_direct_api(input: &str, preferred: Option<&str>) -> Result<String, String> {
    let client = reqwest::Client::new();
    let Some((vendor, key)) = select_vendor_and_key(preferred) else {
        return Err(
            "No API key saved yet. Open Setup AI to save an Anthropic, OpenAI, or Gemini key."
                .into(),
        );
    };

    match vendor {
        "anthropic" => {
            let resp = client
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&serde_json::json!({
                    "model": "claude-sonnet-4-20250514",
                    "max_tokens": 2048,
                    "messages": [{ "role": "user", "content": input }]
                }))
                .send()
                .await
                .map_err(|e| format!("Anthropic request failed: {}", e.without_url()))?;
            let status = resp.status();
            let val: serde_json::Value =
                resp.json().await.map_err(|e| e.without_url().to_string())?;
            if !status.is_success() {
                return Err(val["error"]["message"]
                    .as_str()
                    .unwrap_or("Anthropic API error")
                    .to_string());
            }
            Ok(val["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string())
        }
        "openai" => {
            let resp = client
                .post("https://api.openai.com/v1/chat/completions")
                .bearer_auth(key)
                .json(&serde_json::json!({
                    "model": "gpt-4o-mini",
                    "messages": [{ "role": "user", "content": input }]
                }))
                .send()
                .await
                .map_err(|e| format!("OpenAI request failed: {}", e.without_url()))?;
            let status = resp.status();
            let val: serde_json::Value =
                resp.json().await.map_err(|e| e.without_url().to_string())?;
            if !status.is_success() {
                return Err(val["error"]["message"]
                    .as_str()
                    .unwrap_or("OpenAI API error")
                    .to_string());
            }
            Ok(val["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or("")
                .to_string())
        }
        "gemini" => {
            let resp = client
                .post("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent")
                .header("x-goog-api-key", key)
                .json(&serde_json::json!({
                    "contents": [{ "parts": [{ "text": input }] }]
                }))
                .send()
                .await
                .map_err(|e| format!("Gemini request failed: {}", e.without_url()))?;
            let status = resp.status();
            let val: serde_json::Value =
                resp.json().await.map_err(|e| e.without_url().to_string())?;
            if !status.is_success() {
                return Err(val["error"]["message"]
                    .as_str()
                    .unwrap_or("Gemini API error")
                    .to_string());
            }
            Ok(val["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string())
        }
        _ => Err("Unknown API vendor".into()),
    }
}

async fn stream_direct_api(
    app: &AppHandle,
    request_id: &str,
    input: &str,
    system_prompt: Option<&str>,
    preferred: Option<&str>,
    model_override: Option<&str>,
) -> Result<(), String> {
    let client = reqwest::Client::new();
    let Some((vendor, key)) = select_vendor_and_key(preferred) else {
        return Err(
            "No API key saved yet. Open Setup AI to save an Anthropic, OpenAI, or Gemini key."
                .into(),
        );
    };

    let chosen_model = model_override.map(|s| s.trim()).filter(|s| !s.is_empty());

    let resp = match vendor {
        "anthropic" => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&serde_json::json!({
                "model": chosen_model.unwrap_or("claude-sonnet-4-20250514"),
                "max_tokens": 2048,
                "stream": true,
                "system": system_prompt.unwrap_or(""),
                "messages": [{ "role": "user", "content": input }]
            }))
            .send()
            .await
            .map_err(|e| format!("Anthropic request failed: {}", e.without_url()))?,
        "openai" => client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&serde_json::json!({
                "model": chosen_model.unwrap_or("gpt-4o-mini"),
                "stream": true,
                "messages": if let Some(sys) = system_prompt { serde_json::json!([{ "role": "system", "content": sys }, { "role": "user", "content": input }]) } else { serde_json::json!([{ "role": "user", "content": input }]) }
            }))
            .send()
            .await
            .map_err(|e| format!("OpenAI request failed: {}", e.without_url()))?,
        "gemini" => {
            let gem_model = chosen_model.unwrap_or("gemini-2.5-flash");
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{gem_model}:streamGenerateContent?alt=sse");
            client
                .post(&url)
                .header("x-goog-api-key", key)
                .json(&serde_json::json!({
                    "systemInstruction": system_prompt.map(|sys| serde_json::json!({ "parts": [{ "text": sys }] })),
                    "contents": [{ "parts": [{ "text": input }] }]
                }))
                .send()
                .await
                .map_err(|e| format!("Gemini request failed: {}", e.without_url()))?
        }
        _ => return Err("Unknown API vendor".into()),
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(String::from))
            .unwrap_or_else(|| format!("{vendor} API returned HTTP {status}"));
        return Err(msg);
    }

    let mut byte_stream = resp.bytes_stream();
    let mut lines = ByteLineBuffer::default();
    while let Some(chunk) = byte_stream.next().await {
        let bytes = chunk.map_err(|e| e.without_url().to_string())?;
        for line in lines.push(&bytes) {
            emit_sse_delta(app, request_id, vendor, &line);
        }
    }
    if let Some(line) = lines.finish() {
        emit_sse_delta(app, request_id, vendor, &line);
    }
    Ok(())
}

fn emit_sse_delta(app: &AppHandle, request_id: &str, vendor: &str, line: &str) {
    let Some(data) = line.strip_prefix("data:").map(str::trim) else {
        return;
    };
    if data.is_empty() || data == "[DONE]" {
        return;
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(data) else {
        return;
    };
    let text = match vendor {
        "anthropic" => {
            if val["type"].as_str() == Some("content_block_delta") {
                val["delta"]["text"].as_str()
            } else {
                None
            }
        }
        "openai" => val["choices"][0]["delta"]["content"].as_str(),
        "gemini" => val["candidates"][0]["content"]["parts"][0]["text"].as_str(),
        _ => None,
    };
    if let Some(t) = text {
        if !t.is_empty() {
            emit_delta(app, request_id, t.to_string());
        }
    }
}
