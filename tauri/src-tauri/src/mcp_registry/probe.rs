//! T18b: «Test connection» for a registry entry, only on explicit request (the UI confirms first).
//!
//! - stdio: as `agentic/mcp_probe.rs` (own process group, stderr hidden, 10 s), with the entry's env
//!   (secrets from the store) **in the child's environment only**. Repo entries go through the
//!   existing probe (reread from the area's map, started in the area folder).
//! - HTTP: only to the configured URL, with `/usr/bin/curl` (no redirects, no proxy, 10 s per
//!   request). URL, headers and body go to curl on **stdin** (`--config -`), never on its command line,
//!   so a secret header is not visible in the process list.
//!
//! The tools and those with `readOnlyHint: true` are remembered in the registry.

use super::{parse_derived, AreaSource, McpRegistry};
use crate::agentic::mcp_probe::{self, McpProbe, PROBE_TIMEOUT};
use crate::agentic::McpTransport;
use crate::error::{CortexError, CortexResult};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

pub const CURL: &str = "/usr/bin/curl";

/// Tests an entry and remembers what it found. `cwd`: where an added stdio server starts (the
/// area's folder).
pub fn test_entry(
    reg: &McpRegistry,
    areas: &dyn AreaSource,
    id: &str,
    cwd: &Path,
) -> CortexResult<McpProbe> {
    let probe = match parse_derived(id) {
        Some((_, pid, server_id)) => {
            let root = areas
                .area_root(&pid)
                .ok_or_else(|| CortexError::NotFound("Area not found.".into()))?;
            let launch = reg.launch(areas, id)?;
            match launch.transport {
                McpTransport::Stdio => {
                    let plugins = areas.plugins_dir();
                    let mut p = mcp_probe::probe(&root, &server_id, plugins.as_deref())?;
                    p.server_id = id.to_string();
                    p
                }
                McpTransport::Http => probe_http(&launch.url, &launch.headers, id),
                McpTransport::Sse => {
                    return Err(CortexError::NotAvailable(
                        "SSE servers are not tested from Cortex.".into(),
                    ))
                }
            }
        }
        None => {
            let launch = reg.launch(areas, id)?;
            match launch.transport {
                McpTransport::Stdio => mcp_probe::probe_launch(&launch, cwd, id)?,
                _ => probe_http(&launch.url, &launch.headers, id),
            }
        }
    };
    if probe.ok {
        reg.record_test(id, &probe.tools, &probe.read_only_tools)?;
    }
    Ok(probe)
}

/// T21d (I15 B3): «Test connection» in the Add/Edit MCP sheet, on the form's values before saving.
/// The same probe as a saved entry's, started in `cwd` (the area the sheet was opened from). Secrets
/// stay in memory: typed values come with the input, kept ones (an edited entry, `value: None`) are
/// read from the store; they go only into the child's environment (stdio) or curl's stdin (HTTP),
/// are never written or logged, and are cut out of whatever the server answers. Nothing is recorded
/// in the registry (the entry may not exist yet).
pub fn test_draft(
    reg: &McpRegistry,
    input: &super::EntryInput,
    cwd: &Path,
) -> CortexResult<McpProbe> {
    let (launch, secrets) = reg.draft_launch(input)?;
    const ID: &str = "draft";
    let probe = match launch.transport {
        McpTransport::Stdio => mcp_probe::probe_launch(&launch, cwd, ID)?,
        McpTransport::Http => probe_http(&launch.url, &launch.headers, ID),
        McpTransport::Sse => {
            return Err(CortexError::NotAvailable(
                "SSE servers are not tested from Cortex.".into(),
            ))
        }
    };
    Ok(redacted(probe, &secrets))
}

