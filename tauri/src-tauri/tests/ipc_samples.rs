//! The same JSON samples of `tauri/ipc-samples/` read by the TS tests (`src/test/ipc.test.ts`):
//! every sample deserializes into the Rust type and reserializes identical.

use cortex_tauri_lib::agentic::mcp_probe::McpProbe;
use cortex_tauri_lib::agentic::plugins::{MarketplacesView, PluginActionResult};
use cortex_tauri_lib::agentic::{AgentDetail, AgenticMap, RunStatus, UsedByKind};
use cortex_tauri_lib::agents::store::AgentInfo;
use cortex_tauri_lib::app_settings::{FullSettings, FullSettingsPatch};
use cortex_tauri_lib::attentions::{AttentionKind, AttentionsLoad, SourceType};
use cortex_tauri_lib::chat::model::Conversation;
use cortex_tauri_lib::chat::store::{ChatEvent, ChatIndex};
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::projects::ProjectsLoad;
use cortex_tauri_lib::running::{RunningItem, Starter};
use cortex_tauri_lib::sessions::diff::SessionDiff;
use cortex_tauri_lib::sessions::store::{ApproveResult, SessionLogEvent};
use cortex_tauri_lib::settings::AppSettingsPatch;
use cortex_tauri_lib::settings::{ClaudeRenderer, TerminalRenderer};
use cortex_tauri_lib::smoke::SmokeReport;
use cortex_tauri_lib::terminal::{TerminalSettings, TerminalStatus};
use cortex_tauri_lib::{BootInfo, SessionsLoad, TerminalsLoad};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

fn sample(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc-samples")
        .join(name);
    serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap()
}

fn round_trip<T: Serialize + DeserializeOwned>(name: &str) -> T {
    let v = sample(name);
    let t: T = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        serde_json::to_value(&t).unwrap(),
        v,
        "{name}: riserializzato diverso"
    );
    t
}

#[test]
fn boot_info() {
    let b: BootInfo = round_trip("boot-info.json");
    assert!(b.data_dir.writable);
    assert_eq!(b.projects.projects.len(), 2);
    assert!(b.projects.projects[1].missing);
}

#[test]
fn switch_to_real_data() {
    let list: Vec<cortex_tauri_lib::passaggio::RealDataStatus> =
        round_trip("real-data-status.json");
    assert_eq!(
        list[0].source,
        Some(cortex_tauri_lib::passaggio::WriteSource::Passaggio)
    );
    assert_eq!(
        list[0].enable_command,
        cortex_tauri_lib::passaggio::ENABLE_COMMAND
    );
    assert!(list[2].isolated && list[2].marker.is_none());
}

#[test]
fn data_dir() {
    let d: DataDirInfo = round_trip("data-dir-other-instance.json");
    assert_eq!(d.readonly_reason.unwrap().kind(), "otherInstance");
    let d: DataDirInfo = round_trip("data-dir-protected.json");
    assert_eq!(d.readonly_reason.unwrap().kind(), "realDataProtected");
}

#[test]
fn projects_warning() {
    let p: ProjectsLoad = round_trip("projects-warning.json");
    assert!(p.warning.is_some());
}

#[test]
fn settings_patch() {
    // `lastLocation: null` = «set to null», different from an absent field.
    let p: AppSettingsPatch = round_trip("settings-patch.json");
    assert_eq!(p.last_location, Some(None));
    assert_eq!(p.theme_id.as_deref(), Some("teamsystem"));
    assert_eq!(p.terminal_renderer, Some(TerminalRenderer::Dom));
    assert_eq!(p.claude_renderer, Some(ClaudeRenderer::Classic));
    // T21c: `sidebar2Width: null` = «back to the default» (the key is removed).
    assert_eq!(p.sidebar2_width, Some(None));
    let empty: AppSettingsPatch = serde_json::from_str("{}").unwrap();
    assert_eq!(empty.last_location, None);
}

#[test]
fn error() {
    let e: CortexError = round_trip("error-readonly.json");
    assert!(matches!(e, CortexError::ReadOnly(_)));
}

