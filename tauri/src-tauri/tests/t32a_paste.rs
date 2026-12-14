//! T32a (I32): files pasted in a chat, with a FAKE pasteboard (never the real clipboard) and fixtures
//! under /tmp. The pasted files go through the same copy code as a drop: byte-identical copies, the
//! sources untouched, a symlink and a folder refused with their reasons, the 10-per-message limit
//! counting the chips already pending (the rest refused by name), URLs other than `file:` ignored, a
//! percent-encoded name decoded and sanitised. Per engine: a bot or area chat takes attachments iff
//! its engine's `fileRead` is `Yes` (every `Provider`, from `capability()`), the pasteboard is not even
//! read otherwise; Claude's prompt block and argv stay T22f's, another engine gets the generic block
//! and its own flag (Qwen Code `--include-directories`).
#![cfg(unix)]

mod common;

use common::{arg_after, config, isolated_gate, tmp, ChatEnv, Collector};
use cortex_tauri_lib::bots::engine::ENV_QWEN_BIN;
use cortex_tauri_lib::bots::model::{capability, Cap, Provider};
use cortex_tauri_lib::bots::runner::{BotRunner, RunnerConfig};
use cortex_tauri_lib::bots::store::{self as bot_store, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::area_agents::{agent_id, EngineAreaAgents};
use cortex_tauri_lib::chat::attachments::{self, BLOCK_HEADER, BLOCK_HEADER_OTHER, NO_FILE_READ};
use cortex_tauri_lib::chat::pasteboard::{
    file_url_of, path_of_file_url, FakePasteboard, PasteRead, Pasteboard,
};
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::hub::Hub;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::tasks::TaskStore;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const T: Duration = Duration::from_secs(20);

fn sha(path: &Path) -> String {
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A file of `len` deterministic pseudo-random bytes under `dir`.
fn fixture(dir: &Path, name: &str, len: usize) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let mut x: u32 = 0x2545_F491 ^ len as u32;
    let bytes: Vec<u8> = (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x & 0xFF) as u8
        })
        .collect();
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

fn url(p: &Path) -> String {
    file_url_of(p)
}

fn stamp(p: &Path) -> (std::time::SystemTime, u64) {
    let m = std::fs::metadata(p).unwrap();
    (m.modified().unwrap(), m.len())
}

fn new_chat(store: &ChatStore, p: &ProjectRef) -> String {
    store.create(p, CreateChatOpts::default()).unwrap().id
}

/// A pasteboard that counts its reads (the chat must not read it when it takes no attachments).
#[derive(Default)]
struct Counting {
    inner: FakePasteboard,
    reads: AtomicUsize,
}

impl Pasteboard for Counting {
    fn read(&self) -> cortex_tauri_lib::error::CortexResult<PasteRead> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read()
    }
}

/// T32b: the file names a paste event of `board`'s files shows (every file on it).
fn shown(board: &FakePasteboard) -> Vec<String> {
    board
        .read()
        .unwrap()
        .items
        .iter()
        .flatten()
        .filter_map(|u| path_of_file_url(u))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

#[test]
fn three_file_urls_three_identical_copies_sources_untouched() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let srcs = [
        fixture(&u, "photo.png", 70_000),
        fixture(&u, "spec.pdf", 1_000),
        fixture(&u, "notes.md", 12),
    ];
    let before: Vec<_> = srcs.iter().map(|p| (sha(p), stamp(p))).collect();
    let board = FakePasteboard::new(srcs.iter().map(|p| url(p)));
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    assert!(out.refused.is_empty(), "{:?}", out.refused);
    assert_eq!(
        out.added
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["photo.png", "spec.pdf", "notes.md"]
    );
    for (a, src) in out.added.iter().zip(&srcs) {
        assert_eq!(
            a.path,
            format!("attachments/{}/{}", chat.to_uppercase(), a.name)
        );
        assert_eq!(sha(&env.data.join(&a.path)), sha(src), "{}", a.name);
        assert_eq!(a.size, std::fs::metadata(src).unwrap().len());
    }
    let after: Vec<_> = srcs.iter().map(|p| (sha(p), stamp(p))).collect();
    assert_eq!(before, after, "a source changed");
    // Pasted again: new copies, collisions suffixed, nothing overwritten.
    let again = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 3)
        .unwrap();
    assert_eq!(again.added[0].name, "photo 2.png");
}

