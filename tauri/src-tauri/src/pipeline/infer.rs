//! «Read with AI» (T7 spec, `pipeline/infer.rs`): the inventory of a folder's agents (from the T6 map,
//! plus the bots enabled on the project) and a **read-only** agent turn that proposes a pipeline in
//! JSON. The result is a **proposal**: it is always validated (the UI enables Accept only if it is
//! valid) and **does not change existing ids** (agents, pipelines, nodes).

use super::model::{self, Actor, EdgeKind, GateSchema, Issue, Known, Node, Pipeline, Question};
use super::run::{Executor, StopToken, TurnJob};
use crate::agentic::{AgenticMap, Location, Origin};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// An agent (or a bot) of the inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    /// The id to use in the pipeline: the agent's name, or the bot's UUID.
    pub id: String,
    /// `agent` o `bot`.
    pub kind: String,
    pub name: String,
    pub path: String,
    pub description: String,
    pub model: Option<String>,
    pub tools: Vec<String>,
    pub plugin: Option<String>,
    /// Repo or marketplace (T9): where it comes from, not where it runs.
    #[serde(default)]
    pub origin: Origin,
    /// Where it runs: agents read from disk (repo or installed plugins) are local.
    #[serde(default)]
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotBrief {
    pub id: String,
    pub name: String,
    pub role: String,
}

/// Progress of the reading (`infer_pipeline`'s Channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "stage",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum InferProgress {
    /// A file of the map that goes into the inventory.
    Reading {
        path: String,
        done: u32,
        total: u32,
    },
    /// The agent is reading and proposing.
    Asking,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// The files read for the inventory (instructions, agents, commands, skills, MCP).
    pub read: Vec<String>,
    pub inventory: Vec<InventoryItem>,
    pub pipeline: Option<Pipeline>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default)]
    pub questions: Vec<Question>,
    /// Weaknesses found: the AI's plus Cortex's checks.
    pub weaknesses: Vec<String>,
    pub note: String,
    /// Validation problems: with at least one, Accept stays disabled.
    pub issues: Vec<Issue>,
    pub valid: bool,
    /// The proposal updates an existing pipeline (same id): its ids stay.
    pub updates: Option<String>,
    /// Ids changed by Cortex so as not to touch the existing ones: `(proposed, kept)`.
    pub renamed: Vec<(String, String)>,
}

pub fn inventory(map: &AgenticMap, bots: &[BotBrief]) -> (Vec<String>, Vec<InventoryItem>) {
    let mut read: Vec<String> = vec![];
    read.extend(map.instructions.iter().map(|i| i.path.clone()));
    read.extend(map.agents.iter().map(|a| a.path.clone()));
    read.extend(map.commands.iter().map(|c| c.path.clone()));
    read.extend(map.skills.iter().map(|s| s.path.clone()));
    for m in &map.mcp {
        if !read.contains(&m.path) {
            read.push(m.path.clone());
        }
    }
    // With the same name the first one wins (repo before plugins), as in runs.
    let mut names = HashSet::new();
    let mut inv: Vec<InventoryItem> = map
        .agents
        .iter()
        .filter(|a| names.insert(a.name.clone()))
        .map(|a| InventoryItem {
            id: a.name.clone(),
            kind: "agent".into(),
            name: a.name.clone(),
            path: a.path.clone(),
            description: a.description.clone(),
            model: a.model.clone(),
            tools: a.tools.clone(),
            plugin: a.plugin.clone(),
            origin: a.origin,
            location: a.location,
        })
        .collect();
    inv.extend(bots.iter().map(|b| InventoryItem {
        id: b.id.clone(),
        kind: "bot".into(),
        name: b.name.clone(),
        path: format!("bot {}", b.name),
        description: b.role.clone(),
        model: None,
        tools: vec![],
        plugin: None,
        origin: Origin::Repo,
        location: Location::Local,
    }));
    (read, inv)
}

