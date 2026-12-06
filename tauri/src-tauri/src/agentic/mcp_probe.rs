//! «Prova la connessione» a un server MCP stdio del progetto: **solo su richiesta esplicita**, con
//! conferma nell'interfaccia (avvia un comando scritto in un file del repo). Mai in automatico, mai
//! per i server HTTP (nessuna rete). Il server parte nella cartella del progetto, in un gruppo di
//! processi suo; si manda `initialize`, `notifications/initialized`, `tools/list`, si leggono le
//! risposte (al massimo [`PROBE_TIMEOUT`]) e si chiude il gruppo (SIGTERM, poi SIGKILL).
//! L'uscita d'errore del server non si mostra (può contenere segreti).

use super::confined::Places;
use super::scan::{self, ScanOptions};
use super::McpTransport;
use crate::error::{CortexError, CortexResult};
use crate::process_group;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProbe {
    pub server_id: String,
    pub ok: bool,
    /// `serverInfo.name` della risposta, se c'è.
    pub server_name: Option<String>,
    pub tools: Vec<String>,
    pub message: String,
    pub elapsed_ms: f64,
}

/// La definizione **non mascherata** del server, riletta dal file al momento della prova.
#[derive(Debug, Clone)]
pub struct Launch {
    pub transport: McpTransport,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Rilegge `<file>#<nome>` (formato `mcpServers`) dentro il progetto o, per i plugin installati,
/// nella cache dei plugin (`~/.claude/plugins/…`, T9).
pub fn launch_of(c: &Places, server_id: &str) -> CortexResult<Launch> {
    let (file, name) = server_id
        .rsplit_once('#')
        .ok_or_else(|| CortexError::InvalidData("Server MCP non valido.".into()))?;
    let text = c
        .read_text(file, 256 * 1024)
        .ok_or_else(|| CortexError::NotFound(format!("{file} non c'è più.")))?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| CortexError::InvalidData(format!("{file} non è JSON valido.")))?;
    let s = v
        .get("mcpServers")
        .and_then(|m| m.get(name))
        .ok_or_else(|| CortexError::NotFound(format!("«{name}» non è più in {file}.")))?;
    let url = s.get("url").or_else(|| s.get("httpUrl"));
    let kind = s.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let transport = if url.is_some() || matches!(kind, "http" | "sse" | "streamable-http") {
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
        env: s
            .get("env")
            .and_then(|e| e.as_object())
            .map(|e| {
                e.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn rpc(id: u64, method: &str, params: serde_json::Value) -> String {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        .to_string()
}

/// Avvia il server e chiede l'elenco degli strumenti. Solo un server che sta nella mappa del
/// progetto (con la cache dei plugin `plugins_dir`, se c'è): l'id si rilegge da dove l'ha trovato la
/// scansione, così ciò che si avvia è ciò che la conferma ha mostrato.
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
            "Questo server MCP non è (più) nella mappa del progetto.".into(),
        ));
    }
    let l = launch_of(&c, server_id)?;
    if l.transport != McpTransport::Stdio {
        return Err(CortexError::NotAvailable(
            "Nessuna rete: i server HTTP non si provano da Cortex.".into(),
        ));
    }
    if l.command.trim().is_empty() {
        return Err(CortexError::InvalidData(
            "Il server non ha «command».".into(),
        ));
    }
    let t0 = Instant::now();
    let done = |ok: bool, name: Option<String>, tools: Vec<String>, message: String| McpProbe {
        server_id: server_id.to_string(),
        ok,
        server_name: name,
        tools,
        message,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    };
    let mut cmd = Command::new(&l.command);
    cmd.args(&l.args)
        .current_dir(c.project.real_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    for (k, v) in &l.env {
        cmd.env(k, v);
    }
    let mut child = match cmd.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            return Ok(done(
                false,
                None,
                vec![],
                format!("Il server non parte: {e}."),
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
            return done(false, None, vec![], "Il server si è chiuso subito.".into());
        }
        let Some(init) = wait_for(1) else {
            return done(
                false,
                None,
                vec![],
                format!(
                    "Nessuna risposta a «initialize» entro {} s.",
                    PROBE_TIMEOUT.as_secs()
                ),
            );
        };
        if init.get("error").is_some() {
            return done(
                false,
                None,
                vec![],
                "Il server ha rifiutato «initialize».".into(),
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
                "Connesso, ma «tools/list» non ha risposto.".into(),
            );
        };
        let tools: Vec<String> = list
            .pointer("/result/tools")
            .and_then(|t| t.as_array())
            .map(|t| {
                t.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let n = tools.len();
        done(
            true,
            name,
            tools,
            format!(
                "Connesso: {n} {}.",
                if n == 1 { "strumento" } else { "strumenti" }
            ),
        )
    })();
    drop(stdin);
    // Chiusura: SIGTERM al gruppo, SIGKILL dopo un secondo se serve; poi si raccoglie il figlio.
    process_group::signal(pid, libc::SIGTERM);
    let limit = Instant::now() + Duration::from_secs(1);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                process_group::signal(pid, libc::SIGKILL);
                let _ = child.wait();
                break;
            }
        }
    }
    // Il resto del gruppo (nipoti) se qualcuno è sopravvissuto.
    if process_group::group_alive(pid) {
        // SAFETY: il gruppo l'abbiamo creato noi (`process_group(0)`).
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    Ok(result)
}
