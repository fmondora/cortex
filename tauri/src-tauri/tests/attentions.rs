//! Criterio 1 di T3: `attentions.json` (persistenza, versioni, file rotto), deduplica per sorgente,
//! risoluzione, scadenze; sorgente chat simulata con il Claude finto (errore e rifiuto in una chat
//! non a schermo); registro «in esecuzione» con chi ha avviato e Stop. Le sorgenti terminale e
//! Sessione sono in `terminal_pty.rs` e `sessions_git.rs` (con i loro ambienti finti). Tutto in /tmp.

mod common;

use common::{isolated_gate, tmp, ChatEnv, Collector};
use cortex_tauri_lib::attentions::{
    Attention, AttentionAction, AttentionKind, AttentionSource, AttentionStore, AttentionsFile,
    SourceType, ATTENTIONS_FILE,
};
use cortex_tauri_lib::chat::model::{iso_secs, ChatMode, Date};
use cortex_tauri_lib::chat::store::TurnStatus;
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::hub::{Focus, Hub};
use cortex_tauri_lib::running::{RunningItem, RunningKind, RunningRegistry, Starter};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);
const PID: &str = common::PROJECT_ID;

fn bell(terminal: &str) -> Attention {
    Attention::new(
        AttentionKind::TerminalBell,
        AttentionSource::new(SourceType::Terminal, terminal),
        "«Claude Code» ti aspetta",
        "fermo",
    )
    .project(PID)
}

fn read_file(data: &Path) -> AttentionsFile {
    serde_json::from_slice(&std::fs::read(data.join(ATTENTIONS_FILE)).unwrap()).unwrap()
}

fn readonly_gate(data: &Path) -> Arc<WriteGate> {
    Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.to_path_buf(),
            isolated: false,
            writable: false,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ))
}

/* ---------- Persistenza e versioni ---------- */

#[test]
fn persistenza_formato_e_riapertura() {
    let d = tmp();
    let store = AttentionStore::new(isolated_gate(d.path()));
    assert!(
        !d.path().join(ATTENTIONS_FILE).exists(),
        "niente file finché non serve"
    );
    let id = store.raise(bell("T1"));
    let text = std::fs::read_to_string(d.path().join(ATTENTIONS_FILE)).unwrap();
    // JSON come Swift: chiavi ordinate, `" : "`, versione 1, data ISO 8601 al secondo.
    assert!(text.starts_with("{\n  \"items\" : ["), "{text}");
    assert!(text.contains("\"version\" : 1"));
    assert!(text.contains("\"kind\" : \"terminalBell\""));
    assert!(
        text.contains("\"source\" : {\n        \"id\" : \"T1\",\n        \"type\" : \"terminal\"")
    );
    assert!(text.contains(&format!("\"projectId\" : \"{PID}\"")));
    assert!(!text.contains("resolvedAt"), "aperta: niente resolvedAt");
    let f = read_file(d.path());
    assert_eq!(f.version, 1);
    assert_eq!(f.items[0].id, id);
    assert!(iso_secs::parse(&iso_secs::format(&f.items[0].created_at)).is_some());

    // Riavvio: si ricarica uguale, e la risoluzione si salva.
    let again = AttentionStore::new(isolated_gate(d.path()));
    assert_eq!(again.list(), store.list());
    again.resolve(&id, AttentionAction::Ack).unwrap();
    let f = read_file(d.path());
    assert!(f.items[0].resolved_at.is_some());
    assert!(AttentionStore::new(isolated_gate(d.path()))
        .list()
        .is_empty());
}

#[test]
fn file_piu_recente_non_si_tocca_e_file_rotto_va_in_backup() {
    let d = tmp();
    let newer = r#"{ "items" : [], "version" : 2, "futuro" : true }"#;
    std::fs::write(d.path().join(ATTENTIONS_FILE), newer).unwrap();
    let store = AttentionStore::new(isolated_gate(d.path()));
    assert!(store.warning().unwrap().contains("versione più recente"));
    store.raise(bell("T1"));
    assert_eq!(store.list().len(), 1, "in memoria sì");
    assert_eq!(
        std::fs::read_to_string(d.path().join(ATTENTIONS_FILE)).unwrap(),
        newer,
        "mai sovrascritto"
    );

    let d = tmp();
    std::fs::write(d.path().join(ATTENTIONS_FILE), "{ rotto").unwrap();
    let store = AttentionStore::new(isolated_gate(d.path()));
    assert!(store.warning().unwrap().contains("spostato in"));
    let names: Vec<String> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().any(|n| n.starts_with("attentions.corrupt-")),
        "{names:?}"
    );
    store.raise(bell("T1"));
    assert_eq!(read_file(d.path()).items.len(), 1);
}

