//! A pipeline's format (plan §5.5, T7 spec): `.cortex/pipelines/<id>/pipeline.json` in the project,
//! next to `spec.md` (living specification) and `questions.md` (blocking questions with defaults).
//! A pipeline is a **graph of agent steps**, not a CI: handoff arrows (`handoff`: who reads whose
//! output) and challenge arrows (`challenge`: who questions whom), gates with an owner and a schema
//! (HITL, HOTL, COMMAND).
//!
//! Here: types, validation (no handoff cycles, gates with an owner, existing references), handoff
//! order and reading/writing `questions.md`.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const PIPELINES_DIR: &str = ".cortex/pipelines";
pub const PIPELINE_FILE: &str = "pipeline.json";
pub const SPEC_FILE: &str = "spec.md";
pub const QUESTIONS_FILE: &str = "questions.md";
pub const PIPELINE_VERSION: i64 = 1;
/// HOTL without `timeout`: passes after 30 minutes if nobody steps in.
pub const DEFAULT_HOTL_SECS: u64 = 30 * 60;
/// Longest timeout accepted for a gate: 7 days.
pub const MAX_GATE_TIMEOUT_SECS: u64 = 7 * 24 * 60 * 60;
/// COMMAND without `timeout`: stopped after 10 minutes (and the gate is rejected).
pub const DEFAULT_COMMAND_SECS: u64 = 10 * 60;
/// Default budget: agent turns per run = steps × this (corrections after a challenge count).
pub const DEFAULT_STEP_FACTOR: u32 = 3;
pub const DEFAULT_MAX_MINUTES: u32 = 120;

/// Who carries out a step: an agent of the folder, a Cortex bot, a sub-agent of an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Actor {
    Agent { agent_id: String },
    Bot { bot_id: String },
    Sub { agent_id: String, name: String },
}

impl Actor {
    /// As it reads in the timeline: «agent planner», «bot <id>».
    pub fn label(&self) -> String {
        match self {
            Actor::Agent { agent_id } => format!("agent {agent_id}"),
            Actor::Bot { bot_id } => format!("bot {bot_id}"),
            Actor::Sub { agent_id, name } => format!("sub-agent {name} of {agent_id}"),
        }
    }

    pub fn agent_id(&self) -> Option<&str> {
        match self {
            Actor::Agent { agent_id } | Actor::Sub { agent_id, .. } => Some(agent_id),
            Actor::Bot { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GateSchema {
    /// A person decides: without their yes it does not pass.
    #[serde(rename = "HITL")]
    Hitl,
    /// A person watches and may step in; if nobody does within the timeout, it passes.
    #[serde(rename = "HOTL")]
    Hotl,
    /// A command decides: it passes if it exits 0.
    #[serde(rename = "COMMAND")]
    Command,
}

impl GateSchema {
    pub fn as_str(self) -> &'static str {
        match self {
            GateSchema::Hitl => "HITL",
            GateSchema::Hotl => "HOTL",
            GateSchema::Command => "COMMAND",
        }
    }
}

/// `IN`: the gate is **in** the run (whoever comes after waits). `ON`: it watches **from above**
/// (whoever comes after starts at once; a no stops the run anyway).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Control {
    #[default]
    #[serde(rename = "IN")]
    In,
    #[serde(rename = "ON")]
    On,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Owner {
    User,
    Agent { agent_id: String },
}

impl Owner {
    pub fn label(&self) -> String {
        match self {
            Owner::User => "you".into(),
            Owner::Agent { agent_id } => agent_id.clone(),
        }
    }
}

/// What a step may do: read (default) or also edit files (only in a worktree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    #[default]
    Read,
    Edit,
}

impl Access {
    fn is_read(&self) -> bool {
        *self == Access::Read
    }
}

/// A check declared on a step (`IN` before starting, `ON` on the output): it goes into the prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub kind: Control,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Node {
    Step {
        id: String,
        actor: Actor,
        #[serde(default)]
        role: String,
        #[serde(default, skip_serializing_if = "Access::is_read")]
        access: Access,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        checks: Vec<Check>,
        /// The system state this step starts from (T22e, optional: a state id of `states`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The system state the step leads to when it hands off.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    Gate {
        id: String,
        #[serde(default)]
        label: String,
        /// Optional in the file only to be able to say «owner missing» instead of a format error: the
        /// validation requires it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<Owner>,
        schema: GateSchema,
        #[serde(default)]
        control: Control,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        rule: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        /// Seconds: HOTL = how long to wait before passing; COMMAND = the command's maximum duration.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout: Option<u64>,
        /// The system state the gate checks (T22e, optional).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The system state reached when the gate passes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        /// The system state the run is sent back to when the gate rejects.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_reject: Option<String>,
    },
}

impl Node {
    /// A step that may change files: `edit`, or entrusted to a bot.
    pub fn may_write(&self) -> bool {
        matches!(
            self,
            Node::Step {
                access: Access::Edit,
                ..
            } | Node::Step {
                actor: Actor::Bot { .. },
                ..
            }
        )
    }

