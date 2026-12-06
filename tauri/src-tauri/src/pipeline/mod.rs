//! Pipeline di cooperazione agentica (T7, piano §5.5): **non sono CI**. Una pipeline vive nel
//! progetto, in `.cortex/pipelines/<id>/` (`pipeline.json`, `spec.md`, `questions.md`,
//! `runs/<runId>/` con `run.json`, `notary.jsonl`, `consegne/<nodo>.md`), così si versiona col codice.
//!
//! - [`model`]: formato, validazione, ordine, questions.md;
//! - [`run`]: il motore dei giri (passi, cancelli, sfide, domande, budget);
//! - [`notary`]: il registro con la catena di hash;
//! - [`infer`]: «Leggi con l'AI»;
//! - [`exec`]: turni di Claude Code, giri dei bot, comandi.
//!
//! Ogni scrittura nel progetto passa dal cancello della cartella dati (`WriteGate`): in sola
//! lettura non si scrive nessun file, come per le note di T4.

pub mod exec;
pub mod infer;
pub mod model;
pub mod notary;
pub mod run;

use crate::attentions::{Attention, AttentionAction, AttentionKind};
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use model::{Issue, Pipeline, Question};
use run::{Engine, RunRecord, RunStatus, RunView};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Giri mostrati nella pagina di una pipeline.
pub const RUNS_SHOWN: usize = 30;

pub fn hash_bytes(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// `pipeline.json` di una cartella di pipeline.
pub fn load_file(pdir: &Path) -> CortexResult<Pipeline> {
    load_file_hashed(pdir).map(|(p, _)| p)
}

/// La pipeline e l'impronta degli stessi byte letti (una lettura sola: niente corse).
pub fn load_file_hashed(pdir: &Path) -> CortexResult<(Pipeline, String)> {
    let path = pdir.join(model::PIPELINE_FILE);
    let bytes = std::fs::read(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            CortexError::NotFound("Pipeline non trovata.".into())
        } else {
            CortexError::io("lettura di pipeline.json", &e)
        }
    })?;
    let p = serde_json::from_slice(&bytes)
        .map_err(|e| CortexError::InvalidData(format!("pipeline.json non si legge: {e}")))?;
    Ok((p, hash_bytes(&bytes)))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    pub id: String,
    pub name: String,
    pub goal: String,
    pub path: String,
    pub steps: u32,
    pub gates: u32,
    pub challenges: u32,
    pub last_run: Option<RunBrief>,
    /// Cancelli che aspettano te nei giri vivi.
    pub waiting: u32,
    /// `pipeline.json` illeggibile.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunBrief {
    pub id: String,
    pub status: RunStatus,
    pub started_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineView {
    pub id: String,
    pub path: String,
    pub pipeline: Option<Pipeline>,
    /// Impronta di `pipeline.json` (per `save_pipeline`).
    pub hash: Option<String>,
    pub error: Option<String>,
    pub issues: Vec<Issue>,
    pub spec: Option<String>,
    pub spec_path: String,
    pub questions: Vec<Question>,
    pub questions_path: String,
    pub runs: Vec<RunRecord>,
    /// Il giro in corso, o l'ultimo.
    pub current: Option<RunView>,
    /// Gli agenti della cartella (per «agente mancante» sulla lavagna).
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SaveOutcome {
    Saved {
        hash: String,
    },
    /// `pipeline.json` è cambiato su disco dopo che l'hai letto: niente scritto.
    Conflict {
        hash: Option<String>,
    },
    /// La pipeline non è valida: niente scritto.
    Invalid {
        issues: Vec<Issue>,
    },
}

pub struct PipelineService {
    pub gate: Arc<WriteGate>,
    pub engine: Arc<Engine>,
    pub exec: Arc<dyn run::Executor>,
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.to_string_lossy().into_owned())
}

impl PipelineService {
    pub fn new(
        gate: Arc<WriteGate>,
        engine: Arc<Engine>,
        exec: Arc<dyn run::Executor>,
    ) -> Arc<Self> {
        Arc::new(PipelineService { gate, engine, exec })
    }

    fn pdir(root: &Path, id: &str) -> CortexResult<PathBuf> {
        run::checked_pipeline_dir(root, id)
    }

    fn runs_of(&self, pdir: &Path) -> Vec<RunRecord> {
        let engine = Arc::clone(&self.engine);
        run::list_runs(pdir, &move |id| engine.is_live(id), self.gate.writable())
    }

