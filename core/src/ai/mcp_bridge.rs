use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;

pub const ENV_ACT_PIPE: &str = "PAR_ACT_PIPE";
pub const ENV_ACT_TOKEN: &str = "PAR_ACT_TOKEN";

/// Hard upper bound on a single JSON-RPC / pipe line (16 MiB) to support scaled PNG screenshots safely.
pub const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolDef {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PipeAuthHandshake {
    token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum PipeRequest {
    ListTools,
    CallTool { name: String, arguments: Value },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PipeResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub type ToolCallFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;
pub type ToolCallHandler = Arc<dyn Fn(String, Value) -> ToolCallFuture + Send + Sync>;

/// Reads a single `\n`-terminated line up to `max_bytes`. Returns `Err` if the limit is exceeded.
async fn read_limited_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, String> {
    buf.clear();
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|e| format!("read error: {e}"))?;
        if available.is_empty() {
            return Ok(buf.len());
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if buf.len() + take > max_bytes {
                return Err(format!("Line exceeded maximum size of {max_bytes} bytes"));
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(buf.len());
        }
        let len = available.len();
        if buf.len() + len > max_bytes {
            return Err(format!("Line exceeded maximum size of {max_bytes} bytes"));
        }
        buf.extend_from_slice(available);
        reader.consume(len);
    }
}

/// Generates cryptographically random bytes using Windows BCryptGenRandom.
#[cfg(windows)]
pub fn random_hex(num_bytes: usize) -> Result<String, String> {
    use windows::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };

    let mut buf = vec![0u8; num_bytes];
    let status = unsafe { BCryptGenRandom(None, &mut buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if !status.is_ok() {
        return Err(format!("BCryptGenRandom failed: {status:?}"));
    }
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn random_hex(num_bytes: usize) -> Result<String, String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = String::with_capacity(num_bytes * 2);
    for i in 0..num_bytes {
        let b = ((seed >> ((i % 16) * 8)) as u8) ^ (i as u8).wrapping_mul(37);
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(windows)]
fn current_user_sid_string() -> Result<String, String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_core::PWSTR;

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| format!("OpenProcessToken failed: {e}"))?;

        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            let _ = CloseHandle(token);
            return Err("GetTokenInformation returned 0 length".into());
        }

        let mut buf = vec![0u8; needed as usize];
        let res = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        );
        let _ = CloseHandle(token);
        res.map_err(|e| format!("GetTokenInformation failed: {e}"))?;

        let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut sid_pwstr = PWSTR::null();
        ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr)
            .map_err(|e| format!("ConvertSidToStringSidW failed: {e}"))?;

        let sid_str = sid_pwstr
            .to_string()
            .map_err(|e| format!("SID UTF-16 decode failed: {e}"));
        let _ = LocalFree(Some(HLOCAL(sid_pwstr.0 as *mut c_void)));
        sid_str
    }
}

/// Creates a Windows Named Pipe server instance restricted to the current user SID only,
/// rejecting all remote clients.
#[cfg(windows)]
fn create_current_user_pipe(
    pipe_name: &str,
    first_instance: bool,
) -> Result<tokio::net::windows::named_pipe::NamedPipeServer, String> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use tokio::net::windows::named_pipe::ServerOptions;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_core::{BOOL, HSTRING};

    let sid = current_user_sid_string()?;
    let sddl = format!("D:P(A;;GA;;;{sid})");
    let sddl_h = HSTRING::from(sddl);

    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl_h,
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(|e| format!("ConvertStringSecurityDescriptorToSecurityDescriptorW failed: {e}"))?;

        let mut sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: BOOL(0),
        };

        let mut opts = ServerOptions::new();
        opts.first_pipe_instance(first_instance)
            .reject_remote_clients(true);

        let pipe_res = opts
            .create_with_security_attributes_raw(pipe_name, &mut sa as *mut _ as *mut c_void)
            .map_err(|e| format!("Failed to create named pipe {pipe_name}: {e}"));

        let _ = LocalFree(Some(HLOCAL(sd.0)));
        pipe_res
    }
}

/// Active one-task Named Pipe server running inside the main Par process.
/// Uses a single shared cancellation watch channel that cuts the accept loop,
/// any open client connection, and any in-flight tool handler simultaneously.
pub struct ParActPipeServer {
    pub pipe_name: String,
    pub token: String,
    cancel_tx: watch::Sender<bool>,
}

