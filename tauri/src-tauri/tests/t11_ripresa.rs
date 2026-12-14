//! T11: pick up where you were. State in `tauri-state.json` (full round trip, unknown keys,
//! unreadable file, refused paths, migration from `lastLocation`, coalesced writes, read only,
//! gone entries) and the non-negotiable rule: **no process restarts on its own**, measured by
//! counting processes. All in /tmp with the FAKE Claude and `/bin/sh`. Never the real `claude`.

mod common;

use common::fake_claude;
use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::app_state::{
    self, AppStateFile, AppStatePatch, Known, LocationKind, PlaceState, StateLocation, StateStore,
    STATE_FILE,
};
use cortex_tauri_lib::chat::model::ChatWorkspace;
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::data_dir::{self, DataDirInfo, ReadonlyReason};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::settings;
use cortex_tauri_lib::terminal::model::{StopReason, TerminalProgram, TerminalsFile};
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const OTHER: &str = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427";
const BOT: &str = "6BA7B810-9DAD-11D1-80B4-00C04FD430C8";
const WAIT: Duration = Duration::from_secs(15);

fn sample_state() -> AppStateFile {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/app-state.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn read_state(data: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(data.join(STATE_FILE)).unwrap()).unwrap()
}

fn store(data: &Path, delay: Duration) -> Arc<StateStore> {
    StateStore::open(common::isolated_gate(data), None, delay)
}

fn place(pane: &str) -> PlaceState {
    PlaceState {
        pane: Some(pane.into()),
        ..PlaceState::default()
    }
}

fn patch_place(id: &str, p: PlaceState) -> AppStatePatch {
    AppStatePatch {
        location: None,
        places: BTreeMap::from([(id.to_string(), p)]),
        ..AppStatePatch::default()
    }
}

/* ---------- Criterion 1: full round trip ---------- */

#[test]
fn state_with_all_keys_reads_back_identical() {
    let dir = common::tmp();
    let data = dir.path();
    let full = sample_state();
    std::fs::write(data.join(STATE_FILE), serde_json::to_vec(&full).unwrap()).unwrap();
    let s = store(data, Duration::from_millis(50));
    assert_eq!(s.snapshot(), full);
    assert!(s.warning().is_none());
    // A change to another place: everything is rewritten, the rest identical.
    s.update(patch_place(OTHER, place("agents"))).unwrap();
    s.flush();
    let mut expected = full.clone();
    expected.projects.insert(OTHER.into(), place("agents"));
    let reread = StateStore::open(common::isolated_gate(data), None, Duration::from_millis(50));
    assert_eq!(reread.snapshot(), expected);
    // Format of the common rules: sorted keys, pretty print.
    let text = std::fs::read_to_string(data.join(STATE_FILE)).unwrap();
    assert!(text.contains("\n  \"bots\" : {"), "{text}");
    assert!(text.find("\"bots\"").unwrap() < text.find("\"location\"").unwrap());
}

#[test]
fn unknown_keys_and_wrong_values_are_ignored() {
    let dir = common::tmp();
    let data = dir.path();
    let text = format!(
        r#"{{
  "version": 1, "nuova": {{ "a": 1 }},
  "window": {{ "x": 10, "y": 20, "width": 1000, "height": 700, "maximized": false, "fullscreen": false, "spazio": 3 }},
  "location": {{ "kind": "bot", "id": "{BOT}", "extra": true }},
  "projects": {{
    "{PID}": {{ "pane": 123, "sidebarTab": "boh", "chatID": "non-un-uuid", "file": "/etc/passwd",
                "sideFile": "../fuori.md", "terminalID": "22222222-3333-4444-8555-666666666666",
                "liveTerminals": ["x", "22222222-3333-4444-8555-666666666666"], "futuro": [1] }},
    "non-un-uuid": {{ "pane": "chat" }}
  }},
  "bots": {{ "{BOT}": {{ "pane": "settings", "file": "SOUL.md" }} }}
}}"#
    );
    std::fs::write(data.join(STATE_FILE), text).unwrap();
    let s = store(data, Duration::from_millis(50)).snapshot();
    assert_eq!(s.window.as_ref().unwrap().width, 1000);
    assert_eq!(
        s.location,
        Some(StateLocation {
            kind: LocationKind::Bot,
            id: Some(BOT.into())
        })
    );
    assert_eq!(s.projects.len(), 1, "la chiave non-UUID è sparita");
    let p = &s.projects[PID];
    assert_eq!(p.pane, None);
    assert_eq!(p.sidebar_tab, None);
    assert_eq!(p.chat_id, None);
    assert_eq!(p.file, None, "percorso assoluto rifiutato");
    assert_eq!(p.side_file, None, "percorso con .. rifiutato");
    assert_eq!(
        p.terminal_id.as_deref(),
        Some("22222222-3333-4444-8555-666666666666")
    );
    assert_eq!(p.live_terminals.len(), 1);
    assert_eq!(s.bots[BOT].file.as_deref(), Some("SOUL.md"));
}

