//! Criterio 2 di T2: Sessioni su un repository git di prova in /tmp. Un agente finto (script in
//! /tmp) modifica e committa nel worktree; diff atteso; Approva = merge `--no-ff`; Scarta toglie
//! worktree e branch; repository sporco e conflitto danno errori leggibili e non cambiano nulla.
//! git sempre isolato: niente configurazione globale o di sistema dell'utente.

mod common;

use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::{AgentKind, AgentStore};
use cortex_tauri_lib::lock::{EditLock, LockOwner};
use cortex_tauri_lib::sessions::diff::{FileChange, LineKind};
use cortex_tauri_lib::sessions::git::Git;
use cortex_tauri_lib::sessions::model::SessionStatus;
use cortex_tauri_lib::sessions::store::{SessionLogEvent, SessionStore, SessionsConfig};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(20);

const AGENT: &str = r#"#!/bin/sh
echo "agente finto: $1"
case "$1" in
  crea*)
    printf 'ciao\nmondo\n' > pagina.md
    printf 'Titolo\nseconda riga cambiata\n' > README.md
    git add -A && git commit -q -m "Lavoro dell'agente" && echo fatto ;;
  conflitto*)
    printf 'Titolo dal branch\nseconda riga\n' > README.md
    git commit -q -am "Branch" && echo fatto ;;
  sporca*)
    echo bozza > bozza.md ;;
  fallisci*)
    for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14; do echo "riga $i"; done
    echo "errore finale" >&2
    exit 3 ;;
  lento*)
    echo pronto; sleep 30 ;;
  conta*)
    i=1; while [ $i -le 60 ]; do echo "conto-$i."; i=$((i+1)); sleep 0.01; done ;;
