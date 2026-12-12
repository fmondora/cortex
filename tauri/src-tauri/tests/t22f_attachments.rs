//! T22f (I22): attachments in area and bot chats, with the FAKE Claude (scenario `attachments`) and
//! fixtures generated under /tmp. Copy (byte-identical, the source untouched), sanitised names and
//! collisions, limits, symlinks and folders refused, the message form, `--add-dir` only with
//! attachments (argv byte-identical without), the optional `attachments` key, Ask / read-only / Codex
//! refusals, and a deleted bot's attachments going to the Trash with its folder.
#![cfg(unix)]

mod common;

use common::{arg_after, config, isolated_gate, tmp, ChatEnv, Collector};
use cortex_tauri_lib::bots::store::{self as bot_store, BotStore, BotStoreConfig};
use cortex_tauri_lib::chat::archive::Archive;
use cortex_tauri_lib::chat::attachments::{self, Attachment};
use cortex_tauri_lib::chat::model::{ChatKind, ChatMode, Conversation, Message};
use cortex_tauri_lib::chat::permissions::ChatPermissions;
use cortex_tauri_lib::chat::runner;
use cortex_tauri_lib::chat::store::{ChatStore, CreateChatOpts, ProjectRef};
use cortex_tauri_lib::data_dir::ReadonlyReason;
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::lock::EditLock;
use sha2::{Digest, Sha256};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const T: Duration = Duration::from_secs(15);

