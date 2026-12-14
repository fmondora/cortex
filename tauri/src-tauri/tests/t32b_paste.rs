//! T32b: the T32a review fixes, with a FAKE pasteboard (never the real clipboard) and fixtures under
//! /tmp. M1: a file URL item that cannot be read, resolved or parsed is refused by name, never dropped
//! (so the page cannot fall back to a Finder copy's icon image); every item refused by the system →
//! «Cortex may not read the clipboard.». L1: only the files the paste event named are attached. L3:
//! the same file reached through two paths is copied once. L4: `attachments/./x`, `attachments//x` and
//! a chat segment that is not a chat id are not attachment folders.
#![cfg(unix)]

mod common;

use common::ChatEnv;
use cortex_tauri_lib::chat::attachments::{self, Attachment};
use cortex_tauri_lib::chat::pasteboard::{
    file_url_of, FakePasteboard, PasteRead, GONE, NOT_ALLOWED, NOT_IN_PASTE,
};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::error::CortexError;
use std::path::{Path, PathBuf};

fn fixture(dir: &Path, name: &str, body: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn new_chat(store: &ChatStore, p: &ProjectRef) -> String {
    store.create(p, CreateChatOpts::default()).unwrap().id
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn refused(out: &attachments::AttachOutcome) -> Vec<(String, String)> {
    out.refused
        .iter()
        .map(|r| (r.name.clone(), r.reason.clone()))
        .collect()
}

fn added(out: &attachments::AttachOutcome) -> Vec<&str> {
    out.added.iter().map(|a| a.name.as_str()).collect()
}

#[test]
fn m1_a_file_url_that_cannot_be_resolved_or_parsed_is_refused_by_name() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let board = FakePasteboard::new(["file:///.file/id=0.0", "file://host/x"]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["x", "id=0.0"]), 0)
        .unwrap();
    assert!(out.added.is_empty());
    assert_eq!(
        refused(&out),
        [
            ("file".to_string(), GONE.to_string()),
            ("x".to_string(), GONE.to_string())
        ]
    );
    assert_eq!(GONE, "The file is no longer available.");
}

#[test]
fn m1_three_files_one_gone_two_added_one_refused_by_name() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let a = fixture(&u, "a.txt", "a");
    let b = fixture(&u, "b.md", "b");
    let c = fixture(&u, "c.pdf", "c");
    let board = FakePasteboard::new([&a, &b, &c].map(|p| file_url_of(p)));
    std::fs::remove_file(&c).unwrap();
    let out = env
        .store
        .paste_files(
            &env.project,
            &chat,
            &board,
            &names(&["a.txt", "b.md", "c.pdf"]),
            0,
        )
        .unwrap();
    assert_eq!(added(&out), ["a.txt", "b.md"]);
    assert_eq!(out.refused.len(), 1);
    assert_eq!(out.refused[0].name, "c.pdf");
    // The Finder's own form of a gone file: an unresolved file reference among two files.
    board.set([
        file_url_of(&a),
        "file:///.file/id=6571367.2773".to_string(),
        file_url_of(&b),
    ]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["a.txt", "b.md"]), 0)
        .unwrap();
    assert_eq!(added(&out), ["a 2.txt", "b 2.md"]);
    assert_eq!(refused(&out), [("file".to_string(), GONE.to_string())]);
}

#[test]
fn m1_unreadable_items_are_refused_and_a_denied_read_says_so() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let a = fixture(&u, "a.txt", "a");
    let board = FakePasteboard::default();
    // One item with a file URL type but no data, next to a readable one.
    board.set_read(PasteRead {
        items: vec![Some(file_url_of(&a)), None],
        denied: false,
    });
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["a.txt"]), 0)
        .unwrap();
    assert_eq!(added(&out), ["a.txt"]);
    assert_eq!(refused(&out), [("file".to_string(), GONE.to_string())]);
    // Every file URL item refused by the system: the reason, not a silent fallback.
    board.set_read(PasteRead {
        items: vec![None, None],
        denied: true,
    });
    let e = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["a.txt"]), 0)
        .unwrap_err();
    assert!(matches!(e, CortexError::NotAvailable(_)), "{e:?}");
    assert_eq!(e.message(), NOT_ALLOWED);
    assert_eq!(NOT_ALLOWED, "Cortex may not read the clipboard.");
    // «Always deny» but no file URL item (a screenshot): nothing to say, the page pastes the bytes.
    board.set_read(PasteRead {
        items: vec![],
        denied: true,
    });
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &[], 0)
        .unwrap();
    assert!(out.added.is_empty() && out.refused.is_empty());
}