esac
"#;

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    repo: PathBuf,
    lock: Arc<EditLock>,
    store: Arc<SessionStore>,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let repo = dir.path().join("alfa");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    for d in [&data, &repo, &bin, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Prova"]);
    git(&repo, &["config", "user.email", "prova@example.invalid"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    git(&repo, &["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(repo.join("README.md"), "Titolo\nseconda riga\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Commit iniziale"]);

    let agent = bin.join("agente finto");
    std::fs::write(&agent, AGENT).unwrap();
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            claude_override: None,
            base_env: Some(vec![
                ("HOME".into(), home.display().to_string()),
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("LANG".into(), "en_US.UTF-8".into()),
            ]),
        },
    );
    let mut custom = agents.provider(AgentKind::Custom);
    custom.name = "Agente finto".into();
    custom.executable = agent.display().to_string();
    custom.arguments = vec!["{prompt}".into()];
    agents.update(custom).unwrap();
    let lock = EditLock::new();
    let store = SessionStore::new(
        gate,
        agents,
        lock.clone(),
        SessionsConfig {
            git: Git::isolated(),
            kill_timeout: Duration::from_millis(500),
            drain: Duration::from_millis(500),
        },
    );
    Env {
        _dir: dir,
        data,
        repo,
        lock,
        store,
    }
}

impl Env {
    fn start(&self, prompt: &str) -> String {
        let v = self
            .store
            .start(
                PID,
                "alfa",
                self.repo.to_str().unwrap(),
                None,
                prompt,
                AgentKind::Custom,
                None,
            )
            .unwrap();
        assert!(self.store.wait_for_agent(&v.session.id, WAIT));
        v.session.id
    }
    fn head(&self) -> String {
        git(&self.repo, &["rev-parse", "HEAD"])
    }
}

#[test]
fn crea_diff_e_approva_con_merge_no_ff() {
    let e = env();
    let events = Arc::new(Mutex::new(Vec::<SessionLogEvent>::new()));
    let ev = events.clone();
    let v = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "crea la pagina",
            AgentKind::Custom,
            Some(Arc::new(move |x| ev.lock().unwrap().push(x))),
        )
        .unwrap();
    let id = v.session.id.clone();
    assert_eq!(v.session.branch, "cortex/crea-la-pagina");
    assert_eq!(v.session.base_branch, "main");
    let wt = PathBuf::from(&v.session.worktree_path);
    assert!(wt.ends_with(".cortex-worktrees/alfa/crea-la-pagina"));
    assert!(e.store.wait_for_agent(&id, WAIT));

    // Log sul Channel e su file; esito «in attesa di revisione».
    let s = e.store.session(&id).unwrap();
    assert_eq!(s.status, SessionStatus::Waiting);
    let log = std::fs::read_to_string(&s.agent.as_ref().unwrap().log_path).unwrap();
    assert!(log.contains("agente finto: crea la pagina"));
    assert!(log.contains("fatto"));
    let evs = events.lock().unwrap().clone();
    assert!(evs
        .iter()
        .any(|x| matches!(x, SessionLogEvent::Log { text } if text.contains("fatto"))));
    assert!(matches!(evs.last(), Some(SessionLogEvent::Finished { .. })));
    // Il lock di scrittura sul worktree c'era solo mentre l'agente lavorava.
    assert!(e.lock.holder(&v.session.worktree_path).is_none());

    let d = e.store.diff(&id).unwrap();
    let paths: Vec<&str> = d.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["pagina.md", "README.md"]);
    assert_eq!(d.files[0].change, FileChange::Added);
    assert_eq!(d.files[0].added, Some(2));
    assert_eq!(d.files[1].change, FileChange::Modified);
    assert_eq!((d.files[1].added, d.files[1].removed), (Some(1), Some(1)));
    let lines = &d.files[1].hunks[0].lines;
    assert!(lines
        .iter()
        .any(|l| l.kind == LineKind::Del && l.text == "seconda riga"));
    assert!(lines
        .iter()
        .any(|l| l.kind == LineKind::Add && l.text == "seconda riga cambiata"));
    assert_eq!(d.text, "2 file · +3 −1");
    assert_eq!(
        e.store.view(&id).unwrap().diff_text.as_deref(),
        Some("2 file · +3 −1")
    );

    let before = e.head();
    let r = e.store.approve(&id).unwrap();
    assert!(r.warning.is_none(), "{:?}", r.warning);
    assert_eq!(r.session.session.status, SessionStatus::Completed);
    assert_eq!(r.merge_commit, e.head());
    // --no-ff: commit di merge con due genitori, il primo è la base di prima.
    let parents = git(&e.repo, &["rev-list", "--parents", "-n", "1", "HEAD"]);
    let parents: Vec<&str> = parents.split_whitespace().collect();
    assert_eq!(parents.len(), 3);
    assert_eq!(parents[1], before);
    assert_eq!(
        std::fs::read_to_string(e.repo.join("pagina.md")).unwrap(),
        "ciao\nmondo\n"
    );
    assert!(!wt.exists());
    assert!(git(&e.repo, &["branch", "--list", "cortex/*"]).is_empty());
    // Persistito come Swift: completata, con il commit.
    let text = std::fs::read_to_string(e.data.join("sessions.json")).unwrap();
    assert!(text.contains("\"status\" : \"completed\""));
    assert!(text.contains(&r.merge_commit));
    assert!(text.contains("cortex\\/crea-la-pagina"));
}

#[test]
fn scarta_toglie_worktree_e_branch_anche_con_modifiche() {
    let e = env();
    let id = e.start("sporca il worktree");
    let s = e.store.session(&id).unwrap();
    let wt = PathBuf::from(&s.worktree_path);
    assert!(wt.join("bozza.md").exists());
    let log = s.agent.unwrap().log_path;
    let d = e.store.diff(&id).unwrap();
    assert_eq!(d.files[0].path, "bozza.md");
    assert_eq!(d.files[0].change, FileChange::Added);
    let head = e.head();
    e.store.discard(&id).unwrap();
    assert!(!wt.exists());
    assert!(
        !wt.parent().unwrap().exists(),
        "cartella del progetto vuota rimasta"
    );
    assert!(git(&e.repo, &["branch", "--list", "cortex/*"]).is_empty());
    assert!(!git(&e.repo, &["worktree", "list"]).contains("sporca"));
    assert!(e.store.session(&id).is_none());
    assert!(!Path::new(&log).exists());
    assert_eq!(e.head(), head);
}