#[test]
fn smoke_report() {
    let r: SmokeReport = round_trip("smoke-report.json");
    assert_eq!((r.projects, r.missing), (3, 1));
}

#[test]
fn chat() {
    let ev: Vec<ChatEvent> = round_trip("chat-events.json");
    assert!(matches!(ev.first(), Some(ChatEvent::TurnStarted { .. })));
    assert!(ev
        .iter()
        .any(|e| matches!(e, ChatEvent::PermissionDenied { .. })));
    assert!(ev.iter().any(|e| matches!(e, ChatEvent::Failed { .. })));
    let i: ChatIndex = round_trip("chat-index.json");
    assert_eq!(i.chats.len(), 2);
    assert_eq!(
        i.chats[1].kind,
        Some(cortex_tauri_lib::chat::model::ChatKind::Ask)
    );
    let c: Conversation = round_trip("conversation.json");
    assert!(c.messages.iter().any(|m| m.permission_notice.is_some()));
    let e: CortexError = round_trip("error-conflict.json");
    assert!(matches!(e, CortexError::Conflict(_)));
}

/// T22f: a message with the optional `attachments` key, and what `attach_files` answers.
#[test]
fn chat_attachments() {
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Sample {
        conversation: Conversation,
        attach_outcome: cortex_tauri_lib::chat::attachments::AttachOutcome,
    }
    let s: Sample = round_trip("chat-attachments.json");
    let user = s.conversation.last_user_message().unwrap();
    let a = user.attachments.as_ref().unwrap();
    assert_eq!(a.len(), 2);
    assert_eq!(a[1].mime, "application/pdf");
    assert!(s
        .conversation
        .messages
        .iter()
        .filter(|m| m.role != cortex_tauri_lib::chat::model::Role::User)
        .all(|m| m.attachments.is_none()));
    assert_eq!(s.attach_outcome.refused.len(), 2);
}

#[test]
fn terminals_and_agents() {
    let t: TerminalsLoad = round_trip("terminals-load.json");
    assert_eq!(t.terminals.len(), 3);
    assert_eq!(
        t.terminals[1].status,
        TerminalStatus::Exited { code: Some(0) }
    );
    let s: TerminalSettings = round_trip("terminal-settings.json");
    assert_eq!(
        s,
        TerminalSettings {
            agent_idle_minutes: 45,
            max_live_agents: 4,
            colors: cortex_tauri_lib::terminal::model::TerminalColors::Classic,
            claude_theme_colors: false,
            shell_marks: false,
            reopen_live_terminals: true,
            ..TerminalSettings::default()
        }
    );
    let a: Vec<AgentInfo> = round_trip("agent-infos.json");
    assert_eq!(a.len(), 3);
    assert!(a[2].detection.is_none());
}

#[test]
fn sessions() {
    let s: SessionsLoad = round_trip("sessions-load.json");
    assert!(s.repository);
    assert!(s.sessions[2].agent_running);
    let d: SessionDiff = round_trip("session-diff.json");
    assert_eq!(d.text, "2 file · +3 −1");
    let ev: Vec<SessionLogEvent> = round_trip("session-log-events.json");
    assert!(matches!(ev.last(), Some(SessionLogEvent::Finished { .. })));
    let r: ApproveResult = round_trip("approve-result.json");
    assert_eq!(
        r.session.session.merge_commit.as_deref(),
        Some(r.merge_commit.as_str())
    );
}

#[test]
fn attentions_running_and_settings() {
    let a: AttentionsLoad = round_trip("attentions-load.json");
    assert_eq!(a.attentions.len(), 3);
    assert!(a.attentions[0].urgent);
    assert_eq!(a.attentions[1].source.kind, SourceType::Terminal);
    assert_eq!(a.attentions[2].kind, AttentionKind::BotProposal);
    assert!(a.attentions[2].resolved_at.is_some());
    let r: Vec<RunningItem> = round_trip("running.json");
    assert_eq!(
        r[1].started_by,
        Starter::Bot {
            id: "revisore".into()
        }
    );
    assert_eq!(r[2].started_by, Starter::Schedule);
    // T12: the starter's name and the working folder.
    assert_eq!(r[1].started_by_name.as_deref(), Some("Revisore"));
    assert_eq!(
        r[1].workdir
            .as_ref()
            .and_then(|w| w.session_slug.as_deref()),
        Some("pagina")
    );
    assert!(r[0].started_by_name.is_none() && r[2].workdir.is_none());
    let s: FullSettings = round_trip("app-settings.json");
    assert_eq!(s.agents[1].environment_names, vec!["OPENAI_API_KEY"]);
    assert_eq!(s.themes.errors.len(), 1);
    let p: FullSettingsPatch = round_trip("settings-full-patch.json");
    assert_eq!(p.chat.unwrap().inactivity_timeout, 300);
    assert!(p.app.is_none() && p.terminal.is_none());
}

