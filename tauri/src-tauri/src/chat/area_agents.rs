//! T31c (I31): an area chat answered by another agent than Claude Code (Codex, Qwen Code, Grok
//! Build). The chat keeps its agent for life (`Conversation::agent`, absent = Claude). Its turns reuse
//! the bots' engine adapters ([`crate::bots::engine`]) with the area as owner (its own engine home
//! under `<data>/engines/<engine>/<area UUID>/`), the area's folder (or a Session's worktree) as the
//! working folder and **no MCP server**. They are read-only whatever the chat's mode: only Read, as
//! a bot's turn on that engine (T31 §0.4). Claude chats never come here (exactly today's path).

use super::store::{TurnPlan, TurnPlanRequest};
use crate::bots::engine::{self, TurnInput};
use crate::bots::model::{capability, Cap, Provider};
use crate::mcp_registry::scope::TurnMcp;
use std::path::{Path, PathBuf};

/// The agent id written in a chat (`Conversation::agent`): `codex`, `qwen`, `grok`. `claude` and
/// absent are Claude Code.
pub fn parse_agent(id: &str) -> Option<Provider> {
    match id.trim().to_ascii_lowercase().as_str() {
        "claude" | "" => Some(Provider::Claude),
        "codex" => Some(Provider::Codex),
        "qwen" => Some(Provider::Qwen),
        "grok" => Some(Provider::Grok),
        _ => None,
    }
}

pub fn agent_id(p: Provider) -> &'static str {
    match p {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
        Provider::Qwen => "qwen",
        Provider::Grok => "grok",
    }
}

/// The note shown when Edit (or Plan, Full) is asked of a chat on another agent.
pub const EDIT_CLAUDE_ONLY: &str =
    "Edit is Claude Code only for now: this chat's agent reads only.";

/// Why an engine cannot answer area chats yet (`Ok`: it can). An area chat needs a headless,
/// stream-JSON turn whose read-only mode the probe saw refuse a write (`tauri/engines-probe.json`).
pub fn usable(p: Provider) -> Result<(), String> {
    if p == Provider::Claude {
        return Ok(());
    }
    if engine::adapter(p).is_none() {
        return Err(format!("{}: no engine in Cortex.", p.label()));
    }
    let c = capability(p);
    if c.headless != Cap::Yes || c.stream_json != Cap::Yes {
        return Err(c
            .note
            .unwrap_or_else(|| format!("{}: not verified yet.", p.label())));
    }
    if c.read_only_turn != Cap::Yes {
        return Err(format!(
            "Read-only not verified: run scripts/probe-engines.sh {}",
            agent_id(p)
        ));
    }
    Ok(())
}

/// The working folder's own settings each engine would load (Qwen also as its user settings, since
/// its HOME is the working folder): an MCP server, a tool-discovery command, an approval mode or an
/// API endpoint there could widen a read-only turn. With one of them the turn does not start.
pub fn folder_settings(p: Provider) -> &'static [&'static str] {
    match p {
        Provider::Claude => &[],
        Provider::Codex => &[".codex"],
        Provider::Qwen => &[".qwen", ".env"],
        Provider::Grok => &[".grok"],
    }
}

/// `Err(line)` when `dir` has settings of `p`'s own ([`folder_settings`]).
pub fn check_folder(p: Provider, dir: &Path) -> Result<(), String> {
    match folder_settings(p)
        .iter()
        .find(|n| std::fs::symlink_metadata(dir.join(n)).is_ok())
    {
        Some(n) => Err(format!(
            "{}: this folder has its own `{n}`, which {} would load and which could widen a read-only turn, so Cortex does not start it here. Use Claude Code, or move `{n}` away.",
            p.label(),
            p.label()
        )),
        None => Ok(()),
    }
}