#[test]
fn in_sola_lettura_restano_in_memoria() {
    let d = tmp();
    std::fs::write(d.path().join(ATTENTIONS_FILE), "{ rotto").unwrap();
    let before = common::snapshot(d.path());
    let store = AttentionStore::new(readonly_gate(d.path()));
    assert!(store.warning().unwrap().contains("lasciato dov'è"));
    let id = store.raise(bell("T1"));
    store.resolve(&id, AttentionAction::Ack).unwrap();
    assert_eq!(common::snapshot(d.path()), before, "nessun file toccato");
}

/* ---------- Deduplica, risoluzione, scadenze ---------- */

#[test]
fn una_sola_per_sorgente_aggiornata_o_riaperta() {
    let d = tmp();
    let store = AttentionStore::new(isolated_gate(d.path()));
    let events = Arc::new(AtomicUsize::new(0));
    let e2 = Arc::clone(&events);
    store.set_on_changed(Arc::new(move || {
        e2.fetch_add(1, Ordering::SeqCst);
    }));
    let a = store.raise(bell("T1"));
    let b = store.raise(bell("T1"));
    assert_eq!(a, b);
    assert_eq!(
        events.load(Ordering::SeqCst),
        1,
        "uguale: nessuna scrittura né evento"
    );
    // Stessa sorgente, contenuto nuovo (silenzio invece di campanella): si aggiorna.
    let mut silence = bell("T1");
    silence.kind = AttentionKind::TerminalSilence;
    assert_eq!(store.raise(silence), a);
    assert_eq!(store.list().len(), 1);
    assert_eq!(store.list()[0].kind, AttentionKind::TerminalSilence);
    // Un'altra sorgente è un'altra Attenzione.
    store.raise(bell("T2"));
    assert_eq!(store.list().len(), 2);
    // Risolta e poi di nuovo: la stessa riaperta, non una nuova.
    assert!(store.resolve_source(SourceType::Terminal, "T1"));
    assert!(
        !store.resolve_source(SourceType::Terminal, "T1"),
        "già risolta: niente"
    );
    assert_eq!(store.list().len(), 1);
    assert_eq!(store.raise(bell("T1")), a);
    assert_eq!(store.all().len(), 2);
    assert!(store.open_for(SourceType::Terminal, "T1").is_some());
}

#[test]
fn risoluzione_con_le_azioni_dell_attenzione() {
    let d = tmp();
    let store = AttentionStore::new(isolated_gate(d.path()));
    let id = store.raise(
        Attention::new(
            AttentionKind::BotProposal,
            AttentionSource::new(SourceType::Bot, "revisore"),
            "Proposta",
            "Una modifica",
        )
        .bot("revisore")
        .urgent(true)
        .actions(&[AttentionAction::Approve, AttentionAction::Reject]),
    );
    assert!(matches!(
        store.resolve(&id, AttentionAction::Open),
        Err(CortexError::Conflict(_))
    ));
    let a = store.resolve(&id, AttentionAction::Approve).unwrap();
    assert!(a.resolved_at.is_some());
    // Due clic: la seconda volta va bene così.
    assert!(store.resolve(&id, AttentionAction::Reject).is_ok());
    assert!(matches!(
        store.resolve("NON-ESISTE", AttentionAction::Ack),
        Err(CortexError::NotFound(_))
    ));
    // «Ho visto» vale sempre.
    let id = store.raise(bell("T9").actions(&[AttentionAction::Open]));
    assert!(store.resolve(&id, AttentionAction::Ack).is_ok());
}

#[test]
fn ordine_urgenti_poi_recenti_e_scadenze() {
    let d = tmp();
    let now = Arc::new(Mutex::new(iso_secs::parse("2026-12-05T10:00:00Z").unwrap()));
    let n2 = Arc::clone(&now);
    let store = AttentionStore::with_clock(
        isolated_gate(d.path()),
        Arc::new(move || *n2.lock().unwrap()),
    );
    let set = |s: &str| *now.lock().unwrap() = iso_secs::parse(s).unwrap();
    let info = store.raise(Attention::new(
        AttentionKind::Info,
        AttentionSource::new(SourceType::App, "avviso"),
        "Informativa",
        "",
    ));
    set("2026-12-05T11:00:00Z");
    let t = store.raise(bell("T1"));
    set("2026-12-05T12:00:00Z");
    let u = store.raise(
        Attention::new(
            AttentionKind::SessionFailed,
            AttentionSource::new(SourceType::Session, "S1"),
            "Fallita",
            "",
        )
        .urgent(true),
    );
    set("2026-12-05T12:30:00Z");
    let late = store.raise(bell("T2"));
    let order: Vec<String> = store.list().into_iter().map(|a| a.id).collect();
    assert_eq!(order, vec![u.clone(), late, t.clone(), info.clone()]);
    store.resolve(&t, AttentionAction::Ack).unwrap();

    // Dopo 24 ore l'informativa se ne va; la risolta resta fino a 7 giorni, poi sparisce.
    set("2026-12-06T10:00:01Z");
    assert!(store.list().iter().all(|a| a.id != info));
    assert!(store.all().iter().any(|a| a.id == t));
    let d7: Date = iso_secs::parse("2026-12-12T12:30:01Z").unwrap();
    *now.lock().unwrap() = d7;
    store.list();
    assert!(store.all().iter().all(|a| a.id != t));
    assert!(
        store.all().iter().any(|a| a.id == u),
        "le aperte non scadono"
    );
    assert!(read_file(d.path())
        .items
        .iter()
        .all(|a| a.id != t && a.id != info));
}