/* ---------- T4: files and notes ---------- */

#[test]
fn files_samples() {
    use cortex_tauri_lib::files::doc::{ContentKind, FileContent, WriteOutcome, WriteStatus};
    use cortex_tauri_lib::files::fuzzy::Hit;
    use cortex_tauri_lib::files::{FileStatus, FileTree, FilesChanged};
    let t: FileTree = round_trip("files-tree.json");
    assert_eq!((t.files, t.notes, t.truncated), (3, 2, false));
    assert!(
        t.nodes.iter().any(|n| n.dir && n.count == 0),
        "cartella vuota nell'albero"
    );
    let c: Vec<FileContent> = round_trip("file-contents.json");
    assert_eq!(c[0].kind, ContentKind::Text);
    assert!(c[0].note && c[0].text.is_some());
    assert_eq!(c[1].kind, ContentKind::Binary);
    assert!(c[1].text.is_none());
    let w: Vec<WriteOutcome> = round_trip("write-outcomes.json");
    assert_eq!(w[0].status, WriteStatus::Saved);
    assert_eq!(w[1].status, WriteStatus::Conflict);
    let e: FilesChanged = round_trip("files-changed.json");
    assert_eq!(e.moved.len(), 1);
    let h: Vec<Hit> = round_trip("quick-open.json");
    assert_eq!(h[0].path, "note/idee.md");
    let s: FileStatus = round_trip("file-status.json");
    assert!(s.exists);
    // T21b: the tree's revision and the patch.
    assert_eq!(t.revision, 3);
    let p: Vec<cortex_tauri_lib::files::FilesPatch> = round_trip("files-patch.json");
    assert!(!p[0].full && p[1].full);
    assert_eq!(p[0].entries[0].title.as_deref(), Some("Burst note 001"));
    assert_eq!(p[0].removed, ["vuota"]);
}

/* ---------- T5: bots as folders ---------- */

#[test]
fn bot_samples() {
    use cortex_tauri_lib::bot_commands::BotTasks;
    use cortex_tauri_lib::bots::memory::MemoryView;
    use cortex_tauri_lib::bots::model::{BotActivity, BotsLoad, Capability, Provider};
    use cortex_tauri_lib::bots::runner::{ProjectQueue, RequestOutcome};
    use cortex_tauri_lib::bots::soul::{SoulProposal, SoulVersion};
    use cortex_tauri_lib::bots::store::BotTemplate;
    let b: BotsLoad = round_trip("bots-load.json");
    assert_eq!(b.bots.len(), 2);
    assert_eq!(b.bots[1].activity, BotActivity::Running);
    assert!(b.bots[1].config.pinned && b.bots[1].soul_proposal);
    let t: Vec<BotTemplate> = round_trip("bot-templates.json");
    assert_eq!(t.len(), 4);
    let c: Vec<Capability> = round_trip("bot-capabilities.json");
    assert!(c.iter().all(|c| c.runs == (c.provider == Provider::Claude)));
    let m: MemoryView = round_trip("bot-memory.json");
    assert_eq!(m.pending.len(), 1);
    let h: Vec<SoulVersion> = round_trip("soul-history.json");
    assert_eq!(h[0].n, 1);
    let p: Option<SoulProposal> = round_trip("soul-proposal.json");
    assert_eq!(p.unwrap().rule, "Scrivi più corto.");
    let tasks: BotTasks = round_trip("bot-tasks.json");
    assert!(tasks.sent[0].project_id.is_some());
    let o: Vec<RequestOutcome> = round_trip("bot-outcomes.json");
    assert_eq!(o[2], RequestOutcome::AlreadyQueued);
    let q: ProjectQueue = round_trip("project-queue.json");
    assert_eq!(q.queued, 3);
    let a: AttentionsLoad = round_trip("attentions-bots.json");
    assert_eq!(a.attentions[0].kind, AttentionKind::BotFailed);
    assert!(a.attentions[1].quiet && !a.attentions[0].quiet);
}