/// The turn's prompt: inventory, existing pipelines, required format.
pub fn prompt(map: &AgenticMap, inv: &[InventoryItem], existing: &[Pipeline]) -> String {
    let inv_json = serde_json::to_string_pretty(inv).unwrap_or_default();
    let ex: Vec<serde_json::Value> = existing
        .iter()
        .map(|p| {
            // T22e: the states too, or the AI cannot keep their ids.
            let nodes: Vec<serde_json::Value> = p
                .nodes
                .iter()
                .map(|n| {
                    let mut v = serde_json::json!({"id": n.id(), "name": n.name()});
                    let (f, t) = n.states();
                    for (k, x) in [("from", f), ("to", t), ("onReject", n.on_reject())] {
                        if let Some(x) = x {
                            v[k] = x.into();
                        }
                    }
                    v
                })
                .collect();
            let mut v = serde_json::json!({ "id": p.id, "name": p.name, "nodes": nodes });
            if !p.states.is_empty() {
                v["states"] = p
                    .states
                    .iter()
                    .map(|s| serde_json::json!({"id": s.id, "label": s.label}))
                    .collect();
            }
            v
        })
        .collect();
    let instructions: Vec<&str> = map.instructions.iter().map(|i| i.path.as_str()).collect();
    format!(
        "Read with AI · pipeline proposal\n\n\
You are in a project folder ({root}). Read the instructions ({instr}) and the agents listed below, then propose \
ONE pipeline of cooperation between these agents: who hands off to whom (handoff), who challenges whom (challenge), where \
a gate is needed (HITL = a person decides; HOTL = a person watches, it passes at the timeout; COMMAND = a command that must exit 0).\n\n\
Rules:\n\
- Use ONLY the agents in the inventory, with their exact `id` (actor {{\"type\":\"agent\",\"agentId\":…}} or {{\"type\":\"bot\",\"botId\":…}}).\n\
- If you improve an existing pipeline, keep its `id` and the `id`s of its nodes.\n\
- No handoff cycles. Every gate has an `owner` ({{\"type\":\"user\"}}).\n\
- Steps only read (\"access\":\"read\"), except whoever must write code (\"access\":\"edit\").\n\
- Optionally propose the system states the work passes through: `states` [{{\"id\",\"label\",\"description\"}}] and, on each node, `from` / `to` (state ids; a gate may also have `onReject`). If an existing pipeline has states, keep their `id`s.\n\
- List the weaknesses of the agentic system you find (agents without handoffs, nobody challenging, contradicting rules…).\n\n\
Answer ONLY with a JSON object, like this:\n\
{{\"pipeline\": {{\"id\": \"…\", \"name\": \"…\", \"goal\": \"…\", \"trigger\": \"manual\", \"nodes\": [{{\"kind\":\"step\",\"id\":\"…\",\"actor\":{{\"type\":\"agent\",\"agentId\":\"…\"}},\"role\":\"…\"}}, {{\"kind\":\"gate\",\"id\":\"…\",\"label\":\"…\",\"owner\":{{\"type\":\"user\"}},\"schema\":\"HITL\",\"rule\":\"…\"}}], \"edges\": [{{\"from\":\"…\",\"to\":\"…\",\"kind\":\"handoff\"}}]}}, \
\"spec\": \"text of spec.md\", \"questions\": [{{\"id\":\"q1\",\"text\":\"…\",\"default\":\"…\",\"blocks\":\"<node id>\"}}], \
\"weaknesses\": [\"…\"], \"note\": \"…\"}}\n\n\
## Inventory\n\n{inv_json}\n\n## Existing pipelines\n\n{ex}\n",
        root = map.root,
        instr = if instructions.is_empty() { "none".into() } else { instructions.join(", ") },
        ex = serde_json::to_string_pretty(&ex).unwrap_or_default(),
    )
}

/// The answer's first JSON object (also inside a ```json block).
pub fn extract_json(text: &str) -> Option<serde_json::Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = t.find('{')?;
    // From the first `{`, try the closings from the last one backwards.
    let ends: Vec<usize> = t.match_indices('}').map(|(i, _)| i).collect();
    for &end in ends.iter().rev() {
        if end <= start {
            break;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t[start..=end]) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    pipeline: Option<serde_json::Value>,
    #[serde(default)]
    spec: Option<String>,
    #[serde(default)]
    questions: Vec<Question>,
    #[serde(default)]
    weaknesses: Vec<String>,
    #[serde(default)]
    note: Option<String>,
}

