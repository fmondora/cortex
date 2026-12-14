//! T1 acceptance criteria (= bot spec §5) with the FAKE Claude, fixtures in /tmp.
#![cfg(unix)]

mod common;

use common::{arg_after, eventually, ChatEnv, Collector};
use cortex_tauri_lib::chat::model::{
    ChatMode, ChatWorkspace, FailureKind, MessageStatus, NoticeState, Role,
};
use cortex_tauri_lib::chat::store::{
    ChatEvent, CreateChatOpts, GrantScope, PermissionGrant, TurnStatus,
};
use std::time::{Duration, Instant};

const T: Duration = Duration::from_secs(15);

fn send(env: &ChatEnv, chat: &str, text: &str) -> std::sync::Arc<Collector> {
    let col = Collector::new();
    env.store
        .send(&env.project, chat, text, col.sink())
        .unwrap();
    col
}

fn new_chat(env: &ChatEnv) -> String {
    env.store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id
}

fn edit_chat(env: &ChatEnv) -> String {
    let id = new_chat(env);
    env.store
        .set_mode(&env.project.id, &id, ChatMode::Edit, true)
        .unwrap();
    id
}

/* ---------- 1. Chat multiple ---------- */

#[test]
fn three_chats_with_alternating_turns_stay_separate() {
    let env = ChatEnv::new("ok");
    let ids: Vec<String> = (0..3).map(|_| new_chat(&env)).collect();
    for round in 0..2 {
        for (i, id) in ids.iter().enumerate() {
            let col = send(&env, id, &format!("messaggio {round} alla chat {i}"));
            col.wait_finished(T);
            assert_eq!(col.status(), Some(TurnStatus::Complete));
        }
    }
    let mut sessions = vec![];
    for (i, id) in ids.iter().enumerate() {
        let c = env.store.open(&env.project.id, id).unwrap();
        let sid = c.claude_session_id.clone().unwrap();
        assert!(c.session_started);
        let users: Vec<&str> = c
            .messages
            .iter()
            .filter(|m| m.role == Role::User)
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(
            users,
            [
                format!("messaggio 0 alla chat {i}"),
                format!("messaggio 1 alla chat {i}")
            ]
        );
        let replies: Vec<&str> = c
            .messages
            .iter()
            .filter(|m| m.role == Role::Assistant)
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(
            replies,
            [format!("Ciao da {sid}"), format!("Ciao da {sid}")],
            "risposta nella chat sbagliata"
        );
        assert_eq!(c.title, format!("messaggio 0 alla chat {i}"));
        sessions.push(sid);
    }
    sessions.sort();
    sessions.dedup();
    assert_eq!(sessions.len(), 3);
}

/* ---------- 2. Persistenza ---------- */

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            // The store is writing while this copies (a crash snapshot): an atomic save's temporary
            // file listed above may already be renamed away; the chat file it replaces is copied
            // anyway (before or after the rename), as a crash would leave it.
            match std::fs::copy(e.path(), t) {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                r => {
                    r.unwrap();
                }
            }
        }
    }
}

#[test]
fn close_during_streaming_and_reopen() {
    let env = ChatEnv::new("slow");
    let other = new_chat(&env);
    send(&env, &other, "prima chat").wait_finished(T);
    let id = new_chat(&env);
    let col = send(&env, &id, "racconta");
    // Waits until the partial text has been saved (at most every save_interval).
    let chat_file = env.store.archive().chat_path(&env.project.id, &id);
    assert!(eventually(T, || std::fs::read_to_string(&chat_file)
        .is_ok_and(
            |t| t.contains("\"streaming\"") && t.contains("xxxx")
        )));
    // «Cortex closes»: the folder as it is now, while the process runs; then the fake dies.
    let snap = env.dir.path().join("dopo-il-crash");
    copy_dir(&env.data, &snap);
    let pid = env.store.turn_pid(&id).unwrap();
    unsafe { libc::kill(pid, libc::SIGKILL) };
    col.wait_finished(T);

    let gate = common::isolated_gate(&snap);
    let reopened = cortex_tauri_lib::chat::store::ChatStore::new(
        gate,
        cortex_tauri_lib::lock::EditLock::new(),
        common::config("ok", &env.log),
    );
    let list = reopened.list(&env.project.id);
    assert_eq!(list.chats.len(), 2);
    assert!(list
        .chats
        .iter()
        .all(|s| s.last_turn != cortex_tauri_lib::chat::model::ChatTurnState::Running));
    let c = reopened.open(&env.project.id, &id).unwrap();
    assert_eq!(c.title, "racconta");
    assert!(!c.turn_active);
    let partial = c
        .messages
        .iter()
        .find(|m| m.role == Role::Assistant)
        .unwrap();
    assert_eq!(partial.status, MessageStatus::Interrupted);
    assert!(partial.text.starts_with("xxxx"));
    assert!(c.messages.last().unwrap().text.contains("Cortex closed"));
    let o = reopened.open(&env.project.id, &other).unwrap();
    assert_eq!(o.messages.len(), 2);
    // Rewritten: at the next reopen nothing is «in progress» any more.
    let file = std::fs::read_to_string(reopened.archive().chat_path(&env.project.id, &id)).unwrap();
    assert!(!file.contains("\"streaming\"") && !file.contains("turnActive"));
}

