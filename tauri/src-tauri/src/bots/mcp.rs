//! Il server MCP interno `cortex_*` (spec bot §6.1, §6.2, §10).
//!
//! **Come gira.** Claude Code avvia il server dal `--mcp-config` del turno: è lo stesso eseguibile
//! di Cortex con `--cortex-mcp <socket>`, che fa solo da **relay stdio**: righe JSON-RPC da stdin
//! al socket Unix del turno, risposte dal socket a stdout. La logica (e ogni controllo) sta
//! nell'app, in [`McpServer`]: il socket nasce con il turno, in una cartella `0700`, accetta solo
//! chi presenta il gettone del turno e sparisce a turno finito ([`TurnServer`]). Fuori dal turno
//! non c'è nessun server.
//!
//! **Controlli.** Ogni chiamata guarda, nell'ordine, (1) il progetto è abilitato? (2) la modalità
//! del bot lo permette? ([`decide`], tabella §6.2). Fuori dai progetti abilitati: rifiutata. Oltre
//! la modalità: diventa una **proposta** (Attenzione `botProposal` con Approva/Rifiuta; Approva
//! esegue l'azione proposta). Il bot non ha mai accesso diretto ai file degli altri progetti per
//! scrivere: gli strumenti di Claude sono `Read Glob Grep` più questi.

use super::memory;
use super::model::{BotConfig, Disturb, PermissionMode};
use super::store::BotStore;
use crate::attentions::{Attention, AttentionAction, AttentionKind, AttentionSource, SourceType};
use crate::chat::model::{iso_secs, new_id, Date};
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use crate::tasks::{Party, Task, TaskStatus, TaskStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const SERVER_NAME: &str = "cortex";
pub const RELAY_FLAG: &str = "--cortex-mcp";
pub const TOKEN_ENV: &str = "CORTEX_MCP_TOKEN";
pub const PROPOSALS_FILE: &str = "proposte.json";
const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/* ---------- Modalità × azione (spec §6.2) ---------- */

/// Che cosa vuole fare il bot, con quel che serve per decidere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    /// Elenco e stato dei progetti: titoli e stati, di tutti.
    ReadStatus,
    /// Contenuto di una chat o diff di una Sessione: solo nei progetti abilitati (*default,
    /// modificabile*: domanda aperta §14.4).
    ReadContent,
    StartSession,
    /// `main` = nella cartella principale (non nel worktree di una Sessione).
    OpenTerminal {
        main: bool,
    },
    /// `writes_main` = la chat scrive nella cartella principale (Modifica o Bash senza worktree).
    SendToChat {
        writes_main: bool,
    },
    /// `own` = una Sessione lanciata da questo bot.
    MergeSession {
        own: bool,
    },
    Propose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Diventa un'Attenzione da approvare (il motivo dice perché non l'ha fatto da solo).
    Propose(String),
    Deny(String),
}

/// Why a bot-started Session waits (T12).
pub const SESSION_WAITS: &str =
    "Sessions started by a bot wait for your approval, except in «Full access».";

/// The `status` of a tool result that became a proposal (T12): the bot reads it and stops.
pub const PENDING_APPROVAL: &str = "pendingApproval";

pub fn decide(mode: PermissionMode, action: ActionKind, enabled: bool) -> Decision {
    use ActionKind::*;
    use PermissionMode::*;
    if action == ReadStatus {
        return Decision::Allow;
    }
    if !enabled {
        return Decision::Deny(
            "Il progetto non è abilitato per questo bot: niente lavoro fuori dai progetti abilitati."
                .into(),
        );
    }
    match action {
        ReadStatus | ReadContent | Propose => Decision::Allow,
        // T12: a Session (worktree + agent) started by a bot waits for you in every mode but
        // «Full access», where you explicitly gave the bot full access.
        StartSession if mode == FullAccess => Decision::Allow,
        StartSession => Decision::Propose(SESSION_WAITS.into()),
        _ if mode == Ask => {
            Decision::Propose("In «Chiedi» il bot propone e aspetta il tuo sì.".into())
        }
        OpenTerminal { main: true } | SendToChat { writes_main: true } if mode != FullAccess => {
            Decision::Propose(format!(
                "In «{}» il bot modifica i file solo nel worktree di una Sessione.",
                mode.label()
            ))
        }
        OpenTerminal { .. } | SendToChat { .. } => Decision::Allow,
        MergeSession { .. } if mode == FullAccess => Decision::Allow,
        MergeSession { own: true } if mode == ApproveForMe => Decision::Allow,
        MergeSession { .. } => Decision::Propose(match mode {
            ApproveForMe => {
                "In «Approva per me» il bot unisce solo le Sessioni che ha lanciato lui.".into()
            }
            _ => format!("In «{}» l'unione di una Sessione ti aspetta.", mode.label()),
        }),
    }
}