#[test]
fn approva_rifiuta_repository_o_worktree_sporchi() {
    let e = env();
    let id = e.start("sporca il worktree");
    let err = e.store.approve(&id).unwrap_err();
    assert!(
        err.to_string()
            .contains("Il worktree della sessione ha modifiche non committate"),
        "{err}"
    );

    let e = env();
    let id = e.start("crea la pagina");
    std::fs::write(e.repo.join("README.md"), "modificato ma non committato\n").unwrap();
    let head = e.head();
    let err = e.store.approve(&id).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Il repository principale ha modifiche non committate: committale o mettile da parte prima di unire."
    );
    assert_eq!(e.head(), head);
    assert_eq!(e.store.session(&id).unwrap().status, SessionStatus::Waiting);
    // Su un altro branch: messaggio con i nomi.
    git(&e.repo, &["checkout", "-q", "--", "README.md"]);
    git(&e.repo, &["checkout", "-q", "-b", "altro"]);
    let err = e.store.approve(&id).unwrap_err();
    assert!(
        err.to_string()
            .contains("è su «altro», non sul branch base «main»"),
        "{err}"
    );
}

#[test]
fn conflitto_annullato_e_nulla_cambia() {
    let e = env();
    let id = e.start("conflitto sul titolo");
    std::fs::write(
        e.repo.join("README.md"),
        "Titolo dalla base\nseconda riga\n",
    )
    .unwrap();
    git(&e.repo, &["commit", "-q", "-am", "Base"]);
    let head = e.head();
    let err = e.store.approve(&id).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.starts_with("Unione non riuscita, il branch base è rimasto com'era."),
        "{msg}"
    );
    assert!(msg.contains("CONFLICT"), "{msg}");
    assert_eq!(e.head(), head);
    assert!(git(&e.repo, &["status", "--porcelain"]).is_empty());
    assert!(!e.repo.join(".git/MERGE_HEAD").exists());
    let s = e.store.session(&id).unwrap();
    assert_eq!(s.status, SessionStatus::Waiting);
    assert!(Path::new(&s.worktree_path).exists());
    // I pulsanti tornano attivi.
    assert!(!e.store.view(&id).unwrap().busy);
}

#[test]
fn agente_fallito_mostra_le_ultime_righe() {
    let e = env();
    let id = e.start("fallisci subito");
    let v = e.store.view(&id).unwrap();
    assert_eq!(v.session.status, SessionStatus::Failed);
    assert_eq!(
        v.session.agent.as_ref().unwrap().last_turn().exit_code,
        Some(3)
    );
    assert!(v.failure_lines.len() <= 12);
    assert!(v.failure_lines.iter().any(|l| l.contains("errore finale")));
    assert!(!v.failure_lines.iter().any(|l| l == "riga 1"));
}

#[test]
fn ferma_interrompe_e_rilascia_il_lock() {
    let e = env();
    let v = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            Some("Lavoro lungo"),
            "lento",
            AgentKind::Custom,
            None,
        )
        .unwrap();
    let id = v.session.id.clone();
    assert_eq!(v.session.title, "Lavoro lungo");
    assert!(v.agent_running);
    assert_eq!(
        e.lock.holder(&v.session.worktree_path),
        Some(LockOwner::session(&id, "Lavoro lungo"))
    );
    // Approva/Scarta non si possono usare mentre l'agente lavora.
    assert!(e
        .store
        .approve(&id)
        .unwrap_err()
        .to_string()
        .contains("L'agente sta lavorando"));
    e.store.stop_agent(&id);
    assert!(e.store.wait_for_agent(&id, WAIT));
    assert_eq!(
        e.store.session(&id).unwrap().status,
        SessionStatus::Interrupted
    );
    assert!(e.lock.holder(&v.session.worktree_path).is_none());
}

