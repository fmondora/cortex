#![allow(dead_code)]
//! Helpers shared by the tests: folders only under /tmp, fake process probe.

pub mod italian;

use cortex_tauri_lib::data_dir::ProcessProbe;
use std::path::{Path, PathBuf};

/// A temporary folder under /tmp (never the real Application Support).
pub fn tmp() -> tempfile::TempDir {
    // Windows (T27d): no /tmp; the system's temporary folder.
    #[cfg(windows)]
    let base = std::env::temp_dir();
    #[cfg(not(windows))]
    let base = std::path::PathBuf::from("/tmp");
    tempfile::Builder::new()
        .prefix("cortex-tauri-test-")
        .tempdir_in(base)
        .expect("tempdir in /tmp")
}

pub struct FakeProbe {
    pub swift: bool,
    pub alive: Vec<u32>,
    pub own: u32,
}

impl FakeProbe {
    pub fn quiet() -> Self {
        FakeProbe {
            swift: false,
            alive: vec![],
            own: 4242,
        }
    }
}

impl ProcessProbe for FakeProbe {
    fn swift_app_running(&self) -> bool {
        self.swift
    }
    fn pid_alive(&self, pid: u32) -> bool {
        pid == self.own || self.alive.contains(&pid)
    }
    fn own_pid(&self) -> u32 {
        self.own
    }
}

/// Writes the Swift fixture `projects-swift.json` into `data`, with the project folders under `root`.
pub fn write_projects_fixture(data: &Path, root: &Path) {
    let src = include_str!("../fixtures/projects-swift.json");
    let escaped = root.to_string_lossy().replace('/', "\\/");
    std::fs::write(
        data.join("projects.json"),
        src.replace("__ROOT__", &escaped),
    )
    .unwrap();
}

/// List (name, mtime) of a folder, to say «nothing changed».
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.path(), e.metadata().unwrap().modified().unwrap())
        })
        .collect();
    v.sort();
    v
}

/* ---------- T1: chats with the fake CLI ---------- */

use cortex_tauri_lib::chat::store::{
    ChatConfig, ChatEvent, ChatStore, EventSink, ProjectRef, TurnStatus,
};
use cortex_tauri_lib::data_dir::DataDirInfo;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::lock::EditLock;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const PROJECT_ID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";

pub fn fake_claude() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude")
}

pub fn isolated_gate(data: &Path) -> Arc<WriteGate> {
    Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.to_path_buf(),
            isolated: true,
            writable: true,
            readonly_reason: None,
        },
        Box::new(FakeProbe::quiet()),
    ))
}

/// Data folder, project and store with the fake Claude. All under /tmp.
pub struct ChatEnv {
    pub dir: tempfile::TempDir,
    pub data: PathBuf,
    pub project: ProjectRef,
    pub log: PathBuf,
    pub lock: Arc<EditLock>,
    pub store: Arc<ChatStore>,
}

pub fn config(scenario: &str, log: &Path) -> ChatConfig {
    ChatConfig {
        claude_bin: Some(fake_claude()),
        env: vec![
            ("FAKE_CLAUDE_SCENARIO".into(), scenario.into()),
            ("FAKE_CLAUDE_LOG".into(), log.to_string_lossy().into_owned()),
        ],
        inactivity: Duration::from_secs(30),
        kill_timeout: Duration::from_millis(1_500),
        save_interval: Duration::from_millis(200),
        drain: Duration::from_millis(300),
        model: None,
    }
}

impl ChatEnv {
    pub fn new(scenario: &str) -> Self {
        Self::with(|c| {
            c.env[0].1 = scenario.into();
        })
    }

    pub fn with(f: impl FnOnce(&mut ChatConfig)) -> Self {
        let dir = tmp();
        let data = dir.path().join("dati");
        let root = dir.path().join("progetto");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let log = dir.path().join("argv.log");
        let mut cfg = config("ok", &log);
        f(&mut cfg);
        let lock = EditLock::new();
        let store = ChatStore::new(isolated_gate(&data), Arc::clone(&lock), cfg);
        ChatEnv {
            project: ProjectRef {
                id: PROJECT_ID.into(),
                root_path: root.to_string_lossy().into_owned(),
            },
            dir,
            data,
            log,
            lock,
            store,
        }
    }

    /// Another store on the same folder (= Cortex restart).
    pub fn restart(&self, scenario: &str) -> Arc<ChatStore> {
        let mut cfg = config(scenario, &self.log);
        cfg.save_interval = Duration::from_millis(200);
        ChatStore::new(isolated_gate(&self.data), EditLock::new(), cfg)
    }

    /// The calls to the fake: (arguments, cwd).
    pub fn calls(&self) -> Vec<(Vec<String>, String)> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        fake_log_blocks(&text)
            .filter(|b| !b.trim().is_empty())
            .map(|b| {
                let (args, cwd) = b.split_once("--cwd--\n").unwrap();
                let args: Vec<String> = args.lines().map(|a| a.replace('\u{1e}', "\n")).collect();
                (args, cwd.trim_end().to_string())
            })
            .collect()
    }
}

/// The complete blocks of a fake agent's log (`<args>--cwd--\n<cwd>\n--fine--\n`), oldest first,
/// without the terminator. The fake appends while the tests poll the file: a trailing block
/// without `--fine--` yet is still being written and is left out.
pub fn fake_log_blocks(text: &str) -> std::str::SplitTerminator<'_, &'static str> {
    const END: &str = "--fine--\n";
    let complete = text.rfind(END).map_or("", |i| &text[..i + END.len()]);
    complete.split_terminator(END)
}

pub fn arg_after(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

/// Collects a turn's events and waits for `Finished`.
#[derive(Default)]
pub struct Collector {
    events: Mutex<Vec<ChatEvent>>,
    cv: Condvar,
}

impl Collector {
    pub fn new() -> Arc<Self> {
        Arc::new(Collector::default())
    }

    pub fn sink(self: &Arc<Self>) -> EventSink {
        let me = Arc::clone(self);
        Arc::new(move |e| {
            me.events.lock().unwrap().push(e);
            me.cv.notify_all();
        })
    }

    pub fn events(&self) -> Vec<ChatEvent> {
        self.events.lock().unwrap().clone()
    }

    pub fn wait_for(
        &self,
        timeout: Duration,
        pred: impl Fn(&[ChatEvent]) -> bool,
    ) -> Vec<ChatEvent> {
        let deadline = Instant::now() + timeout;
        let mut g = self.events.lock().unwrap();
        while !pred(&g) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "evento atteso non arrivato; eventi: {:?}",
                *g
            );
            g = self.cv.wait_timeout(g, left).unwrap().0;
        }
        g.clone()
    }

    pub fn wait_finished(&self, timeout: Duration) -> Vec<ChatEvent> {
        self.wait_for(timeout, |e| {
            e.iter().any(|e| matches!(e, ChatEvent::Finished { .. }))
        })
    }

    pub fn status(&self) -> Option<TurnStatus> {
        self.events().iter().find_map(|e| match e {
            ChatEvent::Finished { status } => Some(*status),
            _ => None,
        })
    }
}

/// Waits for a condition to become true (for state outside the events, e.g. the lock).
pub fn eventually(timeout: Duration, f: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}
