//! Criterio 2 (parte su disco): file corrotti e di versione più recente in backup, le altre chat
//! restano; indice mancante o rotto ricostruito; in sola lettura nulla si sposta.

mod common;

use common::{snapshot, tmp, PROJECT_ID};
use cortex_tauri_lib::chat::archive::{Archive, LoadFailure};
use cortex_tauri_lib::chat::model::{
    ChatMode, ChatWorkspace, Conversation, Message, MessageStatus, Role,
};

fn chat(title: &str) -> Conversation {
    let mut c = Conversation::new(
        PROJECT_ID,
        ChatMode::ReadOnly,
        ChatWorkspace::default(),
        Default::default(),
    );
    c.title = title.into();
    c.messages.push(Message::new(
        Role::User,
        format!("ciao {title}"),
        MessageStatus::Complete,
    ));
    c
}

fn setup() -> (tempfile::TempDir, Archive, Vec<Conversation>) {
    let d = tmp();
    let a = Archive::new(d.path());
    let chats: Vec<Conversation> = ["uno", "due", "tre"].iter().map(|t| chat(t)).collect();
    for c in &chats {
        a.write_chat(c).unwrap();
    }
    let summaries: Vec<_> = chats.iter().map(|c| c.summary()).collect();
    a.write_index(PROJECT_ID, &summaries).unwrap();
    (d, a, chats)
}

fn names(a: &Archive) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(a.project_dir(PROJECT_ID))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn file_corrotto_in_backup_le_altre_restano() {
    let (_d, a, chats) = setup();
    std::fs::write(a.chat_path(PROJECT_ID, &chats[1].id), "{ rotto").unwrap();
    match a.load_chat(PROJECT_ID, &chats[1].id, true) {
        Err(LoadFailure::Corrupt(Some(b))) => {
            assert!(b.starts_with(&format!("{}.corrotto-", chats[1].id)), "{b}")
        }
        other => panic!("{other:?}"),
    }
    assert!(names(&a).iter().any(|n| n.contains(".corrotto-")));
    // Il contenuto rotto è conservato.
    let backup = names(&a)
        .into_iter()
        .find(|n| n.contains(".corrotto-"))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(a.project_dir(PROJECT_ID).join(backup)).unwrap(),
        "{ rotto"
    );
    for c in [&chats[0], &chats[2]] {
        assert_eq!(a.load_chat(PROJECT_ID, &c.id, true).unwrap().title, c.title);
    }
    let idx = a.load_index(PROJECT_ID, true);
    assert_eq!(idx.chats.len(), 2);
}

#[test]
fn versione_piu_recente_in_backup() {
    let (_d, a, chats) = setup();
    let p = a.chat_path(PROJECT_ID, &chats[0].id);
    let text = std::fs::read_to_string(&p)
        .unwrap()
        .replace("\"version\" : 1", "\"version\" : 7");
    std::fs::write(&p, text).unwrap();
    match a.load_chat(PROJECT_ID, &chats[0].id, true) {
        Err(LoadFailure::Newer {
            version: 7,
            backup: Some(b),
        }) => assert!(b.contains(".v7-") && b.ends_with(".bak.json")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn indice_mancante_o_rotto_ricostruito() {
    let (_d, a, chats) = setup();
    std::fs::remove_file(a.index_path(PROJECT_ID)).unwrap();
    let idx = a.load_index(PROJECT_ID, true);
    assert!(idx.rebuilt);
    assert_eq!(idx.chats.len(), 3);
    assert!(a.index_path(PROJECT_ID).exists());
    std::fs::write(a.index_path(PROJECT_ID), "non json").unwrap();
    let idx = a.load_index(PROJECT_ID, true);
    assert_eq!(idx.chats.len(), 3);
    assert!(idx.warnings[0].contains("ricostruito"));
    let mut titles: Vec<String> = idx.chats.iter().map(|s| s.title.clone()).collect();
    titles.sort();
    assert_eq!(titles, ["due", "tre", "uno"]);
    // Voce senza file: tolta. File senza voce: aggiunto.
    std::fs::remove_file(a.chat_path(PROJECT_ID, &chats[0].id)).unwrap();
    let extra = chat("quattro");
    a.write_chat(&extra).unwrap();
    let idx = a.load_index(PROJECT_ID, true);
    assert_eq!(idx.chats.len(), 3);
    assert!(idx.chats.iter().any(|s| s.id == extra.id));
    assert!(!idx.chats.iter().any(|s| s.id == chats[0].id));
}

#[test]
fn in_sola_lettura_nulla_si_sposta() {
    let (_d, a, chats) = setup();
    std::fs::write(a.chat_path(PROJECT_ID, &chats[1].id), "{ rotto").unwrap();
    std::fs::remove_file(a.index_path(PROJECT_ID)).unwrap();
    let before = snapshot(&a.project_dir(PROJECT_ID));
    let idx = a.load_index(PROJECT_ID, false);
    assert_eq!(idx.chats.len(), 2);
    assert!(matches!(
        a.load_chat(PROJECT_ID, &chats[1].id, false),
        Err(LoadFailure::Corrupt(None))
    ));
    assert_eq!(snapshot(&a.project_dir(PROJECT_ID)), before);
}