#[test]
fn sessioni_ricaricate_dopo_il_riavvio() {
    let e = env();
    let id = e.start("crea la pagina");
    let gate = common::isolated_gate(&e.data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
            shell: "/bin/sh".into(),
            home: None,
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            claude_override: None,
            base_env: Some(vec![]),
        },
    );
    let store2 = SessionStore::new(
        gate,
        agents,
        EditLock::new(),
        SessionsConfig {
            git: Git::isolated(),
            ..SessionsConfig::default()
        },
    );
    let list = store2.list(PID);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].session.id, id);
    assert_eq!(list[0].session.status, SessionStatus::Waiting);
    assert!(!list[0].missing_worktree);
    // Il log si rilegge dal file.
    assert!(store2.attach_log(&id, None).unwrap().contains("fatto"));
}

#[test]
fn progetto_non_git_o_agente_mancante_non_crea_nulla() {
    let e = env();
    let plain = e.data.parent().unwrap().join("non-git");
    std::fs::create_dir_all(&plain).unwrap();
    let err = e
        .store
        .start(
            PID,
            "x",
            plain.to_str().unwrap(),
            None,
            "crea",
            AgentKind::Custom,
            None,
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "Il progetto non è un repository git.");
    let err = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "crea",
            AgentKind::Gemini,
            None,
        )
        .unwrap_err();
    assert!(
        err.to_string().starts_with("L'agente non è partito"),
        "{err}"
    );
    let err = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "  ",
            AgentKind::Custom,
            None,
        )
        .unwrap_err();
    assert!(err.to_string().contains("prompt"));
    assert!(e.store.list(PID).is_empty());
    assert!(git(&e.repo, &["branch", "--list", "cortex/*"]).is_empty());
}

#[test]
fn log_riagganciato_a_meta_senza_buchi_ne_doppioni() {
    let e = env();
    let v = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "conta",
            AgentKind::Custom,
            None,
        )
        .unwrap();
    let id = v.session.id.clone();
    std::thread::sleep(Duration::from_millis(250));
    let after = Arc::new(Mutex::new(String::new()));
    let a = after.clone();
    let first = e
        .store
        .attach_log(
            &id,
            Some(Arc::new(move |x| {
                if let SessionLogEvent::Log { text } = x {
                    a.lock().unwrap().push_str(&text);
                }
            })),
        )
        .unwrap();
    assert!(e.store.wait_for_agent(&id, WAIT));
    let all = first + &after.lock().unwrap();
    for i in 1..=60 {
        let n = all.matches(&format!("conto-{i}.")).count();
        assert_eq!(n, 1, "conto-{i}: {n} volte in {all:?}");
    }
}