fn sha(path: &Path) -> String {
    let b = std::fs::read(path).unwrap();
    Sha256::digest(&b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A file of `len` pseudo-random bytes (deterministic) under `dir`.
fn fixture(dir: &Path, name: &str, len: usize) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let mut x: u32 = 0x9E37_79B9 ^ len as u32;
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

fn env_attach() -> (ChatEnv, PathBuf) {
    let env = ChatEnv::new("attachments");
    let alog = env.dir.path().join("attach.log");
    (env, alog)
}

/// A store like `ChatEnv`'s, with the fake's attachments log.
fn store_with_log(env: &ChatEnv, alog: &Path) -> Arc<ChatStore> {
    let mut cfg = config("attachments", &env.log);
    cfg.env.push((
        "FAKE_CLAUDE_ATTACH_LOG".into(),
        alog.to_string_lossy().into_owned(),
    ));
    ChatStore::new(isolated_gate(&env.data), EditLock::new(), cfg)
}

fn new_chat(store: &ChatStore, p: &ProjectRef) -> String {
    store.create(p, CreateChatOpts::default()).unwrap().id
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn copy_is_byte_identical_and_leaves_the_source() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let src_dir = env.dir.path().join("user-files");
    let src = fixture(&src_dir, "photo.png", 300 * 1024);
    let before = std::fs::symlink_metadata(&src).unwrap();
    let before_sum = sha(&src);

    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    assert!(out.refused.is_empty(), "{:?}", out.refused);
    assert_eq!(out.added.len(), 1);
    let a = &out.added[0];
    let cid = chat.to_uppercase();
    assert_eq!(a.path, format!("attachments/{cid}/photo.png"));
    assert_eq!(a.name, "photo.png");
    assert_eq!(a.mime, "image/png");
    assert_eq!(a.size, 300 * 1024);
    let copy = env.data.join(&a.path);
    assert_eq!(sha(&copy), before_sum, "the copy is byte-identical");
    assert_ne!(
        std::fs::metadata(&copy).unwrap().ino(),
        before.ino(),
        "a copy, not a link"
    );

    // The source is unchanged: same bytes, same inode, same size and modification time, still there.
    let after = std::fs::symlink_metadata(&src).unwrap();
    assert_eq!(sha(&src), before_sum);
    assert_eq!(after.ino(), before.ino());
    assert_eq!(after.len(), before.len());
    assert_eq!(after.mtime(), before.mtime());
    assert_eq!(after.mtime_nsec(), before.mtime_nsec());
    assert_eq!(after.mode(), before.mode());
    // Nothing else in the folder (no temporary file left).
    let names: Vec<String> = std::fs::read_dir(copy.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["photo.png".to_string()]);
}

#[test]
fn names_are_sanitised_and_collisions_suffixed() {
    assert_eq!(attachments::sanitize("../../etc/passwd"), "passwd");
    assert_eq!(attachments::sanitize(".hidden.txt"), "hidden.txt");
    assert_eq!(attachments::sanitize("...env"), "env");
    assert_eq!(attachments::sanitize("a\u{7}b\nc\t.md"), "abc.md");
    assert_eq!(attachments::sanitize("dir\\sub\\x.png"), "x.png");
    assert_eq!(attachments::sanitize("re:port.pdf"), "report.pdf");
    assert_eq!(attachments::sanitize(""), "attachment");
    // Review L4: instruction file names never land as such in a chat's attachments folder.
    for (given, stored) in [
        ("CLAUDE.md", "attached-CLAUDE.md"),
        ("claude.md", "attached-claude.md"),
        ("Agents.MD", "attached-Agents.MD"),
        ("GEMINI.md", "attached-GEMINI.md"),
        ("qwen.md", "attached-qwen.md"),
        ("dir/AGENTS.md", "attached-AGENTS.md"),
        (".CLAUDE.md", "attached-CLAUDE.md"),
    ] {
        assert_eq!(attachments::sanitize(given), stored, "{given}");
    }
    assert_eq!(attachments::sanitize("CLAUDE.md.txt"), "CLAUDE.md.txt");
    assert_eq!(attachments::sanitize("my-CLAUDE.md"), "my-CLAUDE.md");
    assert_eq!(attachments::sanitize("/"), "attachment");
    let long = format!("{}.pdf", "è".repeat(300));
    let cut = attachments::sanitize(&long);
    assert!(cut.len() <= attachments::MAX_NAME_BYTES, "{}", cut.len());
    assert!(cut.ends_with(".pdf") && cut.starts_with('è'));

    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let src = fixture(&env.dir.path().join("u"), ".notes v1.md", 10);
    let names: Vec<String> = (0..3)
        .map(|_| {
            env.store
                .attach_files(&env.project, &chat, &[s(&src)])
                .unwrap()
                .added[0]
                .name
                .clone()
        })
        .collect();
    assert_eq!(names, ["notes v1.md", "notes v1 2.md", "notes v1 3.md"]);
    // A long name keeps ≤ 120 bytes with its suffix.
    let src = fixture(
        &env.dir.path().join("u"),
        &format!("{}.png", "x".repeat(200)),
        10,
    );
    let a = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    let b = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    assert!(a.added[0].name.len() <= 120 && b.added[0].name.len() <= 120);
    assert!(b.added[0].name.ends_with(" 2.png"), "{}", b.added[0].name);
}

#[test]
fn limits_21_mb_and_the_11th_file_are_refused() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let dir = env.dir.path().join("u");
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.mov");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(21 * 1024 * 1024)
        .unwrap();
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&big)])
        .unwrap();
    assert!(out.added.is_empty());
    assert_eq!(out.refused[0].name, "big.mov");
    assert!(out.refused[0].reason.contains("20 MB"), "{:?}", out.refused);
    // Pasted bytes over the limit too.
    let e = env
        .store
        .attach_bytes(
            &env.project,
            &chat,
            "pasted.png",
            &vec![0u8; 20 * 1024 * 1024 + 1],
        )
        .unwrap_err();
    assert!(e.message().contains("20 MB"));

    let files: Vec<String> = (0..11)
        .map(|i| s(&fixture(&dir, &format!("f{i}.txt"), 5)))
        .collect();
    let out = env.store.attach_files(&env.project, &chat, &files).unwrap();
    assert_eq!(out.added.len(), 10);
    assert_eq!(out.refused.len(), 1);
    assert_eq!(out.refused[0].name, "f10.txt");
    assert!(out.refused[0].reason.contains("At most 10"));
    // An 11th one in a second call: the message refuses 11 at send time.
    let extra = env
        .store
        .attach_files(&env.project, &chat, &[files[10].clone()])
        .unwrap();
    let mut rels: Vec<String> = out.added.iter().map(|a| a.path.clone()).collect();
    rels.push(extra.added[0].path.clone());
    let col = Collector::new();
    let e = env
        .store
        .send_with_attachments(&env.project, &chat, "eleven", &rels, col.sink())
        .unwrap_err();
    assert!(matches!(e, CortexError::InvalidData(_)) && e.message().contains("At most 10"));
}