/// From the agent's answer to the validated proposal.
pub fn build(
    text: &str,
    read: Vec<String>,
    inv: Vec<InventoryItem>,
    existing: &[Pipeline],
    bots_known: Option<Vec<String>>,
) -> Proposal {
    let mut prop = Proposal {
        read,
        inventory: inv,
        pipeline: None,
        spec: None,
        questions: vec![],
        weaknesses: vec![],
        note: String::new(),
        issues: vec![],
        valid: false,
        updates: None,
        renamed: vec![],
    };
    let Some(v) = extract_json(text) else {
        prop.issues.push(Issue {
            node: None,
            message: "The AI did not answer with JSON: no proposal.".into(),
        });
        prop.note = super::super::chat::stream::truncate(text.trim(), 400);
        return prop;
    };
    let raw: Raw = match serde_json::from_value(v.clone()) {
        Ok(r) => r,
        Err(e) => {
            prop.issues.push(Issue {
                node: None,
                message: format!("The AI's answer does not have the expected format: {e}."),
            });
            return prop;
        }
    };
    prop.note = raw.note.unwrap_or_default();
    prop.spec = raw.spec.filter(|s| !s.trim().is_empty());
    prop.weaknesses = raw.weaknesses;
    let Some(pv) = raw.pipeline else {
        prop.issues.push(Issue {
            node: None,
            message: "The AI did not propose a pipeline.".into(),
        });
        return prop;
    };
    let mut p: Pipeline = match serde_json::from_value(pv) {
        Ok(p) => p,
        Err(e) => {
            prop.issues.push(Issue {
                node: None,
                message: format!("The proposed pipeline cannot be read: {e}."),
            });
            return prop;
        }
    };
    let mut questions = raw.questions;
    normalize_actors(&mut p, &prop.inventory);
    let (updates, renamed) = keep_ids(&mut p, &mut questions, existing);
    prop.updates = updates;
    prop.renamed = renamed;
    let agents: Vec<String> = prop
        .inventory
        .iter()
        .filter(|i| i.kind == "agent")
        .map(|i| i.id.clone())
        .collect();
    let known = Known {
        agents: Some(agents),
        bots: bots_known,
    };
    prop.issues = model::validate(&p, &known);
    prop.issues
        .extend(model::validate_questions(&p, &questions));
    // T22e: the proposed states are only checked (warnings), never a reason to refuse Accept.
    for w in model::validate_states(&p) {
        let w = w.message;
        if !prop.weaknesses.contains(&w) {
            prop.weaknesses.push(w);
        }
    }
    for w in weaknesses(&p, &prop.inventory) {
        if !prop.weaknesses.iter().any(|x| x == &w) {
            prop.weaknesses.push(w);
        }
    }
    prop.valid = prop.issues.is_empty();
    prop.questions = questions;
    prop.pipeline = Some(p);
    prop
}

/// The agents' ids as the inventory writes them (case included), bots by name too.
fn normalize_actors(p: &mut Pipeline, inv: &[InventoryItem]) {
    for n in p.nodes.iter_mut() {
        let Node::Step { actor, .. } = n else {
            continue;
        };
        match actor {
            Actor::Agent { agent_id } | Actor::Sub { agent_id, .. } => {
                if let Some(i) = inv
                    .iter()
                    .find(|i| i.kind == "agent" && i.id.eq_ignore_ascii_case(agent_id))
                {
                    *agent_id = i.id.clone();
                }
            }
            Actor::Bot { bot_id } => {
                if let Some(i) = inv.iter().find(|i| {
                    i.kind == "bot"
                        && (i.id.eq_ignore_ascii_case(bot_id)
                            || i.name.eq_ignore_ascii_case(bot_id))
                }) {
                    *bot_id = i.id.clone();
                }
            }
        }
    }
}

/// The «meaning» key of a node: who does it (step) or label and schema (gate).
fn meaning(n: &Node) -> String {
    match n {
        Node::Step { actor, .. } => {
            format!("step:{}", serde_json::to_string(actor).unwrap_or_default())
        }
        Node::Gate { label, schema, .. } => {
            format!("gate:{}:{}", schema.as_str(), label.trim().to_lowercase())
        }
    }
}

fn rename(p: &mut Pipeline, qs: &mut [Question], from: &str, to: &str) {
    for n in p.nodes.iter_mut() {
        if n.id() == from {
            n.set_id(to);
        }
    }
    for e in p.edges.iter_mut() {
        if e.from == from {
            e.from = to.to_string();
        }
        if e.to == from {
            e.to = to.to_string();
        }
    }
    for q in qs.iter_mut() {
        if q.blocks == from {
            q.blocks = to.to_string();
        }
    }
}