#[test]
fn corrupt_file_does_not_lose_the_other_chats() {
    let env = ChatEnv::new("ok");
    let a = new_chat(&env);
    let b = new_chat(&env);
    send(&env, &a, "uno").wait_finished(T);
    send(&env, &b, "due").wait_finished(T);
    std::fs::write(
        env.store.archive().chat_path(&env.project.id, &a),
        "{ rotto",
    )
    .unwrap();
    let store = env.restart("ok");
    assert_eq!(store.list(&env.project.id).chats.len(), 2);
    assert!(store.open(&env.project.id, &a).is_err());
    let list = store.list(&env.project.id);
    assert_eq!(list.chats.len(), 1);
    assert!(list.warnings.iter().any(|w| w.contains("set aside")));
    assert_eq!(store.open(&env.project.id, &b).unwrap().title, "due");
}

/* ---------- 4. Resume ---------- */

#[test]
fn session_id_then_resume_even_after_restart() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "primo").wait_finished(T);
    send(&env, &id, "secondo").wait_finished(T);
    let store = env.restart("ok");
    let col = Collector::new();
    store.send(&env.project, &id, "terzo", col.sink()).unwrap();
    col.wait_finished(T);
    let calls = env.calls();
    assert_eq!(calls.len(), 3);
    let sid = arg_after(&calls[0].0, "--session-id").expect("primo turno con --session-id");
    assert!(arg_after(&calls[0].0, "--resume").is_none());
    for c in &calls[1..] {
        assert_eq!(arg_after(&c.0, "--resume").as_deref(), Some(sid.as_str()));
        assert!(arg_after(&c.0, "--session-id").is_none());
    }
    assert_eq!(arg_after(&calls[0].0, "-p").as_deref(), Some("primo"));
    assert_eq!(
        arg_after(&calls[0].0, "--output-format").as_deref(),
        Some("stream-json")
    );
    assert!(
        calls[0].0.contains(&"--verbose".to_string())
            && calls[0]
                .0
                .contains(&"--include-partial-messages".to_string())
    );
    assert_eq!(
        arg_after(&calls[0].0, "--permission-mode").as_deref(),
        Some("default")
    );
    assert_eq!(
        arg_after(&calls[0].0, "--setting-sources").as_deref(),
        Some("user")
    );
    assert_eq!(
        arg_after(&calls[0].0, "--tools").as_deref(),
        Some("Read,Glob,Grep")
    );
    assert_eq!(
        arg_after(&calls[0].0, "--disallowedTools").as_deref(),
        Some("Edit Write MultiEdit NotebookEdit Bash")
    );
}

#[test]
fn gone_session_then_restart_with_a_summary() {
    let env = ChatEnv::new("session_missing");
    let id = new_chat(&env);
    send(&env, &id, "ricorda il numero 42").wait_finished(T);
    let col = send(&env, &id, "che numero era?");
    let events = col.wait_finished(T);
    let failure = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::Failed { failure, .. } => Some(failure.clone()),
            _ => None,
        })
        .expect("Failed");
    assert_eq!(failure.kind, FailureKind::SessionNotFound);
    assert!(failure.hint.unwrap().contains("Start over with a summary"));
    let old_sid = env
        .store
        .open(&env.project.id, &id)
        .unwrap()
        .claude_session_id
        .unwrap();

    let col = Collector::new();
    env.store
        .restart_with_summary(&env.project, &id, col.sink())
        .unwrap()
        .unwrap();
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Complete));
    let calls = env.calls();
    let last = &calls.last().unwrap().0;
    let new_sid = arg_after(last, "--session-id").expect("sessione nuova");
    assert_ne!(new_sid, old_sid);
    let prompt = arg_after(last, "-p").unwrap();
    assert!(
        prompt.starts_with("[Context resumed by Cortex]"),
        "{prompt}"
    );
    assert!(prompt.contains("User: ricorda il numero 42"), "{prompt}");
    assert!(prompt.ends_with("\n\nche numero era?"));
    let c = env.store.open(&env.project.id, &id).unwrap();
    assert!(c.session_started && !c.resume_summary_pending);
    assert!(
        c.messages.iter().all(|m| m.failure.is_none()),
        "l'errore resta dopo la ripartenza"
    );
}

