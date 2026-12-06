//! Comandi della mappa agentica (T6). La scansione e le letture girano fuori dal thread della UI;
//! «Usato da» e «Giri recenti» si costruiscono dai dati veri dell'app: chat (T1), Sessioni (T2),
//! registro «in esecuzione» (T3), bot e loro registro (T5). Le scritture (agente, plugin) passano
//! dal cancello della cartella dati: in sola lettura non si tocca nessun file, nemmeno del progetto.

use crate::agentic::confined::{join, Confined, Places};
use crate::agentic::mcp_probe::{self, McpProbe};
use crate::agentic::plugins::{self, MarketplacesView, PluginAction, PluginActionResult};
use crate::agentic::scan::{self, ScanOptions};
use crate::agentic::usage::{self, Source};
use crate::agentic::{detail, AgentDetail, AgenticMap, RecentRun, RunStatus, UsedBy, UsedByKind};
use crate::chat::model::iso_ms;
use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::files::doc::WriteOutcome;
use crate::running::RunningKind;
use crate::sessions::model::SessionStatus;
use crate::{blocking, bots, AppState};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

/// Chat lette al massimo per «Usato da», e byte per chat.
const MAX_CHATS: usize = 200;
const MAX_CHAT_BYTES: usize = 2 * 1024 * 1024;
const MAX_RUNS: usize = 30;

fn is_bot(place_id: &str) -> bool {
    bots::place_bot_id(place_id).is_some()
}

/// Le opzioni dell'app: anche la cache dei plugin di Claude Code (T9).
fn options(place_id: &str) -> ScanOptions {
    ScanOptions::for_app(is_bot(place_id))
}

fn root_of(p: &ProjectRef) -> PathBuf {
    PathBuf::from(&p.root_path)
}

/// La mappa di un luogo (progetto o cartella di un bot).
pub fn scan_place(state: &AppState, place_id: &str) -> CortexResult<(ProjectRef, ScanOptions)> {
    let p = state.place(place_id)?;
    Ok((p, options(place_id)))
}