impl ParActPipeServer {
    #[cfg(windows)]
    pub fn start(tools: Vec<McpToolDef>, handler: ToolCallHandler) -> Result<Self, String> {
        let (cancel_tx, cancel_rx) = watch::channel(false);
        Self::start_with_cancel(tools, handler, cancel_tx, cancel_rx)
    }

    #[cfg(windows)]
    pub fn start_with_cancel(
        tools: Vec<McpToolDef>,
        handler: ToolCallHandler,
        cancel_tx: watch::Sender<bool>,
        mut cancel_rx: watch::Receiver<bool>,
    ) -> Result<Self, String> {
        let pipe_id = random_hex(16)?;
        let token = random_hex(32)?;
        let pipe_name = format!(r"\\.\pipe\par-act-{pipe_id}");

        let first_server = create_current_user_pipe(&pipe_name, true)?;
        let expected_token = token.clone();
        let pipe_name_clone = pipe_name.clone();
        let tools_arc = Arc::new(tools);
        let auth_claimed = Arc::new(AtomicBool::new(false));

        tokio::spawn(async move {
            let mut server = first_server;
            loop {
                if *cancel_rx.borrow() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = cancel_rx.changed() => {
                        if *cancel_rx.borrow() {
                            break;
                        }
                    }
                    conn_res = server.connect() => {
                        if conn_res.is_err() || *cancel_rx.borrow() {
                            break;
                        }
                        let connected = server;
                        let next_server = create_current_user_pipe(&pipe_name_clone, false);

                        let tok = expected_token.clone();
                        let tools_c = tools_arc.clone();
                        let handler_c = handler.clone();
                        let client_cancel = cancel_rx.clone();
                        let claimed_c = auth_claimed.clone();
                        tokio::spawn(async move {
                            handle_pipe_client(
                                connected,
                                tok,
                                tools_c,
                                handler_c,
                                client_cancel,
                                claimed_c,
                            )
                            .await;
                        });

                        match next_server {
                            Ok(s) => server = s,
                            Err(_) => break,
                        }
                    }
                }
            }
        });

        Ok(Self {
            pipe_name,
            token,
            cancel_tx,
        })
    }

    #[cfg(not(windows))]
    pub fn start(_tools: Vec<McpToolDef>, _handler: ToolCallHandler) -> Result<Self, String> {
        Err("Named pipe MCP server is currently implemented for Windows only".into())
    }

    pub fn cancel_receiver(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }

    pub fn shutdown(&self) {
        let _ = self.cancel_tx.send(true);
    }
}

impl Drop for ParActPipeServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
async fn write_pipe_response<W: AsyncWriteExt + Unpin>(
    writer: &mut W,
    resp: &PipeResponse,
) -> Result<(), ()> {
    let mut raw = serde_json::to_string(resp).map_err(|_| ())?;
    raw.push('\n');
    writer.write_all(raw.as_bytes()).await.map_err(|_| ())?;
    writer.flush().await.map_err(|_| ())?;
    Ok(())
}