#[test]
fn unreadable_file_goes_to_backup_and_defaults_restart() {
    let dir = common::tmp();
    let data = dir.path();
    std::fs::write(data.join(STATE_FILE), b"{ questo non e' json").unwrap();
    let s = store(data, Duration::from_millis(50));
    assert_eq!(s.snapshot(), AppStateFile::default());
    assert!(s.warning().unwrap().contains("unreadable"));
    assert!(!data.join(STATE_FILE).exists(), "spostato, non lasciato lì");
    let backups: Vec<String> = std::fs::read_dir(data)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("tauri-state") && n != STATE_FILE)
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read(data.join(&backups[0])).unwrap(),
        b"{ questo non e' json"
    );
    // A newer version is not read (and not overwritten behind its back: it goes to backup).
    std::fs::write(data.join(STATE_FILE), br#"{"version": 9, "projects": {}}"#).unwrap();
    assert!(store(data, Duration::from_millis(50)).warning().is_some());
}

#[test]
fn absolute_or_dotted_paths_refused() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data, Duration::from_millis(50));
    s.update(patch_place(PID, place("files"))).unwrap();
    for bad in ["/etc/passwd", "../fuori.md", "docs/../../fuori.md", "~/x"] {
        let r = s.update(patch_place(
            PID,
            PlaceState {
                pane: Some("files".into()),
                file: Some(bad.into()),
                ..PlaceState::default()
            },
        ));
        assert!(matches!(r, Err(CortexError::InvalidData(_))), "{bad}");
        let r = s.update(patch_place(
            PID,
            PlaceState {
                side_file: Some(bad.into()),
                ..PlaceState::default()
            },
        ));
        assert!(matches!(r, Err(CortexError::InvalidData(_))), "{bad}");
    }
    // Nothing changed.
    assert_eq!(s.snapshot().projects[PID], place("files"));
    // Relative inside the folder: fine.
    s.update(patch_place(
        BOT_PLACE.trim(),
        PlaceState {
            file: Some("memoria/2026.md".into()),
            ..PlaceState::default()
        },
    ))
    .unwrap();
    assert_eq!(
        s.snapshot().bots[BOT].file.as_deref(),
        Some("memoria/2026.md")
    );
}

const BOT_PLACE: &str = "bot:6BA7B810-9DAD-11D1-80B4-00C04FD430C8";

/* ---------- Criterio 2: migrazione ---------- */