/* ---------- Ciò che l'app sa fare per il bot ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostProject {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub missing: bool,
}

/// Le azioni vere (chat, terminali, Sessioni dei progetti), fornite dall'app. I test ne usano una
/// finta che registra le chiamate.
pub trait BotHost: Send + Sync {
    fn projects(&self) -> Vec<HostProject>;
    fn project_status(&self, project_id: &str) -> CortexResult<Value>;
    fn read_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Value>;
    fn session_project(&self, session_id: &str) -> Option<String>;
    fn session_diff(&self, session_id: &str) -> CortexResult<Value>;
    /// La chat scrive nella cartella principale (Modifica fuori da un worktree, o Bash ovunque)?
    fn chat_writes_main(&self, project_id: &str, chat_id: &str) -> CortexResult<bool>;
    /// Una chat nuova del progetto scriverebbe nella cartella principale (Bash dei predefiniti)?
    fn new_chat_writes_main(&self, project_id: &str) -> bool;
    fn start_session(
        &self,
        bot: &BotConfig,
        project_id: &str,
        prompt: &str,
        agent: Option<&str>,
    ) -> CortexResult<String>;
    fn open_terminal(
        &self,
        bot: &BotConfig,
        project_id: &str,
        program: &str,
        session_id: Option<&str>,
    ) -> CortexResult<String>;
    fn send_to_chat(
        &self,
        bot: &BotConfig,
        project_id: &str,
        chat_id: Option<&str>,
        text: &str,
    ) -> CortexResult<String>;
    fn merge_session(&self, session_id: &str) -> CortexResult<String>;
    /// Un compito nuovo: il runner fa partire il destinatario.
    fn task_created(&self, task: &Task);
    /// Un compito chiuso: il runner avvisa il mittente.
    fn task_replied(&self, task: &Task);
}

/* ---------- Proposte ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    #[serde(rename = "projectID")]
    pub project_id: String,
    /// Strumento e argomenti da eseguire con Approva, oppure `null` per una proposta a parole.
    pub tool: Option<String>,
    pub arguments: Value,
    pub action: String,
    pub reason: String,
    pub status: ProposalStatus,
    #[serde(with = "iso_secs")]
    pub created_at: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// T12: the task the bot was working on when it proposed (optional, new): on Approve the
    /// started Session is linked to it.
    #[serde(rename = "taskID", default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalsFile {
    pub items: Vec<Proposal>,
    pub version: i64,
}

pub fn proposals(dir: &Path) -> ProposalsFile {
    std::fs::read(dir.join(PROPOSALS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(ProposalsFile {
            items: vec![],
            version: 1,
        })
}

fn save_proposals(store: &BotStore, dir: &Path, mut f: ProposalsFile) -> CortexResult<()> {
    f.version = 1;
    // Le decise più vecchie se ne vanno: restano le ultime 100.
    if f.items.len() > 100 {
        let drop = f.items.len() - 100;
        let mut removed = 0;
        f.items.retain(|p| {
            if removed < drop && p.status != ProposalStatus::Pending {
                removed += 1;
                false
            } else {
                true
            }
        });
    }
    store.write_text(
        &dir.join(PROPOSALS_FILE),
        &String::from_utf8_lossy(&crate::json_io::to_swift_json_unescaped(&f)?),
    )
}

/* ---------- Il server ---------- */

/// Un turno di un bot: chi è, che giro è, a quale compito sta lavorando.
pub struct McpServer {
    pub bot_id: String,
    pub run_id: String,
    pub current_task: Option<String>,
    /// Il compito da cui discende il turno (il compito stesso, o quello di cui si legge l'esito):
    /// i passaggi fatti da qui ereditano la sua profondità (anti-ciclo, §7).
    pub chain_parent: Option<String>,
    pub store: Arc<BotStore>,
    pub tasks: Arc<TaskStore>,
    pub hub: Arc<Hub>,
    pub host: Arc<dyn BotHost>,
}

#[derive(Debug)]
struct ToolError(String);

type ToolResult = Result<String, ToolError>;

impl From<CortexError> for ToolError {
    fn from(e: CortexError) -> Self {
        ToolError(e.message().to_string())
    }
}

fn arg<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| args.get(*n).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn need<'a>(args: &'a Value, names: &[&str]) -> Result<&'a str, ToolError> {
    arg(args, names).ok_or_else(|| ToolError(format!("Manca l'argomento «{}».", names[0])))
}

const P: [&str; 3] = ["projectID", "projectId", "project_id"];