#[cfg(windows)]
async fn handle_pipe_client(
    pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    expected_token: String,
    tools: Arc<Vec<McpToolDef>>,
    handler: ToolCallHandler,
    mut cancel_rx: watch::Receiver<bool>,
    auth_claimed: Arc<AtomicBool>,
) {
    if *cancel_rx.borrow() {
        return;
    }

    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut reader = BufReader::new(read_half);
    let mut line_buf = Vec::new();

    // First line must authenticate with the exact one-run secret.
    let auth_read = tokio::select! {
        biased;
        _ = cancel_rx.changed() => return,
        res = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            read_limited_line(&mut reader, &mut line_buf, MAX_LINE_BYTES),
        ) => res,
    };

    match auth_read {
        Ok(Ok(n)) if n > 0 => {
            if *cancel_rx.borrow() {
                return;
            }
            let line = String::from_utf8_lossy(&line_buf);
            let auth: Result<PipeAuthHandshake, _> = serde_json::from_str(line.trim());
            let valid = auth
                .map(|h| constant_time_eq(h.token.as_bytes(), expected_token.as_bytes()))
                .unwrap_or(false);
            if !valid {
                let _ = write_pipe_response(
                    &mut write_half,
                    &PipeResponse {
                        ok: false,
                        result: None,
                        error: Some("Unauthorized".into()),
                    },
                )
                .await;
                return;
            }
            // Enforce single authenticated client per task.
            if auth_claimed.swap(true, Ordering::SeqCst) {
                let _ = write_pipe_response(
                    &mut write_half,
                    &PipeResponse {
                        ok: false,
                        result: None,
                        error: Some("Task pipe already has an authenticated client".into()),
                    },
                )
                .await;
                return;
            }
            if write_pipe_response(
                &mut write_half,
                &PipeResponse {
                    ok: true,
                    result: Some(json!({"authenticated": true})),
                    error: None,
                },
            )
            .await
            .is_err()
            {
                return;
            }
        }
        _ => return,
    }

    loop {
        if *cancel_rx.borrow() {
            let _ = write_pipe_response(
                &mut write_half,
                &PipeResponse {
                    ok: false,
                    result: None,
                    error: Some("Task stopped".into()),
                },
            )
            .await;
            break;
        }

        let read_res = tokio::select! {
            biased;
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    break;
                }
                continue;
            }
            r = read_limited_line(&mut reader, &mut line_buf, MAX_LINE_BYTES) => r,
        };

        let n = match read_res {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) => {
                let _ = write_pipe_response(
                    &mut write_half,
                    &PipeResponse {
                        ok: false,
                        result: None,
                        error: Some(err),
                    },
                )
                .await;
                break;
            }
        };

        if *cancel_rx.borrow() {
            let _ = write_pipe_response(
                &mut write_half,
                &PipeResponse {
                    ok: false,
                    result: None,
                    error: Some("Task stopped".into()),
                },
            )
            .await;
            break;
        }

        let line = String::from_utf8_lossy(&line_buf[..n]);
        let req: PipeRequest = match serde_json::from_str(line.trim()) {
            Ok(r) => r,
            Err(e) => {
                let _ = write_pipe_response(
                    &mut write_half,
                    &PipeResponse {
                        ok: false,
                        result: None,
                        error: Some(format!("Invalid pipe request: {e}")),
                    },
                )
                .await;
                continue;
            }
        };

        let resp = match req {
            PipeRequest::ListTools => PipeResponse {
                ok: true,
                result: Some(json!({ "tools": *tools })),
                error: None,
            },
            PipeRequest::CallTool { name, arguments } => {
                if *cancel_rx.borrow() {
                    PipeResponse {
                        ok: false,
                        result: None,
                        error: Some("Task stopped".into()),
                    }
                } else {
                    let call_fut = (handler)(name, arguments);
                    tokio::select! {
                        biased;
                        _ = cancel_rx.changed() => {
                            if *cancel_rx.borrow() {
                                PipeResponse {
                                    ok: false,
                                    result: None,
                                    error: Some("Task stopped".into()),
                                }
                            } else {
                                PipeResponse {
                                    ok: false,
                                    result: None,
                                    error: Some("Task cancelled".into()),
                                }
                            }
                        }
                        res = call_fut => match res {
                            Ok(val) => PipeResponse {
                                ok: true,
                                result: Some(val),
                                error: None,
                            },
                            Err(err) => PipeResponse {
                                ok: false,
                                result: None,
                                error: Some(err),
                            },
                        }
                    }
                }
            }
        };

        if write_pipe_response(&mut write_half, &resp).await.is_err() {
            break;
        }
        if *cancel_rx.borrow() {
            break;
        }
    }
}

/// Entry point for `par-core.exe --par-mcp-bridge`.
/// Opens NO window and loads NO user data; speaks MCP JSON-RPC 2.0 over stdin/stdout
/// and forwards tool calls over the authenticated Windows Named Pipe to the running Par.
pub fn run_stdio_bridge() -> i32 {
    #[cfg(not(windows))]
    {
        return 1;
    }

    #[cfg(windows)]
    {
        let pipe_name = match std::env::var(ENV_ACT_PIPE) {
            Ok(v) if !v.trim().is_empty() => v,
            _ => return 2,
        };
        let token = match std::env::var(ENV_ACT_TOKEN) {
            Ok(v) if !v.trim().is_empty() => v,
            _ => return 3,
        };

        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(_) => return 4,
        };

        match rt.block_on(run_stdio_bridge_async(pipe_name, token)) {
            Ok(()) => 0,
            Err(_) => 5,
        }
    }
}