    pub fn id(&self) -> &str {
        match self {
            Node::Step { id, .. } | Node::Gate { id, .. } => id,
        }
    }

    pub fn set_id(&mut self, new: &str) {
        match self {
            Node::Step { id, .. } | Node::Gate { id, .. } => *id = new.to_string(),
        }
    }

    pub fn is_gate(&self) -> bool {
        matches!(self, Node::Gate { .. })
    }

    /// The declared state transition (T22e): `(from, to)`.
    pub fn states(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Node::Step { from, to, .. } | Node::Gate { from, to, .. } => {
                (from.as_deref(), to.as_deref())
            }
        }
    }

    /// Where a rejected gate sends the run (T22e).
    pub fn on_reject(&self) -> Option<&str> {
        match self {
            Node::Gate { on_reject, .. } => on_reject.as_deref(),
            Node::Step { .. } => None,
        }
    }

    /// The name to show: the agent (or the bot) for a step, the label for a gate.
    pub fn name(&self) -> String {
        match self {
            Node::Step { actor, .. } => match actor {
                Actor::Agent { agent_id } => agent_id.clone(),
                Actor::Bot { bot_id } => bot_id.clone(),
                Actor::Sub { name, .. } => name.clone(),
            },
            Node::Gate { label, id, .. } => {
                if label.trim().is_empty() {
                    id.clone()
                } else {
                    label.clone()
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
    Handoff,
    Challenge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A run's budget (plan §8: costs and duration of the real runs).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// Maximum agent turns (steps + corrections after challenges). Default: steps × 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<u32>,
    /// Maximum run duration in minutes (waits at the gates included). Default: 120.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_minutes: Option<u32>,
}

impl Budget {
    fn is_default(&self) -> bool {
        self.max_steps.is_none() && self.max_minutes.is_none()
    }
}

/// A system state the pipeline passes through (T22e): optional, declared in `pipeline.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pipeline {
    #[serde(default = "version")]
    pub version: i64,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub goal: String,
    /// How it starts, in words («by hand», «a bot that proposes it»): pipelines have no schedules in v1.
    #[serde(default)]
    pub trigger: String,
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Budget::is_default")]
    pub budget: Budget,
    /// System states (T22e). Absent = the view derives implicit ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<State>,
}

fn version() -> i64 {
    PIPELINE_VERSION
}

impl Pipeline {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id() == id)
    }

    pub fn steps(&self) -> usize {
        self.nodes.iter().filter(|n| !n.is_gate()).count()
    }

    pub fn gates(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_gate()).count()
    }

    pub fn challenges(&self) -> usize {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Challenge)
            .count()
    }

    /// Who hands off to `id`.
    pub fn preds(&self, id: &str) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Handoff && e.to == id)
            .map(|e| e.from.as_str())
            .collect()
    }

    pub fn max_steps(&self) -> u32 {
        self.budget
            .max_steps
            .unwrap_or((self.steps() as u32).max(1) * DEFAULT_STEP_FACTOR)
    }

    pub fn max_minutes(&self) -> u32 {
        self.budget.max_minutes.unwrap_or(DEFAULT_MAX_MINUTES)
    }

    /// Some step edits files: the run needs a worktree.
    /// Some step may change files: an `edit` step, or a bot (it works with its own permissions, which
    /// may include the project's files). Then every COMMAND waits for your yes.
    pub fn may_write(&self) -> bool {
        self.nodes.iter().any(Node::may_write)
    }

    pub fn needs_worktree(&self) -> bool {
        self.nodes.iter().any(|n| {
            matches!(
                n,
                Node::Step {
                    access: Access::Edit,
                    ..
                }
            )
        })
    }

    /// The commands of the COMMAND gates (to show before starting or accepting).
    pub fn commands(&self) -> Vec<(String, String)> {
        self.nodes
            .iter()
            .filter_map(|n| match n {
                Node::Gate {
                    id,
                    schema: GateSchema::Command,
                    command: Some(c),
                    ..
                } => Some((id.clone(), c.clone())),
                _ => None,
            })
            .collect()
    }
}

