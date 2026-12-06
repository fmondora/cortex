//! Bot (T5): cartelle in `<data>/bots/<slug>/`, giri, server `cortex_*`, memoria, SOUL con
//! cronologia, orari, compiti tra bot. `BotsService` mette insieme i pezzi per i comandi.

pub mod mcp;
pub mod memory;
pub mod model;
pub mod runner;
pub mod schedule;
pub mod soul;
pub mod store;

use crate::attentions::{Attention, AttentionAction, AttentionKind, SourceType};
use crate::chat::store::ChatStore;
use crate::error::{CortexError, CortexResult};
use crate::hub::Hub;
use crate::tasks::{Party, Task, TaskStore};
use chrono::{DateTime, TimeZone, Utc};
use model::*;
use runner::{BotRunner, RequestOutcome, RunRequest, Trigger};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use store::BotStore;

/// Prefisso degli id «di luogo» dei bot nell'IPC: un bot si apre come un progetto
/// (`bot:<UUID>`), così File e Chat riusano gli stessi comandi.
pub const PLACE_PREFIX: &str = "bot:";

pub fn place_bot_id(place: &str) -> Option<String> {
    place
        .strip_prefix(PLACE_PREFIX)
        .filter(|id| crate::chat::model::is_uuid(id))
        .map(str::to_uppercase)
}

pub fn place_id(bot_id: &str) -> String {
    format!("{PLACE_PREFIX}{}", bot_id.to_uppercase())
}

/* ---------- Orari: un solo timer ---------- */

pub struct Scheduler {
    runner: Arc<BotRunner>,
    wake: Mutex<bool>,
    cv: Condvar,
    stop: AtomicBool,
}

impl Scheduler {
    pub fn new(runner: Arc<BotRunner>) -> Arc<Self> {
        Arc::new(Scheduler {
            runner,
            wake: Mutex::new(false),
            cv: Condvar::new(),
            stop: AtomicBool::new(false),
        })
    }

    /// Le pianificazioni attive. Un orario mai visto si registra «da adesso» (non parte per il
    /// passato); uno già visto parte se ha una scadenza fra l'ultima volta e adesso.
    pub fn slots(&self, now: DateTime<Utc>) -> Vec<schedule::Slot> {
        let store = self.runner.store();
        if store.global().paused {
            return vec![];
        }
        let mut out = vec![];
        for (_, bot) in store.list() {
            if bot.archived || bot.paused || !capability(bot.agent.provider).runs {
                continue;
            }
            let state = store.state(&bot.id);
            let mut unseen = vec![];
            for s in bot.triggers.schedules.iter().filter(|s| s.enabled) {
                let since = state
                    .schedules
                    .get(&s.id.to_uppercase())
                    .and_then(|t| crate::chat::model::iso_secs::parse(t));
                let since = match since {
                    Some(t) => t,
                    None => {
                        unseen.push(s.id.to_uppercase());
                        now
                    }
                };
                out.push(schedule::Slot {
                    bot_id: bot.id.to_uppercase(),
                    schedule_id: s.id.to_uppercase(),
                    cron: s.cron.clone(),
                    since,
                });
            }
            if !unseen.is_empty() {
                let stamp = crate::chat::model::iso_secs::format(&now);
                let _ = store.update_state(&bot.id, |st| {
                    for id in unseen {
                        st.schedules.insert(id, stamp.clone());
                    }
                });
            }
        }
        out
    }

    /// Uno scatto a `now`: parte ciò che è scaduto (una volta), restituisce la prossima scadenza.
    pub fn tick<Tz: TimeZone>(&self, now: DateTime<Utc>, tz: &Tz) -> Option<DateTime<Utc>> {
        let slots = self.slots(now);
        let (fire, next) = schedule::due(&slots, now, tz);
        let store = self.runner.store();
        for s in fire {
            let stamp = crate::chat::model::iso_secs::format(&now);
            let _ = store.update_state(&s.bot_id, |st| {
                st.schedules.insert(s.schedule_id.clone(), stamp);
            });
            let Ok(bot) = store.get(&s.bot_id) else {
                continue;
            };
            let Some(sch) = bot
                .triggers
                .schedules
                .iter()
                .find(|x| x.id.eq_ignore_ascii_case(&s.schedule_id))
            else {
                continue;
            };
            let _ = self.runner.request(RunRequest {
                bot_id: bot.id.clone(),
                trigger: Trigger::Schedule {
                    schedule_id: sch.id.clone(),
                },
                prompt: sch.prompt.clone(),
            });
        }
        next
    }

