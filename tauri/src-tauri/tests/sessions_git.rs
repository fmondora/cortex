//! T2 criterion 2: Sessions on a test git repository in /tmp. A fake agent (a script in /tmp) edits
//! and commits in the worktree; expected diff; Approve = merge `--no-ff`; Discard removes worktree
//! and branch; a dirty repository and a conflict give readable errors and change nothing.
//! git always isolated: no global or system configuration of the user.
#![cfg(unix)]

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
            overrides: Default::default(),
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
fn create_diff_and_approve_with_merge_no_ff() {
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

    // Log on the Channel and to file; outcome «waiting for review».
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
    // The write lock on the worktree was there only while the agent was working.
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
    assert_eq!(d.text, "2 files · +3 −1");
    assert_eq!(
        e.store.view(&id).unwrap().diff_text.as_deref(),
        Some("2 files · +3 −1")
    );

    let before = e.head();
    let r = e.store.approve(&id).unwrap();
    assert!(r.warning.is_none(), "{:?}", r.warning);
    assert_eq!(r.session.session.status, SessionStatus::Completed);
    assert_eq!(r.merge_commit, e.head());
    // --no-ff: merge commit with two parents, the first is the base from before.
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
    // Persisted like Swift: completed, with the commit.
    let text = std::fs::read_to_string(e.data.join("sessions.json")).unwrap();
    assert!(text.contains("\"status\" : \"completed\""));
    assert!(text.contains(&r.merge_commit));
    assert!(text.contains("cortex\\/crea-la-pagina"));
}

#[test]
fn discard_removes_worktree_and_branch_even_with_changes() {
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
            .contains("The session worktree has uncommitted changes"),
        "{err}"
    );

    let e = env();
    let id = e.start("crea la pagina");
    std::fs::write(e.repo.join("README.md"), "modificato ma non committato\n").unwrap();
    let head = e.head();
    let err = e.store.approve(&id).unwrap_err();
    assert_eq!(
        err.to_string(),
        "The main repository has uncommitted changes: commit or stash them before merging."
    );
    assert_eq!(e.head(), head);
    assert_eq!(e.store.session(&id).unwrap().status, SessionStatus::Waiting);
    // On another branch: message with the names.
    git(&e.repo, &["checkout", "-q", "--", "README.md"]);
    git(&e.repo, &["checkout", "-q", "-b", "altro"]);
    let err = e.store.approve(&id).unwrap_err();
    assert!(
        err.to_string()
            .contains("is on “altro”, not on the base branch “main”"),
        "{err}"
    );
}

#[test]
fn conflict_aborted_and_nothing_changes() {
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
        msg.starts_with("Merge failed, the base branch stayed as it was."),
        "{msg}"
    );
    assert!(msg.contains("CONFLICT"), "{msg}");
    assert_eq!(e.head(), head);
    assert!(git(&e.repo, &["status", "--porcelain"]).is_empty());
    assert!(!e.repo.join(".git/MERGE_HEAD").exists());
    let s = e.store.session(&id).unwrap();
    assert_eq!(s.status, SessionStatus::Waiting);
    assert!(Path::new(&s.worktree_path).exists());
    // The buttons are active again.
    assert!(!e.store.view(&id).unwrap().busy);
}