pub fn tool_list() -> Value {
    let s = |props: Value, req: &[&str]| json!({ "type": "object", "properties": props, "required": req });
    let str_ = |d: &str| json!({ "type": "string", "description": d });
    json!([
        { "name": "cortex_list_projects", "description": "Elenco di tutti i progetti di Cortex, con quelli abilitati per te.", "inputSchema": s(json!({}), &[]) },
        { "name": "cortex_project_status", "description": "Stato di un progetto: chat, terminali e Sessioni con titoli e stato.", "inputSchema": s(json!({ "projectID": str_("id del progetto") }), &["projectID"]) },
        { "name": "cortex_read_chat", "description": "Legge una chat di un progetto abilitato.", "inputSchema": s(json!({ "projectID": str_("id del progetto"), "chatID": str_("id della chat") }), &["projectID", "chatID"]) },
        { "name": "cortex_read_session_diff", "description": "Il diff di una Sessione di un progetto abilitato.", "inputSchema": s(json!({ "sessionID": str_("id della Sessione") }), &["sessionID"]) },
        { "name": "cortex_start_session", "description": "Lancia una Sessione (worktree + agente) in un progetto abilitato. In «Chiedi» diventa una proposta.", "inputSchema": s(json!({ "projectID": str_("id del progetto"), "prompt": str_("il compito per l'agente"), "agent": str_("agente del registro (claude, codex, qwen, gemini, grok, custom)") }), &["projectID", "prompt"]) },
        { "name": "cortex_open_terminal", "description": "Apre un terminale in un progetto abilitato (nel worktree di una Sessione, salvo «Accesso completo»).", "inputSchema": s(json!({ "projectID": str_("id del progetto"), "program": str_("shell o un agente"), "workspace": str_("id della Sessione, o vuoto per la cartella principale") }), &["projectID", "program"]) },
        { "name": "cortex_send_to_chat", "description": "Scrive in una chat di un progetto abilitato (senza chatID ne apre una nuova).", "inputSchema": s(json!({ "projectID": str_("id del progetto"), "chatID": str_("id della chat (facoltativo)"), "text": str_("il messaggio") }), &["projectID", "text"]) },
        { "name": "cortex_merge_session", "description": "Unisce una Sessione pronta (solo «Approva per me» per le tue Sessioni, o «Accesso completo»).", "inputSchema": s(json!({ "sessionID": str_("id della Sessione") }), &["sessionID"]) },
        { "name": "cortex_propose", "description": "Propone all'utente un'azione su un progetto abilitato: crea un'Attenzione con Approva/Rifiuta.", "inputSchema": s(json!({ "projectID": str_("id del progetto"), "action": str_("che cosa proponi"), "motivo": str_("perché") }), &["projectID", "action", "motivo"]) },
        { "name": "cortex_handoff", "description": "Passa un compito a un altro bot (per nome o id).", "inputSchema": s(json!({ "toBot": str_("nome o id del bot"), "testo": str_("il compito"), "title": str_("titolo breve"), "projectID": str_("progetto (facoltativo)") }), &["toBot", "testo"]) },
        { "name": "cortex_task_reply", "description": "Chiude un compito ricevuto con l'esito.", "inputSchema": s(json!({ "taskID": str_("id del compito"), "esito": str_("l'esito") }), &["taskID", "esito"]) },
        { "name": "cortex_remember", "description": "Aggiunge una cosa alla tua MEMORY.md (o la propone, se l'utente approva).", "inputSchema": s(json!({ "testo": str_("che cosa ricordare") }), &["testo"]) }
    ])
}

impl McpServer {
    fn bot(&self) -> CortexResult<BotConfig> {
        self.store.get(&self.bot_id)
    }

    fn dir(&self) -> CortexResult<PathBuf> {
        self.store.dir(&self.bot_id)
    }

