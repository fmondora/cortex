//! Il dettaglio di un agente (Configurazione, Memorie, Provenienza) e la sua modifica a mano.
//! «Usato da» e «Giri recenti» li aggiunge chi chiama (servono chat, bot e Sessioni dell'app).
//!
//! Memorie: i file nel repo dichiarati dall'agente con `memory:` nel frontmatter — `project` →
//! `.claude/agent-memory/<nome>/`, `local` → `.claude/agent-memory-local/<nome>/` (convenzione di
//! Claude Code, *da verificare*), oppure un percorso nel repo. `user` sta in `~/.claude/`: non si
//! legge in v1.

use super::confined::{join, Confined, Places};
use super::frontmatter;
use super::scan::{self, ScanOptions};
use super::*;
use crate::error::{CortexError, CortexResult};
use crate::files::doc::{self, WriteOutcome};
use std::path::Path;

/// File di un agente letti al massimo (oltre: non modificabile qui).
pub const MAX_AGENT_FILE: usize = 256 * 1024;
const MAX_MEMORIES: usize = 500;

/// L'agente `rel` fra quelli della mappa (anche dalla cache dei plugin, se `opts.plugins_dir`).
fn find_agent(root: &Path, rel: &str, opts: &ScanOptions) -> CortexResult<(Places, AgentDef)> {
    let c = Places::open(root, opts.plugins_dir.as_deref())?;
    let map = scan::scan_with(&c, "", opts);
    let rel = rel.trim_matches('/');
    let a = map
        .agents
        .into_iter()
        .find(|a| a.path == rel)
        .ok_or_else(|| CortexError::NotFound("Questo agente non c'è più.".into()))?;
    Ok((c, a))
}

fn memory_lines(c: &Confined, rel: &str, out: &mut Vec<AgentMemory>) {
    let Some(text) = c.read_text(rel, MAX_AGENT_FILE) else {
        return;
    };
    let (_, body) = frontmatter::parse(&text);
    let offset = text.replace("\r\n", "\n").lines().count() - body.lines().count();
    for (i, l) in body.lines().enumerate() {
        let t = l.trim();
        if t.is_empty() || t.starts_with('#') || t == "---" {
            continue;
        }
        let t = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .unwrap_or(t);
        if out.len() >= MAX_MEMORIES {
            return;
        }
        out.push(AgentMemory {
            path: rel.to_string(),
            line: (offset + i + 1) as u32,
            text: t.to_string(),
        });
    }
}

fn memory_dir(c: &Confined, dir: &str, out: &mut Vec<AgentMemory>) {
    for e in c.read_dir(dir) {
        let rel = join(dir, &e.name);
        if e.is_file && e.name.to_lowercase().ends_with(".md") {
            memory_lines(c, &rel, out);
        }
    }
}

/// Memorie dell'agente e, se mancano, il perché.
pub fn memories(c: &Confined, a: &AgentDef) -> (Vec<AgentMemory>, Option<String>) {
    let mut out = vec![];
    let name = a.name.trim();
    let decl = a.memory.as_deref().map(str::trim).unwrap_or("");
    let safe_name = !name.is_empty() && !name.contains('/') && name != ".." && name != ".";
    match decl {
        "user" => {
            return (
                out,
                Some(format!(
                    "Memoria dell'utente (~/.claude/agent-memory/{name}/): fuori dal progetto, non si legge."
                )),
            )
        }
        "project" | "local" | "" => {
            if safe_name {
                let base = if decl == "local" {
                    ".claude/agent-memory-local"
                } else {
                    ".claude/agent-memory"
                };
                memory_dir(c, &join(base, name), &mut out);
            }
        }
        p => {
            let p = p.trim_start_matches("./");
            if c.is_dir(p) {
                memory_dir(c, p, &mut out);
            } else if c.is_file(p) {
                memory_lines(c, p, &mut out);
            } else {
                return (
                    out,
                    Some(format!("«{p}» non c'è nel progetto (o porta fuori).")),
                );
            }
        }
    }
    let note = out.is_empty().then(|| {
        if decl.is_empty() {
            "Nessuna memoria: questo agente riparte da zero a ogni giro.".to_string()
        } else {
            "Memoria dichiarata, ancora vuota.".to_string()
        }
    });
    (out, note)
}

/// Il dettaglio senza «Usato da» e «Giri recenti».
pub fn read_agent(
    root: &Path,
    rel: &str,
    opts: &ScanOptions,
    writable: bool,
) -> CortexResult<AgentDetail> {
    let (c, agent) = find_agent(root, rel, opts)?;
    let size = c.size(&agent.path).unwrap_or(0) as usize;
    let raw = c
        .read_text(&agent.path, MAX_AGENT_FILE)
        .ok_or_else(|| CortexError::NotFound("Questo agente non c'è più.".into()))?;
    let bytes = c
        .resolve(&agent.path)
        .and_then(|p| std::fs::read(p).ok())
        .unwrap_or_default();
    let (fm, _) = frontmatter::parse(&raw);
    let fields = fm
        .fields
        .iter()
        .map(|(k, v)| FmField {
            key: k.clone(),
            value: v.text(),
        })
        .collect();
    // Le memorie di progetto stanno nel progetto, anche per un agente di plugin.
    let (memories, memory_note) = memories(&c.project, &agent);
    let provenance = match &agent.plugin {
        Some(id) => {
            let (name, market) = id.rsplit_once('@').unwrap_or((id.as_str(), ""));
            Provenance {
                kind: "plugin".into(),
                path: agent.path.clone(),
                plugin: Some(name.to_string()),
                marketplace: (!market.is_empty()).then(|| market.to_string()),
                origin: agent.origin,
                location: agent.location,
            }
        }
        None => Provenance {
            kind: "repo".into(),
            path: agent.path.clone(),
            plugin: None,
            marketplace: None,
            origin: agent.origin,
            location: agent.location,
        },
    };
    Ok(AgentDetail {
        editable: writable && agent.plugin.is_none() && size <= MAX_AGENT_FILE,
        hash: doc::hash(&bytes),
        agent,
        raw,
        fields,
        memories,
        memory_note,
        provenance,
        used_by: vec![],
        runs: vec![],
    })
}

/// Salva il file grezzo di un agente del repo. `expected`: l'impronta letta. File cambiato su
/// disco → `Conflict` e niente scritto (il banner lo dice); sparito → `Missing`.
pub fn write_agent(
    root: &Path,
    rel: &str,
    text: &str,
    expected: &str,
    bot: bool,
) -> CortexResult<WriteOutcome> {
    // Solo agenti del repo: la cache dei plugin non si legge (né si scrive) da qui.
    let opts = ScanOptions {
        bot,
        ..ScanOptions::default()
    };
    let (_, agent) = find_agent(root, rel, &opts)?;
    if agent.plugin.is_some() {
        return Err(CortexError::NotAvailable(
            "L'agente viene da un plugin: si modifica nel plugin.".into(),
        ));
    }
    if text.len() > MAX_AGENT_FILE {
        return Err(CortexError::InvalidData(
            "Testo troppo lungo per un agente.".into(),
        ));
    }
    let (content, _) = doc::read(root, &agent.path)?;
    let format = doc::TextFormat {
        encoding: content.encoding,
        bom: content.bom,
        newline: content.newline,
    };
    doc::write(root, &agent.path, text, Some(expected), format)
}