    /// Ricalcola subito (orari cambiati, finestra di nuovo in primo piano, risveglio).
    pub fn wake(&self) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.cv.notify_all();
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// Il thread del timer: dorme fino alla prossima scadenza (al più 15 minuti) o a un `wake`.
    pub fn spawn(self: &Arc<Self>) {
        let me = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("orari-bot".into())
            .spawn(move || {
                while !me.stop.load(Ordering::SeqCst) {
                    let now = me.runner.now();
                    let next = me.tick(now, &chrono::Local);
                    let wait = schedule::sleep_for(me.runner.now(), next);
                    let guard = me.wake.lock().unwrap_or_else(|e| e.into_inner());
                    let (mut g, _) = me
                        .cv
                        .wait_timeout_while(guard, wait, |w| !*w)
                        .unwrap_or_else(|e| e.into_inner());
                    *g = false;
                }
            });
    }
}

/* ---------- Il servizio ---------- */

pub struct BotsService {
    pub store: Arc<BotStore>,
    pub tasks: Arc<TaskStore>,
    pub runner: Arc<BotRunner>,
    pub scheduler: Arc<Scheduler>,
    pub chats: Arc<ChatStore>,
    pub hub: Arc<Hub>,
    /// Le azioni vere (registrate dall'app): servono anche fuori dai turni (proposte approvate).
    host: Mutex<Option<Arc<dyn mcp::BotHost>>>,
}

impl BotsService {
    pub fn set_host(&self, host: Arc<dyn mcp::BotHost>) {
        self.runner.set_host(Arc::clone(&host));
        *self.host.lock().unwrap_or_else(|e| e.into_inner()) = Some(host);
    }

    pub fn view_of(&self, slug: String, config: BotConfig, open: &[Attention]) -> BotView {
        let id = config.id.to_uppercase();
        let dir = self.store.root.join(&slug);
        let seeking = open.iter().any(|a| {
            a.bot_id
                .as_deref()
                .is_some_and(|b| b.eq_ignore_ascii_case(&id))
                && !a.quiet
                && a.kind != AttentionKind::Info
        });
        let activity = if self.runner.is_active(&id) {
            BotActivity::Running
        } else if seeking {
            BotActivity::Seeking
        } else if self.runner.is_queued(&id) {
            BotActivity::Queued
        } else {
            BotActivity::Idle
        };
        let state = self.store.state(&id);
        let last = state.last_run_at.unwrap_or(config.created_at);
        BotView {
            pending_memory: memory::load(&dir).pending.len(),
            soul_proposal: soul::proposal(&dir).is_some(),
            path: dir.to_string_lossy().into_owned(),
            slug,
            activity,
            last_active_at: crate::chat::model::iso_secs::format(&last),
            config,
        }
    }

    pub fn list(&self) -> BotsLoad {
        let open = self.hub.attentions.list();
        let bots = self
            .store
            .list()
            .into_iter()
            .map(|(slug, c)| self.view_of(slug, c, &open))
            .collect();
        BotsLoad {
            bots,
            warnings: self.store.warnings(),
            paused: self.store.global().paused,
        }
    }

    pub fn view(&self, id: &str) -> CortexResult<BotView> {
        let slug = self
            .store
            .slug_of(id)
            .ok_or_else(|| CortexError::NotFound("Bot non trovato.".into()))?;
        let c = self.store.get(id)?;
        Ok(self.view_of(slug, c, &self.hub.attentions.list()))
    }