    fn project_known(&self, id: &str) -> Result<HostProject, ToolError> {
        self.host
            .projects()
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| ToolError(format!("Progetto sconosciuto: {id}.")))
    }

    /// Una riga JSON-RPC: la risposta (se è una richiesta) come riga.
    pub fn handle_line(&self, line: &str) -> Option<String> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => {
                return Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "JSON non valido" } }).to_string())
            }
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let id = id?; // notifiche (senza id): nessuna risposta
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => {
                let asked = params
                    .get("protocolVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let version = if PROTOCOLS.contains(&asked) {
                    asked
                } else {
                    PROTOCOLS[0]
                };
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "Strumenti di Cortex: leggi lo stato dei progetti e agisci solo su quelli abilitati, nei limiti della tua modalità."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_list() })),
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(name, &args) {
                    Ok(text) => {
                        let mut r = json!({ "content": [{ "type": "text", "text": text }], "isError": false });
                        // T12: a proposal is also a structured result, so the bot can tell the
                        // user and stop instead of retrying.
                        if let Ok(v) = serde_json::from_str::<Value>(&text) {
                            if v.get("status").and_then(|s| s.as_str()) == Some(PENDING_APPROVAL) {
                                r["structuredContent"] = v;
                            }
                        }
                        r
                    }
                    Err(ToolError(text)) => {
                        json!({ "content": [{ "type": "text", "text": text }], "isError": true })
                    }
                })
            }
            _ => Err((-32601, format!("Metodo sconosciuto: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }).to_string(),
            Err((code, m)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } })
                    .to_string()
            }
        })
    }

    /// Uno strumento `cortex_*`, con i controlli di progetto e modalità.
    fn call(&self, name: &str, args: &Value) -> ToolResult {
        let bot = self.bot()?;
        if bot.paused || bot.archived {
            return Err(ToolError(
                "Il bot è in pausa o archiviato: nessuna azione.".into(),
            ));
        }
        match name {
            "cortex_list_projects" => {
                let list: Vec<Value> = self
                    .host
                    .projects()
                    .into_iter()
                    .map(|p| json!({ "id": p.id, "name": p.name, "enabled": bot.is_enabled_on(&p.id), "missing": p.missing }))
                    .collect();
                Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
            }
            "cortex_project_status" => {
                let pid = need(args, &P)?;
                let p = self.project_known(pid)?;
                let mut v = self.host.project_status(&p.id)?;
                if let Some(o) = v.as_object_mut() {
                    o.insert("enabled".into(), json!(bot.is_enabled_on(&p.id)));
                }
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_read_chat" => {
                let pid = need(args, &P)?;
                let cid = need(args, &["chatID", "chatId", "chat_id"])?;
                let p = self.project_known(pid)?;
                self.gate(&bot, ActionKind::ReadContent, &p.id, name, args, "")?;
                let v = self.host.read_chat(&p.id, cid)?;
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_read_session_diff" => {
                let sid = need(args, &["sessionID", "sessionId", "session_id"])?;
                let pid = self
                    .host
                    .session_project(sid)
                    .ok_or_else(|| ToolError("Sessione non trovata.".into()))?;
                self.gate(&bot, ActionKind::ReadContent, &pid, name, args, "")?;
                let v = self.host.session_diff(sid)?;
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "cortex_start_session" => {
                let pid = need(args, &P)?;
                let prompt = need(args, &["prompt"])?;
                let p = self.project_known(pid)?;
                let what = format!("start a Session in {}: {}", p.name, one_line(prompt));
                if let Some(r) =
                    self.gate(&bot, ActionKind::StartSession, &p.id, name, args, &what)?
                {
                    return Ok(r);
                }
                self.do_start_session(&bot, &p.id, args)
            }
            "cortex_open_terminal" => {
                let pid = need(args, &P)?;
                let program = need(args, &["program"])?;
                let ws = arg(args, &["workspace", "sessionID", "sessionId"]);
                let p = self.project_known(pid)?;
                if let Some(s) = ws {
                    if self
                        .host
                        .session_project(s)
                        .is_none_or(|sp| !sp.eq_ignore_ascii_case(&p.id))
                    {
                        return Err(ToolError(
                            "Rifiutato: la Sessione non è di questo progetto.".into(),
                        ));
                    }
                }
                let what = format!(
                    "Terminale «{program}»{}",
                    if ws.is_some() {
                        " nel worktree"
                    } else {
                        " nella cartella principale"
                    }
                );
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::OpenTerminal { main: ws.is_none() },
                    &p.id,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let id = self.host.open_terminal(&bot, &p.id, program, ws)?;
                Ok(format!("Terminale aperto: {id}"))
            }
            "cortex_send_to_chat" => {
                let pid = need(args, &P)?;
                let text = need(args, &["text", "testo"])?;
                let cid = arg(args, &["chatID", "chatId", "chat_id"]);
                let p = self.project_known(pid)?;
                let writes_main = match cid {
                    Some(c) => self.host.chat_writes_main(&p.id, c)?,
                    // Una chat nuova nasce nella cartella principale con i predefiniti del progetto:
                    // se lì Bash è acceso, scrive come una chat in Modifica.
                    None => self.host.new_chat_writes_main(&p.id),
                };
                let what = format!("Messaggio in chat: {}", one_line(text));
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::SendToChat { writes_main },
                    &p.id,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let id = self.host.send_to_chat(&bot, &p.id, cid, text)?;
                Ok(format!("Messaggio inviato nella chat {id}"))
            }
            "cortex_merge_session" => {
                let sid = need(args, &["sessionID", "sessionId", "session_id"])?;
                let pid = self
                    .host
                    .session_project(sid)
                    .ok_or_else(|| ToolError("Sessione non trovata.".into()))?;
                let own = self
                    .store
                    .state(&bot.id)
                    .launched_sessions
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(sid));
                let what = format!("Unire la Sessione {sid}");
                if let Some(r) = self.gate(
                    &bot,
                    ActionKind::MergeSession { own },
                    &pid,
                    name,
                    args,
                    &what,
                )? {
                    return Ok(r);
                }
                let commit = self.host.merge_session(sid)?;
                self.merged_notice(&bot, &pid, sid, &commit);
                Ok(format!("Sessione unita: {commit}"))
            }
            "cortex_propose" => {
                let pid = need(args, &P)?;
                let action = need(args, &["action", "azione"])?;
                let reason = need(args, &["motivo", "reason"])?;
                let p = self.project_known(pid)?;
                match decide(
                    bot.permission_mode,
                    ActionKind::Propose,
                    bot.is_enabled_on(&p.id),
                ) {
                    Decision::Deny(why) => Err(ToolError(format!("Rifiutato: {why}"))),
                    _ => {
                        let (id, _) = self.propose(&bot, &p.id, None, json!({}), action, reason)?;
                        Ok(format!(
                            "Proposta creata ({id}): l'utente la vedrà in Attenzioni."
                        ))
                    }
                }
            }
            "cortex_handoff" => {
                let to = need(args, &["toBot", "to", "bot"])?;
                let text = need(args, &["testo", "text"])?;
                let target = self
                    .store
                    .find(to)
                    .ok_or_else(|| ToolError(format!("Nessun bot si chiama «{to}».")))?;
                if target.archived {
                    return Err(ToolError(format!("Il bot «{}» è archiviato.", target.name)));
                }
                let allowed = bot.allowed_handoff_to.iter().any(|a| {
                    a == "*"
                        || a.eq_ignore_ascii_case(&target.id)
                        || a.eq_ignore_ascii_case(&target.name)
                });
                if !allowed {
                    return Err(ToolError(format!(
                        "Rifiutato: non puoi passare compiti a «{}».",
                        target.name
                    )));
                }
                // Niente deleghe verso chi può di più: un bot in «Chiedi» non fa agire al posto suo
                // uno in «Accesso completo».
                if target.permission_mode > bot.permission_mode {
                    return Err(ToolError(format!(
                        "Rifiutato: «{}» lavora in «{}», con permessi più ampi dei tuoi («{}»). \
                         Proponilo all'utente con cortex_propose.",
                        target.name,
                        target.permission_mode.label(),
                        bot.permission_mode.label()
                    )));
                }
                // Né verso un bot che lavora su progetti che chi passa il compito non ha.
                let foreign = target
                    .enabled_projects
                    .iter()
                    .any(|p| !bot.is_enabled_on(p));
                if foreign {
                    return Err(ToolError(format!(
                        "Rifiutato: «{}» è abilitato su progetti che non sono tuoi.",
                        target.name
                    )));
                }
                let project = arg(args, &P);
                if let Some(p) = project {
                    let p = self.project_known(p)?;
                    if !bot.is_enabled_on(&p.id) {
                        return Err(ToolError(format!(
                            "Rifiutato: {}",
                            "Il progetto non è abilitato per questo bot: niente lavoro fuori dai progetti abilitati."
                        )));
                    }
                }
                let task = self.tasks.create(
                    Party::bot(&bot.id),
                    &target.id,
                    arg(args, &["title", "titolo"]).unwrap_or(""),
                    text,
                    project,
                    self.chain_parent
                        .as_deref()
                        .or(self.current_task.as_deref()),
                )?;
                self.host.task_created(&task);
                Ok(format!("Compito {} passato a «{}».", task.id, target.name))
            }
            "cortex_task_reply" => {
                let tid = need(args, &["taskID", "taskId", "task_id"])?;
                let result = need(args, &["esito", "result"])?;
                let task = self.tasks.get(tid)?;
                if !task.to.is_bot(&bot.id) {
                    return Err(ToolError("Rifiutato: il compito non è tuo.".into()));
                }
                if task.status == TaskStatus::Queued {
                    self.tasks.transition(tid, TaskStatus::Running, None)?;
                }
                let done = self
                    .tasks
                    .transition(tid, TaskStatus::Done, Some(result.into()))?;
                self.host.task_replied(&done);
                Ok(format!("Compito {} chiuso.", done.id))
            }
            "cortex_remember" => {
                let text = need(args, &["testo", "text"])?;
                Ok(
                    match memory::remember(&self.store, &self.hub, &bot, text)? {
                        memory::RememberOutcome::Pending { .. } => {
                            "In attesa: l'utente approva le cose da ricordare.".into()
                        }
                        memory::RememberOutcome::Written { .. } => "Scritto in MEMORY.md.".into(),
                        memory::RememberOutcome::Duplicate => "Lo ricordavi già.".into(),
                    },
                )
            }
            _ => Err(ToolError(format!("Strumento sconosciuto: {name}"))),
        }
    }

    /// Progetto e modalità: `Ok(None)` = procedi, `Ok(Some(testo))` = è diventata una proposta,
    /// `Err` = rifiutata.
    fn gate(
        &self,
        bot: &BotConfig,
        kind: ActionKind,
        project_id: &str,
        tool: &str,
        args: &Value,
        what: &str,
    ) -> Result<Option<String>, ToolError> {
        match decide(bot.permission_mode, kind, bot.is_enabled_on(project_id)) {
            Decision::Allow => Ok(None),
            Decision::Deny(why) => Err(ToolError(format!("Rifiutato: {why}"))),
            Decision::Propose(why) => {
                let (id, created) =
                    self.propose(bot, project_id, Some(tool), args.clone(), what, &why)?;
                Ok(Some(pending_text(&id, created, &why)))
            }
        }
    }

    fn do_start_session(&self, bot: &BotConfig, project_id: &str, args: &Value) -> ToolResult {
        self.start_session_for(bot, project_id, args, self.current_task.as_deref())
    }

    /// Starts the Session (started by the bot) and links it to `task`, if any.
    fn start_session_for(
        &self,
        bot: &BotConfig,
        project_id: &str,
        args: &Value,
        task: Option<&str>,
    ) -> ToolResult {
        let prompt = need(args, &["prompt"])?;
        let sid = self
            .host
            .start_session(bot, project_id, prompt, arg(args, &["agent"]))?;
        self.store
            .update_state(&bot.id, |s| s.launched_sessions.push(sid.clone()))?;
        if let Some(t) = task {
            let _ = self.tasks.add_link(t, "session", &sid);
        }
        Ok(format!("Session started: {sid}"))
    }

    /// Un'unione fatta dal bot: Attenzione informativa con il diff da rivedere (§6.2).
    fn merged_notice(&self, bot: &BotConfig, project_id: &str, session_id: &str, commit: &str) {
        self.hub.attentions.raise(
            Attention::new(
                AttentionKind::Info,
                AttentionSource::new(SourceType::Session, &format!("{session_id}:unita")),
                &format!("«{}» ha unito una Sessione", bot.name),
                &format!("Commit di merge {commit}: rivedi il diff; finché non fai push si può annullare."),
            )
            .project(project_id)
            .bot(&bot.id),
        );
    }

    /// Una proposta: su disco (per eseguirla con Approva) e come Attenzione. `(id, created)`:
    /// the same proposal still pending is returned, not duplicated.
    fn propose(
        &self,
        bot: &BotConfig,
        project_id: &str,
        tool: Option<&str>,
        arguments: Value,
        action: &str,
        reason: &str,
    ) -> CortexResult<(String, bool)> {
        let dir = self.dir()?;
        let _one = self.store.files_lock();
        let mut f = proposals(&dir);
        let key = dedupe_key(tool, &arguments, action);
        if let Some(p) = f.items.iter().find(|p| {
            p.status == ProposalStatus::Pending
                && p.project_id.eq_ignore_ascii_case(project_id)
                && p.tool.as_deref() == tool
                && dedupe_key(p.tool.as_deref(), &p.arguments, &p.action) == key
        }) {
            return Ok((p.id.clone(), false));
        }
        let p = Proposal {
            id: new_id(),
            project_id: project_id.to_uppercase(),
            tool: tool.map(String::from),
            arguments,
            action: action.chars().take(400).collect(),
            reason: reason.chars().take(400).collect(),
            status: ProposalStatus::Pending,
            created_at: super::store::secs_now(),
            outcome: None,
            task_id: self.current_task.clone(),
        };
        let id = p.id.clone();
        f.items.push(p.clone());
        save_proposals(&self.store, &dir, f)?;
        raise_proposal(&self.hub, bot, &p);
        Ok((id, true))
    }
}