#[test]
fn failed_agent_shows_the_last_lines() {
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
fn stop_interrupts_and_releases_the_lock() {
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
    // Approve/Discard cannot be used while the agent works.
    assert!(e
        .store
        .approve(&id)
        .unwrap_err()
        .to_string()
        .contains("The agent is working"));
    e.store.stop_agent(&id);
    assert!(e.store.wait_for_agent(&id, WAIT));
    assert_eq!(
        e.store.session(&id).unwrap().status,
        SessionStatus::Interrupted
    );
    assert!(e.lock.holder(&v.session.worktree_path).is_none());
}

#[test]
fn sessions_reloaded_after_restart() {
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
            overrides: Default::default(),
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
    // The log is re-read from the file.
    assert!(store2.attach_log(&id, None).unwrap().contains("fatto"));
}

#[test]
fn non_git_project_or_missing_agent_creates_nothing() {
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
    assert_eq!(err.to_string(), "The area is not a git repository.");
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
        err.to_string().starts_with("The agent did not start"),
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
fn log_reattached_midway_without_gaps_or_duplicates() {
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
fn newer_sessions_json_stays_intact_and_no_starts() {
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
fn a_flag_in_the_prompt_is_not_a_dangerous_argument() {
    let e = env();
    let id = e.start("spiega --dangerously-skip-permissions");
    let s = e.store.session(&id).unwrap();
    let log = std::fs::read_to_string(&s.agent.as_ref().unwrap().log_path).unwrap();
    assert!(log.contains("agente finto: spiega --dangerously-skip-permissions"));
}

/* ---------- T3: Attentions and «Running» from the Sessions ---------- */

#[test]
fn ready_or_failed_session_creates_an_attention_approve_resolves_it() {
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
    assert!(a.detail.contains("review the diff"), "{}", a.detail);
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
fn session_agent_running_and_stopped_from_the_registry() {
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
fn git_does_not_follow_a_gitdir_inside_the_working_folder() {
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
    // The real worktree passes.
    assert!(g.run(&["status", "--porcelain"], &wt).is_ok());
    // An agent making its own gitdir inside the worktree (with a config that runs things): stopped.
    let evil = wt.join("cartella/.gitx");
    std::fs::create_dir_all(&evil).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: cartella/.gitx\n").unwrap();
    let err = g.run(&["status"], &wt).unwrap_err();
    assert!(err.contains("inside the working folder"), "{err}");
    // A gitdir outside the folder but not a worktree's: stopped.
    let altrove = dir.path().join("altrove");
    std::fs::create_dir_all(&altrove).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", altrove.display())).unwrap();
    assert!(g
        .run(&["status"], &wt)
        .unwrap_err()
        .contains("is not a worktree's one"));
    // A `.git` that is a link: stopped.
    std::fs::remove_file(wt.join(".git")).unwrap();
    std::os::unix::fs::symlink(&evil, wt.join(".git")).unwrap();
    assert!(g
        .run(&["status"], &wt)
        .unwrap_err()
        .contains("symbolic link"));
}

/* ---------- T14: review fixes ---------- */

/// T14 (R-4): Approve and Discard are refused while someone else (a chat, a terminal agent) holds
/// the worktree's lock; the worktree survives.
#[test]
fn t14_approve_and_discard_refused_while_the_worktree_is_held() {
    let e = env();
    let v = e
        .store
        .create_workspace_session(PID, "alfa", e.repo.to_str().unwrap(), "Lavoro")
        .unwrap();
    let id = v.session.id.clone();
    let wt = v.session.worktree_path.clone();
    std::fs::write(Path::new(&wt).join("bozza.md"), "lavoro in corso\n").unwrap();
    let held = e
        .lock
        .acquire(&wt, LockOwner::chat("CHAT-1", "Chat al lavoro"))
        .unwrap();
    let err = e.store.approve(&id).unwrap_err();
    assert_eq!(err.kind(), "conflict", "{}", err.message());
    assert!(
        err.message().contains("Chat al lavoro"),
        "{}",
        err.message()
    );
    let err = e.store.discard(&id).unwrap_err();
    assert_eq!(err.kind(), "conflict", "{}", err.message());
    assert!(Path::new(&wt).join("bozza.md").exists(), "work destroyed");
    assert_eq!(e.lock.holder(&wt).map(|o| o.id), Some("CHAT-1".into()));
    drop(held);
    e.store.discard(&id).unwrap();
    assert!(!Path::new(&wt).exists());
    assert!(e.lock.holder(&wt).is_none());
}

/// T14 (R-4, R-5): a pipeline run holds its worktree's lock until it ends; meanwhile no Approve or
/// Discard.
#[test]
fn t14_pipeline_run_holds_the_worktree_lock_until_it_ends() {
    let e = env();
    let s = e
        .store
        .create_for_pipeline(PID, "alfa", e.repo.to_str().unwrap(), "Pipeline prova")
        .unwrap();
    let wt = s.worktree_path.clone();
    assert_eq!(
        e.lock.holder(&wt).map(|o| (o.kind, o.id)),
        Some(("sessione".to_string(), s.id.clone()))
    );
    let err = e.store.discard(&s.id).unwrap_err();
    assert_eq!(err.kind(), "conflict", "{}", err.message());
    assert!(Path::new(&wt).exists());
    let err = e.store.approve(&s.id).unwrap_err();
    assert_eq!(err.kind(), "conflict", "{}", err.message());
    e.store.pipeline_ended(&s.id, true);
    assert!(e.lock.holder(&wt).is_none());
    e.store.discard(&s.id).unwrap();
    assert!(!Path::new(&wt).exists());
}

/// T14 (R-5): a Session agent does not start in a worktree someone else holds.
#[test]
fn t14_session_agent_does_not_start_in_a_held_worktree() {
    let e = env();
    let real_repo = std::fs::canonicalize(&e.repo).unwrap();
    let predicted = real_repo
        .parent()
        .unwrap()
        .join(".cortex-worktrees/alfa/crea-la-pagina");
    let held = e
        .lock
        .acquire(
            predicted.to_str().unwrap(),
            LockOwner::terminal("TERM-1", "Claude Code"),
        )
        .unwrap();
    let v = e
        .store
        .start(
            PID,
            "alfa",
            e.repo.to_str().unwrap(),
            None,
            "crea la pagina",
            AgentKind::Custom,
            None,
        )
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(&v.session.worktree_path).unwrap(),
        predicted
    );
    assert!(e.store.wait_for_agent(&v.session.id, WAIT));
    let view = e.store.view(&v.session.id).unwrap();
    assert_eq!(view.session.status, SessionStatus::Failed);
    assert!(
        view.failure_lines
            .iter()
            .any(|l| l.contains("the terminal “Claude Code”")),
        "{:?}",
        view.failure_lines
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !predicted.join("pagina.md").exists(),
        "the agent ran in a held worktree"
    );
    assert_eq!(
        e.lock.holder(predicted.to_str().unwrap()).map(|o| o.id),
        Some("TERM-1".into())
    );
    drop(held);
}

/// T14 (R-8): Discard deletes the agent's log only inside `logs/`, never a file an edited
/// sessions.json points at.
#[test]
fn t14_discard_never_deletes_a_log_outside_the_logs_folder() {
    let e = env();
    let id = e.start("crea la pagina");
    let outside = e.data.parent().unwrap().join("note.md");
    std::fs::write(&outside, "mie note\n").unwrap();
    let file = e.data.join("sessions.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let s = v["sessions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == id.as_str())
        .unwrap();
    s["agent"]["logPath"] = outside.to_string_lossy().into_owned().into();
    std::fs::write(&file, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.store.load();
    e.store.discard(&id).unwrap();
    assert!(outside.exists(), "a file outside logs/ was deleted");
    // A log inside logs/ is still deleted.
    let id = e.start("crea la pagina");
    let log = e.store.session(&id).unwrap().agent.unwrap().log_path;
    assert!(Path::new(&log).exists());
    e.store.discard(&id).unwrap();
    assert!(!Path::new(&log).exists());
}

/// T14 (R-8): a branch or a worktree path in sessions.json that is not a Cortex Session's is never
/// merged, force-removed or deleted.
#[test]
fn t14_discard_and_approve_refuse_foreign_branch_or_worktree() {
    let e = env();
    git(&e.repo, &["branch", "importante"]);
    let other = e.repo.parent().unwrap().join("altro-worktree");
    git(
        &e.repo,
        &[
            "worktree",
            "add",
            "-q",
            other.to_str().unwrap(),
            "importante",
        ],
    );
    std::fs::write(other.join("lavoro.md"), "non salvato\n").unwrap();
    let v = e
        .store
        .create_workspace_session(PID, "alfa", e.repo.to_str().unwrap(), "Lavoro")
        .unwrap();
    let id = v.session.id.clone();
    let file = e.data.join("sessions.json");
    let edit = |key: &str, value: &str| {
        let mut j: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let s = j["sessions"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s["id"] == id.as_str())
            .unwrap();
        s[key] = value.into();
        std::fs::write(&file, serde_json::to_vec_pretty(&j).unwrap()).unwrap();
        e.store.load();
    };
    edit("worktreePath", other.to_str().unwrap());
    edit("branch", "importante");
    assert!(e.store.discard(&id).is_err());
    assert!(e.store.approve(&id).is_err());
    assert!(
        other.join("lavoro.md").exists(),
        "a foreign worktree was removed"
    );
    assert!(!git(&e.repo, &["branch", "--list", "importante"]).is_empty());
    edit("branch", "-D");
    assert!(e.store.discard(&id).is_err());
    assert!(other.join("lavoro.md").exists());
}
