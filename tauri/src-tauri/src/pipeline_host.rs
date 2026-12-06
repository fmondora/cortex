//! Il motore delle pipeline e l'app: worktree come Sessioni di T2 (si rivedono, si approvano o si
//! scartano da lì), passi dei bot come giri del `BotRunner` di T5 (coda, budget, modalità del bot).

use crate::bots::runner::{BotRunner, RunRequest, Trigger, TurnOutcome};
use crate::bots::store::BotStore;
use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::pipeline::run::{RunHost, StopToken, TurnJob, TurnResult};
use crate::projects;
use crate::sessions::store::SessionStore;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub struct AppPipelineHost {
    pub gate: Arc<WriteGate>,
    pub sessions: Arc<SessionStore>,
    pub bots: Arc<BotStore>,
}

impl RunHost for AppPipelineHost {
    fn open_worktree(
        &self,
        project_id: &str,
        root: &Path,
        title: &str,
    ) -> CortexResult<(PathBuf, String)> {
        let name = projects::load(&self.gate.path(), false)
            .projects
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(project_id))
            .map(|p| p.name)
            .ok_or_else(|| CortexError::NotFound("Project not found.".into()))?;
        if !self.sessions.is_repository(&root.to_string_lossy()) {
            return Err(CortexError::Conflict(
                "This pipeline has steps that edit files: a git repository is needed (the run works in a worktree).".into(),
            ));
        }
        let s =
            self.sessions
                .create_for_pipeline(project_id, &name, &root.to_string_lossy(), title)?;
        Ok((PathBuf::from(s.worktree_path), s.id))
    }

    fn close_worktree(&self, session_id: &str, ok: bool) {
        self.sessions.pipeline_ended(session_id, ok);
    }

    fn bot_ids(&self, project_id: &str) -> Option<Vec<String>> {
        Some(
            self.bots
                .list()
                .into_iter()
                .filter(|(_, b)| !b.archived && b.is_enabled_on(project_id))
                .map(|(_, b)| b.id)
                .collect(),
        )
    }
}

type Waiter = Sender<Option<(bool, String, Option<String>)>>;

/// I passi dei bot: un giro del bot con `Trigger::Pipeline`, e si aspetta la sua fine.
pub struct BotSteps {
    runner: Mutex<Weak<BotRunner>>,
    store: Arc<BotStore>,
    waiters: Mutex<HashMap<String, Waiter>>,
}

fn key(run_id: &str, node_id: &str) -> String {
    format!("{run_id}:{node_id}")
}

impl BotSteps {
    pub fn new(runner: &Arc<BotRunner>, store: Arc<BotStore>) -> Arc<Self> {
        let me = Arc::new(BotSteps {
            runner: Mutex::new(Arc::downgrade(runner)),
            store,
            waiters: Mutex::new(HashMap::new()),
        });
        let weak = Arc::downgrade(&me);
        runner.set_on_run_end(Arc::new(move |req, out| {
            if let Some(me) = weak.upgrade() {
                me.ended(req, out);
            }
        }));
        me
    }

    fn ended(&self, req: &RunRequest, out: Option<&TurnOutcome>) {
        let Trigger::Pipeline { run_id, node_id } = &req.trigger else {
            return;
        };
        let tx = self
            .waiters
            .lock()
            .ok()
            .and_then(|mut w| w.remove(&key(run_id, node_id)));
        if let Some(tx) = tx {
            let _ = tx.send(out.map(|o| {
                (
                    o.ok(),
                    o.text.clone(),
                    (!o.ok()).then(|| o.errors.first().cloned().unwrap_or_else(|| o.describe())),
                )
            }));
        }
    }

    pub fn turn(&self, job: &TurnJob, stop: &Arc<StopToken>) -> TurnResult {
        let fail = |m: String| TurnResult {
            ok: false,
            text: String::new(),
            error: Some(m),
        };
        let Some(bot_id) = job.bot_id.clone() else {
            return fail("Step without a bot.".into());
        };
        // Solo un bot abilitato su questo progetto e non archiviato (anche se è cambiato a giro avviato).
        match self.store.get(&bot_id) {
            Ok(b) if !b.archived && b.is_enabled_on(&job.project_id) => {}
            Ok(b) => {
                return fail(format!(
                    "“{}” is not enabled on this project (or is archived).",
                    b.name
                ))
            }
            Err(e) => return fail(format!("The bot is not there: {}", e.message())),
        }
        let Some(runner) = self.runner.lock().ok().and_then(|r| r.upgrade()) else {
            return fail("The bots are not available.".into());
        };
        let k = key(&job.run_id, &job.node_id);
        let (tx, rx) = channel();
        if let Ok(mut w) = self.waiters.lock() {
            w.insert(k.clone(), tx);
        }
        let req = RunRequest {
            bot_id: bot_id.clone(),
            trigger: Trigger::Pipeline {
                run_id: job.run_id.clone(),
                node_id: job.node_id.clone(),
            },
            prompt: job.prompt.clone(),
        };
        if let Err(e) = runner.request(req) {
            if let Ok(mut w) = self.waiters.lock() {
                w.remove(&k);
            }
            return fail(format!("The bot did not start: {}", e.message()));
        }
        let weak = Arc::downgrade(&runner);
        drop(runner);
        let b = bot_id.clone();
        stop.on_stop(Box::new(move || {
            if let Some(r) = weak.upgrade() {
                r.stop(&b);
            }
        }));
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Some((ok, text, error))) => return TurnResult { ok, text, error },
                Ok(None) => {
                    return fail("The bot run did not start (removed from the queue).".into())
                }
                Err(RecvTimeoutError::Timeout) => {
                    if stop.is_stopped() {
                        // Fermato: si aspetta poco la fine vera, poi si lascia andare.
                        let r = rx.recv_timeout(Duration::from_secs(3));
                        if let Ok(mut w) = self.waiters.lock() {
                            w.remove(&k);
                        }
                        return match r {
                            Ok(Some((ok, text, error))) => TurnResult { ok, text, error },
                            _ => fail("stopped".into()),
                        };
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return fail("The bot did not answer.".into())
                }
            }
        }
    }
}
