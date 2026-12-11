//! «Test the connection» to a project's stdio MCP server: **only on explicit request**, with
//! confirmation in the UI (it starts a command written in a repo file). Never automatic, never for
//! HTTP servers (no network). The server starts in the project folder, in its own process group;
//! `initialize`, `notifications/initialized`, `tools/list` are sent, the answers are read (at most
//! [`PROBE_TIMEOUT`]) and the group is closed (SIGTERM, then SIGKILL).
//! The server's stderr is not shown (it may contain secrets).

use super::confined::Places;
use super::scan::{self, ScanOptions};
use super::McpTransport;
use crate::error::{CortexError, CortexResult};
use crate::platform::process;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProbe {
    pub server_id: String,
    pub ok: bool,
    /// `serverInfo.name` from the answer, if present.
    pub server_name: Option<String>,
    pub tools: Vec<String>,
    /// T18b: the tools whose annotations say `readOnlyHint: true`.
    #[serde(default)]
    pub read_only_tools: Vec<String>,
    pub message: String,
    pub elapsed_ms: f64,
}

/// The **unmasked** definition of the server, reread from the file at probe time.
#[derive(Debug, Clone)]
pub struct Launch {
    pub transport: McpTransport,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// T18b: HTTP and SSE servers.
    pub url: String,
    pub headers: Vec<(String, String)>,
}