/* ---------- Validazione ---------- */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// The node (or `null` for the whole pipeline).
    pub node: Option<String>,
    pub message: String,
}

fn issue(node: Option<&str>, message: String) -> Issue {
    Issue {
        node: node.map(String::from),
        message,
    }
}

/// A pipeline id: lower-case letters, digits and dashes (it is also the folder's name).
pub fn valid_pipeline_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A node id: letters, digits, `-` and `_` (it ends up in the run's file names).
pub fn valid_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A pipeline id from a name: «Fonderia: Cloudflare» → `fonderia-cloudflare`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(48).collect();
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "pipeline".into()
    } else {
        out
    }
}

/// What is in the folder (from the T6 map) and which bots exist: if present, a step mentioning an
/// agent or a bot that is not there is an error.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub agents: Option<Vec<String>>,
    pub bots: Option<Vec<String>>,
}

/// The problems that prevent saving or starting the pipeline. Empty = valid.
pub fn validate(p: &Pipeline, known: &Known) -> Vec<Issue> {
    let mut out = vec![];
    if p.version > PIPELINE_VERSION {
        out.push(issue(
            None,
            format!(
                "Format version {}: this Cortex reads up to {PIPELINE_VERSION}.",
                p.version
            ),
        ));
    }
    if !valid_pipeline_id(&p.id) {
        out.push(issue(
            None,
            format!(
                "The id “{}” is not valid: only lowercase letters, digits and hyphens.",
                p.id
            ),
        ));
    }
    if p.name.trim().is_empty() {
        out.push(issue(None, "The pipeline name is missing.".into()));
    }
    if p.nodes.is_empty() {
        out.push(issue(None, "The pipeline has no steps.".into()));
    }
    let mut seen = HashSet::new();
    for n in &p.nodes {
        let id = n.id();
        if !valid_node_id(id) {
            out.push(issue(
                Some(id),
                format!("The id “{id}” is not valid: only letters, digits, “-” and “_”."),
            ));
        }
        if !seen.insert(id.to_string()) {
            out.push(issue(
                Some(id),
                format!("Two nodes with the same id “{id}”."),
            ));
        }
        match n {
            Node::Step { actor, .. } => validate_actor(id, actor, known, &mut out),
            Node::Gate {
                owner,
                schema,
                command,
                timeout,
                ..
            } => {
                match (owner, schema) {
                    (None, _) => out.push(issue(
                        Some(id),
                        format!("The gate “{}” has no owner.", n.name()),
                    )),
                    (Some(Owner::Agent { .. }), GateSchema::Hitl | GateSchema::Hotl) => {
                        out.push(issue(
                            Some(id),
                            format!(
                                "The gate “{}” is {}: the owner is a person (you), not an agent.",
                                n.name(),
                                schema.as_str()
                            ),
                        ))
                    }
                    (Some(Owner::Agent { agent_id }), GateSchema::Command)
                        if agent_id.trim().is_empty() =>
                    {
                        out.push(issue(
                            Some(id),
                            format!("The gate “{}” has an owner without a name.", n.name()),
                        ))
                    }
                    _ => {}
                }
                let cmd = command.as_deref().map(str::trim).unwrap_or("");
                if *schema == GateSchema::Command && cmd.is_empty() {
                    out.push(issue(
                        Some(id),
                        format!("The COMMAND gate “{}” has no command.", n.name()),
                    ));
                }
                if *schema != GateSchema::Command && !cmd.is_empty() {
                    out.push(issue(
                        Some(id),
                        format!(
                            "The gate “{}” has a command but is {}: only COMMAND gates run commands.",
                            n.name(),
                            schema.as_str()
                        ),
                    ));
                }
                if *timeout == Some(0) {
                    out.push(issue(
                        Some(id),
                        format!("The timeout of the gate “{}” is zero.", n.name()),
                    ));
                }
                if timeout.is_some_and(|t| t > MAX_GATE_TIMEOUT_SECS) {
                    out.push(issue(
                        Some(id),
                        format!("The timeout of the gate “{}” is over 7 days.", n.name()),
                    ));
                }
            }
        }
    }
    let ids: HashSet<&str> = p.nodes.iter().map(|n| n.id()).collect();
    let mut edges = HashSet::new();
    for e in &p.edges {
        for end in [&e.from, &e.to] {
            if !ids.contains(end.as_str()) {
                out.push(issue(
                    Some(end),
                    format!("An arrow leads to “{end}”, which is not a node of the pipeline."),
                ));
            }
        }
        if e.from == e.to {
            out.push(issue(
                Some(&e.from),
                format!("“{}” cannot hand off to or challenge itself.", e.from),
            ));
        }
        if !edges.insert((e.from.as_str(), e.to.as_str(), e.kind)) {
            out.push(issue(
                Some(&e.from),
                format!("Repeated arrow: {} → {}.", e.from, e.to),
            ));
        }
        if e.kind == EdgeKind::Challenge {
            let gate_end = [&e.from, &e.to]
                .into_iter()
                .any(|x| p.node(x).is_some_and(|n| n.is_gate()));
            if gate_end {
                out.push(issue(
                    Some(&e.from),
                    format!(
                        "The challenge {} → {} touches a gate: only steps are challenged.",
                        e.from, e.to
                    ),
                ));
            }
        }
    }
    if let Some(cycle) = handoff_cycle(p) {
        out.push(issue(
            Some(&cycle[0]),
            format!("The handoffs form a cycle: {}.", cycle.join(" → ")),
        ));
    }
    out
}