#[tauri::command]
pub async fn scan_agentic(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<AgenticMap> {
    let (p, opts) = scan_place(&state, &project_id)?;
    // L'osservatore di T4 tiene d'occhio la cartella (evento `agentic-changed`).
    state.files.ensure_watch(&p);
    blocking(move || scan::scan(&root_of(&p), &p.id, &opts)).await
}

/* ---------- Usato da e Giri recenti ---------- */

fn read_capped(path: &std::path::Path, limit: usize) -> Option<String> {
    use std::io::Read;
    let f = std::fs::File::open(path).ok()?;
    let mut buf = vec![];
    f.take(limit as u64).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Testi di un bot che possono citare un agente: ruolo, SOUL.md, istruzioni/.
fn bot_texts(dir: &std::path::Path, role: &str) -> Vec<(Option<String>, String)> {
    let mut texts = vec![(Some("bot.json".to_string()), role.to_string())];
    let Ok(c) = Confined::new(dir) else {
        return texts;
    };
    if let Some(t) = c.read_text("SOUL.md", 256 * 1024) {
        texts.push((Some("SOUL.md".into()), t));
    }
    let mut stack = vec![("istruzioni".to_string(), 0)];
    let mut n = 0;
    while let Some((d, depth)) = stack.pop() {
        for e in c.read_dir(&d) {
            let rel = join(&d, &e.name);
            if e.is_dir && depth < 3 {
                stack.push((rel, depth + 1));
            } else if e.is_file && e.name.ends_with(".md") && n < 50 {
                n += 1;
                if let Some(t) = c.read_text(&rel, 256 * 1024) {
                    texts.push((Some(rel), t));
                }
            }
        }
    }
    texts
}

fn sources(state: &AppState, place_id: &str, map: &AgenticMap) -> Vec<Source> {
    let mut out = vec![];
    // Chat del luogo (progetto o bot): titolo, anteprima e file della conversazione.
    if let Ok((chats, p)) = state.chat_target(place_id) {
        for s in chats.list(&p.id).chats.into_iter().take(MAX_CHATS) {
            let file = chats.archive().chat_path(&p.id, &s.id);
            let mut texts = vec![(None, s.title.clone())];
            if let Some(t) = read_capped(&file, MAX_CHAT_BYTES) {
                texts.push((None, t));
            }
            out.push(Source {
                kind: UsedByKind::Chat,
                id: s.id.clone(),
                title: s.title.clone(),
                texts,
            });
        }
    }
    let store = &state.bots.store;
    let own_bot = bots::place_bot_id(place_id);
    for (_, cfg) in store.list() {
        let mine = own_bot
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case(&cfg.id));
        if !(mine || (own_bot.is_none() && cfg.is_enabled_on(place_id))) {
            continue;
        }
        let Some(dir) = store.dir_of(&cfg.id) else {
            continue;
        };
        out.push(Source {
            kind: UsedByKind::Bot,
            id: cfg.id.clone(),
            title: cfg.name.clone(),
            texts: bot_texts(&dir, &cfg.role),
        });
    }
    if own_bot.is_none() {
        for v in state.sessions.list(place_id) {
            let s = v.session;
            let mut texts = vec![(Some("title".to_string()), s.title.clone())];
            if let Some(a) = &s.agent {
                texts.push((Some("task".into()), a.prompt.clone()));
                texts.extend(
                    a.turns
                        .iter()
                        .map(|t| (Some("follow-up".to_string()), t.prompt.clone())),
                );
            }
            out.push(Source {
                kind: UsedByKind::Session,
                id: s.id.clone(),
                title: s.title.clone(),
                texts,
            });
        }
    }
    // Anche gli agenti dei plugin installati (cache dei plugin, T9): stessi posti della scansione.
    if let Ok(c) = Places::open(
        std::path::Path::new(&map.root),
        scan::app_plugins_dir().as_deref(),
    ) {
        for p in &map.pipelines {
            if let Some(t) = c.read_text(&p.path, 512 * 1024) {
                out.push(Source {
                    kind: UsedByKind::Pipeline,
                    id: p.id.clone(),
                    title: p.name.clone(),
                    texts: vec![(Some(p.path.clone()), t)],
                });
            }
        }
        for a in &map.agents {
            if let Some(t) = c.read_text(&a.path, detail::MAX_AGENT_FILE) {
                out.push(Source {
                    kind: UsedByKind::Agent,
                    id: a.path.clone(),
                    title: a.name.clone(),
                    texts: vec![(None, t)],
                });
            }
        }
    }
    out
}

fn session_status(s: SessionStatus) -> RunStatus {
    match s {
        SessionStatus::Running => RunStatus::Running,
        SessionStatus::Waiting | SessionStatus::Completed => RunStatus::Done,
        SessionStatus::Failed => RunStatus::Failed,
        SessionStatus::Interrupted => RunStatus::Stopped,
    }
}

fn local_to_iso(s: &str) -> Option<String> {
    let naive = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    let local = naive.and_local_timezone(chrono::Local).earliest()?;
    Some(iso_ms::format(&local.with_timezone(&chrono::Utc)))
}

/// A bot log entry: `- Start:`, `- End:`, `- Outcome:` (`- Inizio:`, `- Fine:`, `- Esito:` in the
/// logs written before T13a, still read).
fn bot_log_run(bot_id: &str, bot_name: &str, rel: &str, text: &str) -> RecentRun {
    let field = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            text.lines()
                .find_map(|l| l.strip_prefix(&format!("- {k}: ")))
                .map(str::trim)
                .map(str::to_string)
        })
    };
    let esito = field(&["Outcome", "Esito"]).unwrap_or_default();
    let status = if esito.starts_with("completed") || esito.starts_with("completato") {
        RunStatus::Done
    } else if esito.contains("stopped") || esito.contains("fermat") {
        RunStatus::Stopped
    } else {
        RunStatus::Failed
    };
    let title = text
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("# "))
        .unwrap_or(bot_name)
        .to_string();
    RecentRun {
        id: format!("bot:{bot_id}:{rel}"),
        kind: UsedByKind::Bot,
        source_id: bot_id.to_string(),
        title,
        status,
        started_by: None,
        started_at: field(&["Start", "Inizio"]).and_then(|s| local_to_iso(&s)),
        ended_at: field(&["End", "Fine"]).and_then(|s| local_to_iso(&s)),
    }
}

fn runs(state: &AppState, used: &[UsedBy]) -> Vec<RecentRun> {
    let cites = |k: UsedByKind, id: &str| {
        used.iter()
            .any(|u| u.kind == k && u.id.eq_ignore_ascii_case(id))
    };
    let kind_of = |k: RunningKind| match k {
        RunningKind::ChatTurn => Some(UsedByKind::Chat),
        RunningKind::Session => Some(UsedByKind::Session),
        RunningKind::Bot => Some(UsedByKind::Bot),
        RunningKind::Pipeline => Some(UsedByKind::Pipeline),
        RunningKind::Terminal => None,
    };
    let mut out: Vec<RecentRun> = vec![];
    // Registro «in esecuzione» di T3: ciò che gira adesso e ciò che è finito in questa sessione.
    let live = state.hub.running.list().into_iter().map(|i| (i, None));
    let done = state
        .hub
        .running
        .recent()
        .into_iter()
        .map(|f| (f.item, Some(f.ended_at)));
    for (item, ended) in live.chain(done) {
        let Some(k) = kind_of(item.kind) else {
            continue;
        };
        // Le Sessioni hanno già il loro registro su disco, con l'esito vero (sotto).
        if k == UsedByKind::Session || !cites(k, &item.source_id) {
            continue;
        }
        out.push(RecentRun {
            id: format!("{}@{}", item.id, iso_ms::format(&item.started_at)),
            kind: k,
            source_id: item.source_id.clone(),
            title: item.title.clone(),
            status: if ended.is_some() {
                RunStatus::Ended
            } else {
                RunStatus::Running
            },
            started_by: Some(item.started_by.clone()),
            started_at: Some(iso_ms::format(&item.started_at)),
            ended_at: ended.map(|d| iso_ms::format(&d)),
        });
    }
    // Sessioni (`sessions.json`): una per giro, con lo stato vero.
    for u in used.iter().filter(|u| u.kind == UsedByKind::Session) {
        if let Some(s) = state.sessions.session(&u.id) {
            out.push(RecentRun {
                id: format!("session:{}", s.id),
                kind: UsedByKind::Session,
                source_id: s.id.clone(),
                title: s.title.clone(),
                status: if state.sessions.is_agent_running(&s.id) {
                    RunStatus::Running
                } else {
                    session_status(s.status)
                },
                started_by: Some(session_starter(state, &s.id)),
                started_at: Some(iso_ms::format(&s.created_at)),
                ended_at: s.completed_at.map(|d| iso_ms::format(&d)),
            });
        }
    }
    // Registro dei bot che lo citano (gli ultimi giri di ciascuno).
    let store = &state.bots.store;
    for u in used.iter().filter(|u| u.kind == UsedByKind::Bot) {
        let Some(dir) = store.dir_of(&u.id) else {
            continue;
        };
        for rel in store.logs(&u.id).into_iter().take(10) {
            if let Some(t) = read_capped(&dir.join(&rel), 64 * 1024) {
                out.push(bot_log_run(&u.id, &u.title, &rel, &t));
            }
        }
    }
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    out.truncate(MAX_RUNS);
    out
}