/* ---------- Registro «in esecuzione» ---------- */

#[test]
fn registro_con_chi_ha_avviato_e_stop() {
    let r = RunningRegistry::new();
    let changes = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&changes);
    r.set_on_changed(Arc::new(move || {
        c2.fetch_add(1, Ordering::SeqCst);
    }));
    let stopped = Arc::new(Mutex::new(vec![]));
    let s2 = Arc::clone(&stopped);
    r.start(
        RunningItem::new(
            RunningKind::ChatTurn,
            "C1",
            Some("abc"),
            "Una chat",
            Starter::User,
        ),
        Arc::new(move || s2.lock().unwrap().push("C1")),
    );
    r.start(
        RunningItem::new(
            RunningKind::Bot,
            "revisore",
            None,
            "Revisore",
            Starter::Schedule,
        ),
        Arc::new(|| {}),
    );
    r.start(
        RunningItem::new(
            RunningKind::Session,
            "S1",
            Some("abc"),
            "Sessione",
            Starter::Bot {
                id: "revisore".into(),
            },
        ),
        Arc::new(|| {}),
    );
    let list = r.list();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].id, "chatTurn:C1");
    assert_eq!(list[0].project_id.as_deref(), Some("ABC"));
    assert_eq!(list[2].started_by.label(), "bot revisore");
    // Come viaggia: chi l'ha avviato con il suo tipo.
    let json = serde_json::to_value(&list[2]).unwrap();
    assert_eq!(
        json["startedBy"],
        serde_json::json!({ "type": "bot", "id": "revisore" })
    );
    assert_eq!(json["kind"], "session");
    assert_eq!(
        serde_json::to_value(Starter::Agent { id: "x".into() }).unwrap(),
        serde_json::json!({ "type": "agent", "id": "x" })
    );
    // Stop chiede a chi la fa girare; la voce sparisce quando finisce davvero.
    r.stop("chatTurn:C1").unwrap();
    assert_eq!(*stopped.lock().unwrap(), vec!["C1"]);
    assert_eq!(r.count(), 3);
    r.finish("chatTurn:C1");
    r.finish("chatTurn:C1");
    assert_eq!(r.count(), 2);
    assert!(matches!(
        r.stop("chatTurn:C1"),
        Err(CortexError::NotFound(_))
    ));
    assert_eq!(changes.load(Ordering::SeqCst), 4, "tre avvii e una fine");
}

/* ---------- Sorgente chat (Claude finto) ---------- */

fn send(env: &ChatEnv, chat: &str, text: &str) -> Vec<cortex_tauri_lib::chat::store::ChatEvent> {
    let col = Collector::new();
    env.store
        .send(&env.project, chat, text, col.sink())
        .unwrap();
    col.wait_finished(WAIT)
}

#[test]
fn chat_errore_e_rifiuto_fuori_schermo_creano_attenzioni() {
    let env = ChatEnv::new("ok");
    let hub = Hub::new(isolated_gate(&env.data));
    env.store.set_hub(Arc::clone(&hub));
    let chat = env
        .store
        .create(&env.project, Default::default())
        .unwrap()
        .id;

    // Errore in una chat che non hai davanti → urgente, nel file.
    send(&env, &chat, "[scenario:crash] ciao");
    let a = hub.attentions.open_for(SourceType::Chat, &chat).unwrap();
    assert_eq!(a.kind, AttentionKind::ChatFailed);
    assert!(a.urgent);
    assert_eq!(a.project_id.as_deref(), Some(PID));
    assert!(read_file(&env.data).items.iter().any(|x| x.id == a.id));
    assert!(hub.running.list().is_empty(), "finito: non gira più");

    // Riaprire la chat la risolve.
    hub.set_focus(Focus {
        chat_id: Some(chat.clone()),
        terminal_id: None,
    });
    assert!(hub.attentions.open_for(SourceType::Chat, &chat).is_none());

    // A schermo: un rifiuto non crea nulla (il riquadro è già lì).
    send(&env, &chat, "[scenario:denial] ciao");
    assert!(hub.attentions.open_for(SourceType::Chat, &chat).is_none());

    // Fuori schermo: sì, con il comando rifiutato.
    hub.set_focus(Focus::default());
    send(&env, &chat, "[scenario:denial] di nuovo");
    let a = hub.attentions.open_for(SourceType::Chat, &chat).unwrap();
    assert_eq!(a.kind, AttentionKind::ChatDenied);
    assert!(!a.urgent);
    assert!(a.detail.contains("Bash (echo ciao)"), "{}", a.detail);
    // Un turno che riparte la risolve (la chat è di nuovo al lavoro).
    send(&env, &chat, "[scenario:ok] va bene");
    assert!(hub.attentions.open_for(SourceType::Chat, &chat).is_none());
}