/// Problems of the declared states (T22e): unknown ids, duplicates, unreachable states. They are
/// **warnings**: they never block saving or starting a run.
pub fn validate_states(p: &Pipeline) -> Vec<Issue> {
    let mut out = vec![];
    let declared = |n: &Node| {
        let (f, t) = n.states();
        f.is_some() || t.is_some() || n.on_reject().is_some()
    };
    if p.states.is_empty() {
        for n in p.nodes.iter().filter(|n| declared(n)) {
            out.push(issue(
                Some(n.id()),
                format!(
                    "“{}” names states, but the pipeline declares none: they are ignored.",
                    n.name()
                ),
            ));
        }
        return out;
    }
    let mut ids = HashSet::new();
    for s in &p.states {
        if s.id.trim().is_empty() {
            out.push(issue(None, "A state has no id.".into()));
        } else if !ids.insert(s.id.as_str()) {
            out.push(issue(
                None,
                format!("Two states with the same id “{}”.", s.id),
            ));
        }
    }
    for n in &p.nodes {
        let (f, t) = n.states();
        for (what, v) in [("from", f), ("to", t), ("onReject", n.on_reject())] {
            if let Some(v) = v {
                if !ids.contains(v) {
                    out.push(issue(
                        Some(n.id()),
                        format!("“{}”: {what} “{v}” is not a declared state.", n.name()),
                    ));
                }
            }
        }
    }
    // Reachable from the first state; a transition without `from` may fire from anywhere.
    let mut reached: HashSet<&str> = HashSet::new();
    reached.insert(p.states[0].id.as_str());
    loop {
        let before = reached.len();
        for n in &p.nodes {
            let (f, t) = n.states();
            if f.is_none_or(|f| reached.contains(f)) {
                reached.extend(t);
                reached.extend(n.on_reject());
            }
        }
        if reached.len() == before {
            break;
        }
    }
    for s in &p.states {
        if !s.id.trim().is_empty() && !reached.contains(s.id.as_str()) {
            let name = if s.label.trim().is_empty() {
                &s.id
            } else {
                &s.label
            };
            out.push(issue(
                None,
                format!(
                    "The state “{name}” cannot be reached from “{}”.",
                    p.states[0].id
                ),
            ));
        }
    }
    out
}