/* ---------- 5. Workspace ---------- */

fn write_sessions(env: &ChatEnv, status: &str, worktree: &std::path::Path) {
    let json = format!(
        r#"{{"version":2,"sessions":[{{"id":"AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE","projectID":"{}","title":"Sessione uno","slug":"uno","branch":"cortex/uno","baseBranch":"main","repositoryPath":"/tmp","worktreePath":"{}","createdAt":"2026-12-01T10:00:00Z","status":"{status}"}}]}}"#,
        env.project.id,
        worktree.display()
    );
    std::fs::write(env.data.join("sessions.json"), json).unwrap();
}

#[test]
fn process_runs_in_the_shown_folder() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "dove sei?").wait_finished(T);
    let real = std::fs::canonicalize(&env.project.root_path).unwrap();
    assert_eq!(env.calls()[0].1, real.to_string_lossy());

    let wt = env.dir.path().join("worktree-uno");
    std::fs::create_dir_all(&wt).unwrap();
    write_sessions(&env, "waiting", &wt);
    let ws = cortex_tauri_lib::sessions::available_workspaces(&env.data, &env.project.id);
    assert_eq!(ws.len(), 2);
    env.store
        .set_workspace(&env.project.id, &id, ws[1].clone())
        .unwrap();
    send(&env, &id, "e adesso?").wait_finished(T);
    let calls = env.calls();
    assert_eq!(
        calls[1].1,
        std::fs::canonicalize(&wt).unwrap().to_string_lossy()
    );
    // Same Claude session, and Claude knows the folder changed.
    assert!(arg_after(&calls[1].0, "--resume").is_some());
    assert!(arg_after(&calls[1].0, "-p")
        .unwrap()
        .starts_with("[Cortex note: the working folder is now"));
}