fn pairs(v: Option<&serde_json::Value>) -> Vec<(String, String)> {
    v.and_then(|e| e.as_object())
        .map(|e| {
            e.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Rereads `<file>#<name>` (`mcpServers` format) inside the project or, for installed plugins, in the
/// plugin cache (`~/.claude/plugins/…`, T9).
pub fn launch_of(c: &Places, server_id: &str) -> CortexResult<Launch> {
    let (file, name) = server_id
        .rsplit_once('#')
        .ok_or_else(|| CortexError::InvalidData("Invalid MCP server.".into()))?;
    let text = c
        .read_text(file, 256 * 1024)
        .ok_or_else(|| CortexError::NotFound(format!("{file} is no longer there.")))?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| CortexError::InvalidData(format!("{file} is not valid JSON.")))?;
    let s = v
        .get("mcpServers")
        .and_then(|m| m.get(name))
        .ok_or_else(|| CortexError::NotFound(format!("“{name}” is no longer in {file}.")))?;
    let url = s
        .get("url")
        .or_else(|| s.get("httpUrl"))
        .or_else(|| s.get("serverUrl"));
    let kind = s.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let transport = if kind == "sse" {
        McpTransport::Sse
    } else if url.is_some() || matches!(kind, "http" | "streamable-http") {
        McpTransport::Http
    } else {
        McpTransport::Stdio
    };
    Ok(Launch {
        transport,
        command: s
            .get("command")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string(),
        args: s
            .get("args")
            .and_then(|a| a.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        env: pairs(s.get("env")),
        url: url.and_then(|u| u.as_str()).unwrap_or("").to_string(),
        headers: pairs(s.get("headers")),
    })
}

/// The tool names of a `tools/list` answer, and those marked `readOnlyHint: true`.
pub fn tools_of(list: &serde_json::Value) -> (Vec<String>, Vec<String>) {
    let mut all = vec![];
    let mut read_only = vec![];
    for t in list
        .pointer("/result/tools")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
    {
        let Some(name) = t.get("name").and_then(|n| n.as_str()) else {
            continue;
        };
        all.push(name.to_string());
        if t.pointer("/annotations/readOnlyHint")
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            read_only.push(name.to_string());
        }
    }
    (all, read_only)
}

fn rpc(id: u64, method: &str, params: serde_json::Value) -> String {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        .to_string()
}

/// Starts the server and asks for the tool list. Only a server that is in the project's map (with the
/// plugin cache `plugins_dir`, if any): the id is reread from where the scan found it, so what starts
/// is what the confirmation showed.
pub fn probe(root: &Path, server_id: &str, plugins_dir: Option<&Path>) -> CortexResult<McpProbe> {
    let c = Places::open(root, plugins_dir)?;
    let opts = ScanOptions {
        plugins_dir: plugins_dir.map(Path::to_path_buf),
        ..ScanOptions::default()
    };
    if !scan::scan_with(&c, "", &opts)
        .mcp
        .iter()
        .any(|m| m.id == server_id)
    {
        return Err(CortexError::NotFound(
            "This MCP server is not (or no longer) in the area map.".into(),
        ));
    }
    let l = launch_of(&c, server_id)?;
    probe_launch(&l, c.project.real_root(), server_id)
}

/// Starts a stdio server described by `l` in `cwd` (its own process group, stderr hidden, at most
/// [`PROBE_TIMEOUT`]) and asks for its tools. Used for repo servers (above) and, in T18b, for the
/// registry's added entries (with their secrets in the child's environment only).
pub fn probe_launch(l: &Launch, cwd: &Path, server_id: &str) -> CortexResult<McpProbe> {
    if l.transport != McpTransport::Stdio {
        return Err(CortexError::NotAvailable(
            "No network: HTTP servers are not tried from Cortex.".into(),
        ));
    }
    if l.command.trim().is_empty() {
        return Err(CortexError::InvalidData(
            "The server has no “command”.".into(),
        ));
    }
    let t0 = Instant::now();
    let done = |ok: bool, name: Option<String>, tools: Vec<String>, message: String| McpProbe {
        server_id: server_id.to_string(),
        ok,
        server_name: name,
        tools,
        read_only_tools: vec![],
        message,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    };
    let mut cmd =
        match process::command_in(Path::new(&l.command), &l.args, process::path_in(&l.env)) {
            Ok(c) => c,
            Err(e) => {
                return Ok(done(
                    false,
                    None,
                    vec![],
                    format!("The server does not start: {e}."),
                ))
            }
        };
    cmd.current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in &l.env {
        cmd.env(k, v);
    }
    let mut child = match process::spawn_in_group(&mut cmd) {
        Ok(ch) => ch,
        Err(e) => {
            return Ok(done(
                false,
                None,
                vec![],
                format!("The server does not start: {e}."),
            ))
        }
    };
    let pid = child.id() as i32;
    let (tx, rx) = mpsc::channel::<serde_json::Value>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
    }
    let mut stdin = child.stdin.take();
    let mut send = |s: String| -> bool {
        stdin
            .as_mut()
            .is_some_and(|w| w.write_all(format!("{s}\n").as_bytes()).is_ok() && w.flush().is_ok())
    };
    let deadline = t0 + PROBE_TIMEOUT;
    let wait_for = |id: u64| -> Option<serde_json::Value> {
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            let v = rx.recv_timeout(left).ok()?;
            if v.get("id").and_then(|x| x.as_u64()) == Some(id) {
                return Some(v);
            }
        }
    };
    let result = (|| {
        if !send(rpc(
            1,
            "initialize",
            serde_json::json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "cortex", "version": env!("CARGO_PKG_VERSION") }
            }),
        )) {
            return done(false, None, vec![], "The server closed right away.".into());
        }
        let Some(init) = wait_for(1) else {
            return done(
                false,
                None,
                vec![],
                format!(
                    "No answer to “initialize” within {} s.",
                    PROBE_TIMEOUT.as_secs()
                ),
            );
        };
        if init.get("error").is_some() {
            return done(
                false,
                None,
                vec![],
                "The server refused “initialize”.".into(),
            );
        }
        let name = init
            .pointer("/result/serverInfo/name")
            .and_then(|n| n.as_str())
            .map(str::to_string);
        send(
            serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
                .to_string(),
        );
        send(rpc(2, "tools/list", serde_json::json!({})));
        let Some(list) = wait_for(2) else {
            return done(
                false,
                name,
                vec![],
                "Connected, but “tools/list” did not answer.".into(),
            );
        };
        let (tools, read_only) = tools_of(&list);
        let n = tools.len();
        McpProbe {
            read_only_tools: read_only,
            ..done(
                true,
                name,
                tools,
                format!("Connected: {n} {}.", if n == 1 { "tool" } else { "tools" }),
            )
        }
    })();
    drop(stdin);
    // Shutdown: SIGTERM to the group, SIGKILL after one second if needed; then reap the child.
    process::signal(pid, process::SIGTERM);
    let limit = Instant::now() + Duration::from_secs(1);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                process::signal(pid, process::SIGKILL);
                let _ = child.wait();
                break;
            }
        }
    }
    // The rest of the group (grandchildren) if someone survived.
    if process::group_alive(pid) {
        // We created the group.
        process::signal_group(pid, process::SIGKILL);
    }
    Ok(result)
}
