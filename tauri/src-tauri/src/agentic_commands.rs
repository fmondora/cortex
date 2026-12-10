//! Agentic map commands (T6). The scan and the reads run off the UI thread; «Used by» and «Recent
//! runs» are built from the app's real data: chats (T1), Sessions (T2), «running» registry (T3), bots
//! and their log (T5). Writes (agent, plugin) go through the data folder gate: when read-only no file
//! is touched, not even the project's.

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

/// Maximum chats read for «Used by», and bytes per chat.
const MAX_CHATS: usize = 200;
const MAX_CHAT_BYTES: usize = 2 * 1024 * 1024;
const MAX_RUNS: usize = 30;

fn is_bot(place_id: &str) -> bool {
    bots::place_bot_id(place_id).is_some()
}

/// The app's options: also Claude Code's plugin cache (T9).
fn options(place_id: &str) -> ScanOptions {
    ScanOptions::for_app(is_bot(place_id))
}

fn root_of(p: &ProjectRef) -> PathBuf {
    PathBuf::from(&p.root_path)
}

/// The map of a place (project or bot folder).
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
    // The T4 watcher keeps an eye on the folder (`agentic-changed` event).
    state.files.ensure_watch(&p);
    blocking(move || scan::scan(&root_of(&p), &p.id, &opts)).await
}

/* ---------- Used by and Recent runs ---------- */

fn read_capped(path: &std::path::Path, limit: usize) -> Option<String> {
    use std::io::Read;
    let f = std::fs::File::open(path).ok()?;
    let mut buf = vec![];
    f.take(limit as u64).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// A bot's texts that may mention an agent: role, `SOUL.md`, `istruzioni/`.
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
    // The place's chats (project or bot): title, preview and the conversation file.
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
    // Also the agents of installed plugins (plugin cache, T9): same places as the scan.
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
    let outcome = field(&["Outcome", "Esito"]).unwrap_or_default();
    let status = if outcome.starts_with("completed") || outcome.starts_with("completato") {
        RunStatus::Done
    } else if outcome.contains("stopped") || outcome.contains("fermat") {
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
        RunningKind::Terminal | RunningKind::Check => None,
    };
    let mut out: Vec<RecentRun> = vec![];
    // T3's «running» registry: what runs now and what finished in this session.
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
        // Sessions already have their log on disk, with the real outcome (below).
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
    // Sessions (`sessions.json`): one per run, with the real status.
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
    // Log of the bots that mention it (the last runs of each).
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
    // Agent file, chats, bots and Sessions: all disk reads, off the UI thread.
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
            "Plugins are installed in areas, not in bot folders.".into(),
        ));
    }
    let (p, _) = scan_place(&state, &project_id)?;
    blocking(move || {
        plugins::plugin_action(&root_of(&p), &plugin_id, action, expected_hash.as_deref())
    })
    .await
}

/// Starts the MCP server to probe it: only on explicit request (the UI asks for confirmation).
#[tauri::command]
pub async fn probe_mcp(
    project_id: String,
    server_id: String,
    state: State<'_, AppState>,
) -> CortexResult<McpProbe> {
    // T14 (R-7): read-only Cortex starts nothing, as the UI already says.
    state.gate.check()?;
    let (p, opts) = scan_place(&state, &project_id)?;
    let pid = p.id.clone();
    let sid = server_id.clone();
    let probe =
        blocking(move || mcp_probe::probe(&root_of(&p), &server_id, opts.plugins_dir.as_deref()))
            .await?;
    // T18b: the tools (and the read-only ones) a repo server showed go to the registry, for
    // read-only grants. Plugin servers are recorded under their plugin id.
    if probe.ok && !is_bot(&project_id) {
        let source = if sid.contains("/.mcp.json#") && !sid.starts_with(".mcp.json#") {
            crate::mcp_registry::Source::Plugin
        } else {
            crate::mcp_registry::Source::Repo
        };
        let areas = crate::mcp_commands::AppAreas {
            gate: std::sync::Arc::clone(&state.gate),
        };
        let id = state
            .mcp
            .derived(&areas, &pid)
            .into_iter()
            .find(|e| e.id.ends_with(&format!(":{sid}")))
            .map(|e| e.id)
            .unwrap_or_else(|| crate::mcp_registry::derived_id(source, &pid, &sid));
        let _ = state
            .mcp
            .record_test(&id, &probe.tools, &probe.read_only_tools);
    }
    Ok(probe)
}

/// A bot's log read as a «run» (also for the tests).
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
