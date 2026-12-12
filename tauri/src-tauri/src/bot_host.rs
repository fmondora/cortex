//! The real actions of bots on projects (`BotHost`): the app's chats, terminals and Sessions. The
//! checks (project enabled, mode) were already done by the `cortex_*` server: here they run.

use crate::agents::AgentKind;
use crate::bots::mcp::{BotHost, HostProject};
use crate::bots::model::BotConfig;
use crate::bots::runner::BotRunner;
use crate::chat::model::{ChatMode, ChatWorkspace, Conversation};
use crate::chat::store::{ChatStore, CreateChatOpts, EventSink, ProjectRef};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::projects;
use crate::running::{RunningItem, RunningKind, Starter, Workdir};
use crate::sessions::store::SessionStore;
use crate::tasks::Task;
use crate::terminal::store::OpenSpec;
use crate::terminal::{TerminalProgram, TerminalStore};
use serde_json::{json, Value};
use std::sync::{Arc, Weak};

pub struct AppHost {
    pub gate: Arc<WriteGate>,
    pub chats: Arc<ChatStore>,
    /// T33b: the bots' own chats (`None`: a bot cannot set Full on its own chat).
    pub bot_chats: Option<Arc<ChatStore>>,
    pub terminals: Arc<TerminalStore>,
    pub sessions: Arc<SessionStore>,
    pub runner: Weak<BotRunner>,
    /// T18b: registry, areas and call log (`None`: bots get no external MCP server).
    pub mcp: Option<(
        Arc<crate::mcp_registry::McpRegistry>,
        Arc<crate::mcp_commands::AppAreas>,
        Arc<crate::mcp_registry::log::McpLog>,
    )>,
    /// T18d: the knowledge index behind `cortex_search` / `cortex_read`.
    pub knowledge: Option<crate::search::KnowledgeIndex>,
}

/// T28a: while a check runs it is in «Running» (kind `check`, the area's id); gone when it ends,
/// whatever the outcome.
struct CheckEntry {
    hub: Arc<crate::hub::Hub>,
    run_id: String,
}

impl Drop for CheckEntry {
    fn drop(&mut self) {
        self.hub.ended(RunningKind::Check, &self.run_id);
    }
}

/// T20b: runs a declared check in the area folder `root` or in the Session's worktree. In a worktree
/// the check holds its lock like a Session agent (T14 R-4/R-5), released when the check ends.
/// T28a: registered in «Running» for the area `project_id` while it runs, with «Stop».
pub fn run_check_in(
    sessions: &SessionStore,
    project_id: &str,
    root: &str,
    session_id: Option<&str>,
    name: &str,
    def: &crate::checks::CheckDef,
    started_by: Starter,
) -> CortexResult<crate::checks::CheckReport> {
    let run_id = crate::chat::model::new_id();
    let (dir, _guard, path_env) = match session_id {
        Some(s) => {
            let (dir, guard, path) = sessions.hold_for_check(s, &run_id, name)?;
            (dir, Some(guard), path)
        }
        None => (root.to_string(), None, sessions.agents_path()),
    };
    let stop = Arc::new(crate::checks::CheckStop::default());
    let _entry = sessions.hub().map(|hub| {
        let workdir = match session_id {
            Some(_) => {
                let slug = std::path::Path::new(&dir)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Workdir::session(&dir, &slug)
            }
            None => Workdir::project(root),
        };
        let stopper = Arc::clone(&stop);
        hub.start_item(
            RunningItem::new(
                RunningKind::Check,
                &run_id,
                Some(project_id),
                &format!("Check {name}"),
                started_by,
            )
            .with_workdir(Some(workdir)),
            Arc::new(move || stopper.request()),
        );
        CheckEntry {
            hub,
            run_id: run_id.clone(),
        }
    });
    crate::checks::run(
        name,
        def,
        std::path::Path::new(&dir),
        &crate::checks::RunOptions {
            path_env,
            stop: Some(stop),
            ..Default::default()
        },
    )
}

fn pick(v: &Value, keys: &[&str]) -> Value {
    let mut out = serde_json::Map::new();
    for k in keys {
        if let Some(x) = v.pointer(k) {
            out.insert(k.rsplit('/').next().unwrap_or(k).to_string(), x.clone());
        }
    }
    Value::Object(out)
}

impl AppHost {
    fn project(&self, id: &str) -> CortexResult<projects::Project> {
        projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| CortexError::NotFound("Area not found.".into()))
    }

    fn pref(&self, id: &str) -> CortexResult<ProjectRef> {
        let p = self.project(id)?;
        Ok(ProjectRef {
            id: p.id.to_uppercase(),
            root_path: p.root_path,
        })
    }
}