#[test]
fn migration_from_last_location_without_rewriting_settings() {
    let dir = common::tmp();
    let data = dir.path();
    let settings_text = format!(
        "{{\n  \"lastLocation\" : {{ \"id\" : \"{PID}\", \"kind\" : \"project\" }},\n  \"themeId\" : \"system\",\n  \"version\" : 1\n}}\n"
    );
    std::fs::write(data.join(settings::SETTINGS_FILE), &settings_text).unwrap();
    let before = std::fs::metadata(data.join(settings::SETTINGS_FILE))
        .unwrap()
        .modified()
        .unwrap();
    let (loaded, _) = settings::load(data, true);
    let s = StateStore::open(
        common::isolated_gate(data),
        loaded.last_location.as_ref(),
        Duration::from_millis(50),
    );
    assert_eq!(
        s.snapshot().location,
        Some(StateLocation {
            kind: LocationKind::Project,
            id: Some(PID.into())
        })
    );
    assert!(
        !data.join(STATE_FILE).exists(),
        "nessuna scrittura all'avvio"
    );
    s.update(patch_place(PID, place("terminal"))).unwrap();
    s.flush();
    let v = read_state(data);
    assert_eq!(v["location"]["id"], PID);
    assert_eq!(v["projects"][PID]["pane"], "terminal");
    assert_eq!(
        std::fs::read_to_string(data.join(settings::SETTINGS_FILE)).unwrap(),
        settings_text
    );
    assert_eq!(
        std::fs::metadata(data.join(settings::SETTINGS_FILE))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
    // From here the state wins, even if lastLocation says otherwise.
    let other = settings::Location {
        kind: "project".into(),
        id: OTHER.into(),
    };
    let again = StateStore::open(
        common::isolated_gate(data),
        Some(&other),
        Duration::from_millis(50),
    );
    assert_eq!(again.snapshot().location.unwrap().id.as_deref(), Some(PID));
}

/* ---------- Risks: too many writes, read only, gone entries ---------- */

#[test]
fn a_burst_of_50_changes_in_200_ms_makes_one_write() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data, app_state::STATE_DEBOUNCE);
    // The debounce runs from the last change: what makes this a burst is that no gap between two changes
    // reaches it, not the burst's total length (a busy CI runner stretches the 4 ms sleeps).
    let mut last = Instant::now();
    let mut widest = Duration::ZERO;
    for i in 0..50 {
        let pane = ["chat", "terminal", "files", "agents"][i % 4];
        s.update(patch_place(PID, place(pane))).unwrap();
        std::thread::sleep(Duration::from_millis(4));
        widest = widest.max(last.elapsed());
        last = Instant::now();
    }
    assert!(widest < app_state::STATE_DEBOUNCE / 2, "gap {widest:?}");
    assert_eq!(s.writes(), 0, "durante la raffica niente scritture");
    std::thread::sleep(app_state::STATE_DEBOUNCE + Duration::from_millis(400));
    assert_eq!(s.writes(), 1, "una sola scrittura per raffica");
    // The last of the 50 (49 % 4 = 1).
    assert_eq!(read_state(data)["projects"][PID]["pane"], "terminal");
    // The same thing again does not write.
    s.update(patch_place(PID, place("terminal"))).unwrap();
    std::thread::sleep(app_state::STATE_DEBOUNCE + Duration::from_millis(300));
    assert_eq!(s.writes(), 1);
}

#[test]
fn read_only_state_stays_in_memory() {
    let dir = common::tmp();
    let data = dir.path();
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: data.to_path_buf(),
            isolated: false,
            writable: false,
            readonly_reason: Some(ReadonlyReason::RealDataProtected),
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let s = StateStore::open(gate, None, Duration::from_millis(20));
    s.update(patch_place(PID, place("files"))).unwrap();
    s.flush();
    std::thread::sleep(Duration::from_millis(100));
    assert!(!data.join(STATE_FILE).exists());
    assert_eq!(s.snapshot().projects[PID], place("files"));
    assert_eq!(s.writes(), 0);
}

#[test]
fn entries_of_gone_projects_and_bots_are_removed_on_write() {
    let dir = common::tmp();
    let data = dir.path();
    let s = store(data, Duration::from_millis(20));
    s.update(patch_place(PID, place("chat"))).unwrap();
    s.update(patch_place(OTHER, place("files"))).unwrap();
    s.update(patch_place(BOT_PLACE, place("settings"))).unwrap();
    s.set_known(Arc::new(|| {
        Some(Known {
            projects: vec![PID.to_lowercase()],
            bots: vec![],
        })
    }));
    s.flush();
    let v = read_state(data);
    assert!(v["projects"].get(PID).is_some());
    assert!(v["projects"].get(OTHER).is_none());
    assert!(v["bots"].as_object().unwrap().is_empty());
    // Without a reliable list (unreadable projects.json) nothing is removed.
    s.update(patch_place(OTHER, place("files"))).unwrap();
    s.set_known(Arc::new(|| None));
    s.flush();
    assert!(read_state(data)["projects"].get(OTHER).is_some());
}