fn validate_actor(id: &str, actor: &Actor, known: &Known, out: &mut Vec<Issue>) {
    match actor {
        Actor::Agent { agent_id } | Actor::Sub { agent_id, .. } => {
            if agent_id.trim().is_empty() {
                out.push(issue(
                    Some(id),
                    format!("The step “{id}” does not say who does it."),
                ));
            } else if let Some(list) = &known.agents {
                if !list.iter().any(|a| a == agent_id) {
                    out.push(issue(
                        Some(id),
                        format!("The agent “{agent_id}” is not in this folder."),
                    ));
                }
            }
            if let Actor::Sub { name, .. } = actor {
                if name.trim().is_empty() {
                    out.push(issue(
                        Some(id),
                        format!("The sub-agent of the step “{id}” has no name."),
                    ));
                }
            }
        }
        Actor::Bot { bot_id } => {
            if bot_id.trim().is_empty() {
                out.push(issue(
                    Some(id),
                    format!("The step “{id}” does not say which bot."),
                ));
            } else if let Some(list) = &known.bots {
                if !list.iter().any(|b| b.eq_ignore_ascii_case(bot_id)) {
                    out.push(issue(
                        Some(id),
                        format!("The bot “{bot_id}” does not exist (or was deleted)."),
                    ));
                }
            }
        }
    }
}

/// A cycle in the handoffs, if any (challenges may go backwards: they do not count).
pub fn handoff_cycle(p: &Pipeline) -> Option<Vec<String>> {
    let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in p.edges.iter().filter(|e| e.kind == EdgeKind::Handoff) {
        next.entry(e.from.as_str()).or_default().push(e.to.as_str());
    }
    // 0 = never seen, 1 = on the stack, 2 = closed.
    let mut mark: HashMap<&str, u8> = HashMap::new();
    let mut stack: Vec<&str> = vec![];
    fn visit<'a>(
        n: &'a str,
        next: &HashMap<&'a str, Vec<&'a str>>,
        mark: &mut HashMap<&'a str, u8>,
        stack: &mut Vec<&'a str>,
    ) -> Option<Vec<String>> {
        mark.insert(n, 1);
        stack.push(n);
        for m in next.get(n).into_iter().flatten() {
            match mark.get(m).copied().unwrap_or(0) {
                1 => {
                    let start = stack.iter().position(|x| x == m).unwrap_or(0);
                    let mut cyc: Vec<String> =
                        stack[start..].iter().map(|s| s.to_string()).collect();
                    cyc.push(m.to_string());
                    return Some(cyc);
                }
                0 => {
                    if let Some(c) = visit(m, next, mark, stack) {
                        return Some(c);
                    }
                }
                _ => {}
            }
        }
        stack.pop();
        mark.insert(n, 2);
        None
    }
    for n in &p.nodes {
        if mark.get(n.id()).copied().unwrap_or(0) == 0 {
            if let Some(c) = visit(n.id(), &next, &mut mark, &mut stack) {
                return Some(c);
            }
        }
    }
    None
}

/// The nodes in handoff order (challenges do not count); on ties, the file's order.
pub fn order(p: &Pipeline) -> Vec<String> {
    let mut indeg: HashMap<&str, usize> = p.nodes.iter().map(|n| (n.id(), 0)).collect();
    let hand: Vec<&Edge> = p
        .edges
        .iter()
        .filter(|e| {
            e.kind == EdgeKind::Handoff
                && indeg.contains_key(e.from.as_str())
                && indeg.contains_key(e.to.as_str())
        })
        .collect();
    for e in &hand {
        *indeg.entry(e.to.as_str()).or_default() += 1;
    }
    let mut left: Vec<&str> = p.nodes.iter().map(|n| n.id()).collect();
    let mut out = vec![];
    while !left.is_empty() {
        let i = left
            .iter()
            .position(|n| indeg.get(n).copied().unwrap_or(0) == 0)
            .unwrap_or(0);
        let n = left.remove(i);
        out.push(n.to_string());
        for e in hand.iter().filter(|e| e.from == n) {
            if let Some(d) = indeg.get_mut(e.to.as_str()) {
                *d = d.saturating_sub(1);
            }
        }
    }
    out
}

/* ---------- questions.md ---------- */

/// A blocking question: it always has a default and blocks a node until you answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub default: String,
    /// The node that stays still until there is an answer.
    #[serde(default)]
    pub blocks: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// ISO 8601.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<String>,
}