/* ---------- T6: mappa agentica ---------- */

#[test]
fn mappa_agentica() {
    let m: AgenticMap = round_trip("agentic-map.json");
    assert_eq!(m.agents.len(), 5);
    // T9: origin and place distinct; a marketplace plugin in the cache is local.
    {
        use cortex_tauri_lib::agentic::{Location, Origin};
        let rev = m
            .agents
            .iter()
            .find(|a| a.name == "revisore-sicurezza")
            .unwrap();
        assert_eq!(
            (rev.origin, rev.location),
            (Origin::Marketplace, Location::Local)
        );
        let p = m
            .plugins
            .iter()
            .find(|p| p.id == "revisori@bottega")
            .unwrap();
        assert_eq!(
            (p.origin, p.location),
            (Origin::Marketplace, Location::Local)
        );
        let r = m.plugins.iter().find(|p| p.id == "remoto@altrove").unwrap();
        assert_eq!(r.location, Location::Missing);
    }
    assert!(m.agents.iter().any(|a| a.to_verify));
    assert!(m.agents.iter().any(|a| a.plugin.is_some()));
    assert!(!m.mcp.is_empty() && !m.warnings.is_empty());
    let d: AgentDetail = round_trip("agent-detail.json");
    assert_eq!(d.used_by.len(), 3);
    assert_eq!(d.used_by[1].kind, UsedByKind::Bot);
    assert_eq!(d.runs[2].status, RunStatus::Failed);
    let v: MarketplacesView = round_trip("marketplaces.json");
    assert_eq!(v.marketplaces.len(), 2);
    let p: Vec<McpProbe> = round_trip("mcp-probes.json");
    assert!(p[0].ok && !p[1].ok);
    let a: Vec<PluginActionResult> = round_trip("plugin-actions.json");
    assert_eq!(a[1].status, "conflict");
}

/* ---------- T7: pipeline ---------- */

#[test]
fn pipeline_samples() {
    use cortex_tauri_lib::pipeline::infer::{InferProgress, Proposal};
    use cortex_tauri_lib::pipeline::notary::{self, NotaryCheck};
    use cortex_tauri_lib::pipeline::run::{NodeState, RunView};
    use cortex_tauri_lib::pipeline::{PipelineSummary, PipelineView, SaveOutcome};
    let l: Vec<PipelineSummary> = round_trip("pipelines-list.json");
    assert_eq!(l[0].waiting, 1);
    let v: PipelineView = round_trip("pipeline-view.json");
    assert_eq!(v.questions.len(), 1);
    assert!(v.current.is_some());
    let r: RunView = round_trip("run-view.json");
    assert_eq!(r.record.nodes["g-piano"].state, NodeState::Gate);
    // The sample's log is a real chain.
    let text: String = r
        .notary
        .iter()
        .map(|e| serde_json::to_string(e).unwrap() + "\n")
        .collect();
    let check = notary::verify_text(&text);
    assert!(check.ok, "{check:?}");
    assert_eq!(check.entries, 4);
    let c: Vec<NotaryCheck> = round_trip("notary-check.json");
    assert!(c[0].ok && !c[1].ok && c[1].broken_at == Some(1));
    let p: Proposal = round_trip("proposal.json");
    assert!(p.valid && p.updates.as_deref() == Some("fonderia-cloudflare"));
    let g: Vec<InferProgress> = round_trip("infer-progress.json");
    assert_eq!(g.len(), 3);
    let s: Vec<SaveOutcome> = round_trip("save-outcomes.json");
    assert!(matches!(s[2], SaveOutcome::Invalid { .. }));
    // T22e: the state warnings and a notary entry with a state transition (a real chain).
    assert_eq!(v.warnings.len(), 1);
    let n: Vec<notary::NotaryEntry> = round_trip("notary-state.json");
    assert_eq!(n[1].state.as_ref().map(|s| s.to.as_str()), Some("planned"));
    let text: String = n
        .iter()
        .map(|e| serde_json::to_string(e).unwrap() + "\n")
        .collect();
    assert!(notary::verify_text(&text).ok);
}