/// What makes two pending proposals the same (T12): for a Session the project (compared by the
/// caller), the full prompt and the agent; for the other tools the action text.
fn dedupe_key(tool: Option<&str>, args: &Value, action: &str) -> String {
    match tool {
        Some("cortex_start_session") => format!(
            "{}\u{1f}{}",
            arg(args, &["prompt"]).unwrap_or(""),
            arg(args, &["agent"]).unwrap_or("claude").to_lowercase()
        ),
        _ => action.to_string(),
    }
}

/// The tool result of a proposal (T12): JSON, also sent as `structuredContent`.
fn pending_text(id: &str, created: bool, why: &str) -> String {
    let message = if created {
        format!(
            "Not done yet: {why} Proposal {id} created: the user sees it in Cortex › Attention \
             with Approve and Reject. Tell the user and stop; do not call the tool again."
        )
    } else {
        format!(
            "Already waiting for approval as proposal {id}: nothing new was created. Tell the \
             user and stop; do not call the tool again."
        )
    };
    serde_json::to_string_pretty(&json!({
        "status": PENDING_APPROVAL,
        "proposalId": id,
        "created": created,
        "message": message,
    }))
    .unwrap_or_default()
}

fn one_line(s: &str) -> String {
    let l = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if l.chars().count() > 80 {
        format!("{}…", l.chars().take(80).collect::<String>())
    } else {
        l
    }
}