#[test]
fn turno_della_chat_in_esecuzione_e_fermato_dal_registro() {
    let env = ChatEnv::new("slow");
    let hub = Hub::new(isolated_gate(&env.data));
    env.store.set_hub(Arc::clone(&hub));
    let chat = env
        .store
        .create(&env.project, Default::default())
        .unwrap()
        .id;
    let col = Collector::new();
    env.store
        .send(&env.project, &chat, "lento", col.sink())
        .unwrap();
    assert!(common::eventually(WAIT, || hub.running.count() == 1));
    let item = hub.running.list().remove(0);
    assert_eq!(item.kind, RunningKind::ChatTurn);
    assert_eq!(item.source_id, chat);
    assert_eq!(item.started_by, Starter::User);
    assert_eq!(item.project_id.as_deref(), Some(PID));
    hub.running.stop(&item.id).unwrap();
    col.wait_finished(WAIT);
    assert_eq!(col.status(), Some(TurnStatus::Stopped));
    assert!(common::eventually(WAIT, || hub.running.count() == 0));
    assert!(
        hub.attentions.list().is_empty(),
        "fermato da te: nessuna Attenzione"
    );
}

/* ---------- Impostazioni › Chat (in agents.json, come Swift) ---------- */

#[test]
fn impostazioni_chat_in_agents_json_senza_toccare_il_resto() {
    use cortex_tauri_lib::agents::store::AgentsConfig;
    use cortex_tauri_lib::agents::AgentStore;
    use cortex_tauri_lib::app_settings::{chat_prefs, chat_prefs_from};
    let d = tmp();
    std::fs::write(
        d.path().join("agents.json"),
        r#"{ "chat" : { "defaultMode" : "plan", "extraArguments" : [ "--verbose" ], "hideEndMarker" : true, "inactivityTimeout" : 90, "model" : "opus" }, "providers" : [], "version" : 1 }"#,
    )
    .unwrap();
    let agents = AgentStore::new(
        isolated_gate(d.path()),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(1),
            version_timeout: Duration::from_secs(1),
            claude_override: None,
            base_env: Some(vec![]),
        },
    );
    let p = chat_prefs(&agents);
    assert_eq!(p.default_mode, Some(ChatMode::Plan));
    assert_eq!(p.inactivity, Some(Duration::from_secs(90)));
    agents.set_chat_settings("edit", 300).unwrap();
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.path().join("agents.json")).unwrap()).unwrap();
    assert_eq!(v["chat"]["defaultMode"], "edit");
    assert_eq!(v["chat"]["inactivityTimeout"], 300);
    assert_eq!(v["chat"]["model"], "opus", "il resto resta");
    assert_eq!(v["chat"]["extraArguments"][0], "--verbose");
    assert_eq!(v["chat"]["hideEndMarker"], true);
    // Come Swift: modalità sconosciuta → Sola lettura, inattività fuori scala → 120.
    let (m, t) =
        chat_prefs_from(&serde_json::json!({ "defaultMode": "x", "inactivityTimeout": 5 }));
    assert_eq!((m, t), (ChatMode::ReadOnly, 120));

    // La chat nuova prende la modalità predefinita (non sulla cartella principale se scrive).
    let env = ChatEnv::new("ok");
    env.store
        .set_prefs(cortex_tauri_lib::chat::store::ChatPrefs {
            default_mode: Some(ChatMode::Plan),
            inactivity: Some(Duration::from_secs(45)),
        });
    let c = env.store.create(&env.project, Default::default()).unwrap();
    assert_eq!(c.mode, ChatMode::Plan);
    assert_eq!(env.store.inactivity(), Duration::from_secs(45));
    env.store
        .set_prefs(cortex_tauri_lib::chat::store::ChatPrefs {
            default_mode: Some(ChatMode::Edit),
            inactivity: None,
        });
    let c = env.store.create(&env.project, Default::default()).unwrap();
    assert_eq!(c.mode, ChatMode::ReadOnly);
    assert_eq!(
        env.store.inactivity(),
        Duration::from_secs(30),
        "quella della config"
    );
}
