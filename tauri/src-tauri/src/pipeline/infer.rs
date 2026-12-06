//! «Leggi con l'AI» (spec T7, `pipeline/infer.rs`): l'inventario degli agenti di una cartella
//! (dalla mappa di T6, più i bot abilitati sul progetto) e un turno di agente **in sola lettura**
//! che propone una pipeline in JSON. Il risultato è una **proposta**: si valida sempre (la UI
//! accende Accetta solo se è valida) e **non cambia gli id esistenti** (agenti, pipeline, nodi).

use super::model::{self, Actor, EdgeKind, GateSchema, Issue, Known, Node, Pipeline, Question};
use super::run::{Executor, StopToken, TurnJob};
use crate::agentic::{AgenticMap, Location, Origin};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// Un agente (o un bot) dell'inventario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryItem {
    /// L'id da usare nella pipeline: il nome dell'agente, o l'UUID del bot.
    pub id: String,
    /// `agent` o `bot`.
    pub kind: String,
    pub name: String,
    pub path: String,
    pub description: String,
    pub model: Option<String>,
    pub tools: Vec<String>,
    pub plugin: Option<String>,
    /// Repo o marketplace (T9): da dove viene, non dove gira.
    #[serde(default)]
    pub origin: Origin,
    /// Dove gira: gli agenti letti dal disco (repo o plugin installati) sono locali.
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

/// Avanzamento della lettura (Channel di `infer_pipeline`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "stage",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum InferProgress {
    /// Un file della mappa che entra nell'inventario.
    Reading {
        path: String,
        done: u32,
        total: u32,
    },
    /// L'agente sta leggendo e proponendo.
    Asking,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    /// I file letti per l'inventario (istruzioni, agenti, comandi, skill, MCP).
    pub read: Vec<String>,
    pub inventory: Vec<InventoryItem>,
    pub pipeline: Option<Pipeline>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default)]
    pub questions: Vec<Question>,
    /// Debolezze trovate: quelle dell'AI più i controlli di Cortex.
    pub weaknesses: Vec<String>,
    pub note: String,
    /// Problemi di validazione: con almeno uno, Accetta resta spento.
    pub issues: Vec<Issue>,
    pub valid: bool,
    /// La proposta aggiorna una pipeline che c'è già (stesso id): i suoi id restano.
    pub updates: Option<String>,
    /// Id cambiati da Cortex per non toccare quelli esistenti: `(proposto, tenuto)`.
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
    // A parità di nome vale il primo (il repo prima dei plugin), come nei giri.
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

/// Il prompt del turno: inventario, pipeline esistenti, formato richiesto.
pub fn prompt(map: &AgenticMap, inv: &[InventoryItem], existing: &[Pipeline]) -> String {
    let inv_json = serde_json::to_string_pretty(inv).unwrap_or_default();
    let ex: Vec<serde_json::Value> = existing
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id, "name": p.name,
                "nodes": p.nodes.iter().map(|n| serde_json::json!({"id": n.id(), "name": n.name()})).collect::<Vec<_>>()
            })
        })
        .collect();
    let instructions: Vec<&str> = map.instructions.iter().map(|i| i.path.as_str()).collect();
    format!(
        "Leggi con l'AI · proposta di pipeline\n\n\
Sei in una cartella di progetto ({root}). Leggi le istruzioni ({instr}) e gli agenti elencati qui sotto, poi proponi \
UNA pipeline di cooperazione fra questi agenti: chi consegna a chi (handoff), chi sfida chi (challenge), dove serve \
un cancello (HITL = decide una persona; HOTL = una persona guarda, passa al timeout; COMMAND = un comando che deve uscire 0).\n\n\
Regole:\n\
- Usa SOLO gli agenti dell'inventario, con il loro `id` esatto (actor {{\"type\":\"agent\",\"agentId\":…}} o {{\"type\":\"bot\",\"botId\":…}}).\n\
- Se migliori una pipeline esistente, tieni il suo `id` e gli `id` dei suoi nodi.\n\
- Niente cicli di consegna. Ogni cancello ha un `owner` ({{\"type\":\"user\"}}).\n\
- I passi leggono e basta (\"access\":\"read\"), salvo chi deve scrivere codice (\"access\":\"edit\").\n\
- Elenca le debolezze del sistema agentico che trovi (agenti senza consegne, nessuno che sfida, regole in contraddizione…).\n\n\
Rispondi SOLO con un oggetto JSON, così:\n\
{{\"pipeline\": {{\"id\": \"…\", \"name\": \"…\", \"goal\": \"…\", \"trigger\": \"a mano\", \"nodes\": [{{\"kind\":\"step\",\"id\":\"…\",\"actor\":{{\"type\":\"agent\",\"agentId\":\"…\"}},\"role\":\"…\"}}, {{\"kind\":\"gate\",\"id\":\"…\",\"label\":\"…\",\"owner\":{{\"type\":\"user\"}},\"schema\":\"HITL\",\"rule\":\"…\"}}], \"edges\": [{{\"from\":\"…\",\"to\":\"…\",\"kind\":\"handoff\"}}]}}, \
\"spec\": \"testo di spec.md\", \"questions\": [{{\"id\":\"q1\",\"text\":\"…\",\"default\":\"…\",\"blocks\":\"<id nodo>\"}}], \
\"weaknesses\": [\"…\"], \"note\": \"…\"}}\n\n\
## Inventario\n\n{inv_json}\n\n## Pipeline esistenti\n\n{ex}\n",
        root = map.root,
        instr = if instructions.is_empty() { "nessuna".into() } else { instructions.join(", ") },
        ex = serde_json::to_string_pretty(&ex).unwrap_or_default(),
    )
}