#[cfg(windows)]
async fn run_stdio_bridge_async(pipe_name: String, token: String) -> Result<(), String> {
    use tokio::net::windows::named_pipe::ClientOptions;

    let client = {
        let mut last_err = None;
        let mut connected = None;
        for _ in 0..20 {
            match ClientOptions::new().open(&pipe_name) {
                Ok(c) => {
                    connected = Some(c);
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
            }
        }
        connected.ok_or_else(|| format!("Failed to open pipe: {last_err:?}"))?
    };

    let (pipe_read, mut pipe_write) = tokio::io::split(client);
    let mut pipe_reader = BufReader::new(pipe_read);

    // Authenticate with the one-run secret.
    let mut auth_line = serde_json::to_string(&PipeAuthHandshake { token })
        .map_err(|e| format!("Auth serialize failed: {e}"))?;
    auth_line.push('\n');
    pipe_write
        .write_all(auth_line.as_bytes())
        .await
        .map_err(|e| format!("Auth write failed: {e}"))?;
    pipe_write
        .flush()
        .await
        .map_err(|e| format!("Auth flush failed: {e}"))?;

    let mut ack_buf = Vec::new();
    let n = read_limited_line(&mut pipe_reader, &mut ack_buf, MAX_LINE_BYTES).await?;
    if n == 0 {
        return Err("Pipe closed during auth".into());
    }
    let ack_str = String::from_utf8_lossy(&ack_buf);
    let ack: PipeResponse =
        serde_json::from_str(ack_str.trim()).map_err(|e| format!("Invalid auth ack: {e}"))?;
    if !ack.ok {
        return Err(ack.error.unwrap_or_else(|| "Pipe auth rejected".into()));
    }

    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut stdin_reader = BufReader::new(stdin);
    let mut line_buf = Vec::new();

    loop {
        let n = read_limited_line(&mut stdin_reader, &mut line_buf, MAX_LINE_BYTES).await?;
        if n == 0 {
            break;
        }
        let trimmed = String::from_utf8_lossy(&line_buf);
        let trimmed = trimmed.trim();
        if trimmed.is_empty() {
            continue;
        }

        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let id = msg.get("id").cloned();
        let method = msg
            .get("method")
            .and_then(|v| v.as_str())
            .unwrap_or_default();

        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let response = match method {
            "initialize" => {
                let proto = msg
                    .get("params")
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("2024-11-05");
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": proto,
                        "capabilities": {
                            "tools": {}
                        },
                        "serverInfo": {
                            "name": "par",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    }
                })
            }
            "ping" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {}
            }),
            "tools/list" => {
                match pipe_rpc(&mut pipe_write, &mut pipe_reader, &PipeRequest::ListTools).await {
                    Ok(PipeResponse {
                        ok: true,
                        result: Some(res),
                        ..
                    }) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": res
                    }),
                    Ok(PipeResponse { error, .. }) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32000, "message": error.unwrap_or_else(|| "tools/list failed".into()) }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32000, "message": e }
                    }),
                }
            }
            "tools/call" => {
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                let tool_name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match pipe_rpc(
                    &mut pipe_write,
                    &mut pipe_reader,
                    &PipeRequest::CallTool {
                        name: tool_name,
                        arguments,
                    },
                )
                .await
                {
                    Ok(PipeResponse {
                        ok: true,
                        result: Some(res),
                        ..
                    }) => {
                        let content = if let Some(blocks) = res.get("__parMcpContent").and_then(|v| v.as_array()) {
                            Value::Array(blocks.clone())
                        } else {
                            let text = if let Some(s) = res.as_str() {
                                s.to_string()
                            } else {
                                serde_json::to_string_pretty(&res).unwrap_or_else(|_| res.to_string())
                            };
                            json!([{ "type": "text", "text": text }])
                        };
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": content,
                                "isError": false
                            }
                        })
                    }
                    Ok(PipeResponse { error, .. }) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": error.unwrap_or_else(|| "Tool failed".into()) }],
                            "isError": true
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": e }],
                            "isError": true
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        let mut out_line =
            serde_json::to_string(&response).map_err(|e| format!("JSON encode failed: {e}"))?;
        out_line.push('\n');
        stdout
            .write_all(out_line.as_bytes())
            .await
            .map_err(|e| format!("stdout write failed: {e}"))?;
        stdout
            .flush()
            .await
            .map_err(|e| format!("stdout flush failed: {e}"))?;
    }

    Ok(())
}