    pub fn list(&self, root: &Path, project_id: &str) -> Vec<PipelineSummary> {
        let mut out = vec![];
        let Ok(rd) = std::fs::read_dir(root.join(model::PIPELINES_DIR)) else {
            return out;
        };
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.path().join(model::PIPELINE_FILE).is_file())
            .filter(|e| run::checked_pipeline_dir(root, &e.file_name().to_string_lossy()).is_ok())
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for pdir in dirs {
            let id = pdir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let path = rel(root, &pdir.join(model::PIPELINE_FILE));
            let runs = self.runs_of(&pdir);
            let last_run = runs.first().map(|r| RunBrief {
                id: r.id.clone(),
                status: r.status,
                started_at: r.started_at.clone(),
            });
            let waiting = self
                .engine
                .live_runs(project_id, &id)
                .iter()
                .filter_map(|r| self.engine.view(r))
                .map(|v| {
                    v.record
                        .nodes
                        .values()
                        .filter(|n| n.state == run::NodeState::Gate)
                        .count() as u32
                })
                .sum();
            match load_file(&pdir) {
                // L'id è quello della cartella: è da lì che la pagina la riapre.
                Ok(p) => out.push(PipelineSummary {
                    id: id.clone(),
                    name: p.name.clone(),
                    goal: p.goal.clone(),
                    path,
                    steps: p.steps() as u32,
                    gates: p.gates() as u32,
                    challenges: p.challenges() as u32,
                    last_run,
                    waiting,
                    error: None,
                }),
                Err(e) => out.push(PipelineSummary {
                    name: id.clone(),
                    id,
                    goal: String::new(),
                    path,
                    steps: 0,
                    gates: 0,
                    challenges: 0,
                    last_run,
                    waiting,
                    error: Some(e.message().to_string()),
                }),
            }
        }
        out
    }

    pub fn load(&self, root: &Path, project_id: &str, id: &str) -> CortexResult<PipelineView> {
        let pdir = Self::pdir(root, id)?;
        let file = pdir.join(model::PIPELINE_FILE);
        let bytes = std::fs::read(&file).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CortexError::NotFound("Pipeline non trovata.".into())
            } else {
                CortexError::io("lettura di pipeline.json", &e)
            }
        })?;
        let hash = Some(hash_bytes(&bytes));
        let (pipeline, error) = match serde_json::from_slice::<Pipeline>(&bytes) {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(format!("pipeline.json non si legge: {e}"))),
        };
        let agents: Vec<String> = run::agent_definitions(root, self.engine.plugins_dir())
            .into_keys()
            .collect();
        let questions = run::read_questions(&pdir);
        let mut issues = vec![];
        if let Some(p) = &pipeline {
            issues = model::validate(
                p,
                &model::Known {
                    agents: Some(agents.clone()),
                    bots: None,
                },
            );
            issues.extend(model::validate_questions(p, &questions));
        }
        let mut runs = self.runs_of(&pdir);
        runs.truncate(RUNS_SHOWN);
        let current = self
            .engine
            .live_runs(project_id, id)
            .first()
            .and_then(|r| self.engine.view(r))
            .or_else(|| runs.first().and_then(|r| run::load_run(&pdir, &r.id).ok()));
        let mut agents = agents;
        agents.sort();
        Ok(PipelineView {
            id: id.to_string(),
            path: rel(root, &file),
            pipeline,
            hash,
            error,
            issues,
            spec: std::fs::read_to_string(pdir.join(model::SPEC_FILE)).ok(),
            spec_path: rel(root, &pdir.join(model::SPEC_FILE)),
            questions,
            questions_path: rel(root, &pdir.join(model::QUESTIONS_FILE)),
            runs,
            current,
            agents,
        })
    }

    pub fn load_run(&self, root: &Path, pipeline_id: &str, run_id: &str) -> CortexResult<RunView> {
        if let Some(v) = self.engine.view(run_id) {
            return Ok(v);
        }
        let mut v = run::load_run(&Self::pdir(root, pipeline_id)?, run_id)?;
        v.check = self.engine.anchored(run_id, v.check, &v.notary);
        Ok(v)
    }

    pub fn verify(
        &self,
        root: &Path,
        pipeline_id: &str,
        run_id: &str,
    ) -> CortexResult<notary::NotaryCheck> {
        if !run::valid_run_id(run_id) {
            return Err(CortexError::NotFound("Giro non trovato.".into()));
        }
        let path = Self::pdir(root, pipeline_id)?
            .join(run::RUNS_DIR)
            .join(run_id)
            .join(notary::NOTARY_FILE);
        if !path.exists() {
            return Err(CortexError::NotFound("Il giro non ha un registro.".into()));
        }
        Ok(self
            .engine
            .anchored(run_id, notary::verify(&path), &notary::read(&path)))
    }

    /// Salva `pipeline.json` (validata, con controllo d'impronta) e, se mancano, `spec.md` e
    /// `questions.md` della proposta accettata.
    pub fn save(
        &self,
        root: &Path,
        p: &Pipeline,
        expected_hash: Option<&str>,
        spec: Option<&str>,
        questions: Option<&[Question]>,
    ) -> CortexResult<SaveOutcome> {
        self.gate.check()?;
        let agents: Vec<String> = run::agent_definitions(root, self.engine.plugins_dir())
            .into_keys()
            .collect();
        let mut issues = model::validate(
            p,
            &model::Known {
                agents: Some(agents),
                bots: None,
            },
        );
        if let Some(qs) = questions {
            issues.extend(model::validate_questions(p, qs));
        }
        if !issues.is_empty() {
            return Ok(SaveOutcome::Invalid { issues });
        }
        let pdir = Self::pdir(root, &p.id)?;
        let file = pdir.join(model::PIPELINE_FILE);
        let disk = std::fs::read(&file).ok().map(|b| hash_bytes(&b));
        if disk.as_deref() != expected_hash {
            return Ok(SaveOutcome::Conflict { hash: disk });
        }
        std::fs::create_dir_all(&pdir)
            .map_err(|e| CortexError::io("cartella della pipeline", &e))?;
        let mut p = p.clone();
        p.version = model::PIPELINE_VERSION;
        let bytes = json_io::to_swift_json_unescaped(&p)?;
        json_io::write_atomic(&file, &bytes)?;
        let spec_file = pdir.join(model::SPEC_FILE);
        if let Some(s) = spec.filter(|s| !s.trim().is_empty()) {
            if !spec_file.exists() {
                json_io::write_atomic(&spec_file, s.as_bytes())?;
            }
        }
        let q_file = pdir.join(model::QUESTIONS_FILE);
        if let Some(qs) = questions.filter(|q| !q.is_empty()) {
            if !q_file.exists() {
                let doc = model::QuestionsDoc {
                    preamble: String::new(),
                    questions: qs.to_vec(),
                };
                json_io::write_atomic(&q_file, model::render_questions(&doc).as_bytes())?;
            }
        }
        Ok(SaveOutcome::Saved {
            hash: hash_bytes(&bytes),
        })
    }

    /// Risponde a una domanda (`None` = tieni il default) e sblocca i giri che aspettano.
    pub fn answer(
        &self,
        root: &Path,
        project_id: &str,
        pipeline_id: &str,
        question_id: &str,
        answer: Option<&str>,
        now: &str,
    ) -> CortexResult<Vec<Question>> {
        self.gate.check()?;
        let pdir = Self::pdir(root, pipeline_id)?;
        let file = pdir.join(model::QUESTIONS_FILE);
        let text = std::fs::read_to_string(&file)
            .map_err(|_| CortexError::NotFound("questions.md non c'è.".into()))?;
        let mut doc = model::parse_questions(&text);
        let q = doc
            .questions
            .iter_mut()
            .find(|q| q.id == question_id)
            .ok_or_else(|| CortexError::NotFound("Domanda non trovata.".into()))?;
        let a = match answer.map(str::trim).filter(|a| !a.is_empty()) {
            Some(a) => a.to_string(),
            None => q.default.trim().to_string(),
        };
        if a.is_empty() {
            return Err(CortexError::Conflict(
                "La domanda non ha un default: scrivi una risposta.".into(),
            ));
        }
        q.answer = Some(a.split_whitespace().collect::<Vec<_>>().join(" "));
        q.answered_at = Some(now.to_string());
        let answered = q.clone();
        json_io::write_atomic(&file, model::render_questions(&doc).as_bytes())?;
        self.engine
            .question_answered(project_id, pipeline_id, &answered);
        Ok(doc.questions)
    }

    /// Approva/Respingi da un'Attenzione `pipelineGate`. `true` se ha fatto qualcosa.
    pub fn on_attention(&self, a: &Attention, action: AttentionAction) -> CortexResult<bool> {
        if a.kind != AttentionKind::PipelineGate {
            return Ok(false);
        }
        let approve = match action {
            AttentionAction::Approve => true,
            AttentionAction::Reject => false,
            _ => return Ok(false),
        };
        let Some((run_id, gate_id)) = run::parse_gate_source(&a.source.id) else {
            return Ok(false);
        };
        if !self.engine.is_live(&run_id) {
            // Il giro non c'è più (app riavviata, giro fermato): l'Attenzione si chiude e basta.
            return Ok(false);
        }
        self.engine.decide(&run_id, &gate_id, approve, None)?;
        Ok(true)
    }
}