/* ---------- Criterion 7: temporary folder ---------- */

#[test]
fn temporary_folder() {
    let tmpdir = Path::new("/var/folders/ab/xyz/T/");
    assert!(data_dir::is_temporary(Path::new("/tmp/cortex"), None));
    assert!(data_dir::is_temporary(
        Path::new("/private/tmp/cortex"),
        None
    ));
    assert!(data_dir::is_temporary(
        Path::new("/var/folders/ab/xyz/T/cortex"),
        Some(tmpdir)
    ));
    assert!(!data_dir::is_temporary(
        Path::new("/Users/prova/Library/Application Support/Cortex"),
        Some(tmpdir)
    ));
    assert!(!data_dir::is_temporary(Path::new("/tmpo/cortex"), None));
    assert!(!data_dir::is_temporary(Path::new("relativo"), None));
    // A real folder under /tmp (with the /tmp → /private/tmp symlink resolved).
    let dir = common::tmp();
    assert!(data_dir::is_temporary(dir.path(), None));
}

/* ---------- Criterion 5: no process at start ---------- */

#[derive(Clone, Default)]
struct Screen(Arc<(Mutex<Vec<u8>>, Condvar)>);

impl Screen {
    fn sink(&self) -> Sink {
        let s = self.clone();
        Arc::new(move |b| {
            let (m, cv) = &*s.0;
            m.lock().unwrap().extend_from_slice(&b);
            cv.notify_all();
        })
    }
    fn wait(&self, needle: &str) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut g = m.lock().unwrap();
        while !String::from_utf8_lossy(&g).contains(needle) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "in attesa di {needle}");
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
}

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    project: ProjectRef,
    log: PathBuf,
    agents: Arc<AgentStore>,
    base: BTreeMap<String, String>,
}

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("dati");
    let root = dir.path().join("alfa");
    let home = dir.path().join("home");
    for d in [&data, &root, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    let log = dir.path().join("argv.log");
    let base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap().to_string()),
        ("PATH", "/usr/bin:/bin".to_string()),
        ("SHELL", "/bin/sh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("FAKE_CLAUDE_LOG", log.to_str().unwrap().to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let agents = AgentStore::new(
        common::isolated_gate(&data),
        AgentsConfig {
            fixed_search_path: Some("/usr/bin:/bin".into()),
            shell: "/bin/sh".into(),
            home: Some(home.display().to_string()),
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            overrides: [(
                cortex_tauri_lib::agents::AgentKind::Claude,
                fake_claude().display().to_string(),
            )]
            .into(),
            base_env: Some(base.clone().into_iter().collect()),
        },
    );
    Env {
        project: ProjectRef {
            id: PID.into(),
            root_path: root.display().to_string(),
        },
        _dir: dir,
        data,
        log,
        agents,
        base,
    }
}

/// A «just started» TerminalStore on the data folder (as after an app restart).
fn terminals(e: &Env, reopen: bool, max_live: u32) -> Arc<TerminalStore> {
    let mut tc = TerminalConfig {
        base_env: Some(e.base.clone()),
        termination_interval: Duration::from_millis(300),
        pty: PtyOptions {
            silence: None,
            ..PtyOptions::default()
        },
        app_version: "0.0.0-test".into(),
        claude_grace: Duration::from_millis(300),
        ..TerminalConfig::default()
    };
    tc.compat.hooks = false;
    let t = TerminalStore::new(
        common::isolated_gate(&e.data),
        Arc::clone(&e.agents),
        EditLock::new(),
        tc,
    );
    let mut s = t.settings();
    s.shell_path = "/bin/sh".into();
    s.reopen_live_terminals = reopen;
    s.max_live_agents = max_live;
    t.update_settings(s).unwrap();
    t
}