/// Does a bot need a proposal to drive this chat? Bash does not stay in the worktree, and project
/// MCP servers or MCP rules reach outside it (T14, R-6: a server can write files, send mail or run
/// commands): a chat with any of them counts as main wherever it is. So does Edit in the main folder
/// or in a worktree that no longer matches its Session. T33: a Full chat counts as main wherever
/// it is (Bash and the user's MCP servers do not stay in a worktree), so a bot drives one only with
/// a proposal unless it has «Full access».
pub fn chat_writes_main(c: &Conversation) -> bool {
    c.permissions.has_extras()
        || c.mode == ChatMode::Full
        || (c.mode.writes() && (c.workspace.is_main() || c.workspace_lost))
}

/// T12: what a bot starts carries its id (the name is resolved when «Running» is listed).
fn bot_starter(bot: &BotConfig) -> Starter {
    Starter::Bot { id: bot.id.clone() }
}

fn quiet_sink() -> EventSink {
    Arc::new(|_| {})
}

impl BotHost for AppHost {
    fn turn_mcp(&self, bot: &BotConfig) -> crate::mcp_registry::scope::TurnMcp {
        match &self.mcp {
            Some((reg, areas, _)) => reg.bot_turn(areas.as_ref(), bot),
            None => Default::default(),
        }
    }

    fn mcp_calls(&self, calls: &[crate::mcp_registry::log::McpCall]) {
        if let Some((_, _, log)) = &self.mcp {
            let _ = log.append(calls);
        }
    }

    fn knowledge(&self) -> Option<crate::search::KnowledgeIndex> {
        self.knowledge.clone()
    }

    fn projects(&self) -> Vec<HostProject> {
        projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .map(|p| HostProject {
                id: p.id.to_uppercase(),
                name: p.name,
                root_path: p.root_path,
                missing: p.missing,
            })
            .collect()
    }

    /// Titles and states, no contents: this holds for non-enabled projects too.
    fn project_status(&self, project_id: &str) -> CortexResult<Value> {
        let p = self.pref(project_id)?;
        let full = self.project(project_id)?;
        let chats: Vec<Value> = self
            .chats
            .list(&p.id)
            .chats
            .iter()
            .filter_map(|c| serde_json::to_value(c).ok())
            .map(|v| {
                pick(
                    &v,
                    &[
                        "/id",
                        "/title",
                        "/mode",
                        "/updatedAt",
                        "/archived",
                        "/lastTurn",
                    ],
                )
            })
            .collect();
        let terminals: Vec<Value> = self
            .terminals
            .list(&p)
            .iter()
            .filter_map(|t| serde_json::to_value(t).ok())
            .map(|v| {
                pick(
                    &v,
                    &[
                        "/terminal/id",
                        "/terminal/title",
                        "/terminal/program",
                        "/status",
                    ],
                )
            })
            .collect();
        let sessions: Vec<Value> = self
            .sessions
            .list(&p.id)
            .iter()
            .filter_map(|s| serde_json::to_value(s).ok())
            .map(|v| {
                pick(
                    &v,
                    &[
                        "/session/id",
                        "/session/title",
                        "/session/status",
                        "/session/branch",
                        "/agentRunning",
                    ],
                )
            })
            .collect();
        Ok(
            json!({ "id": p.id, "name": full.name, "missing": full.missing, "chats": chats, "terminals": terminals, "sessions": sessions }),
        )
    }

    fn read_chat(&self, project_id: &str, chat_id: &str) -> CortexResult<Value> {
        let p = self.pref(project_id)?;
        let c = self.chats.open(&p.id, chat_id)?;
        let messages: Vec<Value> = c
            .messages
            .iter()
            .map(|m| json!({ "role": m.role.label(), "text": m.text }))
            .collect();
        Ok(json!({ "id": c.id, "title": c.title, "mode": c.mode, "messages": messages }))
    }

    fn session_project(&self, session_id: &str) -> Option<String> {
        self.sessions
            .session(session_id)
            .map(|s| s.project_id.to_uppercase())
    }

    fn session_diff(&self, session_id: &str) -> CortexResult<Value> {
        let d = self.sessions.diff(session_id)?;
        Ok(
            json!({ "summary": format!("{} file · +{} −{}", d.files.len(), d.added, d.removed), "text": d.text }),
        )
    }

    fn chat_writes_main(&self, project_id: &str, chat_id: &str) -> CortexResult<bool> {
        let p = self.pref(project_id)?;
        let c = self.chats.open(&p.id, chat_id)?;
        Ok(chat_writes_main(&c))
    }