/* ---------- T10a ---------- */

#[test]
fn t10a_chat_and_terminal() {
    use cortex_tauri_lib::claude_session::OwnerChanged;
    use cortex_tauri_lib::terminal::model::StopReason;
    use cortex_tauri_lib::terminal::store::PausedNotice;
    let busy: CortexError = round_trip("error-session-busy.json");
    assert_eq!(busy.kind(), "sessionBusy");
    let limit: CortexError = round_trip("error-agent-limit.json");
    assert_eq!(limit.kind(), "agentLimit");
    let o: OwnerChanged = round_trip("session-owner.json");
    assert_eq!(o.owner.unwrap().kind, "terminal");
    let f: cortex_tauri_lib::FolderCheck = round_trip("folder-check.json");
    assert_eq!(f.dirty_files, 3);
    let p: PausedNotice = round_trip("agent-paused.json");
    assert_eq!(p.reason, StopReason::Limit);
    assert_eq!(
        p.text(),
        "Paused “Claude Code 2” (idle for 14 min) · Reopen"
    );
    let c: Conversation = round_trip("conversation.json");
    assert_eq!(c.terminal_spans.len(), 2);
    assert!(c.terminal_spans[1].ended_at.is_none());
    assert_eq!(
        c.messages
            .iter()
            .filter(|m| m.via.as_deref() == Some("terminal"))
            .count(),
        2
    );
    let i: ChatIndex = round_trip("chat-index.json");
    assert!(i.chats[0].live_terminal_id.is_some());
    let t: TerminalsLoad = round_trip("terminals-load.json");
    assert_eq!(t.terminals[1].terminal.stop_reason, Some(StopReason::Idle));
    assert!(t.terminals[1].terminal.chat_id.is_some());
    let s: TerminalSettings = round_trip("terminal-settings.json");
    assert_eq!((s.agent_idle_minutes, s.max_live_agents), (45, 4));
}

#[test]
fn t11_window_state() {
    use cortex_tauri_lib::app_state::{AppStateFile, AppStatePatch, LocationKind};
    let s: AppStateFile = round_trip("app-state.json");
    assert_eq!(s.window.as_ref().unwrap().width, 1440);
    assert_eq!(s.location.as_ref().unwrap().kind, LocationKind::Project);
    let p = &s.projects["3F2504E0-4F89-11D3-9A0C-0305E82C3301"];
    assert_eq!(p.side_file.as_deref(), Some("README.md"));
    assert_eq!(p.live_terminals.len(), 1);
    // The lenient reader gives the same result as the strict format.
    let bytes = serde_json::to_vec(&sample("app-state.json")).unwrap();
    assert_eq!(cortex_tauri_lib::app_state::parse(&bytes), Some(s));
    let patch: AppStatePatch = round_trip("app-state-patch.json");
    assert_eq!(patch.location.unwrap().kind, LocationKind::Bots);
    assert_eq!(patch.places.len(), 2);
    let b: BootInfo = round_trip("boot-info.json");
    assert!(b.temp_data_dir);
    assert_eq!(b.state.projects.len(), 1);
}

/* ---------- T18a: Knowledge ---------- */

#[test]
fn knowledge() {
    use cortex_tauri_lib::knowledge::{ItemKind, KnowledgeDoc, KnowledgeSources};
    let s: KnowledgeSources = round_trip("knowledge-sources.json");
    assert_eq!(s.memories[0].items.len(), 2);
    assert_eq!(s.history[1].kind, ItemKind::Session);
    assert!(s.memories[0].items[1].date.is_none());
    let d: Vec<KnowledgeDoc> = round_trip("knowledge-docs.json");
    assert!(d.iter().all(|d| d.read_only));
    assert!(d[1].link.is_none() && d[1].truncated);
}