    pub fn create(&self, draft: BotDraft) -> CortexResult<BotView> {
        let (slug, c) = self.store.create(draft)?;
        self.scheduler.wake();
        Ok(self.view_of(slug, c, &[]))
    }

    pub fn update(&self, id: &str, config: BotConfig) -> CortexResult<(BotView, Option<String>)> {
        let before = self.store.get(id).ok();
        let (after, notice) = self.store.update(id, config)?;
        self.restart_schedules(before.as_ref(), &after, false);
        self.scheduler.wake();
        Ok((self.view(id)?, notice))
    }

    pub fn write_raw(&self, id: &str, text: &str) -> CortexResult<BotView> {
        let before = self.store.get(id).ok();
        let after = self.store.write_raw(id, text)?;
        self.restart_schedules(before.as_ref(), &after, false);
        self.scheduler.wake();
        self.view(id)
    }

    /// Un orario nuovo nel cron, riacceso, o un bot che torna dalla pausa: si riparte «da adesso».
    /// Il recupero «una volta» vale per l'app chiusa o il Mac addormentato, non per le pause volute
    /// o le modifiche (sennò salvare un cron nuovo farebbe partire subito un giro «perso»).
    fn restart_schedules(&self, before: Option<&BotConfig>, after: &BotConfig, all: bool) {
        let fresh: Vec<String> = after
            .triggers
            .schedules
            .iter()
            .filter(|s| s.enabled)
            .filter(|s| {
                all || !before.is_some_and(|b| {
                    b.triggers
                        .schedules
                        .iter()
                        .any(|o| o.id.eq_ignore_ascii_case(&s.id) && o.enabled && o.cron == s.cron)
                })
            })
            .map(|s| s.id.to_uppercase())
            .collect();
        if fresh.is_empty() {
            return;
        }
        let stamp = crate::chat::model::iso_secs::format(&self.runner.now());
        let _ = self.store.update_state(&after.id, |st| {
            for id in fresh {
                st.schedules.insert(id, stamp.clone());
            }
        });
    }

    /// «Pausa bot» per tutti; alla ripresa gli orari ripartono da adesso.
    pub fn set_paused_all(&self, paused: bool) -> CortexResult<()> {
        let was = self.store.global().paused;
        self.store.set_paused_all(paused)?;
        if was && !paused {
            for (_, c) in self.store.list() {
                self.restart_schedules(None, &c, true);
            }
        }
        self.scheduler.wake();
        Ok(())
    }

    /// Ferma il giro del bot, anche se sta rispondendo in chat.
    pub fn stop_bot(&self, id: &str) {
        if let Some(chat) = self.runner.active_chat(id) {
            self.chats.stop(&chat);
        }
        self.runner.stop(id);
    }

    pub fn set_flags(
        &self,
        id: &str,
        pinned: Option<bool>,
        paused: Option<bool>,
        archived: Option<bool>,
    ) -> CortexResult<BotView> {
        let before = self.store.get(id)?;
        let after = self.store.modify(id, |c| {
            if let Some(p) = pinned {
                c.pinned = p;
            }
            if let Some(p) = paused {
                c.paused = p;
            }
            if let Some(a) = archived {
                c.archived = a;
                if a {
                    c.pinned = false;
                }
            }
        })?;
        if paused == Some(true) || archived == Some(true) {
            self.stop_bot(id);
        }
        let resumed = (before.paused && !after.paused) || (before.archived && !after.archived);
        if resumed {
            self.restart_schedules(Some(&before), &after, true);
        }
        self.scheduler.wake();
        self.view(id)
    }

    pub fn duplicate(&self, id: &str) -> CortexResult<BotView> {
        let (slug, c) = self.store.duplicate(id)?;
        self.scheduler.wake();
        Ok(self.view_of(slug, c, &[]))
    }

    pub fn delete(&self, id: &str) -> CortexResult<String> {
        self.stop_bot(id);
        let target = self.store.delete(id)?;
        self.hub.attentions.resolve_bot(id);
        self.scheduler.wake();
        Ok(target.to_string_lossy().into_owned())
    }