const TERM_A: &str = "AAAAAAAA-1111-4111-8111-111111111111";
const TERM_B: &str = "BBBBBBBB-2222-4222-8222-222222222222";
/// The Claude sessions of the two terminals, different for each test (the tests run in parallel and
/// the processes are counted from argv).
fn sids(tag: &str) -> (String, String) {
    (
        format!("aaaaaaaa-5555-4555-8555-t11{tag}a"),
        format!("bbbbbbbb-6666-4666-8666-t11{tag}b"),
    )
}

/// Two Claude terminals that were live at close (B more recent), and the state with `liveTerminals`.
fn after_restart(e: &Env, tag: &str) -> (String, String) {
    let (sid_a, sid_b) = sids(tag);
    let rec = |id: &str, sid: &str, last: &str| {
        format!(
            r#"{{ "id": "{id}", "projectID": "{PID}", "title": "Claude Code {id}", "program": "claude",
                 "workspace": {{}}, "claudeSessionID": "{sid}", "claudeSessionUsed": true,
                 "createdAt": "2026-12-01T10:00:00Z", "lastActivity": "{last}", "stopReason": "restart" }}"#
        )
    };
    std::fs::create_dir_all(e.data.join("terminals")).unwrap();
    std::fs::write(
        e.data.join(format!("terminals/{PID}.json")),
        format!(
            r#"{{ "version": 1, "projectID": "{PID}", "terminals": [ {}, {} ] }}"#,
            rec(TERM_A, &sid_a, "2026-12-05T10:00:00Z"),
            rec(TERM_B, &sid_b, "2026-12-05T11:00:00Z")
        ),
    )
    .unwrap();
    std::fs::write(
        e.data.join(STATE_FILE),
        format!(
            r#"{{ "version": 1, "window": null, "location": {{ "kind": "project", "id": "{PID}" }},
                 "projects": {{ "{PID}": {{ "pane": "terminal", "liveTerminals": ["{TERM_A}", "{TERM_B}"] }} }}, "bots": {{}} }}"#
        ),
    )
    .unwrap();
    (sid_a, sid_b)
}

/// Real system processes with that session in argv (the fake Claude receives `--resume <id>`).
fn processes_with(needle: &str) -> usize {
    let out = std::process::Command::new("/bin/ps")
        .args(["-axww", "-o", "command="])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains(needle) && !l.contains("/bin/ps"))
        .count()
}