/// What the chat store needs for a turn on another agent.
pub trait AreaAgents: Send + Sync {
    /// `Err(reason)`: the agent cannot answer area chats (not verified).
    fn usable(&self, agent: Provider) -> Result<(), String>;
    /// The agent's executable.
    fn bin(&self, agent: Provider) -> Result<PathBuf, String>;
    /// The turn: argv, environment (engine home), parser. `Err`: the turn does not start.
    fn plan(&self, agent: Provider, req: &TurnPlanRequest) -> Result<TurnPlan, Vec<String>>;
}

/// The adapters of `bots::engine`.
pub struct EngineAreaAgents {
    pub data_dir: PathBuf,
    /// The engines' executables (`CORTEX_*_BIN`) and more variables for the turn, after the
    /// adapter's own (tests: the fakes' logs). Empty in the app.
    pub env: Vec<(String, String)>,
    /// Tests and the debug `area-chat-agents` smoke only (fake CLIs): run an engine whose read-only
    /// turn the probe did not verify yet. Always `false` in the app.
    pub unverified: bool,
}

/// The rules an area chat's agent gets (its system prompt or the equivalent flag).
pub fn system_note(directory: &str) -> String {
    format!("You answer in a chat of a Cortex area. The area's folder: {directory}. Answer in the language of the last message.")
}

impl AreaAgents for EngineAreaAgents {
    fn usable(&self, agent: Provider) -> Result<(), String> {
        match usable(agent) {
            Err(_) if self.unverified && engine::adapter(agent).is_some() => Ok(()),
            r => r,
        }
    }

    fn bin(&self, agent: Provider) -> Result<PathBuf, String> {
        let eng = engine::adapter(agent)
            .ok_or_else(|| format!("{}: no engine in Cortex.", agent.label()))?;
        eng.resolve_bin(&self.env)
    }

    fn plan(&self, agent: Provider, req: &TurnPlanRequest) -> Result<TurnPlan, Vec<String>> {
        self.usable(agent).map_err(|e| vec![e])?;
        check_folder(agent, Path::new(&req.directory)).map_err(|e| vec![e])?;
        let eng = engine::adapter(agent)
            .ok_or_else(|| vec![format!("{}: no engine in Cortex.", agent.label())])?;
        let system = system_note(&req.directory);
        let extra = TurnMcp::default();
        let area = req.owner_id.to_uppercase();
        let mut prepared = eng
            .prepare(
                &TurnInput {
                    bot_id: &area,
                    prompt: &req.message,
                    system: &system,
                    state: "",
                    add_dirs: &[],
                    model: None,
                    session: Some((&req.session_id, req.resume)),
                    mcp_config: None,
                    extra: &extra,
                    cwd: Path::new(&req.directory),
                    area_chat: true,
                },
                &self.data_dir,
            )
            .map_err(|e| vec![e.message().to_string()])?;
        if let Ok(bin) = eng.resolve_bin(&self.env) {
            prepared.env.extend(eng.launch_env(&bin));
        }
        prepared.env.extend(self.env.iter().cloned());
        Ok(TurnPlan {
            args: prepared.args,
            env: prepared.env,
            guard: Box::new(()),
            mcp_targets: vec![],
            parser: Some(eng.parser()),
            watchdog: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_ids_round_trip_and_unknown_is_none() {
        for p in Provider::ALL {
            assert_eq!(parse_agent(agent_id(p)), Some(p));
        }
        assert_eq!(parse_agent("Claude"), Some(Provider::Claude));
        assert_eq!(parse_agent("gemini"), None);
    }

    #[test]
    fn usable_follows_the_probe() {
        assert!(usable(Provider::Claude).is_ok());
        // T31a: Qwen's read-only turn is verified, Codex's is not (not probed again), Grok signed out.
        assert!(usable(Provider::Qwen).is_ok());
        assert_eq!(
            usable(Provider::Codex).unwrap_err(),
            "Read-only not verified: run scripts/probe-engines.sh codex"
        );
        assert!(usable(Provider::Grok).is_err());
    }
}