    fn start_session(
        &self,
        bot: &BotConfig,
        project_id: &str,
        prompt: &str,
        agent: Option<&str>,
    ) -> CortexResult<String> {
        let p = self.project(project_id)?;
        let kind: AgentKind = match agent {
            Some(a) => serde_json::from_value(json!(a.to_lowercase()))
                .map_err(|_| CortexError::InvalidData(format!("Unknown agent: {a}.")))?,
            None => AgentKind::Claude,
        };
        let title = format!(
            "✦ {} · {}",
            bot.name,
            crate::chat::model::Conversation::title_from(prompt)
        );
        let v = self.sessions.start_by(
            &p.id,
            &p.name,
            &p.root_path,
            Some(&title),
            prompt,
            kind,
            None,
            bot_starter(bot),
        )?;
        Ok(v.session.id)
    }

    fn open_terminal(
        &self,
        bot: &BotConfig,
        project_id: &str,
        program: &str,
        session_id: Option<&str>,
    ) -> CortexResult<String> {
        let p = self.pref(project_id)?;
        let program: TerminalProgram = serde_json::from_value(json!(program.to_lowercase()))
            .map_err(|_| CortexError::InvalidData(format!("Unknown program: {program}.")))?;
        let workspace = match session_id {
            Some(s) => crate::sessions::available_workspaces(&self.gate.path(), &p.id)
                .into_iter()
                .find(|w| {
                    w.session_id
                        .as_deref()
                        .is_some_and(|x| x.eq_ignore_ascii_case(s))
                })
                .ok_or_else(|| CortexError::NotFound("Session worktree not found.".into()))?,
            None => ChatWorkspace::default(),
        };
        // No view attached: the terminal shows in the project's list (Reopen shows it).
        let info = self.terminals.open_spec(
            &p,
            program,
            workspace,
            120,
            32,
            false,
            Arc::new(|_| {}),
            OpenSpec {
                started_by: Some((bot_starter(bot), Some(bot.name.clone()))),
                ..OpenSpec::default()
            },
        )?;
        Ok(info.terminal.id)
    }

    fn send_to_chat(
        &self,
        bot: &BotConfig,
        project_id: &str,
        chat_id: Option<&str>,
        text: &str,
    ) -> CortexResult<String> {
        let p = self.pref(project_id)?;
        let cid = match chat_id {
            Some(c) => c.to_uppercase(),
            None => {
                let s = self.chats.create(&p, CreateChatOpts::default())?;
                let title = format!(
                    "✦ {} · {}",
                    bot.name,
                    crate::chat::model::Conversation::title_from(text)
                );
                let _ = self.chats.rename(&p.id, &s.id, &title);
                s.id
            }
        };
        self.chats
            .send_by(&p, &cid, text, quiet_sink(), bot_starter(bot))?;
        Ok(cid)
    }

    fn new_chat_writes_main(&self, project_id: &str) -> bool {
        self.pref(project_id)
            .map(|p| self.chats.project_defaults(&p.id).has_extras())
            .unwrap_or(true)
    }

    fn run_check(
        &self,
        bot: &BotConfig,
        project_id: &str,
        session_id: Option<&str>,
        name: &str,
        def: &crate::checks::CheckDef,
    ) -> CortexResult<crate::checks::CheckReport> {
        let p = self.project(project_id)?;
        run_check_in(
            &self.sessions,
            &p.id,
            &p.root_path,
            session_id,
            name,
            def,
            bot_starter(bot),
        )
    }

    fn set_chat_full(
        &self,
        bot: &BotConfig,
        project_id: &str,
        chat_id: &str,
    ) -> CortexResult<crate::chat::store::BotFullOutcome> {
        let p = self.pref(project_id)?;
        self.chats
            .set_full_by_bot(&p.id, chat_id, &bot.id, &bot.name)
    }

    fn set_own_chat_full(
        &self,
        bot: &BotConfig,
        chat_id: &str,
    ) -> CortexResult<crate::chat::store::BotFullOutcome> {
        let store = self.bot_chats.as_ref().ok_or_else(|| {
            CortexError::NotAvailable("Bot chats are not available right now.".into())
        })?;
        store.set_full_by_bot(&bot.id, chat_id, &bot.id, &bot.name)
    }

    fn merge_session(&self, session_id: &str) -> CortexResult<String> {
        Ok(self.sessions.approve(session_id)?.merge_commit)
    }

    fn task_created(&self, task: &Task) {
        if let Some(r) = self.runner.upgrade() {
            let t = task.clone();
            // Off the MCP call's thread: the recipient's turn starts by itself.
            std::thread::spawn(move || r.task_created(&t));
        }
    }

    fn task_replied(&self, task: &Task) {
        if let Some(r) = self.runner.upgrade() {
            let t = task.clone();
            std::thread::spawn(move || r.task_replied(&t));
        }
    }
}