/// Il motivo e, per una proposta con strumento, **tutti** gli argomenti che Approva eseguirà: il
/// titolo ne mostra solo l'inizio.
fn proposal_detail(p: &Proposal) -> String {
    if p.tool.as_deref() == Some("cortex_start_session") {
        return format!(
            "Agent: {}. {}\n\nPrompt:\n{}",
            arg(&p.arguments, &["agent"]).unwrap_or("claude"),
            p.reason,
            arg(&p.arguments, &["prompt"]).unwrap_or("")
        );
    }
    match &p.tool {
        Some(tool) => format!(
            "{}\n\nCon Approva: {tool}\n{}",
            p.reason,
            serde_json::to_string_pretty(&p.arguments).unwrap_or_default()
        ),
        None => p.reason.clone(),
    }
}

/// T12: «Reviewer wants to start a Session in alfa: fix the tests».
fn proposal_title(bot: &BotConfig, p: &Proposal) -> String {
    match p.tool.as_deref() {
        Some("cortex_start_session") => format!("{} wants to {}", bot.name, p.action),
        _ => format!("«{}» propone: {}", bot.name, p.action),
    }
}

pub fn raise_proposal(hub: &Hub, bot: &BotConfig, p: &Proposal) {
    hub.attentions.raise(
        Attention::new(
            AttentionKind::BotProposal,
            AttentionSource::new(SourceType::Bot, &p.id),
            &proposal_title(bot, p),
            &proposal_detail(p),
        )
        .project(&p.project_id)
        .bot(&bot.id)
        .quiet(bot.disturb != Disturb::All)
        .actions(&[
            AttentionAction::Approve,
            AttentionAction::Reject,
            AttentionAction::Open,
        ]),
    );
}