#[test]
fn l1_only_the_files_the_paste_event_named_are_attached() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let a = fixture(&u, "a.txt", "a");
    let key = fixture(&u.join(".ssh"), "id_rsa", "secret");
    let board = FakePasteboard::new([file_url_of(&a), file_url_of(&key)]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["a.txt"]), 0)
        .unwrap();
    assert_eq!(added(&out), ["a.txt"]);
    assert_eq!(
        refused(&out),
        [("id_rsa".to_string(), NOT_IN_PASTE.to_string())]
    );
    // No name at all: nothing is copied (and the page does not fall back to an image).
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &[], 0)
        .unwrap();
    assert!(out.added.is_empty());
    assert_eq!(out.refused.len(), 2);
    let dir = env.data.join(attachments::DIR).join(chat.to_uppercase());
    let copies: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    assert_eq!(copies.len(), 1, "only a.txt was copied");
}

#[test]
fn l3_the_same_file_through_two_paths_is_copied_once() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let a = fixture(&u, "a.txt", "a");
    // A folder link on the way: another path, the same file (as /tmp and /private/tmp).
    let alias = env.dir.path().join("alias");
    std::os::unix::fs::symlink(&u, &alias).unwrap();
    let other = alias.join("a.txt");
    let board = FakePasteboard::new([file_url_of(&a), file_url_of(&other)]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &names(&["a.txt"]), 0)
        .unwrap();
    assert_eq!(added(&out), ["a.txt"]);
    assert!(out.refused.is_empty(), "{:?}", out.refused);
    // A drop of the same two paths: one copy too.
    let out = env
        .store
        .attach_files(
            &env.project,
            &chat,
            &[
                a.to_string_lossy().into_owned(),
                other.to_string_lossy().into_owned(),
            ],
        )
        .unwrap();
    assert_eq!(added(&out), ["a 2.txt"]);
    assert!(out.refused.is_empty(), "{:?}", out.refused);
}

#[test]
fn l4_dot_and_empty_segments_and_a_non_chat_folder_are_not_attachments() {
    let env = ChatEnv::new("ok");
    let base = env.data.join(attachments::DIR);
    let chat = "C32B0000-0000-4000-8000-000000000001";
    fixture(&base, "x.png", "loose");
    fixture(&base.join(chat), "y.png", "ok");
    fixture(&base.join("not-a-chat"), "z.png", "z");
    for bad in [
        "attachments/./x.png",
        "attachments//x.png",
        "attachments/../attachments/x.png",
    ] {
        assert!(attachments::resolve(&env.data, bad).is_err(), "{bad}");
    }
    assert!(attachments::resolve(&env.data, &format!("attachments/{chat}/y.png")).is_ok());
    let att = |path: &str| Attachment {
        name: "f".into(),
        path: path.into(),
        size: 1,
        mime: "image/png".into(),
    };
    let bad = [
        att("attachments/./x.png"),
        att("attachments//x.png"),
        att("attachments/not-a-chat/z.png"),
    ];
    let refs: Vec<&Attachment> = bad.iter().collect();
    assert!(attachments::area_dirs(&env.data, &refs).is_empty());
    let good = att(&format!("attachments/{chat}/y.png"));
    let dirs = attachments::area_dirs(&env.data, &[&good]);
    assert_eq!(dirs.len(), 1);
    assert!(dirs[0].ends_with(chat), "{dirs:?}");
}