/* ---------- T19a: split layout and snapshots ---------- */

#[test]
fn knowledge_layout_and_snapshots() {
    use cortex_tauri_lib::app_state::{AppStateFile, LayoutNode};
    use cortex_tauri_lib::knowledge_snapshots::{KnowledgeSnapshot, SnapshotKind};
    let s: AppStateFile = round_trip("app-state.json");
    let l = s.projects["3F2504E0-4F89-11D3-9A0C-0305E82C3301"]
        .knowledge_layout
        .clone()
        .unwrap();
    assert_eq!(l.panes.len(), 3);
    assert!(matches!(l.split, LayoutNode::Split { ratio: 450, .. }));
    // Valid as written: the reader keeps it as it is.
    assert_eq!(l.clone().sanitized(), Some(l));
    let snaps: Vec<KnowledgeSnapshot> = round_trip("knowledge-snapshots.json");
    assert_eq!(snaps[0].kind, SnapshotKind::McpResult);
    assert!(snaps[0].mcp.as_ref().unwrap().ok && snaps[0].ask.is_none());
    assert_eq!(snaps[1].kind, SnapshotKind::AskAnswer);
    assert!(snaps[1].ask.is_some() && snaps[1].mcp.is_none());
}

/* ---------- T18c: unified local search ---------- */

#[test]
fn knowledge_search() {
    use cortex_tauri_lib::search::{
        HitKind, IndexState, IndexStatus, SearchGroup, SearchQuery, SearchResults,
    };
    let r: SearchResults = round_trip("knowledge-search.json");
    assert_eq!(r.hits[0].kind, HitKind::Note);
    assert_eq!(r.hits[1].group, SearchGroup::Memories);
    assert!(r.hits[2].line.is_none() && r.hits[2].snippet[0].is_match);
    let s: Vec<IndexStatus> = round_trip("knowledge-index-status.json");
    assert_eq!(s[1].state, IndexState::Indexing);
    assert!(s[2].in_memory && s[2].message.is_some());
    let q: Vec<SearchQuery> = round_trip("knowledge-search-query.json");
    assert!(q[0].areas.is_none());
    assert_eq!(q[1].groups.as_ref().unwrap().len(), 2);
}

/* ---------- T18b: MCP registry and agent MCP scope ---------- */

#[test]
fn mcp_registry() {
    use cortex_tauri_lib::mcp_commands::{RegistryView, ScopeView};
    use cortex_tauri_lib::mcp_registry::log::McpCall;
    use cortex_tauri_lib::mcp_registry::{EntryInput, EnvKind, Source};
    let r: RegistryView = round_trip("mcp-registry.json");
    assert_eq!(r.entries[0].env[0].kind, EnvKind::Secret);
    assert!(r.entries[0].env[0].value.is_none());
    assert_eq!(r.entries[1].source, Source::Repo);
    assert!(!r.entries[1].editable);
    let s: ScopeView = round_trip("mcp-scope.json");
    assert!(s.granted[0].read_only && s.granted[0].explicit);
    assert_eq!(s.own[0].entry.source, Source::Plugin);
    let c: Vec<McpCall> = round_trip("mcp-calls.json");
    assert!(c[1].entry_id.is_none() && !c[1].ok);
    assert_eq!((c[2].query_length, c[2].results), (Some(6), Some(3)));
    let i: EntryInput = round_trip("mcp-entry-input.json");
    assert!(i.env[0].secret && i.env[0].value.is_none());
}

/* ---------- T20b: «To triage» ---------- */

#[test]
fn triage_samples() {
    use cortex_tauri_lib::bots::model::BotsLoad;
    use cortex_tauri_lib::triage::TriageItem;
    let t: Vec<TriageItem> = round_trip("triage-items.json");
    assert!(!t[0].handled && t[1].handled);
    assert_eq!(t[1].handled_by.as_deref(), Some("Cortex PM"));
    let b: BotsLoad = round_trip("bots-load.json");
    assert!(b.bots[1].config.triage_input && !b.bots[0].config.triage_input);
}