/// Existing ids do not change: (1) a pipeline with the same id (or name) is an update and keeps its
/// id; its nodes keep their ids (same agent, or same gate) and an existing id does not move to a node
/// with another meaning; (2) a new id does not take another pipeline's.
fn keep_ids(
    p: &mut Pipeline,
    qs: &mut [Question],
    existing: &[Pipeline],
) -> (Option<String>, Vec<(String, String)>) {
    let mut renamed = vec![];
    if !model::valid_pipeline_id(&p.id) {
        let id = model::slug(if p.name.trim().is_empty() {
            &p.id
        } else {
            &p.name
        });
        renamed.push((p.id.clone(), id.clone()));
        p.id = id;
    }
    let target = existing.iter().find(|e| e.id == p.id).or_else(|| {
        existing
            .iter()
            .find(|e| e.name.trim().eq_ignore_ascii_case(p.name.trim()))
    });
    let Some(old) = target else {
        return (None, renamed);
    };
    if p.id != old.id {
        renamed.push((p.id.clone(), old.id.clone()));
        p.id = old.id.clone();
    }
    let old_by_meaning: HashMap<String, &str> =
        old.nodes.iter().map(|n| (meaning(n), n.id())).collect();
    let old_meaning_of: HashMap<&str, String> =
        old.nodes.iter().map(|n| (n.id(), meaning(n))).collect();
    // First: an existing id used for a node with another meaning → new id.
    let taken: HashSet<String> = old.nodes.iter().map(|n| n.id().to_string()).collect();
    let snapshot: Vec<(String, String)> = p
        .nodes
        .iter()
        .map(|n| (n.id().to_string(), meaning(n)))
        .collect();
    for (id, m) in &snapshot {
        if let Some(om) = old_meaning_of.get(id.as_str()) {
            if om != m && !old_by_meaning.contains_key(m) {
                let mut k = 2;
                let fresh = loop {
                    let c = format!("{id}-{k}");
                    if !taken.contains(&c) && !p.nodes.iter().any(|n| n.id() == c) {
                        break c;
                    }
                    k += 1;
                };
                rename(p, qs, id, &fresh);
                renamed.push((id.clone(), fresh));
            }
        }
    }
    // Then: a node with the same meaning as an existing one takes back its id.
    let snapshot: Vec<(String, String)> = p
        .nodes
        .iter()
        .map(|n| (n.id().to_string(), meaning(n)))
        .collect();
    for (id, m) in snapshot {
        if let Some(old_id) = old_by_meaning.get(&m) {
            if *old_id != id {
                // If the existing id is still taken by another proposed node, that one moves.
                if p.nodes.iter().any(|n| n.id() == *old_id) {
                    let tmp = format!("{old_id}-x");
                    rename(p, qs, old_id, &tmp);
                    renamed.push((old_id.to_string(), tmp));
                }
                rename(p, qs, &id, old_id);
                renamed.push((id, old_id.to_string()));
            }
        }
    }
    keep_state_ids(p, old, &mut renamed);
    (Some(old.id.clone()), renamed)
}

/// T22e: the existing states survive «Read with AI».
/// - A proposal without states keeps the existing ones, and the nodes that kept their id keep their
///   `from` / `to` / `onReject` (an AI that ignores states must not delete them on Accept).
/// - A proposed state with the label of an existing one takes back its id.
/// - A proposed state with an existing id is that state (relabelled), unless another proposed state
///   took that id back by label: then it gets a fresh id.
///
/// The nodes' `from`, `to` and `onReject` follow every change.
fn keep_state_ids(p: &mut Pipeline, old: &Pipeline, renamed: &mut Vec<(String, String)>) {
    if old.states.is_empty() {
        return;
    }
    if p.states.is_empty() {
        p.states = old.states.clone();
        for n in p.nodes.iter_mut() {
            let Some(o) = old.nodes.iter().find(|o| o.id() == n.id()) else {
                continue;
            };
            if n.states() == (None, None) && n.on_reject().is_none() {
                copy_states(n, o);
            }
        }
        return;
    }
    let label = |s: &model::State| s.label.trim().to_lowercase();
    let mut map: HashMap<String, String> = HashMap::new();
    // By label first: the strongest sign that a proposed state is an existing one.
    for s in &p.states {
        if let Some(o) = old.states.iter().find(|o| label(o) == label(s)) {
            if o.id != s.id {
                map.insert(s.id.clone(), o.id.clone());
            }
        }
    }
    let claimed: HashSet<String> = map.values().cloned().collect();
    let taken: HashSet<&str> = old.states.iter().map(|s| s.id.as_str()).collect();
    for s in &p.states {
        if map.contains_key(&s.id) || !claimed.contains(&s.id) {
            continue;
        }
        let mut k = 2;
        let fresh = loop {
            let c = format!("{}-{k}", s.id);
            if !taken.contains(c.as_str()) && !p.states.iter().any(|x| x.id == c) {
                break c;
            }
            k += 1;
        };
        map.insert(s.id.clone(), fresh);
    }
    if map.is_empty() {
        return;
    }
    let fix = |v: &mut Option<String>| {
        if let Some(n) = v.as_ref().and_then(|x| map.get(x)) {
            *v = Some(n.clone());
        }
    };
    for n in p.nodes.iter_mut() {
        match n {
            Node::Step { from, to, .. } => {
                fix(from);
                fix(to);
            }
            Node::Gate {
                from,
                to,
                on_reject,
                ..
            } => {
                fix(from);
                fix(to);
                fix(on_reject);
            }
        }
    }
    for s in p.states.iter_mut() {
        if let Some(n) = map.get(&s.id) {
            renamed.push((s.id.clone(), n.clone()));
            s.id = n.clone();
        }
    }
}