    /// Casella «bot abilitato su questo progetto» (dalla barra 2 del progetto o del bot).
    pub fn set_enabled(
        &self,
        bot_id: &str,
        project_id: &str,
        enabled: bool,
    ) -> CortexResult<BotView> {
        if !crate::chat::model::is_uuid(project_id) {
            return Err(CortexError::InvalidData(
                "Id di progetto non valido.".into(),
            ));
        }
        let pid = project_id.to_uppercase();
        self.store.modify(bot_id, |c| {
            c.enabled_projects.retain(|p| !p.eq_ignore_ascii_case(&pid));
            if enabled {
                c.enabled_projects.push(pid.clone());
            }
        })?;
        self.view(bot_id)
    }

    pub fn run_now(&self, id: &str, prompt: Option<String>) -> CortexResult<RequestOutcome> {
        let prompt = prompt
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "Fai un giro: guarda lo stato dei progetti abilitati e dimmi se c'è qualcosa che merita la mia attenzione.".into());
        self.runner.request(RunRequest {
            bot_id: id.to_uppercase(),
            trigger: Trigger::Manual,
            prompt,
        })
    }

    /// «Assegna a…»: un compito dall'utente.
    pub fn assign(
        &self,
        bot_id: &str,
        title: &str,
        body: &str,
        project_id: Option<&str>,
    ) -> CortexResult<Task> {
        let bot = self.store.get(bot_id)?;
        let t = self
            .tasks
            .create(Party::user(), &bot.id, title, body, project_id, None)?;
        self.runner.task_created(&t);
        self.tasks.get(&t.id)
    }

    /// Un server `cortex_*` fuori da un turno, per eseguire una proposta approvata.
    fn approval_server(&self, bot_id: &str) -> CortexResult<mcp::McpServer> {
        let host = self.runner_host()?;
        Ok(mcp::McpServer {
            bot_id: bot_id.to_uppercase(),
            run_id: "approvazione".into(),
            current_task: None,
            chain_parent: None,
            store: Arc::clone(&self.store),
            tasks: Arc::clone(&self.tasks),
            hub: Arc::clone(&self.hub),
            host,
        })
    }

    fn runner_host(&self) -> CortexResult<Arc<dyn mcp::BotHost>> {
        self.host
            .lock()
            .ok()
            .and_then(|h| h.clone())
            .ok_or_else(|| CortexError::NotAvailable("I bot non sono pronti.".into()))
    }

    /// Prima di risolvere un'Attenzione dei bot: Approva/Rifiuta hanno un effetto. `Ok(true)` se
    /// l'Attenzione era dei bot (e l'effetto è avvenuto).
    pub fn on_attention(&self, a: &Attention, action: AttentionAction) -> CortexResult<bool> {
        let approve = match action {
            AttentionAction::Approve => true,
            AttentionAction::Reject => false,
            _ => return Ok(false),
        };
        match (a.kind, a.source.kind) {
            (AttentionKind::BotProposal, SourceType::Bot) => {
                let bot = a
                    .bot_id
                    .clone()
                    .ok_or_else(|| CortexError::NotFound("Bot non trovato.".into()))?;
                let server = self.approval_server(&bot)?;
                mcp::decide_proposal(&server, &a.source.id, approve)?;
                Ok(true)
            }
            (AttentionKind::MemoryPending, SourceType::Memory) => {
                let bot = self.store.get(&a.source.id)?;
                if approve {
                    memory::approve(&self.store, &self.hub, &bot, None)?;
                } else {
                    memory::reject(&self.store, &self.hub, &bot, None)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

impl BotsService {
    pub fn new(
        store: Arc<BotStore>,
        tasks: Arc<TaskStore>,
        runner: Arc<BotRunner>,
        chats: Arc<ChatStore>,
        hub: Arc<Hub>,
    ) -> Arc<Self> {
        let scheduler = Scheduler::new(Arc::clone(&runner));
        Arc::new(BotsService {
            store,
            tasks,
            runner,
            scheduler,
            chats,
            hub,
            host: Mutex::new(None),
        })
    }
}
