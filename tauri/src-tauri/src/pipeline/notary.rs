//! Il registro del notaio di un giro: `runs/<runId>/notary.jsonl`, una voce per riga, ognuna con
//! l'hash della precedente (`prevHash`) e il suo (`hash` = SHA-256 della voce senza `hash`, in
//! JSON compatto con i campi in ordine fisso). La prima voce ha `prevHash` = 64 zeri.
//!
//! `verify` rilegge il file e dice dove la catena si rompe: una voce alterata (l'hash non torna),
//! tolta o spostata (`seq` o `prevHash` non tornano), illeggibile.

use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const NOTARY_FILE: &str = "notary.jsonl";
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotaryKind {
    /// Il giro parte, finisce, si ferma.
    Giro,
    Passo,
    Cancello,
    Sfida,
    /// Una domanda di questions.md che sblocca un passo (risposta o default).
    Domanda,
    /// «Dove siamo»: il giro aspetta (un cancello, una domanda).
    Dove,
}

/// Una richiesta accettata o respinta (un cancello, una risposta, una sfida).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Accettata,
    Respinta,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaryEntry {
    pub seq: u64,
    /// ISO 8601 al millisecondo.
    pub at: String,
    pub kind: NotaryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// Esito del passo o del cancello (`fatto`, `fallito`, `approvato`, `esce 0`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// Chi: `tu`, `agente X`, `bot <id>`, `comando`, `Cortex`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub text: String,
    pub prev_hash: String,
    pub hash: String,
}

/// Ciò che si aggiunge: il resto (seq, ora, catena) lo mette il registro.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub kind: Option<NotaryKind>,
    pub node_id: Option<String>,
    pub outcome: Option<String>,
    pub verdict: Option<Verdict>,
    pub by: Option<String>,
    pub text: String,
}

impl Draft {
    pub fn new(kind: NotaryKind, text: impl Into<String>) -> Self {
        Draft {
            kind: Some(kind),
            text: text.into(),
            ..Default::default()
        }
    }
    pub fn node(mut self, id: &str) -> Self {
        self.node_id = Some(id.into());
        self
    }
    pub fn outcome(mut self, o: &str) -> Self {
        self.outcome = Some(o.into());
        self
    }
    pub fn verdict(mut self, v: Verdict) -> Self {
        self.verdict = Some(v);
        self
    }
    pub fn by(mut self, b: &str) -> Self {
        self.by = Some(b.into());
        self
    }
}

/// I campi che entrano nell'hash, in ordine fisso (non dipende da come è scritto il file).
#[derive(Serialize)]
struct Body<'a> {
    seq: u64,
    at: &'a str,
    kind: NotaryKind,
    node_id: &'a Option<String>,
    outcome: &'a Option<String>,
    verdict: &'a Option<Verdict>,
    by: &'a Option<String>,
    text: &'a str,
    prev_hash: &'a str,
}