#[test]
fn symlinks_folders_and_paths_outside_are_refused() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let dir = env.dir.path().join("u");
    let target = fixture(&dir, "real.txt", 10);
    let link = dir.join("link.txt");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let folder = dir.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    let out = env
        .store
        .attach_files(
            &env.project,
            &chat,
            &[
                s(&link),
                s(&folder),
                s(&dir.join("missing.txt")),
                "rel.txt".into(),
            ],
        )
        .unwrap();
    assert!(out.added.is_empty());
    let reasons: Vec<&str> = out.refused.iter().map(|r| r.reason.as_str()).collect();
    assert!(reasons[0].contains("symbolic link"), "{reasons:?}");
    assert!(reasons[1].contains("folder"), "{reasons:?}");
    assert!(reasons[2].contains("does not exist"), "{reasons:?}");
    assert!(reasons[3].contains("absolute"), "{reasons:?}");
    for r in &reasons {
        assert!(r.is_ascii(), "English reason: {r}");
    }
    assert!(std::fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());

    // Stored paths: only inside an attachments folder, never a link planted there, never `..`.
    let cid = chat.to_uppercase();
    let adir = env.data.join("attachments").join(&cid);
    std::fs::create_dir_all(&adir).unwrap();
    std::os::unix::fs::symlink(&target, adir.join("planted.txt")).unwrap();
    for bad in [
        format!("attachments/{cid}/planted.txt"),
        format!("attachments/{cid}/../../projects.json"),
        "attachments/../x".to_string(),
        "/etc/hosts".to_string(),
        "chats/x.json".to_string(),
    ] {
        assert!(
            attachments::resolve(&env.data, &bad).is_err(),
            "{bad} resolved"
        );
        assert!(attachments::read(&env.data, &bad).is_err());
    }
    let col = Collector::new();
    let e = env
        .store
        .send_with_attachments(
            &env.project,
            &chat,
            "x",
            &[format!("attachments/{cid}/planted.txt")],
            col.sink(),
        )
        .unwrap_err();
    assert!(e.message().contains("Not an attachment"), "{}", e.message());
}

#[test]
fn links_planted_on_the_way_are_refused_and_reads_are_capped() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let cid = chat.to_uppercase();
    let src = fixture(&env.dir.path().join("u"), "a.txt", 10);
    // The chat's folder is a link to a folder outside the data folder: nothing is written there.
    let outside = env.dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(env.data.join("attachments")).unwrap();
    std::os::unix::fs::symlink(&outside, env.data.join("attachments").join(&cid)).unwrap();
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    assert!(out.added.is_empty());
    assert!(
        out.refused[0].reason.contains("plain folder"),
        "{:?}",
        out.refused
    );
    assert!(env
        .store
        .attach_bytes(&env.project, &chat, "x.png", b"png")
        .is_err());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    // A folder link to another place inside the data folder: its files are not attachments.
    let other = env.data.join("bots").join("someone");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("SOUL.md"), b"soul").unwrap();
    std::os::unix::fs::symlink(&other, env.data.join("attachments").join("LINKED")).unwrap();
    assert!(attachments::resolve(&env.data, "attachments/LINKED/SOUL.md").is_err());
    assert!(attachments::read(&env.data, "attachments/LINKED/SOUL.md").is_err());
    assert!(attachments::area_dirs(
        &env.data,
        &[&Attachment {
            name: "SOUL.md".into(),
            path: "attachments/LINKED/SOUL.md".into(),
            size: 4,
            mime: "text/markdown".into(),
        }]
    )
    .is_empty());
    assert!(other.join("SOUL.md").is_file());
    // A copy over 20 MB placed by hand is not read back.
    let big = env.data.join("attachments").join("BIG");
    std::fs::create_dir_all(&big).unwrap();
    std::fs::File::create(big.join("big.bin"))
        .unwrap()
        .set_len(attachments::MAX_FILE_BYTES + 1)
        .unwrap();
    let e = attachments::read(&env.data, "attachments/BIG/big.bin").unwrap_err();
    assert!(e.message().contains("20 MB"), "{}", e.message());
    // No leading dot survives sanitising.
    assert_eq!(attachments::sanitize(". .."), "attachment");
    assert_eq!(attachments::sanitize(" . .hidden.txt"), "hidden.txt");
}