/// The existing node's `from` / `to` / `onReject` onto the proposed node with its id.
fn copy_states(n: &mut Node, o: &Node) {
    let (f, t) = o.states();
    let (f, t, r) = (
        f.map(str::to_string),
        t.map(str::to_string),
        o.on_reject().map(str::to_string),
    );
    match n {
        Node::Step { from, to, .. } => {
            *from = f;
            *to = t;
        }
        Node::Gate {
            from,
            to,
            on_reject,
            ..
        } => {
            *from = f;
            *to = t;
            *on_reject = r;
        }
    }
}

/// Cortex's checks on the proposal (added to the AI's).
pub fn weaknesses(p: &Pipeline, inv: &[InventoryItem]) -> Vec<String> {
    let mut out = vec![];
    if p.challenges() == 0 && p.steps() > 1 {
        out.push("No challenges: every agent trusts the one before.".into());
    }
    if !p.nodes.iter().any(|n| {
        matches!(
            n,
            Node::Gate {
                schema: GateSchema::Hitl,
                ..
            }
        )
    }) {
        out.push("No HITL gate: no person decides before the run moves on.".into());
    }
    let used: HashSet<&str> = p
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Step { actor, .. } => actor.agent_id(),
            _ => None,
        })
        .collect();
    let unused: Vec<&str> = inv
        .iter()
        .filter(|i| i.kind == "agent" && !used.contains(i.id.as_str()))
        .map(|i| i.id.as_str())
        .collect();
    if !unused.is_empty() {
        out.push(format!(
            "Agents of the folder the pipeline does not use: {}.",
            unused.join(", ")
        ));
    }
    let has_edit = p.needs_worktree();
    let has_cmd = !p.commands().is_empty();
    if has_edit && !has_cmd {
        out.push(
            "Steps that edit files without a COMMAND gate (build or tests) after them.".into(),
        );
    }
    for (id, cmd) in p.commands() {
        out.push(format!(
            "The gate “{id}” runs “{cmd}” in the working folder: check it before accepting."
        ));
    }
    let targets: HashSet<&str> = p
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Handoff)
        .map(|e| e.to.as_str())
        .collect();
    let sources: HashSet<&str> = p
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Handoff)
        .map(|e| e.from.as_str())
        .collect();
    let starts = p.nodes.iter().filter(|n| !targets.contains(n.id())).count();
    if p.nodes.len() > 1 {
        let isolated: Vec<String> = p
            .nodes
            .iter()
            .filter(|n| !targets.contains(n.id()) && !sources.contains(n.id()))
            .map(|n| n.name())
            .collect();
        if !isolated.is_empty() {
            out.push(format!(
                "Nodes without incoming or outgoing handoffs: {}.",
                isolated.join(", ")
            ));
        } else if starts > 1 {
            out.push(format!("The run starts from {starts} points at once."));
        }
    }
    out
}

/// The turn of the agent that proposes (read-only, in the project folder).
pub fn ask(
    exec: &Arc<dyn Executor>,
    root: &Path,
    project_id: &str,
    prompt: String,
    stop: &Arc<StopToken>,
) -> super::run::TurnResult {
    let job = TurnJob {
        project_id: project_id.to_string(),
        pipeline_id: String::new(),
        run_id: String::new(),
        node_id: "leggi-con-l-ai".into(),
        cwd: root.to_path_buf(),
        prompt,
        system: "You are the architect of Cortex's agentic systems. Only read: do not edit files. Answer only with the requested JSON.".into(),
        access: model::Access::Read,
        model: None,
        bot_id: None,
    };
    exec.turn(&job, stop)
}