#[test]
fn a_symlink_and_a_folder_are_refused_with_their_reasons() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let real = fixture(&u, "real.txt", 10);
    let link = u.join("link.txt");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let folder = u.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    // A link to a folder, written with the trailing slash a folder URL has: still the link.
    let dir_link = u.join("dir-link");
    std::os::unix::fs::symlink(&folder, &dir_link).unwrap();
    let board = FakePasteboard::new([
        url(&link),
        format!("{}/", url(&folder)),
        format!("{}/", url(&dir_link)),
        url(&real),
    ]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    assert_eq!(
        out.added
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["real.txt"]
    );
    let reasons: Vec<(&str, &str)> = out
        .refused
        .iter()
        .map(|r| (r.name.as_str(), r.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            (
                "link.txt",
                "A symbolic link: attach the file it points to instead."
            ),
            ("folder", "A folder: attach the files inside it instead."),
            (
                "dir-link",
                "A symbolic link: attach the file it points to instead."
            ),
        ]
    );
}

#[test]
fn twelve_files_ten_added_two_refused_by_name() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let srcs: Vec<PathBuf> = (1..=12)
        .map(|i| fixture(&u, &format!("f{i:02}.txt"), 5 + i))
        .collect();
    let board = FakePasteboard::new(srcs.iter().map(|p| url(p)));
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    assert_eq!(out.added.len(), 10);
    let refused: Vec<(&str, &str)> = out
        .refused
        .iter()
        .map(|r| (r.name.as_str(), r.reason.as_str()))
        .collect();
    assert_eq!(
        refused,
        [
            ("f11.txt", "At most 10 files in a message."),
            ("f12.txt", "At most 10 files in a message.")
        ]
    );
    // Only ten copies were made.
    let dir = env.data.join("attachments").join(chat.to_uppercase());
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 10);
}

#[test]
fn eight_pending_chips_and_three_pasted_one_refused() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let srcs: Vec<PathBuf> = ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|n| fixture(&u, n, 9))
        .collect();
    let board = FakePasteboard::new(srcs.iter().map(|p| url(p)));
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 8)
        .unwrap();
    assert_eq!(
        out.added
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["a.txt", "b.txt"]
    );
    assert_eq!(out.refused.len(), 1);
    assert_eq!(out.refused[0].name, "c.txt");
    assert_eq!(out.refused[0].reason, attachments::too_many());
    // Full already: everything refused by name, nothing copied.
    let full = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 10)
        .unwrap();
    assert!(full.added.is_empty());
    assert_eq!(full.refused.len(), 3);
}

#[test]
fn non_file_urls_ignored_and_a_percent_encoded_name_decoded_and_sanitised() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let u = env.dir.path().join("u");
    let odd = fixture(&u, "Q4: plan (v2) é.pdf", 33);
    let encoded = url(&odd);
    assert!(
        encoded.contains("Q4%3A%20plan%20%28v2%29%20%C3%A9.pdf"),
        "{encoded}"
    );
    let board = FakePasteboard::new([
        "https://example.com/photo.png".to_string(),
        "mailto:someone@example.com".into(),
        "file://server/share/x.txt".into(),
        encoded,
    ]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    // T32b (M1): a `file:` URL with a host is refused by name, not dropped.
    assert_eq!(
        out.refused
            .iter()
            .map(|r| (r.name.as_str(), r.reason.as_str()))
            .collect::<Vec<_>>(),
        [("x.txt", "The file is no longer available.")]
    );
    assert_eq!(out.added.len(), 1);
    assert_eq!(out.added[0].name, "Q4 plan (v2) é.pdf");
    assert_eq!(out.added[0].mime, "application/pdf");
    assert_eq!(sha(&env.data.join(&out.added[0].path)), sha(&odd));
    // No file URL at all: both lists empty (the page then pastes the image bytes, as before).
    board.set(["https://example.com/x.png"]);
    let none = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    assert!(none.added.is_empty() && none.refused.is_empty());
}

