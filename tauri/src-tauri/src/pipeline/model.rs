//! Il formato di una pipeline (piano §5.5, spec T7): `.cortex/pipelines/<id>/pipeline.json` nel
//! progetto, accanto a `spec.md` (specifica viva) e `questions.md` (domande bloccanti con default).
//! Una pipeline è un **grafo di passi di agenti**, non una CI: frecce di consegna (`handoff`: chi
//! legge l'uscita di chi) e di sfida (`challenge`: chi mette in discussione chi), cancelli con un
//! proprietario e uno schema (HITL, HOTL, COMMAND).
//!
//! Qui: tipi, validazione (niente cicli di consegna, cancelli con proprietario, riferimenti
//! esistenti), ordine di consegna e lettura/scrittura di `questions.md`.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const PIPELINES_DIR: &str = ".cortex/pipelines";
pub const PIPELINE_FILE: &str = "pipeline.json";
pub const SPEC_FILE: &str = "spec.md";
pub const QUESTIONS_FILE: &str = "questions.md";
pub const PIPELINE_VERSION: i64 = 1;
/// HOTL senza `timeout`: passa dopo 30 minuti se nessuno interviene.
pub const DEFAULT_HOTL_SECS: u64 = 30 * 60;
/// Timeout più lungo accettato per un cancello: 7 giorni.
pub const MAX_GATE_TIMEOUT_SECS: u64 = 7 * 24 * 60 * 60;
/// COMMAND senza `timeout`: fermato dopo 10 minuti (e il cancello è respinto).
pub const DEFAULT_COMMAND_SECS: u64 = 10 * 60;
/// Budget predefinito: turni di agente per giro = passi × questo (le correzioni dopo una sfida contano).
pub const DEFAULT_STEP_FACTOR: u32 = 3;
pub const DEFAULT_MAX_MINUTES: u32 = 120;

/// Chi esegue un passo: un agente della cartella, un bot di Cortex, un sotto-agente di un agente.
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
    /// Come si legge nella linea del tempo: «agente planner», «bot <id>».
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
    /// Decide una persona: senza il suo sì non si passa.
    #[serde(rename = "HITL")]
    Hitl,
    /// Una persona guarda e può intervenire; se nessuno interviene entro il timeout, passa.
    #[serde(rename = "HOTL")]
    Hotl,
    /// Decide un comando: passa se esce 0.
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

/// `IN`: il cancello sta **nel** giro (chi viene dopo aspetta). `ON`: lo guarda **da sopra** (chi
/// viene dopo parte subito; un no ferma comunque il giro).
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
            Owner::User => "tu".into(),
            Owner::Agent { agent_id } => agent_id.clone(),
        }
    }
}

/// Che cosa può fare un passo: leggere (predefinito) o anche modificare file (solo in un worktree).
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

/// Un controllo dichiarato su un passo (`IN` prima di partire, `ON` sull'uscita): entra nel prompt.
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
    },
    Gate {
        id: String,
        #[serde(default)]
        label: String,
        /// Facoltativo nel file solo per poter dire «manca il proprietario» invece di un errore
        /// di formato: la validazione lo esige.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<Owner>,
        schema: GateSchema,
        #[serde(default)]
        control: Control,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        rule: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        /// Secondi: HOTL = quanto aspettare prima di passare; COMMAND = durata massima del comando.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout: Option<u64>,
    },
}

impl Node {
    /// Un passo che può cambiare file: `edit`, oppure affidato a un bot.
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

    /// Il nome da mostrare: l'agente (o il bot) per un passo, l'etichetta per un cancello.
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

/// Budget di un giro (piano §8: costi e durata dei giri reali).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// Turni di agente al massimo (passi + correzioni dopo le sfide). Predefinito: passi × 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<u32>,
    /// Durata massima del giro in minuti (attese ai cancelli comprese). Predefinito: 120.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_minutes: Option<u32>,
}

impl Budget {
    fn is_default(&self) -> bool {
        self.max_steps.is_none() && self.max_minutes.is_none()
    }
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
    /// Come parte, a parole («a mano», «un bot che la propone»): le pipeline non hanno orari in v1.
    #[serde(default)]
    pub trigger: String,
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Budget::is_default")]
    pub budget: Budget,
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

    /// Chi consegna a `id`.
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

    /// Qualche passo modifica file: il giro ha bisogno di un worktree.
    /// Qualche passo può cambiare file: un passo `edit`, o un bot (lavora con i permessi suoi, che
    /// possono includere i file del progetto). Allora ogni COMMAND aspetta il tuo sì.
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

    /// I comandi dei cancelli COMMAND (da mostrare prima di avviare o accettare).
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
    /// Il nodo (o `null` per la pipeline intera).
    pub node: Option<String>,
    pub message: String,
}

fn issue(node: Option<&str>, message: String) -> Issue {
    Issue {
        node: node.map(String::from),
        message,
    }
}

/// Un id di pipeline: lettere minuscole, cifre e trattini (è anche il nome della cartella).
pub fn valid_pipeline_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Un id di nodo: lettere, cifre, `-` e `_` (finisce nei nomi dei file del giro).
pub fn valid_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Un id di pipeline da un nome: «Fonderia: Cloudflare» → `fonderia-cloudflare`.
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

/// Che cosa c'è nella cartella (dalla mappa di T6) e quali bot esistono: se presenti, un passo che
/// cita un agente o un bot che non c'è è un errore.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub agents: Option<Vec<String>>,
    pub bots: Option<Vec<String>>,
}

/// I problemi che impediscono di salvare o di avviare la pipeline. Vuoto = valida.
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

/// Un giro nelle consegne, se c'è (le sfide possono tornare indietro: non contano).
pub fn handoff_cycle(p: &Pipeline) -> Option<Vec<String>> {
    let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in p.edges.iter().filter(|e| e.kind == EdgeKind::Handoff) {
        next.entry(e.from.as_str()).or_default().push(e.to.as_str());
    }
    // 0 = mai visto, 1 = sulla pila, 2 = chiuso.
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

/// I nodi in ordine di consegna (le sfide non contano); a pari merito, l'ordine del file.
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

/// Una domanda bloccante: ha sempre un default e blocca un nodo finché non rispondi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub default: String,
    /// Il nodo che resta fermo finché non c'è una risposta.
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

/// `questions.md`: il testo prima della prima domanda resta com'è; ogni domanda è
///
/// ```text
/// ## q1 · Un database per utente, o uno solo?
/// - blocca: ops
/// - default: Uno solo, con tenant_id.
/// - risposta: Uno solo.
/// - risposta il: 2026-12-06T10:00:00.000Z
/// ```
///
/// Le righe che non sono chiavi si aggiungono al testo della domanda.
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

/// Problemi delle domande rispetto alla pipeline (un `blocca` che non esiste, id doppi).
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