/// Approva o rifiuta una proposta (dall'Attenzione). Approva esegue l'azione proposta con i
/// permessi del bot, **senza** il limite della modalità (l'hai approvata tu), ma sempre solo su un
/// progetto ancora abilitato.
pub fn decide_proposal(
    server: &McpServer,
    proposal_id: &str,
    approve: bool,
) -> CortexResult<Proposal> {
    let bot = server.bot()?;
    let dir = server.dir()?;
    // Prima si segna la decisione su disco (sotto lock), poi si esegue fuori dal lock: la stessa
    // proposta non parte due volte e un turno che scrive proposte nel frattempo non si perde.
    let p = {
        let _one = server.store.files_lock();
        let mut f = proposals(&dir);
        let p = f
            .items
            .iter_mut()
            .find(|p| p.id.eq_ignore_ascii_case(proposal_id))
            .ok_or_else(|| CortexError::NotFound("Proposta non trovata.".into()))?;
        if p.status != ProposalStatus::Pending {
            return Ok(p.clone());
        }
        if !approve {
            p.status = ProposalStatus::Rejected;
            // T12: what the bot reads among its decided proposals in its next turn.
            p.outcome = Some(match p.tool.as_deref() {
                Some("cortex_start_session") => {
                    "Rejected by the user: no Session was started.".into()
                }
                _ => "Rejected by the user.".into(),
            });
        } else if !bot.is_enabled_on(&p.project_id) {
            p.status = ProposalStatus::Failed;
            p.outcome = Some("Il progetto non è più abilitato per il bot.".into());
        } else {
            p.status = ProposalStatus::Approved;
            p.outcome = Some("In esecuzione…".into());
        }
        let out = p.clone();
        save_proposals(&server.store, &dir, f)?;
        if !approve || out.status == ProposalStatus::Failed {
            return Ok(out);
        }
        out
    };
    let mut p = p;
    {
        let args = p.arguments.clone();
        let outcome: Result<String, ToolError> = match p.tool.as_deref() {
            None => Ok("Approvata.".into()),
            // Linked to the task the bot was working on when it proposed.
            Some("cortex_start_session") => {
                server.start_session_for(&bot, &p.project_id, &args, p.task_id.as_deref())
            }
            Some("cortex_open_terminal") => server
                .host
                .open_terminal(
                    &bot,
                    &p.project_id,
                    arg(&args, &["program"]).unwrap_or("shell"),
                    arg(&args, &["workspace", "sessionID", "sessionId"]),
                )
                .map(|id| format!("Terminale aperto: {id}"))
                .map_err(Into::into),
            Some("cortex_send_to_chat") => server
                .host
                .send_to_chat(
                    &bot,
                    &p.project_id,
                    arg(&args, &["chatID", "chatId", "chat_id"]),
                    arg(&args, &["text", "testo"]).unwrap_or(""),
                )
                .map(|id| format!("Messaggio inviato nella chat {id}"))
                .map_err(Into::into),
            Some("cortex_merge_session") => {
                let sid = arg(&args, &["sessionID", "sessionId", "session_id"])
                    .unwrap_or("")
                    .to_string();
                server
                    .host
                    .merge_session(&sid)
                    .map(|c| format!("Sessione unita: {c}"))
                    .map_err(Into::into)
            }
            Some(other) => Err(ToolError(format!("Azione non eseguibile: {other}"))),
        };
        match outcome {
            Ok(o) => {
                p.status = ProposalStatus::Approved;
                p.outcome = Some(o);
            }
            Err(ToolError(e)) => {
                p.status = ProposalStatus::Failed;
                p.outcome = Some(e);
            }
        }
    }
    let _one = server.store.files_lock();
    let mut f = proposals(&dir);
    if let Some(x) = f.items.iter_mut().find(|x| x.id == p.id) {
        *x = p.clone();
    }
    save_proposals(&server.store, &dir, f)?;
    Ok(p)
}

/* ---------- Socket del turno e relay ---------- */

/// Il socket di un turno: esiste solo finché esiste questo valore.
pub struct TurnServer {
    pub socket: PathBuf,
    pub config: PathBuf,
    pub token: String,
    stop: Arc<AtomicBool>,
    pub calls: Arc<Mutex<Vec<String>>>,
}

/// Dove mettere socket e configurazione: `<data>/.run/` se il percorso è corto (i socket Unix
/// hanno un limite di ~104 byte), altrimenti la cartella temporanea dell'utente. Cartella `0700`.
pub fn run_dir(data_dir: &Path) -> PathBuf {
    let candidate = data_dir.join(".run");
    if candidate.as_os_str().len() < 60 {
        candidate
    } else {
        std::env::temp_dir().join("cortex-mcp")
    }
}