/// Every `Provider`, area chats and bot chats: attachments iff `capability(p).file_read == Yes`.
/// The bot side goes through the runner's own decision, wired as the app wires it.
#[test]
fn attachments_follow_each_engines_file_read() {
    // Area chats (the `agent` key of T31c).
    for p in Provider::ALL {
        let env = ChatEnv::new("ok");
        // Chats on an engine whose read-only turn is not verified can exist only this way (tests).
        env.store.set_area_agents(Arc::new(EngineAreaAgents {
            data_dir: env.data.clone(),
            env: vec![],
            unverified: true,
        }));
        let u = env.dir.path().join("u");
        let src = fixture(&u, "x.txt", 10);
        let opts = CreateChatOpts {
            agent: (p != Provider::Claude).then(|| agent_id(p).to_string()),
            ..Default::default()
        };
        let chat = env.store.create(&env.project, opts).unwrap().id;
        let board = Counting::default();
        board.inner.set([url(&src)]);
        let r = env
            .store
            .paste_files(&env.project, &chat, &board, &shown(&board.inner), 0);
        let reads = capability(p).file_read == Cap::Yes;
        match r {
            Ok(out) => {
                assert!(reads, "{p:?}: attached without a verified file read");
                assert_eq!(out.added.len(), 1, "{p:?}");
            }
            Err(e) => {
                assert!(!reads, "{p:?}: refused: {e:?}");
                assert!(matches!(e, CortexError::NotAvailable(_)), "{p:?}");
                assert_eq!(e.message(), NO_FILE_READ);
                assert_eq!(board.reads.load(Ordering::SeqCst), 0, "{p:?}: read");
                // The 📎 / drop path refuses the same way.
                assert!(env
                    .store
                    .attach_files(&env.project, &chat, &[src.to_string_lossy().into()])
                    .is_err());
            }
        }
    }
    // Bot chats: one bot per platform, the runner's `reads_files` as the chat store's reader.
    let dir = tmp();
    let data = dir.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let gate = isolated_gate(&data);
    let store = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(dir.path().join("Trash")),
        },
    );
    let runner = BotRunner::new(
        Arc::clone(&store),
        TaskStore::new(Arc::clone(&gate)),
        Hub::new(Arc::clone(&gate)),
        RunnerConfig::default(),
    );
    let bs = Arc::clone(&store);
    let archive = Archive::with_dirs(
        store.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let chats = ChatStore::new_for_bots(
        Arc::clone(&gate),
        EditLock::new(),
        config("ok", &dir.path().join("l")),
        archive,
    );
    let r = Arc::downgrade(&runner);
    chats.set_file_reader(Arc::new(move |bot_id| {
        r.upgrade().is_some_and(|r| r.reads_files(bot_id))
    }));
    let src = fixture(&dir.path().join("u"), "y.txt", 10);
    for p in Provider::ALL {
        let mut d = bot_store::templates()
            .into_iter()
            .find(|t| t.key == "tester")
            .unwrap()
            .draft;
        d.name = format!("Reader {}", agent_id(p));
        d.triggers.schedules.clear();
        d.agent.provider = p;
        let (_, bot) = store.create(d).unwrap();
        let place = ProjectRef {
            id: bot.id.clone(),
            root_path: store.dir(&bot.id).unwrap().to_string_lossy().into_owned(),
        };
        let chat = chats.create(&place, CreateChatOpts::default()).unwrap().id;
        let board = FakePasteboard::new([url(&src)]);
        let r = chats.paste_files(&place, &chat, &board, &shown(&board), 0);
        assert_eq!(
            r.is_ok(),
            capability(p).file_read == Cap::Yes,
            "{p:?}: {r:?}"
        );
        if let Err(e) = r {
            assert_eq!(e.message(), NO_FILE_READ);
        }
    }
}