#[test]
fn merged_session_notice_and_no_change_without_confirmation() {
    let env = ChatEnv::new("ok");
    let wt = env.dir.path().join("worktree-uno");
    std::fs::create_dir_all(&wt).unwrap();
    write_sessions(&env, "running", &wt);
    let ws =
        cortex_tauri_lib::sessions::available_workspaces(&env.data, &env.project.id)[1].clone();
    let id = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                mode: None,
                workspace: Some(ws.clone()),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    send(&env, &id, "ciao").wait_finished(T);
    write_sessions(&env, "completed", &wt);
    let col = Collector::new();
    let err = env
        .store
        .send(&env.project, &id, "ancora", col.sink())
        .unwrap_err();
    assert_eq!(err.kind(), "conflict");
    let c = env.store.open(&env.project.id, &id).unwrap();
    assert!(c.workspace_lost);
    assert_eq!(c.workspace, ws, "lo spazio di lavoro non cambia da solo");
    assert_eq!(
        c.messages
            .iter()
            .filter(|m| m.text.contains("was merged"))
            .count(),
        1
    );
    // Reopened: the notice is not repeated.
    let store = env.restart("ok");
    let c = store.open(&env.project.id, &id).unwrap();
    assert_eq!(
        c.messages
            .iter()
            .filter(|m| m.text.contains("was merged"))
            .count(),
        1
    );
    // With the confirmation (the user's choice) it goes back to the main folder, read only.
    store
        .set_workspace(&env.project.id, &id, ChatWorkspace::default())
        .unwrap();
    let col = Collector::new();
    store.send(&env.project, &id, "ora", col.sink()).unwrap();
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Complete));
    // Discarded = gone from sessions.json: at reopen it says so and does not send.
    write_sessions(&env, "running", &wt);
    let id2 = store
        .create(
            &env.project,
            CreateChatOpts {
                mode: None,
                workspace: Some(ws.clone()),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    std::fs::write(
        env.data.join("sessions.json"),
        r#"{"version":2,"sessions":[]}"#,
    )
    .unwrap();
    let c = store.open(&env.project.id, &id2).unwrap();
    assert!(
        c.workspace_lost
            && c.messages
                .iter()
                .any(|m| m.text.contains("discarded or deleted")),
        "{:?}",
        c.messages
    );
    assert_eq!(c.workspace, ws);
    let col = Collector::new();
    assert_eq!(
        store
            .send(&env.project, &id2, "ci sei?", col.sink())
            .unwrap_err()
            .kind(),
        "conflict"
    );
}

/* ---------- 6. Permissions and denials ---------- */

#[test]
fn one_denial_one_event_then_allow_relaunches_with_the_rule() {
    let env = ChatEnv::new("denial");
    let id = new_chat(&env);
    let col = send(&env, &id, "esegui echo ciao");
    let events = col.wait_finished(T);
    let denied: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            ChatEvent::PermissionDenied { message_id, notice } => {
                Some((message_id.clone(), notice.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(denied.len(), 1, "un solo riquadro: {events:?}");
    let (notice_id, notice) = denied[0].clone();
    assert_eq!(notice.denials.len(), 1);
    assert_eq!(notice.denials[0].detail, "echo ciao");
    let c = env.store.open(&env.project.id, &id).unwrap();
    let pos = c.messages.iter().position(|m| m.id == notice_id).unwrap();
    // Under the right message: after this turn's answer, the chat's last one.
    assert_eq!(pos, c.messages.len() - 1);
    assert_eq!(c.messages[pos - 1].text, "Non ho potuto.");
    assert_eq!(
        c.messages
            .iter()
            .filter(|m| m.permission_notice.is_some())
            .count(),
        1
    );
    // Proposal: the exact command.
    let sugg = env
        .store
        .notice_suggestions(&env.project, &id, &notice_id)
        .unwrap();
    let rule = match &sugg[0] {
        cortex_tauri_lib::chat::permissions::Suggestion::Rule { rule, .. } => rule.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(rule, "Bash(echo ciao)");

    let col = Collector::new();
    let turn = env
        .store
        .allow_denied(
            &env.project,
            &id,
            &notice_id,
            PermissionGrant::Rule { rule: rule.clone() },
            GrantScope::Project,
            false,
            col.sink(),
        )
        .unwrap();
    assert!(turn.is_some(), "il turno va rilanciato");
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Complete));
    assert!(
        !col.events()
            .iter()
            .any(|e| matches!(e, ChatEvent::PermissionDenied { .. })),
        "al primo colpo"
    );
    let calls = env.calls();
    let last = &calls.last().unwrap().0;
    assert!(arg_after(last, "--allowedTools")
        .unwrap()
        .contains("Bash(echo ciao)"));
    assert_eq!(
        arg_after(last, "--tools").as_deref(),
        Some("Read,Glob,Grep,Bash")
    );
    assert_eq!(
        arg_after(last, "--resume"),
        arg_after(&calls[0].0, "--session-id")
    );
    let c = env.store.open(&env.project.id, &id).unwrap();
    assert_eq!(
        c.messages[pos].permission_notice.as_ref().unwrap().state,
        NoticeState::Resent
    );
    assert_eq!(
        c.messages.iter().filter(|m| m.role == Role::User).count(),
        1,
        "il messaggio non si ripete"
    );

    // The project's rules hold for new chats…
    let fresh = env.store.open(&env.project.id, &new_chat(&env)).unwrap();
    assert!(fresh.permissions.bash_rules.contains(&rule));
    assert!(env.data.join("chat-permissions.json").exists());
}

#[test]
fn project_rules_do_not_change_existing_chats() {
    let env = ChatEnv::new("denial");
    let existing = new_chat(&env);
    let id = new_chat(&env);
    let col = send(&env, &id, "esegui");
    let events = col.wait_finished(T);
    let notice_id = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::PermissionDenied { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .unwrap();
    let col = Collector::new();
    env.store
        .allow_denied(
            &env.project,
            &id,
            &notice_id,
            PermissionGrant::Rule {
                rule: "Bash(echo ciao)".into(),
            },
            GrantScope::Project,
            false,
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    let e = env.store.open(&env.project.id, &existing).unwrap();
    assert!(e.permissions.bash_rules.is_empty());
    // «For this chat»: the defaults do not change.
    let env2 = ChatEnv::new("denial");
    let id = new_chat(&env2);
    let events = send(&env2, &id, "esegui").wait_finished(T);
    let notice_id = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::PermissionDenied { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .unwrap();
    let col = Collector::new();
    env2.store
        .allow_denied(
            &env2.project,
            &id,
            &notice_id,
            PermissionGrant::Rule {
                rule: "Bash(echo ciao)".into(),
            },
            GrantScope::Chat,
            false,
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    assert!(env2
        .store
        .project_defaults(&env2.project.id)
        .bash_rules
        .is_empty());
    assert!(!env2.data.join("chat-permissions.json").exists());
}

#[test]
fn later_closes_the_pane_without_relaunching() {
    let env = ChatEnv::new("denial");
    let id = new_chat(&env);
    let events = send(&env, &id, "esegui").wait_finished(T);
    let notice_id = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::PermissionDenied { message_id, .. } => Some(message_id.clone()),
            _ => None,
        })
        .unwrap();
    env.store
        .dismiss_notice(&env.project.id, &id, &notice_id)
        .unwrap();
    let c = env.store.open(&env.project.id, &id).unwrap();
    assert_eq!(
        c.messages
            .last()
            .unwrap()
            .permission_notice
            .as_ref()
            .unwrap()
            .state,
        NoticeState::Dismissed
    );
    assert_eq!(env.calls().len(), 1);
}

/* ---------- 7. Lock ---------- */

#[test]
fn second_edit_chat_runs_read_only_and_says_so() {
    let env = ChatEnv::new("ignore_term");
    let a = edit_chat(&env);
    let b = edit_chat(&env);
    let col_a = send(&env, &a, "scrivi");
    col_a.wait_for(T, |e| {
        e.iter().any(|e| matches!(e, ChatEvent::TextDelta { .. }))
    });
    let owner = env
        .store
        .lock_status(&env.project.root_path)
        .expect("lock della prima chat");
    assert_eq!(owner.label(), format!("chat {a}"));
    let col_b = send(&env, &b, "[scenario:ok] scrivi anche tu");
    let events = col_b.wait_finished(T);
    match &events[0] {
        ChatEvent::TurnStarted {
            read_only_because_locked: true,
            lock_owner: Some(o),
            ..
        } => assert_eq!(o.id, a),
        other => panic!("{other:?}"),
    }
    let calls = env.calls();
    let b_call = calls
        .iter()
        .find(|c| arg_after(&c.0, "-p").unwrap().contains("anche tu"))
        .unwrap();
    assert_eq!(
        arg_after(&b_call.0, "--permission-mode").as_deref(),
        Some("default")
    );
    let c = env.store.open(&env.project.id, &b).unwrap();
    assert!(c
        .messages
        .iter()
        .any(|m| m.text.contains("taken by the chat") && m.text.contains("read-only")));
    assert_eq!(
        c.mode,
        ChatMode::Edit,
        "la modalità della chat resta Modifica"
    );
    // Stop (SIGTERM ignored → SIGKILL): releases the lock.
    env.store.stop(&a);
    col_a.wait_finished(T);
    assert!(env.store.lock_status(&env.project.root_path).is_none());
}

#[test]
fn lock_is_released_on_end_stop_crash_and_sigkill() {
    // Fine.
    let env = ChatEnv::new("ok");
    let id = edit_chat(&env);
    let col = send(&env, &id, "ciao");
    col.wait_finished(T);
    assert!(env.lock.is_empty());
    let call = &env.calls()[0].0;
    assert_eq!(
        arg_after(call, "--permission-mode").as_deref(),
        Some("acceptEdits")
    );
    assert_eq!(
        arg_after(call, "--tools").as_deref(),
        Some("Read,Glob,Grep,Edit,Write")
    );
    // Crash.
    let col = send(&env, &id, "[scenario:crash] vai");
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Failed));
    assert!(env.lock.is_empty());
    // Stop.
    let col = send(&env, &id, "[scenario:slow] vai");
    col.wait_for(T, |e| {
        e.iter().any(|e| matches!(e, ChatEvent::TextDelta { .. }))
    });
    assert!(!env.lock.is_empty());
    env.store.stop(&id);
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Stopped));
    assert!(env.lock.is_empty());
    // SIGKILL from outside.
    let col = send(&env, &id, "[scenario:ignore_term] vai");
    col.wait_for(T, |e| {
        e.iter().any(|e| matches!(e, ChatEvent::TextDelta { .. }))
    });
    assert!(!env.lock.is_empty());
    let pid = env.store.turn_pid(&id).unwrap();
    unsafe { libc::kill(-pid, libc::SIGKILL) };
    col.wait_finished(T);
    assert_eq!(col.status(), Some(TurnStatus::Failed));
    let f = col
        .events()
        .iter()
        .find_map(|e| match e {
            ChatEvent::Failed { failure, .. } => Some(failure.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(f.kind, FailureKind::Signal);
    assert!(env.lock.is_empty());
}

/* ---------- 8. Errors ---------- */

fn failure_of(scenario: &str) -> cortex_tauri_lib::chat::model::Failure {
    let env = ChatEnv::new(scenario);
    let id = new_chat(&env);
    let col = send(&env, &id, "prova");
    let events = col.wait_finished(T);
    assert_eq!(
        col.status(),
        Some(TurnStatus::Failed),
        "{scenario}: {events:?}"
    );
    let f = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::Failed { failure, .. } => Some(failure.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{scenario}: nessun Failed"));
    assert!(
        f.hint.as_ref().is_some_and(|h| !h.is_empty()),
        "{scenario}: senza suggerimento"
    );
    // On disk too, readable.
    let c = env.store.open(&env.project.id, &id).unwrap();
    assert_eq!(
        c.messages.last().unwrap().failure.as_ref(),
        Some(&f),
        "{scenario}: {:#?}",
        c.messages
    );
    f
}

#[test]
fn every_error_has_kind_and_hint() {
    assert_eq!(failure_of("crash").kind, FailureKind::Generic);
    assert_eq!(failure_of("malformed").kind, FailureKind::MalformedOutput);
    let login = failure_of("login_expired");
    assert_eq!(login.kind, FailureKind::NotAuthenticated);
    assert!(login.lines.iter().any(|l| l.contains("Not logged in")));
    assert_eq!(failure_of("network").kind, FailureKind::Network);
    // CLI missing: nonexistent path.
    let env = ChatEnv::with(|c| c.claude_bin = Some("/tmp/cortex-tauri-non-esiste/claude".into()));
    let id = new_chat(&env);
    let col = send(&env, &id, "ciao");
    let events = col.wait_finished(T);
    let f = events
        .iter()
        .find_map(|e| match e {
            ChatEvent::Failed { failure, .. } => Some(failure.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(f.kind, FailureKind::ClaudeNotFound);
    assert!(f.hint.is_some());
    assert!(!env.store.is_active(&id));
}

#[test]
fn crash_keeps_the_text_received() {
    let env = ChatEnv::new("crash");
    let id = new_chat(&env);
    send(&env, &id, "vai").wait_finished(T);
    let c = env.store.open(&env.project.id, &id).unwrap();
    let a = c
        .messages
        .iter()
        .find(|m| m.role == Role::Assistant)
        .unwrap();
    assert_eq!(a.text, "Sto per cadere");
    assert_eq!(a.status, MessageStatus::Interrupted);
}

#[test]
fn silence_produces_stalled_then_wait_and_stop() {
    let env = ChatEnv::with(|c| {
        c.env[0].1 = "silence".into();
        c.inactivity = Duration::from_millis(300);
    });
    let id = new_chat(&env);
    let col = send(&env, &id, "ci sei?");
    col.wait_for(T, |e| {
        e.iter().any(|e| matches!(e, ChatEvent::Stalled { .. }))
    });
    // «Wait»: the timer re-arms and says it again.
    env.store.continue_waiting(&id);
    col.wait_for(T, |e| {
        e.iter()
            .filter(|e| matches!(e, ChatEvent::Stalled { .. }))
            .count()
            >= 2
    });
    let t0 = Instant::now();
    env.store.stop(&id);
    col.wait_finished(T);
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert_eq!(col.status(), Some(TurnStatus::Stopped));
}

#[test]
fn stop_within_2_seconds_and_keeps_the_text() {
    let env = ChatEnv::new("ignore_term");
    let id = new_chat(&env);
    let col = send(&env, &id, "lavora");
    col.wait_for(T, |e| {
        e.iter().any(|e| matches!(e, ChatEvent::TextDelta { .. }))
    });
    let t0 = Instant::now();
    env.store.stop(&id);
    col.wait_finished(T);
    let took = t0.elapsed();
    assert!(took < Duration::from_secs(2), "Stop in {took:?}");
    let c = env.store.open(&env.project.id, &id).unwrap();
    let a = c
        .messages
        .iter()
        .find(|m| m.role == Role::Assistant)
        .unwrap();
    assert_eq!(a.text, "Lavoro");
    assert_eq!(a.status, MessageStatus::Interrupted);
    assert_eq!(c.messages.last().unwrap().text, "Interrupted.");
    let run = c.last_run.unwrap();
    assert!(run.stopped && run.killed);
}

/* ---------- 9. Concorrenza ---------- */

#[test]
fn three_chats_streaming_together_all_finish_in_order() {
    let env = ChatEnv::new("slow");
    let ids: Vec<String> = (0..3).map(|_| new_chat(&env)).collect();
    let cols: Vec<_> = ids
        .iter()
        .map(|id| send(&env, id, "scrivi tanto"))
        .collect();
    // In parallel: all three are streaming before any finishes (one at a time, the first would end before
    // the third starts). Order, not wall time: a busy CI runner stretches every turn alike.
    for col in &cols {
        col.wait_for(T, |e| e.iter().any(|e| matches!(e, ChatEvent::TextDelta { .. })));
    }
    for col in &cols {
        assert!(
            !col.events()
                .iter()
                .any(|e| matches!(e, ChatEvent::Finished { .. })),
            "a turn finished before all three were streaming"
        );
    }
    for col in &cols {
        col.wait_finished(Duration::from_secs(20));
        assert_eq!(col.status(), Some(TurnStatus::Complete));
    }
    for (id, col) in ids.iter().zip(&cols) {
        let ev = col.events();
        assert!(
            matches!(ev.first(), Some(ChatEvent::TurnStarted { chat_id, .. }) if chat_id == id)
        );
        assert!(matches!(ev.last(), Some(ChatEvent::Finished { .. })));
        let deltas: Vec<&ChatEvent> = ev
            .iter()
            .filter(|e| matches!(e, ChatEvent::TextDelta { .. }))
            .collect();
        assert_eq!(deltas.len(), 40);
        let mut ids_seen: Vec<&String> = deltas
            .iter()
            .map(|e| match e {
                ChatEvent::TextDelta { message_id, .. } => message_id,
                _ => unreachable!(),
            })
            .collect();
        ids_seen.dedup();
        assert_eq!(ids_seen.len(), 1, "tutti i delta allo stesso messaggio");
        let c = env.store.open(&env.project.id, id).unwrap();
        let a = c
            .messages
            .iter()
            .find(|m| m.role == Role::Assistant)
            .unwrap();
        assert_eq!(a.text.len(), 40 * 512);
        assert_eq!(&a.id, ids_seen[0]);
    }
}

/* ---------- Other ---------- */

#[test]
fn partial_text_is_saved_at_most_every_interval() {
    let env = ChatEnv::with(|c| {
        c.env[0].1 = "slow".into();
        c.save_interval = Duration::from_millis(500);
    });
    let id = new_chat(&env);
    let path = env.store.archive().chat_path(&env.project.id, &id);
    let t0 = Instant::now();
    let col = send(&env, &id, "conta le scritture");
    let mut mtimes = std::collections::BTreeSet::new();
    while !col
        .events()
        .iter()
        .any(|e| matches!(e, ChatEvent::Finished { .. }))
    {
        if let Ok(m) = std::fs::metadata(&path) {
            mtimes.insert(m.modified().unwrap());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Saves every 0.5 s: one per interval of the turn's real length (~2 s here, longer on a busy CI runner)
    // plus the first and the last, not one per delta (40).
    let took = t0.elapsed();
    let max = (took.as_millis() / 500) as usize + 2;
    assert!(mtimes.len() <= max, "{} scritture in {took:?}, al massimo {max}", mtimes.len());
    assert!(mtimes.len() < 40, "{} scritture", mtimes.len());
}

#[test]
fn read_only_is_read_but_not_sent() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "ciao").wait_finished(T);
    let gate = std::sync::Arc::new(cortex_tauri_lib::gate::WriteGate::new(
        cortex_tauri_lib::data_dir::DataDirInfo {
            path: env.data.clone(),
            isolated: false,
            writable: false,
            readonly_reason: Some(cortex_tauri_lib::data_dir::ReadonlyReason::RealDataProtected),
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let ro = cortex_tauri_lib::chat::store::ChatStore::new(
        gate,
        cortex_tauri_lib::lock::EditLock::new(),
        common::config("ok", &env.log),
    );
    let before = common::snapshot(&env.store.archive().project_dir(&env.project.id));
    assert_eq!(ro.open(&env.project.id, &id).unwrap().messages.len(), 2);
    let col = Collector::new();
    assert_eq!(
        ro.send(&env.project, &id, "posso?", col.sink())
            .unwrap_err()
            .kind(),
        "readOnly"
    );
    assert_eq!(
        ro.create(&env.project, CreateChatOpts::default())
            .unwrap_err()
            .kind(),
        "readOnly"
    );
    assert_eq!(
        common::snapshot(&env.store.archive().project_dir(&env.project.id)),
        before
    );
    assert_eq!(env.calls().len(), 1);
}

#[test]
fn swift_app_open_before_a_write_blocks_and_says_so() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    struct Toggle(Arc<AtomicBool>);
    impl cortex_tauri_lib::data_dir::ProcessProbe for Toggle {
        fn swift_app_running(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
        fn pid_alive(&self, _: u32) -> bool {
            false
        }
        fn own_pid(&self) -> u32 {
            1
        }
    }
    let env = ChatEnv::new("ok");
    let swift = Arc::new(AtomicBool::new(false));
    let gate = Arc::new(cortex_tauri_lib::gate::WriteGate::new(
        cortex_tauri_lib::data_dir::DataDirInfo {
            path: env.data.clone(),
            isolated: false,
            writable: true,
            readonly_reason: None,
        },
        Box::new(Toggle(Arc::clone(&swift))),
    ));
    let changed = Arc::new(AtomicBool::new(false));
    let c2 = Arc::clone(&changed);
    gate.set_on_change(Box::new(move |info| {
        assert!(!info.writable);
        c2.store(true, Ordering::SeqCst);
    }));
    let store = cortex_tauri_lib::chat::store::ChatStore::new(
        Arc::clone(&gate),
        cortex_tauri_lib::lock::EditLock::new(),
        common::config("ok", &env.log),
    );
    let id = store
        .create(&env.project, CreateChatOpts::default())
        .unwrap()
        .id;
    swift.store(true, Ordering::SeqCst);
    let before = common::snapshot(&store.archive().project_dir(&env.project.id));
    assert_eq!(
        store
            .rename(&env.project.id, &id, "nuovo")
            .unwrap_err()
            .kind(),
        "readOnly"
    );
    assert!(changed.load(Ordering::SeqCst), "la UI va avvisata");
    assert_eq!(
        gate.info().readonly_reason,
        Some(cortex_tauri_lib::data_dir::ReadonlyReason::SwiftAppRunning)
    );
    // Even if the Swift app closes, this session stays read only.
    swift.store(false, Ordering::SeqCst);
    assert!(gate.check().is_err());
    assert_eq!(
        common::snapshot(&store.archive().project_dir(&env.project.id)),
        before
    );
}

#[test]
fn duplicate_rename_archive() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "prima domanda").wait_finished(T);
    let s = env
        .store
        .rename(&env.project.id, &id, "  Titolo nuovo ")
        .unwrap();
    assert_eq!(s.title, "Titolo nuovo");
    let dup = env.store.duplicate(&env.project.id, &id).unwrap();
    assert_eq!(dup.title, "Titolo nuovo (copy)");
    let col = Collector::new();
    env.store
        .send(&env.project, &dup.id, "seguito", col.sink())
        .unwrap();
    col.wait_finished(T);
    let last = env.calls().last().unwrap().0.clone();
    assert!(arg_after(&last, "--session-id").is_some(), "nuova sessione");
    assert!(arg_after(&last, "-p")
        .unwrap()
        .contains("User: prima domanda"));
    let a = env.store.archive_chat(&env.project.id, &id).unwrap();
    assert!(a.archived);
    let u = env.store.unarchive_chat(&env.project.id, &id).unwrap();
    assert!(!u.archived && u.updated_at > a.updated_at);
    // Edit on the main folder: confirmation needed.
    assert_eq!(
        env.store
            .set_mode(&env.project.id, &id, ChatMode::Edit, false)
            .unwrap_err()
            .kind(),
        "conflict"
    );
}

#[test]
fn switching_to_edit_from_a_denial_on_the_main_folder_asks_confirmation() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "ciao").wait_finished(T);
    // Any pane is enough: the check comes first.
    let col = Collector::new();
    let err = env
        .store
        .allow_denied(
            &env.project,
            &id,
            "NESSUNO",
            PermissionGrant::EditMode,
            GrantScope::Chat,
            false,
            col.sink(),
        )
        .unwrap_err();
    assert_eq!(err.kind(), "conflict");
    assert_eq!(
        env.store.open(&env.project.id, &id).unwrap().mode,
        ChatMode::ReadOnly
    );
    assert_eq!(env.calls().len(), 1, "nessun turno rilanciato");
}

/// T18a: the Knowledge view reads a chat as it is: an interrupted turn on disk is not fixed (that is
/// `open`'s job, when the chat itself is opened), nothing is written.
#[test]
fn read_only_for_knowledge_never_writes() {
    let env = ChatEnv::new("ok");
    let id = new_chat(&env);
    send(&env, &id, "ciao").wait_finished(T);
    let path = env.store.archive().chat_path(&env.project.id, &id);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["conversation"]["turnActive"] = true.into();
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    let gate = std::sync::Arc::new(cortex_tauri_lib::gate::WriteGate::new(
        cortex_tauri_lib::data_dir::DataDirInfo {
            path: env.data.clone(),
            isolated: true,
            writable: true,
            readonly_reason: None,
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let fresh = cortex_tauri_lib::chat::store::ChatStore::new(
        gate,
        cortex_tauri_lib::lock::EditLock::new(),
        common::config("ok", &env.log),
    );
    let before = common::snapshot(&env.store.archive().project_dir(&env.project.id));
    let c = fresh.read_only(&env.project.id, &id).unwrap();
    assert!(c.turn_active, "read as it is");
    assert_eq!(c.messages.len(), 2);
    assert!(fresh
        .read_only(&env.project.id, "C0000000-0000-4000-8000-0000000000FF")
        .is_err());
    assert!(fresh
        .read_only("AAAAAAAA-0000-4000-8000-000000000009", &id)
        .is_err());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        common::snapshot(&env.store.archive().project_dir(&env.project.id)),
        before
    );
}