impl Question {
    pub fn open(&self) -> bool {
        self.answer
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    }

    pub fn kept_default(&self) -> bool {
        self.answer.as_deref().map(str::trim) == Some(self.default.trim())
    }
}

/// `questions.md`: the text before the first question stays as it is; each question is (the keys are
/// a file format and are written in Italian; the English ones are read too)
///
/// ```text
/// ## q1 · One database per user, or a single one?
/// - blocca: ops
/// - default: A single one, with tenant_id.
/// - risposta: A single one.
/// - risposta il: 2026-12-06T10:00:00.000Z
/// ```
///
/// Lines that are not keys are added to the question's text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestionsDoc {
    pub preamble: String,
    pub questions: Vec<Question>,
}

pub fn parse_questions(text: &str) -> QuestionsDoc {
    let mut doc = QuestionsDoc::default();
    let mut cur: Option<Question> = None;
    let mut pre = vec![];
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            if let Some(q) = cur.take() {
                doc.questions.push(q);
            }
            let h = h.trim();
            let (id, rest) = match h.find(|c: char| c.is_whitespace() || c == ':' || c == '·') {
                Some(i) => (&h[..i], &h[i..]),
                None => (h, ""),
            };
            let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '·');
            cur = Some(Question {
                id: id.trim().to_string(),
                text: rest.trim().to_string(),
                default: String::new(),
                blocks: String::new(),
                answer: None,
                answered_at: None,
            });
            continue;
        }
        let Some(q) = cur.as_mut() else {
            pre.push(line);
            continue;
        };
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let kv = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "));
        let mut used = false;
        if let Some(kv) = kv {
            if let Some((k, v)) = kv.split_once(':') {
                let v = v.trim().to_string();
                used = true;
                match k.trim().to_lowercase().as_str() {
                    // The questions.md keys are a file format (kept in Italian when written);
                    // the English ones are read too.
                    "blocca" | "blocks" => q.blocks = v,
                    "default" => q.default = v,
                    "risposta" | "answer" => q.answer = (!v.is_empty()).then_some(v),
                    "risposta il" | "risposto il" | "answered at" => {
                        q.answered_at = (!v.is_empty()).then_some(v)
                    }
                    _ => used = false,
                }
            }
        }
        if !used {
            if !q.text.is_empty() {
                q.text.push(' ');
            }
            q.text.push_str(t);
        }
    }
    if let Some(q) = cur.take() {
        doc.questions.push(q);
    }
    doc.preamble = pre.join("\n").trim_end().to_string();
    doc
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn render_questions(doc: &QuestionsDoc) -> String {
    let mut out = String::new();
    if doc.preamble.trim().is_empty() {
        out.push_str("# Domande bloccanti\n\nOgni domanda ha un default e ferma un passo finché non rispondi (o tieni il default).\n");
    } else {
        out.push_str(doc.preamble.trim_end());
        out.push('\n');
    }
    for q in &doc.questions {
        out.push_str(&format!("\n## {} · {}\n", q.id, one_line(&q.text)));
        out.push_str(&format!("- blocca: {}\n", one_line(&q.blocks)));
        out.push_str(&format!("- default: {}\n", one_line(&q.default)));
        out.push_str(&format!(
            "- risposta: {}\n",
            one_line(q.answer.as_deref().unwrap_or(""))
        ));
        if let Some(at) = &q.answered_at {
            out.push_str(&format!("- risposta il: {at}\n"));
        }
    }
    out
}

/// Problems of the questions with respect to the pipeline (a `blocca` that does not exist, duplicate ids).
pub fn validate_questions(p: &Pipeline, qs: &[Question]) -> Vec<Issue> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for q in qs {
        if q.id.is_empty() || !seen.insert(q.id.clone()) {
            out.push(issue(
                None,
                format!("questions.md: id “{}” empty or repeated.", q.id),
            ));
        }
        if p.node(&q.blocks).is_none() {
            out.push(issue(
                None,
                format!(
                    "questions.md: the question {} blocks “{}”, which is not a node of the pipeline.",
                    q.id, q.blocks
                ),
            ));
        }
        if q.default.trim().is_empty() {
            out.push(issue(
                None,
                format!("questions.md: the question {} has no default.", q.id),
            ));
        }
    }
    out
}