/// Claude Code: the prompt's block is T22f's (the `attachments` fake «reads» the paths it lists), and
/// the argv is the T22f one: `--add-dir` on the folder (its own test in `t22f_attachments.rs` is
/// unchanged and green).
#[test]
fn a_claude_area_chat_keeps_the_t22f_prompt_block() {
    let env = ChatEnv::new("attachments");
    let alog = env.dir.path().join("attach.log");
    let mut cfg = config("attachments", &env.log);
    cfg.env.push((
        "FAKE_CLAUDE_ATTACH_LOG".into(),
        alog.to_string_lossy().into_owned(),
    ));
    let store = ChatStore::new(isolated_gate(&env.data), EditLock::new(), cfg);
    let chat = new_chat(&store, &env.project);
    let src = fixture(&env.dir.path().join("u"), "shot.png", 2048);
    let board = FakePasteboard::new([url(&src)]);
    let out = store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    let rels: Vec<String> = out.added.iter().map(|a| a.path.clone()).collect();
    let c = Collector::new();
    store
        .send_with_attachments(&env.project, &chat, "Look", &rels, c.sink())
        .unwrap();
    c.wait_finished(T);
    let prompt = std::fs::read_to_string(format!("{}.prompt", alog.display())).unwrap();
    assert!(
        prompt.starts_with(&format!(
            "Look\n\n{BLOCK_HEADER}\n- {}",
            env.data.join(&rels[0]).display()
        )),
        "{prompt}"
    );
    let line = std::fs::read_to_string(&alog).unwrap();
    assert!(
        line.contains(&sha(&src)) && line.contains("reachable"),
        "{line}"
    );
    let calls = env.calls();
    let (args, _) = calls.last().unwrap();
    let dir =
        std::fs::canonicalize(env.data.join("attachments").join(chat.to_uppercase())).unwrap();
    assert_eq!(
        arg_after(args, "--add-dir").as_deref(),
        Some(dir.to_string_lossy().as_ref())
    );
}

/// Another engine (Qwen Code, whose file read the probe verified): the generic block, and the
/// attachments' folder reached through `--include-directories` (the flag its README «Engines» row
/// documents); no `--add-dir`.
#[test]
fn a_qwen_area_chat_reaches_its_attachments_with_include_directories() {
    let env = ChatEnv::new("ok");
    let qlog = env.dir.path().join("qwen.jsonl");
    let fake_qwen = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-qwen");
    env.store.set_area_agents(Arc::new(EngineAreaAgents {
        data_dir: env.data.clone(),
        env: vec![
            (
                ENV_QWEN_BIN.to_string(),
                fake_qwen.to_string_lossy().into_owned(),
            ),
            ("FAKE_QWEN_LOG".into(), qlog.to_string_lossy().into_owned()),
        ],
        unverified: false,
    }));
    let chat = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                agent: Some("qwen".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    let src = fixture(&env.dir.path().join("u"), "data.csv", 300);
    let board = FakePasteboard::new([url(&src)]);
    let out = env
        .store
        .paste_files(&env.project, &chat, &board, &shown(&board), 0)
        .unwrap();
    assert_eq!(out.added.len(), 1, "{:?}", out.refused);
    let rels: Vec<String> = out.added.iter().map(|a| a.path.clone()).collect();
    let c = Collector::new();
    env.store
        .send_with_attachments(&env.project, &chat, "Sum it", &rels, c.sink())
        .unwrap();
    c.wait_finished(T);
    let log = std::fs::read_to_string(&qlog).unwrap();
    let run: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let argv: Vec<String> = serde_json::from_value(run["argv"].clone()).unwrap();
    let dir =
        std::fs::canonicalize(env.data.join("attachments").join(chat.to_uppercase())).unwrap();
    assert_eq!(
        arg_after(&argv, "--include-directories").as_deref(),
        Some(dir.to_string_lossy().as_ref()),
        "{argv:?}"
    );
    assert!(!argv.iter().any(|a| a == "--add-dir"), "{argv:?}");
    let prompt = arg_after(&argv, "-p").unwrap();
    assert!(
        prompt.starts_with(&format!(
            "Sum it\n\n{BLOCK_HEADER_OTHER}\n- {}",
            env.data.join(&rels[0]).display()
        )),
        "{prompt}"
    );
    assert!(env.calls().is_empty(), "Claude ran");
    // Without attachments the Qwen argv has no `--include-directories` (as before T32a).
    let plain = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                agent: Some("qwen".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    let c = Collector::new();
    env.store
        .send(&env.project, &plain, "hi", c.sink())
        .unwrap();
    c.wait_finished(T);
    let log = std::fs::read_to_string(&qlog).unwrap();
    let run: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let argv: Vec<String> = serde_json::from_value(run["argv"].clone()).unwrap();
    assert!(
        !argv.iter().any(|a| a == "--include-directories"),
        "{argv:?}"
    );
}