#[test]
fn concurrent_attaches_never_overwrite_each_other() {
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let handles: Vec<_> = (0..8u8)
        .map(|i| {
            let store = Arc::clone(&env.store);
            let p = ProjectRef {
                id: env.project.id.clone(),
                root_path: env.project.root_path.clone(),
            };
            let chat = chat.clone();
            std::thread::spawn(move || {
                let bytes = vec![i; 64 * 1024];
                let a = store
                    .attach_bytes(&p, &chat, "pasted-20261209-101500.png", &bytes)
                    .unwrap();
                (a, bytes)
            })
        })
        .collect();
    let mut paths = std::collections::HashSet::new();
    for h in handles {
        let (a, bytes) = h.join().unwrap();
        assert_eq!(std::fs::read(env.data.join(&a.path)).unwrap(), bytes);
        assert!(paths.insert(a.path));
    }
    assert_eq!(paths.len(), 8);
    let dir = env.data.join("attachments").join(chat.to_uppercase());
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 8, "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with('.')), "{names:?}");
}

#[test]
fn the_cortex_chat_refuses_attachments() {
    let dir = tmp();
    let data = dir.path().join("dati");
    let chats_dir = data.join("cortex").join("chats");
    std::fs::create_dir_all(&chats_dir).unwrap();
    let d = chats_dir.clone();
    let archive = Archive::with_dirs(chats_dir.clone(), Arc::new(move |_| Some(d.clone())));
    let home = ChatStore::new_for_cortex(
        isolated_gate(&data),
        EditLock::new(),
        config("ok", &dir.path().join("l")),
        archive,
    );
    let place = ProjectRef {
        id: "cortex".into(),
        root_path: s(&data.join("cortex")),
    };
    let chat = home.create(&place, CreateChatOpts::default()).unwrap().id;
    let src = fixture(&dir.path().join("u"), "a.txt", 4);
    let e = home.attach_files(&place, &chat, &[s(&src)]).unwrap_err();
    assert!(
        matches!(e, CortexError::NotAvailable(_)) && e.message().contains("Cortex chat"),
        "{}",
        e.message()
    );
    assert!(home.attach_bytes(&place, &chat, "x.png", b"png").is_err());
    assert!(!data.join("attachments").exists());
}