/// Il primo oggetto JSON della risposta (anche dentro un blocco ```json).
pub fn extract_json(text: &str) -> Option<serde_json::Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = t.find('{')?;
    // Dal primo `{`, prova le chiusure dall'ultima indietro.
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

/// Dalla risposta dell'agente alla proposta validata.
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
            message: "L'AI non ha risposto con un JSON: nessuna proposta.".into(),
        });
        prop.note = super::super::chat::stream::truncate(text.trim(), 400);
        return prop;
    };
    let raw: Raw = match serde_json::from_value(v.clone()) {
        Ok(r) => r,
        Err(e) => {
            prop.issues.push(Issue {
                node: None,
                message: format!("La risposta dell'AI non ha il formato atteso: {e}."),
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
            message: "L'AI non ha proposto una pipeline.".into(),
        });
        return prop;
    };
    let mut p: Pipeline = match serde_json::from_value(pv) {
        Ok(p) => p,
        Err(e) => {
            prop.issues.push(Issue {
                node: None,
                message: format!("La pipeline proposta non si legge: {e}."),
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

/// Gli id degli agenti come li scrive l'inventario (maiuscole comprese), i bot anche per nome.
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

/// La chiave «di significato» di un nodo: chi lo fa (passo) o etichetta e schema (cancello).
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

/// Gli id esistenti non cambiano: (1) una pipeline con lo stesso id (o nome) è un aggiornamento e
/// tiene il suo id; i suoi nodi tengono i loro id (stesso agente, o stesso cancello) e un id
/// esistente non passa a un nodo con un altro significato; (2) un id nuovo non prende quello di
/// un'altra pipeline.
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
    // Prima: un id esistente usato per un nodo con un altro significato → id nuovo.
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
    // Poi: un nodo che ha lo stesso significato di uno esistente riprende il suo id.
    let snapshot: Vec<(String, String)> = p
        .nodes
        .iter()
        .map(|n| (n.id().to_string(), meaning(n)))
        .collect();
    for (id, m) in snapshot {
        if let Some(old_id) = old_by_meaning.get(&m) {
            if *old_id != id {
                // Se l'id esistente è ancora occupato da un altro nodo proposto, quello si sposta.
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
    (Some(old.id.clone()), renamed)
}

/// I controlli di Cortex sulla proposta (si aggiungono a quelli dell'AI).
pub fn weaknesses(p: &Pipeline, inv: &[InventoryItem]) -> Vec<String> {
    let mut out = vec![];
    if p.challenges() == 0 && p.steps() > 1 {
        out.push("Nessuna sfida: ogni agente si fida di quello prima.".into());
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
        out.push(
            "Nessun cancello HITL: nessuna persona decide prima che il giro vada avanti.".into(),
        );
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
            "Agenti della cartella che la pipeline non usa: {}.",
            unused.join(", ")
        ));
    }
    let has_edit = p.needs_worktree();
    let has_cmd = !p.commands().is_empty();
    if has_edit && !has_cmd {
        out.push(
            "Passi che modificano file senza un cancello COMMAND (build o prove) dopo.".into(),
        );
    }
    for (id, cmd) in p.commands() {
        out.push(format!(
            "Il cancello «{id}» esegue «{cmd}» nella cartella di lavoro: controllalo prima di accettare."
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
                "Nodi senza consegne né in entrata né in uscita: {}.",
                isolated.join(", ")
            ));
        } else if starts > 1 {
            out.push(format!("Il giro parte da {starts} punti insieme."));
        }
    }
    out
}

/// Il turno dell'agente che propone (sola lettura, nella cartella del progetto).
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
        system: "Sei l'architetto dei sistemi agentici di Cortex. Leggi e basta: non modificare file. Rispondi solo con il JSON richiesto.".into(),
        access: model::Access::Read,
        model: None,
        bot_id: None,
    };
    exec.turn(&job, stop)
}