/// Stable count: the same for 600 ms.
fn steady_count(needle: &str) -> usize {
    let first = processes_with(needle);
    let end = Instant::now() + Duration::from_millis(600);
    while Instant::now() < end {
        assert_eq!(
            processes_with(needle),
            first,
            "il numero di processi cambia"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    first
}

#[test]
fn switch_off_zero_processes_after_start_and_open() {
    let e = env();
    let (sid_a, sid_b) = after_restart(&e, "spento");
    let ui = StateStore::open(
        common::isolated_gate(&e.data),
        None,
        Duration::from_millis(50),
    );
    let t = terminals(&e, false, 6);
    // Start: no processes.
    assert_eq!(t.live_count(), 0);
    // Opening the project: the list and the UI's request.
    let list = t.list(&e.project);
    assert_eq!(list.len(), 2);
    let plan = cortex_tauri_lib::take_live(&t, &ui, PID);
    assert!(plan.is_empty(), "interruttore spento: nessuno da riaprire");
    assert_eq!(t.live_count(), 0);
    assert_eq!(
        steady_count(&sid_a) + steady_count(&sid_b),
        0,
        "zero processi"
    );
    for info in t.list(&e.project) {
        assert_eq!(info.terminal.stop_reason, Some(StopReason::Restart));
        assert!(!info.status.is_live(), "in pausa · riavvio, non vivo");
    }
    // The list stays: nothing was consumed.
    assert_eq!(ui.live_terminals(PID).len(), 2);
    assert!(!e.log.exists(), "il Claude finto non è mai partito");
}

#[test]
fn switch_on_cap_1_only_the_most_recent_starts_with_resume() {
    let e = env();
    let (sid_a, sid_b) = after_restart(&e, "acceso");
    let ui = StateStore::open(
        common::isolated_gate(&e.data),
        None,
        Duration::from_millis(50),
    );
    let t = terminals(&e, true, 1);
    assert_eq!(t.live_count(), 0, "all'avvio dell'app nessuno parte");
    let plan = cortex_tauri_lib::take_live(&t, &ui, PID);
    assert_eq!(plan, vec![TERM_B.to_string()], "il più recente, uno solo");
    // The UI reopens each one with its grid (like «Reopen»).
    let screen = Screen::default();
    for id in &plan {
        t.reopen(&e.project, id, 80, 24, false, screen.sink())
            .unwrap();
    }
    screen.wait("claude-finto pronto> ");
    assert_eq!(t.live_count(), 1);
    assert_eq!(steady_count(&sid_b), 1, "un processo per B");
    assert_eq!(steady_count(&sid_a), 0, "A resta in pausa");
    let log = std::fs::read_to_string(&e.log).unwrap();
    assert!(
        log.contains(&format!("--resume\n{sid_b}\n")),
        "Claude riprende con --resume: {log}"
    );
    assert!(!log.contains(&sid_a));
    assert_eq!(ui.live_terminals(PID), vec![TERM_A.to_string()]);
    let a = t.record(TERM_A).unwrap();
    assert_eq!(a.stop_reason, Some(StopReason::Restart));
    // A second request (project reopened) restarts nobody: cap full.
    assert!(cortex_tauri_lib::take_live(&t, &ui, PID).is_empty());
    t.terminate_all(Duration::from_secs(3));
    assert!(common::eventually(WAIT, || processes_with(&sid_b) == 0));
}

/* ---------- On exit: the live ones become «paused · restart» ---------- */

#[test]
fn on_exit_live_shell_comes_back_paused_restart_and_nothing_restarts() {
    let e = env();
    let ui = StateStore::open(
        common::isolated_gate(&e.data),
        None,
        Duration::from_millis(50),
    );
    let t = terminals(&e, false, 6);
    let screen = Screen::default();
    let info = t
        .open(
            &e.project,
            TerminalProgram::Shell,
            ChatWorkspace::default(),
            80,
            24,
            false,
            screen.sink(),
        )
        .unwrap();
    let id = info.terminal.id.clone();
    assert!(common::eventually(WAIT, || t.is_running(&id)));
    // The app's exit (RunEvent::Exit): mark, state, signals.
    let live = t.mark_restart_all();
    assert_eq!(live, vec![(PID.to_string(), id.clone())]);
    let on_disk: TerminalsFile = serde_json::from_slice(
        &std::fs::read(e.data.join(format!("terminals/{PID}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(
        on_disk.terminals[0].stop_reason,
        Some(StopReason::Restart),
        "scritto prima dei segnali"
    );
    ui.set_live_terminals(&live, |p| t.restart_pending(p));
    ui.flush();
    assert_eq!(
        read_state(&e.data)["projects"][PID]["liveTerminals"][0],
        id.as_str()
    );
    t.terminate_all(Duration::from_secs(3));
    assert!(common::eventually(WAIT, || !t.is_running(&id)));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        t.record(&id).unwrap().stop_reason,
        Some(StopReason::Restart)
    );
    // App restart: the terminal is there, stopped, «paused · restart».
    let t2 = terminals(&e, false, 6);
    let list = t2.list(&e.project);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].terminal.stop_reason, Some(StopReason::Restart));
    assert!(!list[0].status.is_live());
    assert_eq!(t2.live_count(), 0);
    // At the next close, without having been reopened, it stays in the list.
    let ui2 = StateStore::open(
        common::isolated_gate(&e.data),
        None,
        Duration::from_millis(50),
    );
    ui2.set_live_terminals(&[], |p| t2.restart_pending(p));
    assert_eq!(ui2.live_terminals(PID), vec![id.clone()]);
    // Reopened and closed by hand: it leaves the list.
    t2.reopen(&e.project, &id, 80, 24, false, Screen::default().sink())
        .unwrap();
    t2.interrupt(&id);
    assert!(common::eventually(WAIT, || !t2.is_running(&id)));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(t2.record(&id).unwrap().stop_reason, None);
    ui2.set_live_terminals(&[], |p| t2.restart_pending(p));
    assert!(ui2.live_terminals(PID).is_empty());
}