#[test]
fn sessions_json_piu_recente_resta_intatto_e_niente_avvii() {
    let e = env();
    let file = e.data.join("sessions.json");
    let newer = r#"{ "version" : 99, "sessions" : [] }"#;
    std::fs::write(&file, newer).unwrap();
    e.store.load();
    let r = e.store.start(
        PID,
        "alfa",
        e.repo.to_str().unwrap(),
        None,
        "crea la pagina",
        AgentKind::Custom,
        None,
    );
    assert!(r.is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    assert!(Command::new("/usr/bin/git")
        .args(["branch", "--list", "cortex/*"])
        .current_dir(&e.repo)
        .output()
        .unwrap()
        .stdout
        .is_empty());
}

#[test]
fn un_flag_nel_prompt_non_e_un_argomento_pericoloso() {
    let e = env();
    let id = e.start("spiega --dangerously-skip-permissions");
    let s = e.store.session(&id).unwrap();
    let log = std::fs::read_to_string(&s.agent.as_ref().unwrap().log_path).unwrap();
    assert!(log.contains("agente finto: spiega --dangerously-skip-permissions"));
}

/* ---------- T3: Attenzioni e «In esecuzione» dalle Sessioni ---------- */

#[test]
fn sessione_pronta_o_fallita_crea_un_attenzione_approva_la_risolve() {
    use cortex_tauri_lib::attentions::{AttentionAction, AttentionKind, SourceType};
    use cortex_tauri_lib::hub::Hub;
    let e = env();
    let hub = Hub::new(common::isolated_gate(&e.data));
    e.store.set_hub(hub.clone());
    let id = e.start("crea la pagina");
    let a = hub.attentions.open_for(SourceType::Session, &id).unwrap();
    assert_eq!(a.kind, AttentionKind::SessionReady);
    assert_eq!(a.actions, vec![AttentionAction::Open]);
    assert_eq!(a.project_id.as_deref(), Some(PID));
    assert!(a.detail.contains("rivedi il diff"), "{}", a.detail);
    assert!(hub.running.list().is_empty(), "finita: non gira più");
    e.store.approve(&id).unwrap();
    assert!(hub.attentions.open_for(SourceType::Session, &id).is_none());

    let f = e.start("fallisci adesso");
    let a = hub.attentions.open_for(SourceType::Session, &f).unwrap();
    assert_eq!(a.kind, AttentionKind::SessionFailed);
    assert!(a.urgent);
    assert!(a.detail.contains("errore finale"), "{}", a.detail);
    e.store.discard(&f).unwrap();
    assert!(hub.attentions.list().is_empty());
}

#[test]
fn agente_di_una_sessione_in_esecuzione_e_fermato_dal_registro() {
    use cortex_tauri_lib::hub::Hub;
    use cortex_tauri_lib::running::{RunningKind, Starter};
    let e = env();
    let hub = Hub::new(common::isolated_gate(&e.data));
    e.store.set_hub(hub.clone());
    let v = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "lento",
            AgentKind::Custom,
            None,
        )
        .unwrap();
    let id = v.session.id;
    let list = hub.running.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, RunningKind::Session);
    assert_eq!(list[0].source_id, id);
    assert_eq!(list[0].started_by, Starter::User);
    assert!(list[0].title.contains("Agente finto"), "{}", list[0].title);
    hub.running.stop(&list[0].id).unwrap();
    assert!(e.store.wait_for_agent(&id, WAIT));
    assert_eq!(
        e.store.session(&id).unwrap().status,
        SessionStatus::Interrupted
    );
    assert!(hub.running.list().is_empty());
    assert!(hub.attentions.list().is_empty(), "fermata da te: niente");
}

#[test]
fn git_non_segue_un_gitdir_dentro_la_cartella_di_lavoro() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let g = Git::isolated();
    assert!(g.run(&["init", "-q"], &repo).unwrap().ok());
    let wt = dir.path().join("wt");
    assert!(g
        .run(
            &[
                "worktree",
                "add",
                "-q",
                "--orphan",
                "-b",
                "w",
                wt.to_str().unwrap()
            ],
            &repo
        )
        .unwrap()
        .ok());
    // Il worktree vero passa.
    assert!(g.run(&["status", "--porcelain"], &wt).is_ok());
    // Un agente che si fa un gitdir suo dentro il worktree (con una config che esegue cose): fermo.
    let evil = wt.join("cartella/.gitx");
    std::fs::create_dir_all(&evil).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: cartella/.gitx\n").unwrap();
    let err = g.run(&["status"], &wt).unwrap_err();
    assert!(err.contains("dentro la cartella di lavoro"), "{err}");
    // Un gitdir fuori dalla cartella ma che non è quello di un worktree: fermo.
    let altrove = dir.path().join("altrove");
    std::fs::create_dir_all(&altrove).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", altrove.display())).unwrap();
    assert!(g
        .run(&["status"], &wt)
        .unwrap_err()
        .contains("non è quello di un worktree"));
    // Un `.git` che è un link: fermo.
    std::fs::remove_file(wt.join(".git")).unwrap();
    std::os::unix::fs::symlink(&evil, wt.join(".git")).unwrap();
    assert!(g
        .run(&["status"], &wt)
        .unwrap_err()
        .contains("link simbolico"));
}