pub fn hash_of(e: &NotaryEntry) -> String {
    let body = Body {
        seq: e.seq,
        at: &e.at,
        kind: e.kind,
        node_id: &e.node_id,
        outcome: &e.outcome,
        verdict: &e.verdict,
        by: &e.by,
        text: &e.text,
        prev_hash: &e.prev_hash,
    };
    let json = serde_json::to_vec(&body).unwrap_or_default();
    let digest = Sha256::digest(&json);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Chi scrive il registro di un giro: tiene `seq` e l'ultimo hash (un solo scrittore per giro).
pub struct NotaryWriter {
    path: PathBuf,
    seq: u64,
    last: String,
    /// Le voci scritte (per la vista del giro senza rileggere il file).
    pub entries: Vec<NotaryEntry>,
}

impl NotaryWriter {
    pub fn new(path: PathBuf) -> Self {
        NotaryWriter {
            path,
            seq: 0,
            last: GENESIS.into(),
            entries: vec![],
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Aggiunge una voce (`append` + `fsync`). `at` = ISO 8601.
    pub fn append(&mut self, d: Draft, at: String) -> CortexResult<NotaryEntry> {
        let mut e = NotaryEntry {
            seq: self.seq + 1,
            at,
            kind: d.kind.unwrap_or(NotaryKind::Passo),
            node_id: d.node_id,
            outcome: d.outcome,
            verdict: d.verdict,
            by: d.by,
            text: d.text,
            prev_hash: self.last.clone(),
            hash: String::new(),
        };
        e.hash = hash_of(&e);
        let mut line = serde_json::to_vec(&e)
            .map_err(|err| CortexError::InvalidData(format!("voce del notaio: {err}")))?;
        line.push(b'\n');
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|err| CortexError::io("registro del notaio", &err))?;
        f.write_all(&line)
            .and_then(|_| f.sync_data())
            .map_err(|err| CortexError::io("registro del notaio", &err))?;
        self.seq = e.seq;
        self.last = e.hash.clone();
        self.entries.push(e.clone());
        Ok(e)
    }
}

/// Esito della verifica della catena.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaryCheck {
    pub ok: bool,
    pub entries: u64,
    /// Numero (da 1) della prima voce che non torna.
    pub broken_at: Option<u64>,
    pub problem: Option<String>,
}

/// L'ultima voce scritta da Cortex, tenuta fuori dal repo (nei dati dell'app): la catena da sola non
/// vede una riscrittura completa (hash ricalcolati) né un taglio delle ultime voci; l'ancora sì.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub seq: u64,
    pub hash: String,
}

/// Confronta l'esito della catena con l'ancora. `None` = nessuna ancora per questo giro (giro fatto
/// altrove o prima delle ancore): la catena torna, ma lo si dice.
pub fn with_anchor(
    check: NotaryCheck,
    entries: &[NotaryEntry],
    anchor: Option<&Anchor>,
) -> NotaryCheck {
    if !check.ok {
        return check;
    }
    let Some(a) = anchor else {
        return NotaryCheck {
            problem: Some(
                "Nessuna ancora in Cortex per questo giro: la catena torna, ma una riscrittura completa non si vedrebbe."
                    .into(),
            ),
            ..check
        };
    };
    match entries.last() {
        Some(last) if last.seq == a.seq && last.hash == a.hash => check,
        _ => NotaryCheck {
            ok: false,
            entries: check.entries,
            broken_at: Some(a.seq.min(check.entries + 1).max(1)),
            problem: Some(format!(
                "Il registro non corrisponde all'ancora che Cortex tiene fuori dal repo (voce {}): è stato riscritto o tagliato.",
                a.seq
            )),
        },
    }
}

/// Le voci leggibili (quelle rotte si saltano: per vederle c'è `verify`).
pub fn read(path: &Path) -> Vec<NotaryEntry> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn verify(path: &Path) -> NotaryCheck {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return NotaryCheck {
                ok: true,
                entries: 0,
                broken_at: None,
                problem: None,
            }
        }
        Err(e) => {
            return NotaryCheck {
                ok: false,
                entries: 0,
                broken_at: Some(1),
                problem: Some(format!("Registro illeggibile: {e}")),
            }
        }
    };
    verify_text(&text)
}

pub fn verify_text(text: &str) -> NotaryCheck {
    let mut prev = GENESIS.to_string();
    let mut n = 0u64;
    let broken = |n: u64, p: String| NotaryCheck {
        ok: false,
        entries: n.saturating_sub(1),
        broken_at: Some(n),
        problem: Some(p),
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        n += 1;
        let e: NotaryEntry = match serde_json::from_str(line) {
            Ok(e) => e,
            Err(_) => return broken(n, format!("La voce {n} è illeggibile.")),
        };
        if e.seq != n {
            return broken(
                n,
                format!(
                    "La voce {n} porta il numero {}: una voce è stata tolta, aggiunta o spostata.",
                    e.seq
                ),
            );
        }
        if e.prev_hash != prev {
            return broken(
                n,
                format!("La voce {n} non si aggancia alla precedente: la catena è stata cambiata."),
            );
        }
        if hash_of(&e) != e.hash {
            return broken(
                n,
                format!("La voce {n} è stata alterata: il suo hash non torna."),
            );
        }
        prev = e.hash;
    }
    NotaryCheck {
        ok: true,
        entries: n,
        broken_at: None,
        problem: None,
    }
}