#[test]
fn message_form_and_the_turn_reads_every_path() {
    assert_eq!(attachments::size_label(0), "1 KB");
    assert_eq!(attachments::size_label(1024), "1 KB");
    assert_eq!(attachments::size_label(1025), "2 KB");
    assert_eq!(attachments::size_label(1024 * 1024), "1.0 MB");
    assert_eq!(attachments::size_label(1_572_864), "1.5 MB");
    let a = |name: &str, size: u64, mime: &str| Attachment {
        name: name.into(),
        path: format!("attachments/C1/{name}"),
        size,
        mime: mime.into(),
    };
    let atts = [
        a("photo.png", 300 * 1024, "image/png"),
        a("spec (v2).pdf", 1_572_864, "application/pdf"),
    ];
    assert_eq!(
        attachments::prompt("Look at these", &atts, Path::new("/data")),
        "Look at these\n\nAttached files (read them with the Read tool):\n- /data/attachments/C1/photo.png (image/png, 300 KB)\n- /data/attachments/C1/spec (v2).pdf (application/pdf, 1.5 MB)"
    );
    assert_eq!(
        attachments::prompt("", &atts[..1], Path::new("/data")),
        "Attached files (read them with the Read tool):\n- /data/attachments/C1/photo.png (image/png, 300 KB)"
    );
    assert_eq!(
        attachments::prompt("plain", &[], Path::new("/data")),
        "plain"
    );

    // End to end on the fake: the stored text is the user's, the prompt carries the block, and the
    // fake reached each copy (through `--add-dir`) byte-identical to its source.
    let (env, alog) = env_attach();
    let store = store_with_log(&env, &alog);
    let chat = new_chat(&store, &env.project);
    let dir = env.dir.path().join("user files");
    let png = fixture(&dir, "screen shot.png", 2048);
    let pdf = fixture(&dir, "spec (v2).pdf", 1_572_864);
    let out = store
        .attach_files(&env.project, &chat, &[s(&png), s(&pdf)])
        .unwrap();
    let rels: Vec<String> = out.added.iter().map(|a| a.path.clone()).collect();
    let col = Collector::new();
    store
        .send_with_attachments(
            &env.project,
            &chat,
            "  What is in them?  ",
            &rels,
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    let calls = env.calls();
    let (args, _) = calls.last().unwrap();
    let prompt = arg_after(args, "-p").unwrap();
    assert_eq!(
        prompt,
        attachments::prompt("What is in them?", &out.added, &env.data)
    );
    assert!(prompt.contains(&format!(
        "- {} (image/png, 2 KB)",
        env.data.join(&rels[0]).display()
    )));
    let log = std::fs::read_to_string(&alog).unwrap();
    let lines: Vec<Vec<&str>> = log.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(lines.len(), 2, "{log}");
    for (l, src) in lines.iter().zip([&png, &pdf]) {
        assert_eq!(l[2], "reachable", "{log}");
        assert_eq!(l[1], sha(src), "byte-identical");
    }
    let c = store.open(&env.project.id, &chat).unwrap();
    let m = c.last_user_message().unwrap();
    assert_eq!(m.text, "What is in them?");
    assert_eq!(m.attachments.as_deref(), Some(&out.added[..]));
    // On disk: the optional key with paths relative to the data folder.
    let cid = chat.to_uppercase();
    let file = walk(&env.data)
        .into_iter()
        .find(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().contains(&cid))
        })
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&file).unwrap();
    let stored = v["conversation"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "user")
        .unwrap();
    assert_eq!(stored["text"], "What is in them?");
    assert_eq!(
        stored["attachments"][0]["path"],
        format!("attachments/{cid}/screen shot.png")
    );
    assert_eq!(stored["attachments"][1]["mime"], "application/pdf");

    // «Retry» rebuilds the same block from the stored message.
    let col = Collector::new();
    store.retry(&env.project, &chat, col.sink()).unwrap();
    col.wait_finished(T);
    let calls = env.calls();
    assert_eq!(arg_after(&calls.last().unwrap().0, "-p").unwrap(), prompt);
    assert_eq!(std::fs::read_to_string(&alog).unwrap().lines().count(), 4);
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn area_argv_gains_add_dir_only_with_attachments() {
    // Pure: with no folder the arguments are exactly the pre-T22f ones.
    let perms = ChatPermissions::default();
    for mode in [ChatMode::ReadOnly, ChatMode::Plan, ChatMode::Edit] {
        assert_eq!(
            runner::arguments_with_attachments(
                "hi",
                "sid",
                true,
                mode,
                &perms,
                &[],
                Some("opus"),
                true,
                &[]
            ),
            runner::arguments("hi", "sid", true, mode, &perms, &[], Some("opus"), true)
        );
    }
    let with = runner::arguments_with_attachments(
        "hi",
        "sid",
        false,
        ChatMode::Edit,
        &perms,
        &[],
        None,
        false,
        &["/d/attachments/C1".into()],
    )
    .unwrap();
    let base =
        runner::arguments("hi", "sid", false, ChatMode::Edit, &perms, &[], None, false).unwrap();
    assert_eq!(&with[..base.len() - 1], &base[..base.len() - 1]);
    assert_eq!(
        arg_after(&with, "--disallowedTools").unwrap(),
        format!(
            "{} Edit(//d/attachments/C1/**) Write(//d/attachments/C1/**)",
            arg_after(&base, "--disallowedTools").unwrap()
        )
    );
    assert_eq!(&with[base.len()..], ["--add-dir", "/d/attachments/C1"]);

    // On the fake: a chat without attachments is byte-identical to `arguments`; one with them adds the
    // folder (and keeps it on the next, plain, turn: the file can still be read).
    let (env, alog) = env_attach();
    let store = store_with_log(&env, &alog);
    let plain = new_chat(&store, &env.project);
    let col = Collector::new();
    store
        .send(&env.project, &plain, "hello", col.sink())
        .unwrap();
    col.wait_finished(T);
    let (args, _) = env.calls().last().unwrap().clone();
    let sid = arg_after(&args, "--session-id").unwrap();
    // T33: the turn adds the mode line after `arguments` (unchanged).
    assert_eq!(
        args,
        runner::with_mode_line(
            runner::arguments(
                "hello",
                &sid,
                false,
                ChatMode::ReadOnly,
                &perms,
                &[],
                None,
                false
            )
            .unwrap(),
            runner::mode_line(ChatMode::ReadOnly, &perms)
        )
    );
    assert!(!args.iter().any(|a| a == "--add-dir"));

    let chat = new_chat(&store, &env.project);
    let src = fixture(&env.dir.path().join("u"), "a.txt", 20);
    let out = store.attach_files(&env.project, &chat, &[s(&src)]).unwrap();
    let col = Collector::new();
    store
        .send_with_attachments(
            &env.project,
            &chat,
            "read it",
            &[out.added[0].path.clone()],
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    // The resolved folder (Claude Code matches its rules on the real path: here /tmp → /private/tmp).
    let dir =
        std::fs::canonicalize(env.data.join("attachments").join(chat.to_uppercase())).unwrap();
    let (args, _) = env.calls().last().unwrap().clone();
    assert_eq!(arg_after(&args, "--add-dir").unwrap(), s(&dir));
    let denied = arg_after(&args, "--disallowedTools").unwrap();
    assert!(
        denied.contains(&format!("Edit(/{}/**)", dir.display())),
        "{denied}"
    );
    assert!(
        denied.contains(&format!("Write(/{}/**)", dir.display())),
        "{denied}"
    );
    let col = Collector::new();
    store
        .send(&env.project, &chat, "and again", col.sink())
        .unwrap();
    col.wait_finished(T);
    let (args, _) = env.calls().last().unwrap().clone();
    assert_eq!(arg_after(&args, "--add-dir").unwrap(), s(&dir));
    assert_eq!(arg_after(&args, "-p").unwrap(), "and again");
}

#[test]
fn the_optional_key_round_trips_and_an_old_chat_file_reads() {
    // An old message (no key) reads; written back, it has no key.
    let old = r#"{"id":"8C1CC2B5-7E06-45C9-877D-451B2FB589EC","role":"user","text":"ciao","date":"2026-12-05T15:08:05Z","status":"complete"}"#;
    let m: Message = serde_json::from_str(old).unwrap();
    assert!(m.attachments.is_none());
    assert!(!serde_json::to_string(&m).unwrap().contains("attachments"));
    // A new one round-trips.
    let mut m2 = m.clone();
    m2.attachments = Some(vec![Attachment {
        name: "a.png".into(),
        path: "attachments/C/a.png".into(),
        size: 3,
        mime: "image/png".into(),
    }]);
    let text = serde_json::to_string(&m2).unwrap();
    assert!(text.contains(r#""attachments":[{"name":"a.png","path":"attachments/C/a.png","size":3,"mime":"image/png"}]"#), "{text}");
    assert_eq!(serde_json::from_str::<Message>(&text).unwrap(), m2);
    // A whole older chat file (the shared sample, written before T22f) still reads.
    let sample = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/conversation.json"),
    )
    .unwrap();
    let c: Conversation = serde_json::from_slice(&sample).unwrap();
    assert!(c.messages.iter().all(|m| m.attachments.is_none()));

    // After a restart the store reads the key back.
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let src = fixture(&env.dir.path().join("u"), "n.md", 30);
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    let col = Collector::new();
    env.store
        .send_with_attachments(
            &env.project,
            &chat,
            "",
            &[out.added[0].path.clone()],
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    let again = env.restart("ok");
    let c = again.open(&env.project.id, &chat).unwrap();
    let m = c.last_user_message().unwrap();
    assert_eq!(m.text, "");
    assert_eq!(m.attachments.as_deref(), Some(&out.added[..]));
    assert_eq!(
        c.title, "n.md",
        "an attachments-only message titles the chat with the file"
    );
}

#[test]
fn ask_cortex_read_only_and_discard() {
    let env = ChatEnv::new("ok");
    let src = fixture(&env.dir.path().join("u"), "a.txt", 4);
    let ask = env
        .store
        .create(
            &env.project,
            CreateChatOpts {
                kind: Some(ChatKind::Ask),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
    let e = env
        .store
        .attach_files(&env.project, &ask, &[s(&src)])
        .unwrap_err();
    assert!(matches!(e, CortexError::NotAvailable(_)) && e.message().contains("Ask reads only"));
    assert!(!env.data.join("attachments").exists());

    // Discard: an unsent copy goes, the source stays.
    let chat = new_chat(&env.store, &env.project);
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    let rel = out.added[0].path.clone();
    env.store
        .discard_attachment(&env.project, &chat, &rel)
        .unwrap();
    assert!(!env.data.join(&rel).exists());
    assert!(src.exists());
    // A sent one stays.
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    let rel = out.added[0].path.clone();
    let col = Collector::new();
    env.store
        .send_with_attachments(
            &env.project,
            &chat,
            "keep",
            std::slice::from_ref(&rel),
            col.sink(),
        )
        .unwrap();
    col.wait_finished(T);
    env.store
        .discard_attachment(&env.project, &chat, &rel)
        .unwrap();
    assert!(env.data.join(&rel).is_file());
    // Another chat's file cannot be sent, nor discarded, from here; nor a path out of the folder.
    let other = new_chat(&env.store, &env.project);
    let col = Collector::new();
    let e = env
        .store
        .send_with_attachments(
            &env.project,
            &other,
            "x",
            std::slice::from_ref(&rel),
            col.sink(),
        )
        .unwrap_err();
    assert!(e.message().contains("another chat"), "{}", e.message());
    let out = env
        .store
        .attach_files(&env.project, &chat, &[s(&src)])
        .unwrap();
    let unsent = out.added[0].path.clone();
    let e = env
        .store
        .discard_attachment(&env.project, &other, &unsent)
        .unwrap_err();
    assert!(e.message().contains("another chat"), "{}", e.message());
    assert!(env.data.join(&unsent).is_file());
    std::fs::write(env.data.join("projects-copy.json"), b"{}").unwrap();
    for bad in [
        "../projects-copy.json".to_string(),
        format!(
            "attachments/{}/../../projects-copy.json",
            chat.to_uppercase()
        ),
        s(&env.data.join("projects-copy.json")),
    ] {
        assert!(env
            .store
            .discard_attachment(&env.project, &chat, &bad)
            .is_err());
    }
    assert!(env.data.join("projects-copy.json").is_file());

    // A read-only data folder: nothing is copied.
    let dir = tmp();
    let data = dir.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let gate = isolated_gate(&data);
    let store = ChatStore::new(
        Arc::clone(&gate),
        EditLock::new(),
        config("ok", &dir.path().join("l")),
    );
    let p = ProjectRef {
        id: env.project.id.clone(),
        root_path: env.project.root_path.clone(),
    };
    let chat = new_chat(&store, &p);
    gate.set_readonly(ReadonlyReason::RealDataProtected);
    let e = store.attach_files(&p, &chat, &[s(&src)]).unwrap_err();
    assert!(matches!(e, CortexError::ReadOnly(_)));
    assert!(store.attach_bytes(&p, &chat, "x.png", b"png").is_err());
    assert!(!data.join("attachments").exists());
}

fn bot_env() -> (
    tempfile::TempDir,
    PathBuf,
    PathBuf,
    Arc<BotStore>,
    Arc<ChatStore>,
    ProjectRef,
) {
    let dir = tmp();
    let data = dir.path().join("dati");
    std::fs::create_dir_all(&data).unwrap();
    let trash = dir.path().join("Trash");
    let gate = isolated_gate(&data);
    let store = BotStore::new(
        Arc::clone(&gate),
        BotStoreConfig {
            trash_dir: Some(trash.clone()),
        },
    );
    let mut d = bot_store::templates()
        .into_iter()
        .find(|t| t.key == "tester")
        .unwrap()
        .draft;
    d.name = "Reader".into();
    d.triggers.schedules.clear();
    let (_, bot) = store.create(d).unwrap();
    let bs = Arc::clone(&store);
    let archive = Archive::with_dirs(
        store.root.clone(),
        Arc::new(move |id| bs.dir_of(id).map(|d| d.join("chats"))),
    );
    let chats = ChatStore::new_for_bots(
        gate,
        EditLock::new(),
        config("ok", &dir.path().join("l")),
        archive,
    );
    let place = ProjectRef {
        id: bot.id.clone(),
        root_path: s(&store.dir(&bot.id).unwrap()),
    };
    (dir, data, trash, store, chats, place)
}

#[test]
fn bot_chat_attachments_live_in_the_bot_folder_and_go_to_the_trash_with_it() {
    let (dir, data, trash, store, chats, place) = bot_env();
    let chat = chats.create(&place, CreateChatOpts::default()).unwrap().id;
    let png = fixture(&dir.path().join("u"), "x.png", 1000);
    let out = chats.attach_files(&place, &chat, &[s(&png)]).unwrap();
    assert!(out.refused.is_empty(), "{:?}", out.refused);
    let bot_dir = PathBuf::from(&place.root_path);
    let slug = bot_dir.file_name().unwrap().to_string_lossy().into_owned();
    let rel = format!("bots/{slug}/attachments/{}/x.png", chat.to_uppercase());
    assert_eq!(out.added[0].path, rel);
    assert_eq!(sha(&data.join(&rel)), sha(&png));
    assert!(
        data.join(&rel).starts_with(&bot_dir),
        "inside the bot's working folder"
    );
    assert_eq!(
        attachments::read(&data, &rel).unwrap(),
        std::fs::read(&png).unwrap()
    );
    // Not a bot memory.
    assert!(cortex_tauri_lib::knowledge::memory_files(&bot_dir)
        .iter()
        .all(|f| !f.contains("attachments")));
    // Delete: the whole folder, attachments included, goes to the Trash; nothing is deleted.
    let target = store.delete(&place.id).unwrap();
    assert!(target.starts_with(&trash));
    assert!(!bot_dir.exists());
    let moved = target
        .join("attachments")
        .join(chat.to_uppercase())
        .join("x.png");
    assert_eq!(sha(&moved), sha(&png));
    assert!(png.exists(), "the source stays");
}

#[test]
fn a_bot_on_an_engine_without_verified_file_read_refuses() {
    let (dir, _data, _trash, _store, chats, place) = bot_env();
    chats.set_bin_resolver(Arc::new(|_| Some(Ok(PathBuf::from("/tmp/not-run-codex")))));
    let chat = chats.create(&place, CreateChatOpts::default()).unwrap().id;
    let png = fixture(&dir.path().join("u"), "x.png", 10);
    let e = chats.attach_files(&place, &chat, &[s(&png)]).unwrap_err();
    assert!(
        matches!(e, CortexError::NotAvailable(_)) && e.message().contains("no verified file read")
    );
    assert!(!PathBuf::from(&place.root_path).join("attachments").exists());

    // The decision is the engine's, not whether a binary resolves (a Grok bot resolves none).
    chats.set_bin_resolver(Arc::new(|_| None));
    chats.set_file_reader(Arc::new(|_| false));
    let e = chats.attach_files(&place, &chat, &[s(&png)]).unwrap_err();
    assert!(e.message().contains("no verified file read"));
    chats.set_file_reader(Arc::new(|_| true));
    let out = chats.attach_files(&place, &chat, &[s(&png)]).unwrap();
    assert_eq!(out.added.len(), 1);
    // A chip can be discarded even after the engine changes.
    chats.set_file_reader(Arc::new(|_| false));
    chats
        .discard_attachment(&place, &chat, &out.added[0].path)
        .unwrap();
    assert!(!PathBuf::from(&place.root_path)
        .join(&out.added[0].path)
        .exists());
}

#[test]
fn pasted_names_and_mime_types() {
    use chrono::TimeZone;
    let t = chrono::Local
        .with_ymd_and_hms(2026, 12, 9, 7, 5, 3)
        .unwrap();
    assert_eq!(
        attachments::pasted_name(t, b""),
        "pasted-20261209-070503.png"
    );
    // The extension follows the bytes, so name, MIME type and content agree.
    assert!(attachments::pasted_name(t, b"\xFF\xD8\xFF\xE0rest").ends_with(".jpg"));
    assert!(attachments::pasted_name(t, b"GIF89a").ends_with(".gif"));
    assert!(attachments::pasted_name(t, b"RIFF\0\0\0\0WEBPVP8 ").ends_with(".webp"));
    assert!(attachments::pasted_name(t, b"MM\0*\0\0").ends_with(".tiff"));
    assert!(attachments::pasted_name(t, b"\0\0\0\x18ftypheic").ends_with(".heic"));
    assert!(attachments::pasted_name(t, b"\x89PNG\r\n").ends_with(".png"));
    assert_eq!(attachments::mime_of("A.PNG"), "image/png");
    assert_eq!(attachments::mime_of("doc.pdf"), "application/pdf");
    assert_eq!(attachments::mime_of("notes.md"), "text/markdown");
    assert_eq!(attachments::mime_of("noext"), "application/octet-stream");
    let env = ChatEnv::new("ok");
    let chat = new_chat(&env.store, &env.project);
    let a = env
        .store
        .attach_bytes(
            &env.project,
            &chat,
            &attachments::pasted_name(t, b""),
            b"\x89PNG",
        )
        .unwrap();
    assert_eq!(a.name, "pasted-20261209-070503.png");
    assert_eq!(std::fs::read(env.data.join(&a.path)).unwrap(), b"\x89PNG");
}