/// La cartella del turno è nostra e solo nostra: niente link simbolici, `chmod 0700` riuscito
/// (riesce solo al proprietario) e modo riletto. Altrimenti il turno non parte.
fn private_dir(dir: &Path) -> CortexResult<()> {
    let refuse = |why: &str| {
        Err(CortexError::InvalidData(format!(
            "Cartella del turno {} non sicura: {why}.",
            dir.display()
        )))
    };
    let meta =
        std::fs::symlink_metadata(dir).map_err(|e| CortexError::io("cartella del turno", &e))?;
    if !meta.is_dir() {
        return refuse("non è una cartella");
    }
    if std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).is_err() {
        return refuse("non è dell'utente");
    }
    let mode = std::fs::symlink_metadata(dir)
        .map_err(|e| CortexError::io("cartella del turno", &e))?
        .permissions()
        .mode();
    if mode & 0o077 != 0 {
        return refuse("aperta ad altri");
    }
    Ok(())
}

impl TurnServer {
    pub fn start(run_dir: &Path, relay: &Path, server: Arc<McpServer>) -> CortexResult<TurnServer> {
        std::fs::create_dir_all(run_dir).map_err(|e| CortexError::io("cartella del turno", &e))?;
        private_dir(run_dir)?;
        let short = new_id().replace('-', "")[..12].to_lowercase();
        let socket = run_dir.join(format!("{short}.sock"));
        let config = run_dir.join(format!("{short}.json"));
        let token = new_id();
        let listener =
            UnixListener::bind(&socket).map_err(|e| CortexError::io("socket del turno", &e))?;
        let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
        // Configurazione MCP del turno, compatta e in un ordine fisso.
        let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
        let text = format!(
            "{{\"mcpServers\":{{\"{SERVER_NAME}\":{{\"type\":\"stdio\",\"command\":{},\"args\":[{},{}],\"env\":{{\"{TOKEN_ENV}\":{}}}}}}}}}",
            q(&relay.to_string_lossy()),
            q(RELAY_FLAG),
            q(&socket.to_string_lossy()),
            q(&token)
        );
        let write_config = || -> std::io::Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode_0600()
                .open(&config)?;
            f.write_all(text.as_bytes())
        };
        if let Err(e) = write_config() {
            let _ = std::fs::remove_file(&socket);
            return Err(CortexError::io("configurazione MCP del turno", &e));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(Mutex::new(vec![]));
        let (stop2, token2, calls2) = (Arc::clone(&stop), token.clone(), Arc::clone(&calls));
        std::thread::Builder::new()
            .name("mcp-turno".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if stop2.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    let (server, token, calls) =
                        (Arc::clone(&server), token2.clone(), Arc::clone(&calls2));
                    std::thread::spawn(move || serve(conn, &server, &token, &calls));
                }
            })
            .map_err(|e| CortexError::io("thread del server MCP", &e))?;
        Ok(TurnServer {
            socket,
            config,
            token,
            stop,
            calls,
        })
    }
}

trait Mode0600 {
    fn mode_0600(&mut self) -> &mut Self;
}

impl Mode0600 for std::fs::OpenOptions {
    fn mode_0600(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
    }
}

impl Drop for TurnServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Sveglia l'`accept` bloccato, poi via socket e configurazione.
        let _ = UnixStream::connect(&self.socket);
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.config);
    }
}

/// Una connessione: prima riga = gettone del turno, poi JSON-RPC riga per riga.
fn serve(conn: UnixStream, server: &McpServer, token: &str, calls: &Mutex<Vec<String>>) {
    let Ok(mut out) = conn.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(conn);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let ok = serde_json::from_str::<Value>(first.trim())
        .ok()
        .and_then(|v| {
            v.get("cortexToken")
                .and_then(|t| t.as_str())
                .map(|t| t == token)
        })
        .unwrap_or(false);
    if !ok {
        return;
    }
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if v.get("method").and_then(|m| m.as_str()) == Some("tools/call") {
                let name = v
                    .pointer("/params/name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Ok(mut c) = calls.lock() {
                    c.push(name);
                }
            }
        }
        if let Some(resp) = server.handle_line(&line) {
            if out
                .write_all(resp.as_bytes())
                .and_then(|_| out.write_all(b"\n"))
                .and_then(|_| out.flush())
                .is_err()
            {
                break;
            }
        }
    }
}

/// `cortex-tauri --cortex-mcp <socket>`: il relay stdio che Claude Code avvia. Restituisce il
/// codice d'uscita. Niente finestra, niente cartella dati: solo byte avanti e indietro.
pub fn relay_main(args: &[String]) -> i32 {
    let Some(sock) = args
        .iter()
        .position(|a| a == RELAY_FLAG)
        .and_then(|i| args.get(i + 1))
    else {
        eprintln!("uso: {RELAY_FLAG} <socket>");
        return 2;
    };
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    let Ok(mut stream) = UnixStream::connect(sock) else {
        eprintln!("server MCP di Cortex non raggiungibile (il turno è finito?)");
        return 1;
    };
    if stream
        .write_all(format!("{}\n", json!({ "cortexToken": token })).as_bytes())
        .is_err()
    {
        return 1;
    }
    let Ok(mut up) = stream.try_clone() else {
        return 1;
    };
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = [0u8; 16 * 1024];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if up.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = up.shutdown(std::net::Shutdown::Write);
    });
    let mut stdout = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stdout
                    .write_all(&buf[..n])
                    .and_then(|_| stdout.flush())
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    0
}