#[tauri::command]
pub async fn read_agent(
    project_id: String,
    path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CortexResult<AgentDetail> {
    let (p, opts) = scan_place(&state, &project_id)?;
    let writable = state.gate.check().is_ok();
    // File dell'agente, chat, bot e Sessioni: tutte letture su disco, fuori dal thread della UI.
    blocking(move || {
        let state = app.state::<AppState>();
        let root = root_of(&p);
        let mut d = detail::read_agent(&root, &path, &opts, writable)?;
        let map = scan::scan(&root, &p.id, &opts)?;
        let srcs = sources(&state, &project_id, &map);
        d.used_by = usage::used_by(&d.agent.name, &d.agent.path, &srcs);
        d.runs = runs(&state, &d.used_by);
        Ok(d)
    })
    .await
}

#[tauri::command]
pub async fn write_agent(
    project_id: String,
    path: String,
    text: String,
    expected_hash: String,
    state: State<'_, AppState>,
) -> CortexResult<WriteOutcome> {
    state.gate.check()?;
    let (p, opts) = scan_place(&state, &project_id)?;
    blocking(move || detail::write_agent(&root_of(&p), &path, &text, &expected_hash, opts.bot))
        .await
}

#[tauri::command]
pub async fn list_marketplaces(
    project_id: String,
    state: State<'_, AppState>,
) -> CortexResult<MarketplacesView> {
    let (p, opts) = scan_place(&state, &project_id)?;
    blocking(move || plugins::list_marketplaces(&root_of(&p), opts.plugins_dir.as_deref())).await
}

#[tauri::command]
pub async fn plugin_action(
    project_id: String,
    plugin_id: String,
    action: PluginAction,
    expected_hash: Option<String>,
    state: State<'_, AppState>,
) -> CortexResult<PluginActionResult> {
    state.gate.check()?;
    if is_bot(&project_id) {
        return Err(CortexError::NotAvailable(
            "Plugins are installed in projects, not in bot folders.".into(),
        ));
    }
    let (p, _) = scan_place(&state, &project_id)?;
    blocking(move || {
        plugins::plugin_action(&root_of(&p), &plugin_id, action, expected_hash.as_deref())
    })
    .await
}

/// Avvia il server MCP per provarlo: solo su richiesta esplicita (l'interfaccia chiede conferma).
#[tauri::command]
pub async fn probe_mcp(
    project_id: String,
    server_id: String,
    state: State<'_, AppState>,
) -> CortexResult<McpProbe> {
    let (p, opts) = scan_place(&state, &project_id)?;
    let probe =
        blocking(move || mcp_probe::probe(&root_of(&p), &server_id, opts.plugins_dir.as_deref()))
            .await?;
    Ok(probe)
}

/// Il registro di un bot letto come «giro» (anche per i test).
pub fn parse_bot_log(bot_id: &str, name: &str, rel: &str, text: &str) -> RecentRun {
    bot_log_run(bot_id, name, rel, text)
}

/// T12: who started a Session: known in this app run, else a bot that recorded it among its
/// launched Sessions, else you.
fn session_starter(state: &AppState, session_id: &str) -> crate::running::Starter {
    if let Some(by) = state.sessions.origin(session_id) {
        return by;
    }
    state
        .bots
        .store
        .list()
        .into_iter()
        .find(|(_, b)| {
            state
                .bots
                .store
                .state(&b.id)
                .launched_sessions
                .iter()
                .any(|x| x.eq_ignore_ascii_case(session_id))
        })
        .map(|(_, b)| crate::running::Starter::Bot { id: b.id })
        .unwrap_or(crate::running::Starter::User)
}