/// The probe without any of `secrets` in its texts (a server could echo what it got).
pub fn redacted(mut p: McpProbe, secrets: &[String]) -> McpProbe {
    let cut = |s: &str| {
        secrets
            .iter()
            .filter(|v| !v.is_empty())
            .fold(s.to_string(), |acc, v| acc.replace(v.as_str(), "••••••"))
    };
    p.message = cut(&p.message);
    p.server_name = p.server_name.as_deref().map(cut);
    p.tools = p.tools.iter().map(|t| cut(t)).collect();
    p.read_only_tools = p.read_only_tools.iter().map(|t| cut(t)).collect();
    p
}

/// The directory an added stdio server starts in: the first attached area that exists, else `home`.
pub fn added_cwd(areas: &dyn AreaSource, attached: &[String], home: PathBuf) -> PathBuf {
    attached
        .iter()
        .find_map(|a| areas.area_root(a))
        .unwrap_or(home)
}

/* ---------- HTTP (Streamable HTTP, JSON or SSE answers) ---------- */

/// A value inside a curl config file: double quotes, `\` and `"` escaped. Newlines refused.
fn quoted(s: &str) -> Option<String> {
    if s.contains(['\n', '\r']) {
        return None;
    }
    Some(format!(
        "\"{}\"",
        s.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

struct HttpAnswer {
    status: u16,
    session: Option<String>,
    body: Vec<Value>,
}

fn parse_answer(raw: &str) -> Option<HttpAnswer> {
    // `-i`: possibly several header blocks (e.g. `100 Continue`); the last one counts.
    let mut rest = raw;
    let (mut head, mut body);
    loop {
        let (h, b) = rest
            .split_once("\r\n\r\n")
            .or_else(|| rest.split_once("\n\n"))?;
        head = h;
        body = b;
        if head.starts_with("HTTP/") && head.split_whitespace().nth(1) == Some("100") {
            rest = b;
            continue;
        }
        break;
    }
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    let mut session = None;
    let mut sse = false;
    for line in head.lines().skip(1) {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        if k == "mcp-session-id" {
            session = Some(v.to_string());
        }
        if k == "content-type" && v.starts_with("text/event-stream") {
            sse = true;
        }
    }
    let values = if sse {
        body.lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
            .collect()
    } else {
        serde_json::from_str::<Value>(body.trim())
            .ok()
            .map(|v| match v {
                Value::Array(a) => a,
                v => vec![v],
            })
            .unwrap_or_default()
    };
    Some(HttpAnswer {
        status,
        session,
        body: values,
    })
}

fn post(
    url: &str,
    headers: &[(String, String)],
    session: Option<&str>,
    body: &Value,
) -> Result<HttpAnswer, String> {
    let mut cfg = String::new();
    cfg.push_str(&format!("url = {}\n", quoted(url).ok_or("Invalid URL.")?));
    cfg.push_str("header = \"Content-Type: application/json\"\n");
    cfg.push_str("header = \"Accept: application/json, text/event-stream\"\n");
    if let Some(s) = session {
        cfg.push_str(&format!(
            "header = {}\n",
            quoted(&format!("Mcp-Session-Id: {s}")).ok_or("Invalid session id.")?
        ));
    }
    for (k, v) in headers {
        let h = quoted(&format!("{k}: {v}")).ok_or("A header contains a newline.")?;
        cfg.push_str(&format!("header = {h}\n"));
    }
    cfg.push_str(&format!(
        "data-binary = {}\n",
        quoted(&body.to_string()).ok_or("Invalid body.")?
    ));
    let mut child = Command::new(CURL)
        .args([
            // First: never read the user's ~/.curlrc (it could trace headers to a file).
            "-q",
            "--config",
            "-",
            "--silent",
            "--include",
            "--noproxy",
            "*",
            "--proto",
            "=http,https",
            "--max-redirs",
            "0",
            "--max-time",
            &PROBE_TIMEOUT.as_secs().to_string(),
            "--request",
            "POST",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_remove("http_proxy")
        .env_remove("https_proxy")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("ALL_PROXY")
        .env_remove("CURL_HOME")
        .spawn()
        .map_err(|e| format!("curl does not start: {e}."))?;
    if let Some(mut w) = child.stdin.take() {
        let _ = w.write_all(cfg.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("curl failed: {e}."))?;
    if !out.status.success() && out.stdout.is_empty() {
        return Err(match out.status.code() {
            Some(28) => format!("No answer within {} s.", PROBE_TIMEOUT.as_secs()),
            Some(6) | Some(7) => "The server cannot be reached.".into(),
            Some(c) => format!("The request failed (curl exit {c})."),
            None => "The request was interrupted.".into(),
        });
    }
    parse_answer(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "The server’s answer is not HTTP.".to_string())
}

fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn find(a: &HttpAnswer, id: u64) -> Option<&Value> {
    a.body
        .iter()
        .find(|v| v.get("id").and_then(|x| x.as_u64()) == Some(id))
}

/// `initialize`, `notifications/initialized`, `tools/list` over HTTP.
pub fn probe_http(url: &str, headers: &[(String, String)], server_id: &str) -> McpProbe {
    let t0 = Instant::now();
    let done = |ok: bool,
                name: Option<String>,
                tools: Vec<String>,
                read_only: Vec<String>,
                message: String| McpProbe {
        server_id: server_id.to_string(),
        ok,
        server_name: name,
        tools,
        read_only_tools: read_only,
        message,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    };
    let init = rpc(
        1,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "cortex", "version": env!("CARGO_PKG_VERSION") }
        }),
    );
    let a = match post(url, headers, None, &init) {
        Ok(a) => a,
        Err(m) => return done(false, None, vec![], vec![], m),
    };
    if a.status == 401 || a.status == 403 {
        return done(
            false,
            None,
            vec![],
            vec![],
            format!("The server refused the credentials (HTTP {}).", a.status),
        );
    }
    let Some(answer) = find(&a, 1).filter(|_| a.status < 300) else {
        return done(
            false,
            None,
            vec![],
            vec![],
            format!("No answer to “initialize” (HTTP {}).", a.status),
        );
    };
    if answer.get("error").is_some() {
        return done(
            false,
            None,
            vec![],
            vec![],
            "The server refused “initialize”.".into(),
        );
    }
    let name = answer
        .pointer("/result/serverInfo/name")
        .and_then(|n| n.as_str())
        .map(str::to_string);
    let session = a.session.clone();
    let _ = post(
        url,
        headers,
        session.as_deref(),
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    );
    let list = match post(
        url,
        headers,
        session.as_deref(),
        &rpc(2, "tools/list", json!({})),
    ) {
        Ok(l) => l,
        Err(m) => return done(false, name, vec![], vec![], format!("Connected, but {m}")),
    };
    let Some(list) = find(&list, 2) else {
        return done(
            false,
            name,
            vec![],
            vec![],
            "Connected, but “tools/list” did not answer.".into(),
        );
    };
    let (tools, read_only) = mcp_probe::tools_of(list);
    let n = tools.len();
    done(
        true,
        name,
        tools,
        read_only,
        format!("Connected: {n} {}.", if n == 1 { "tool" } else { "tools" }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_config_quoting() {
        assert_eq!(quoted(r#"a "b" \c"#).unwrap(), r#""a \"b\" \\c""#);
        assert!(quoted("a\nb").is_none());
    }

    #[test]
    fn answers_json_and_sse() {
        let a = parse_answer("HTTP/1.1 200 OK\r\nMcp-Session-Id: s1\r\nContent-Type: application/json\r\n\r\n{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}").unwrap();
        assert_eq!(a.status, 200);
        assert_eq!(a.session.as_deref(), Some("s1"));
        assert!(find(&a, 1).is_some());
        let b = parse_answer("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}\n\n").unwrap();
        assert!(find(&b, 2).is_some());
    }
}