#[cfg(windows)]
async fn pipe_rpc<W, R>(
    writer: &mut W,
    reader: &mut BufReader<R>,
    req: &PipeRequest,
) -> Result<PipeResponse, String>
where
    W: AsyncWriteExt + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    let mut raw = serde_json::to_string(req).map_err(|e| format!("Serialize error: {e}"))?;
    raw.push('\n');
    writer
        .write_all(raw.as_bytes())
        .await
        .map_err(|e| format!("Pipe write error: {e}"))?;
    writer
        .flush()
        .await
        .map_err(|e| format!("Pipe flush error: {e}"))?;

    let mut resp_buf = Vec::new();
    let n = read_limited_line(reader, &mut resp_buf, MAX_LINE_BYTES).await?;
    if n == 0 {
        return Err("Par closed the task pipe".into());
    }
    let resp_str = String::from_utf8_lossy(&resp_buf);
    serde_json::from_str(resp_str.trim()).map_err(|e| format!("Invalid pipe response: {e}"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::net::windows::named_pipe::ClientOptions;

    #[tokio::test]
    async fn pipe_rejects_wrong_token_second_client_and_calls_after_stop() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = calls.clone();
        let tools = vec![McpToolDef {
            name: "par_ping".into(),
            description: "Ping test".into(),
            input_schema: json!({"type": "object", "properties": {}}),
        }];
        let handler: ToolCallHandler = Arc::new(move |name, _args| {
            let c = calls_c.clone();
            Box::pin(async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok(json!({ "called": name }))
            })
        });
        let server = ParActPipeServer::start(tools, handler).expect("start pipe server");

        // 1. Wrong token rejected
        let bad_client = ClientOptions::new().open(&server.pipe_name).unwrap();
        let (r, mut w) = tokio::io::split(bad_client);
        let mut br = BufReader::new(r);
        w.write_all(b"{\"token\":\"wrong-token\"}\n").await.unwrap();
        w.flush().await.unwrap();
        let mut line = String::new();
        br.read_line(&mut line).await.unwrap();
        let bad_ack: PipeResponse = serde_json::from_str(line.trim()).unwrap();
        assert!(!bad_ack.ok);

        // 2. First valid client accepted
        let good_client = ClientOptions::new().open(&server.pipe_name).unwrap();
        let (r2, mut w2) = tokio::io::split(good_client);
        let mut br2 = BufReader::new(r2);
        let auth = format!("{{\"token\":\"{}\"}}\n", server.token);
        w2.write_all(auth.as_bytes()).await.unwrap();
        w2.flush().await.unwrap();
        line.clear();
        br2.read_line(&mut line).await.unwrap();
        let good_ack: PipeResponse = serde_json::from_str(line.trim()).unwrap();
        assert!(good_ack.ok);

        // 3. Second authenticated client rejected (one client per task)
        let dup_client = ClientOptions::new().open(&server.pipe_name).unwrap();
        let (r3, mut w3) = tokio::io::split(dup_client);
        let mut br3 = BufReader::new(r3);
        w3.write_all(auth.as_bytes()).await.unwrap();
        w3.flush().await.unwrap();
        line.clear();
        br3.read_line(&mut line).await.unwrap();
        let dup_ack: PipeResponse = serde_json::from_str(line.trim()).unwrap();
        assert!(!dup_ack.ok);

        // 4. Call before Stop succeeds
        let call_resp = pipe_rpc(
            &mut w2,
            &mut br2,
            &PipeRequest::CallTool {
                name: "par_ping".into(),
                arguments: json!({}),
            },
        )
        .await
        .unwrap();
        assert!(call_resp.ok);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 5. Stop cuts the open connected client: call after Stop is refused and handler never runs
        server.shutdown();
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        let after_stop = pipe_rpc(
            &mut w2,
            &mut br2,
            &PipeRequest::CallTool {
                name: "par_ping".into(),
                arguments: json!({}),
            },
        )
        .await;
        match after_stop {
            Err(_) => {} // pipe closed cleanly
            Ok(resp) => assert!(!resp.ok, "Call after Stop must be refused"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "Handler must not run after Stop");
    }
}
