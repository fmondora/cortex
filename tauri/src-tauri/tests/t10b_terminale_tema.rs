//! T10b: il tema di Claude nel file `--settings` dei terminali Claude (criterio 2), l'integrazione
//! della shell con OSC 133 su `/bin/zsh` con un HOME finto (criterio 3), l'attività
//! `promptSubmitted` per il ripiego dei segni di Claude (criterio 4) e la chiave `terminal` dei temi
//! personalizzati (criterio 1). Tutto in /tmp, col Claude FINTO; mai il `claude` vero.

mod common;

use common::{arg_after, fake_claude};
use cortex_tauri_lib::agents::store::AgentsConfig;
use cortex_tauri_lib::agents::AgentStore;
use cortex_tauri_lib::chat::model::ChatWorkspace;
use cortex_tauri_lib::chat::store::ProjectRef;
use cortex_tauri_lib::claude_session::compat::Compat;
use cortex_tauri_lib::claude_session::hooks;
use cortex_tauri_lib::claude_session::theme::TerminalAppearance;
use cortex_tauri_lib::lock::EditLock;
use cortex_tauri_lib::pty::PtyOptions;
use cortex_tauri_lib::terminal::model::TerminalProgram;
use cortex_tauri_lib::terminal::store::{Sink, TerminalConfig, TerminalStore};
use cortex_tauri_lib::themes;
use serde_json::Value;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PID: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const WAIT: Duration = Duration::from_secs(15);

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
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0 .0.lock().unwrap()).into_owned()
    }
    fn wait_count(&self, needle: &str, n: usize) {
        let (m, cv) = &*self.0;
        let deadline = Instant::now() + WAIT;
        let mut g = m.lock().unwrap();
        while String::from_utf8_lossy(&g).matches(needle).count() < n {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "in attesa di {needle:?} ×{n}; visto: {:?}",
                String::from_utf8_lossy(&g)
            );
            g = cv.wait_timeout(g, left).unwrap().0;
        }
    }
}

/// Un agente finto che non è Claude.
const FAKE_CODEX: &str = "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.1 (finto)\"; exit 0; fi\nprintf 'codex-finto> '\nwhile read line; do printf 'ok\\n'; done\n";

struct T {
    _dir: tempfile::TempDir,
    data: PathBuf,
    root: PathBuf,
    home: PathBuf,
    log: PathBuf,
    terminals: Arc<TerminalStore>,
}

fn env(compat: Compat, extra: &[(&str, &str)], zshrc: Option<&str>) -> T {
    let dir = common::tmp();
    let data = dir.path().join("dati");
    let root = dir.path().join("alfa");
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    for d in [&data, &root, &bin, &home] {
        std::fs::create_dir_all(d).unwrap();
    }
    if let Some(rc) = zshrc {
        std::fs::write(home.join(".zshrc"), rc).unwrap();
    }
    let codex = bin.join("codex");
    std::fs::write(&codex, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = dir.path().join("argv.log");
    let mut base: BTreeMap<String, String> = [
        ("HOME", home.to_str().unwrap().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bin.display())),
        ("SHELL", "/bin/zsh".into()),
        ("LANG", "en_US.UTF-8".into()),
        ("FAKE_CLAUDE_LOG", log.to_str().unwrap().to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    for (k, v) in extra {
        base.insert(k.to_string(), v.to_string());
    }
    let gate = common::isolated_gate(&data);
    let agents = AgentStore::new(
        gate.clone(),
        AgentsConfig {
            fixed_search_path: Some(format!("{}:/usr/bin:/bin", bin.display())),
            shell: "/bin/sh".into(),
            home: Some(home.display().to_string()),
            path_timeout: Duration::from_secs(3),
            version_timeout: Duration::from_secs(3),
            claude_override: Some(fake_claude().display().to_string()),
            base_env: Some(base.clone().into_iter().collect()),
        },
    );
    let tc = TerminalConfig {
        base_env: Some(base),
        termination_interval: Duration::from_millis(300),
        pty: PtyOptions {
            silence: None,
            ..PtyOptions::default()
        },
        app_version: "0.0.0-test".into(),
        claude_grace: Duration::from_millis(300),
        idle_minute: Duration::from_millis(200),
        compat,
        ..TerminalConfig::default()
    };
    let terminals = TerminalStore::new(gate, agents, EditLock::new(), tc);
    let mut s = terminals.settings();
    s.shell_path = "/bin/zsh".into();
    s.agent_idle_minutes = 0;
    terminals.update_settings(s).unwrap();
    T {
        _dir: dir,
        data,
        root,
        home,
        log,
        terminals,
    }
}

impl T {
    fn project(&self) -> ProjectRef {
        ProjectRef {
            id: PID.into(),
            root_path: self.root.display().to_string(),
        }
    }

    fn open(&self, program: TerminalProgram, screen: &Screen) -> String {
        self.terminals
            .open(
                &self.project(),
                program,
                ChatWorkspace::default(),
                100,
                30,
                true,
                screen.sink(),
            )
            .unwrap_or_else(|e| panic!("{program:?} non aperto: {e:?}"))
            .terminal
            .id
    }

    /// Gli argomenti dell'ultima chiamata al finto.
    fn last_args(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        let block = text
            .split("--fine--\n")
            .filter(|b| !b.trim().is_empty())
            .last()
            .unwrap_or_default();
        block
            .split("--cwd--\n")
            .next()
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn settings_of(&self, args: &[String]) -> Option<Value> {
        let file = arg_after(args, "--settings")?;
        assert!(
            file.starts_with(self.data.to_str().unwrap()),
            "il file --settings sta nella cartella dati: {file}"
        );
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).ok()
    }
}

/// File e cartelle sotto `dir` con dimensione e data di modifica.
fn snapshot(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let m = std::fs::symlink_metadata(e.path()).unwrap();
            out.push(format!(
                "{}|{}|{:?}",
                e.path().display(),
                m.len(),
                m.modified().ok()
            ));
            if m.is_dir() {
                stack.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/* ---------- Criterio 2: il tema di Claude ---------- */

#[test]
fn claude_riceve_il_tema_secondo_la_variante_e_l_interruttore() {
    let t = env(Compat::default(), &[], None);
    let home_before = snapshot(&t.home);

    // Variante chiara (predefinita): light-ansi, accanto agli hook di T10a.
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    let args = t.last_args();
    let v = t.settings_of(&args).expect("--settings");
    assert_eq!(v["theme"], "light-ansi");
    assert!(v["hooks"]["Stop"].is_array(), "gli hook restano: {v}");
    assert!(t.terminals.stop_and_wait(&id));

    // Variante scura: dark-ansi (dal prossimo avvio).
    t.terminals.set_appearance(TerminalAppearance {
        dark: true,
        ..Default::default()
    });
    t.terminals
        .reopen(&t.project(), &id, 100, 30, true, s.sink())
        .unwrap();
    s.wait_count("claude-finto pronto> ", 2);
    let v = t.settings_of(&t.last_args()).unwrap();
    assert_eq!(v["theme"], "dark-ansi");
    assert!(t.terminals.stop_and_wait(&id));

    // Interruttore spento: niente `theme` (gli hook sì).
    let mut ts = t.terminals.settings();
    ts.claude_theme_colors = false;
    t.terminals.update_settings(ts).unwrap();
    t.terminals
        .reopen(&t.project(), &id, 100, 30, true, s.sink())
        .unwrap();
    s.wait_count("claude-finto pronto> ", 3);
    let v = t.settings_of(&t.last_args()).unwrap();
    assert!(v.get("theme").is_none(), "{v}");
    assert!(v["hooks"].is_object());
    assert!(t.terminals.stop_and_wait(&id));

    // Shell e altri agenti: mai `--settings`.
    let s2 = Screen::default();
    let codex = t.open(TerminalProgram::Codex, &s2);
    s2.wait_count("codex-finto> ", 1);
    let shell = t.open(TerminalProgram::Shell, &Screen::default());
    std::thread::sleep(Duration::from_millis(300));
    let calls = std::fs::read_to_string(&t.log).unwrap();
    assert_eq!(
        calls.matches("--fine--").count(),
        3,
        "solo i tre avvii di Claude passano dal finto"
    );
    for id in [codex, shell] {
        assert!(!hooks::settings_path(&t.data, &id).exists());
    }
    // Con i processi vivi: all'uscita zsh può scrivere la sua `.zsh_history` (lo fa /etc/zshrc di
    // macOS), come in ogni terminale; Cortex no.
    assert_eq!(snapshot(&t.home), home_before, "nessun file sotto HOME");
    t.terminals.terminate_all(Duration::from_secs(3));
}

#[test]
fn senza_hook_il_tema_da_solo_e_col_punto_6_il_plugin_dalla_cartella_dati() {
    // Hook spenti (passo zero 1–2 non regge): il file --settings ha solo il tema.
    let t = env(
        Compat {
            hooks: false,
            ..Compat::default()
        },
        &[],
        None,
    );
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    let v = t.settings_of(&t.last_args()).unwrap();
    assert_eq!(v, serde_json::json!({ "theme": "light-ansi" }));
    assert!(t.terminals.stop_and_wait(&id));

    // Punto 5 non regge: niente --settings.
    let t = env(
        Compat {
            hooks: false,
            theme_via_settings: false,
            ..Compat::default()
        },
        &[],
        None,
    );
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    assert!(arg_after(&t.last_args(), "--settings").is_none());
    assert!(t.terminals.stop_and_wait(&id));

    // Punto 6 confermato: tema personalizzato e plugin dalla cartella dati, niente sotto HOME.
    let t = env(
        Compat {
            theme_plugin: true,
            ..Compat::default()
        },
        &[],
        None,
    );
    let home_before = snapshot(&t.home);
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    let args = t.last_args();
    assert_eq!(
        t.settings_of(&args).unwrap()["theme"],
        "custom:cortex:cortex-chiaro"
    );
    let plugin = arg_after(&args, "--plugin-dir").expect("--plugin-dir");
    assert!(plugin.starts_with(t.data.to_str().unwrap()));
    assert!(Path::new(&plugin)
        .join(".claude-plugin/plugin.json")
        .is_file());
    assert!(t.terminals.stop_and_wait(&id));
    assert_eq!(snapshot(&t.home), home_before);
}

/* ---------- Criterio 3: la shell ---------- */

/// I segni OSC 133 nell'output: comandi partiti (`C`) e finiti con il loro codice (`D;n`).
fn osc_marks(text: &str) -> (usize, Vec<String>) {
    let c = text.matches("\x1b]133;C\x07").count();
    let d = text
        .split("\x1b]133;D;")
        .skip(1)
        .map(|r| r.split('\x07').next().unwrap_or_default().to_string())
        .collect();
    (c, d)
}

const ZSHRC: &str = "export CORTEX_PROVA_ZSHRC=caricato\nPS1='prova%# '\nunset HISTFILE\n";

#[test]
fn zsh_carica_i_file_dell_utente_e_segna_i_comandi() {
    let t = env(Compat::default(), &[], Some(ZSHRC));
    let before = snapshot(&t.home);
    let s = Screen::default();
    let id = t.open(TerminalProgram::Shell, &s);
    s.wait_count("prova% ", 1);
    t.terminals
        .write(&id, b"echo zshrc=$CORTEX_PROVA_ZSHRC\r")
        .unwrap();
    s.wait_count("zshrc=caricato", 1);
    t.terminals.write(&id, b"echo a\r").unwrap();
    s.wait_count("prova% ", 3);
    t.terminals.write(&id, b"false\r").unwrap();
    s.wait_count("prova% ", 4);
    // Un Invio a vuoto non è un comando.
    t.terminals.write(&id, b"\r").unwrap();
    s.wait_count("prova% ", 5);
    let (c, d) = osc_marks(&s.text());
    assert_eq!(c, 3, "tre comandi: {:?}", s.text());
    assert_eq!(d, ["0", "0", "1"], "il terzo (false) con errore");
    // B in fondo al prompt (la riga dove scrivi).
    assert!(s.text().contains("prova% \x1b]133;B\x07"));
    assert_eq!(
        snapshot(&t.home),
        before,
        "nessun file in HOME creato o modificato"
    );
    // Gli script stanno nella cartella dati.
    assert!(t.data.join("shell-integration/zsh/.zshenv").is_file());
    t.terminals.terminate_all(Duration::from_secs(3));
}

#[test]
fn zsh_rispetta_la_zdotdir_dell_utente() {
    let dir = common::tmp();
    let zdot = dir.path().join("zdot");
    std::fs::create_dir_all(&zdot).unwrap();
    std::fs::write(
        zdot.join(".zshenv"),
        "export CORTEX_PROVA_ENV=dallazdotdir\n",
    )
    .unwrap();
    std::fs::write(
        zdot.join(".zshrc"),
        "export CORTEX_PROVA_ZSHRC=zdotdir\nPS1='zd%# '\nunset HISTFILE\n",
    )
    .unwrap();
    let t = env(
        Compat::default(),
        &[("ZDOTDIR", zdot.to_str().unwrap())],
        Some("export CORTEX_PROVA_ZSHRC=home\n"),
    );
    let before = snapshot(&zdot);
    let s = Screen::default();
    let id = t.open(TerminalProgram::Shell, &s);
    s.wait_count("zd% ", 1);
    t.terminals
        .write(
            &id,
            b"echo r=$CORTEX_PROVA_ZSHRC e=$CORTEX_PROVA_ENV z=$ZDOTDIR\r",
        )
        .unwrap();
    let want = format!("r=zdotdir e=dallazdotdir z={}", zdot.display());
    s.wait_count(&want, 1);
    assert_eq!(osc_marks(&s.text()).0, 1);
    assert_eq!(snapshot(&zdot), before);
    t.terminals.terminate_all(Duration::from_secs(3));
}

#[test]
fn interruttore_spento_nessuna_integrazione() {
    let t = env(Compat::default(), &[], Some(ZSHRC));
    let mut ts = t.terminals.settings();
    ts.shell_marks = false;
    t.terminals.update_settings(ts).unwrap();
    let s = Screen::default();
    let id = t.open(TerminalProgram::Shell, &s);
    s.wait_count("prova% ", 1);
    t.terminals.write(&id, b"echo a\r").unwrap();
    t.terminals.write(&id, b"false\r").unwrap();
    s.wait_count("prova% ", 3);
    assert!(!s.text().contains("\x1b]133;"), "{:?}", s.text());
    assert!(!t.data.join("shell-integration").exists());
    t.terminals.terminate_all(Duration::from_secs(3));
}

#[test]
fn una_configurazione_che_azzera_precmd_lascia_un_terminale_funzionante() {
    let t = env(
        Compat::default(),
        &[],
        Some("precmd_functions=()\nPS1='rotto%# '\nunset HISTFILE\n"),
    );
    let s = Screen::default();
    let id = t.open(TerminalProgram::Shell, &s);
    s.wait_count("rotto% ", 1);
    t.terminals.write(&id, b"echo funziona\r").unwrap();
    s.wait_count("funziona", 2);
    assert_eq!(
        osc_marks(&s.text()).0,
        0,
        "niente segni, ma il terminale va"
    );
    t.terminals.terminate_all(Duration::from_secs(3));
}

#[test]
fn bash_con_init_file_carica_il_profilo_e_segna_i_comandi() {
    if !Path::new("/bin/bash").exists() {
        return;
    }
    let t = env(Compat::default(), &[], None);
    std::fs::write(
        t.home.join(".bash_profile"),
        "export CORTEX_PROVA_BASH=profilo\nPS1='b\\$ '\n",
    )
    .unwrap();
    let mut ts = t.terminals.settings();
    ts.shell_path = "/bin/bash".into();
    t.terminals.update_settings(ts).unwrap();
    let before = snapshot(&t.home);
    let s = Screen::default();
    let id = t.open(TerminalProgram::Shell, &s);
    s.wait_count("b$ ", 1);
    t.terminals
        .write(&id, b"echo p=$CORTEX_PROVA_BASH\r")
        .unwrap();
    s.wait_count("p=profilo", 1);
    t.terminals.write(&id, b"false\r").unwrap();
    s.wait_count("b$ ", 3);
    t.terminals.write(&id, b"\r").unwrap();
    s.wait_count("b$ ", 4);
    let (c, d) = osc_marks(&s.text());
    assert_eq!(c, 2, "{:?}", s.text());
    assert_eq!(d, ["0", "1"]);
    // bash può scrivere .bash_history all'uscita, non prima.
    assert_eq!(snapshot(&t.home), before);
    t.terminals.terminate_all(Duration::from_secs(3));
}

/* ---------- Criterio 4: `promptSubmitted` dagli hook ---------- */

#[test]
fn user_prompt_submit_arriva_alla_vista() {
    let t = env(Compat::default(), &[("FAKE_CLAUDE_NO_ECHO", "1")], None);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sv = Arc::clone(&seen);
    t.terminals.set_on_activity(Arc::new(move |id, kind| {
        sv.lock().unwrap().push(format!("{id}:{kind}"));
    }));
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    t.terminals.write(&id, b"ciao\r").unwrap();
    s.wait_count("eco: ciao", 1);
    // Con FAKE_CLAUDE_NO_ECHO la riga «❯ ciao» non c'è.
    assert!(!s.text().contains("❯ ciao"));
    // Il timer della pausa rilegge gli hook anche con «mai».
    let want = format!("{id}:promptSubmitted");
    assert!(
        common::eventually(WAIT, || seen.lock().unwrap().contains(&want)),
        "{:?}",
        seen.lock().unwrap()
    );
    t.terminals.write(&id, b"/exit\r").unwrap();
    t.terminals.terminate_all(Duration::from_secs(3));

    // Senza FAKE_CLAUDE_NO_ECHO il finto stampa la riga del messaggio utente.
    let t = env(Compat::default(), &[], None);
    let s = Screen::default();
    let id = t.open(TerminalProgram::Claude, &s);
    s.wait_count("claude-finto pronto> ", 1);
    t.terminals.write(&id, b"ciao\r").unwrap();
    s.wait_count("\n\u{276f} ciao", 1);
    t.terminals.terminate_all(Duration::from_secs(3));
}

/* ---------- Criterio 1: la chiave `terminal` dei temi personalizzati ---------- */

#[test]
fn tema_personalizzato_con_i_colori_del_terminale() {
    let ok = themes::decode(
        br##"{"id":"notte","name":"Notte","terminal":{"red":"#b00020","brightBlue":{"light":"#123456","dark":"#abcdef"}}}"##,
    )
    .unwrap();
    let term = ok.terminal.unwrap();
    assert_eq!(term["red"].light, "#b00020");
    assert_eq!(term["brightBlue"].dark.as_deref(), Some("#abcdef"));
    let bad = themes::decode(br##"{"id":"notte","name":"Notte","terminal":{"rosso":"#b00020"}}"##)
        .unwrap_err();
    assert!(bad.to_string().contains("terminal.rosso"), "{bad}");
    let bad = themes::decode(br##"{"id":"notte","name":"Notte","terminal":{"red":"rosso"}}"##)
        .unwrap_err();
    assert!(bad.to_string().contains("terminal.red"), "{bad}");
    // Un file che Swift rifiuta dà l'errore di Swift, non quello di `terminal`.
    let bad =
        themes::decode(br##"{"id":"no id!","name":"N","terminal":{"rosso":"x"}}"##).unwrap_err();
    assert!(bad.to_string().contains("id"), "{bad}");
    // Senza `terminal` il tema si riserializza come prima (niente chiave nuova).
    let plain = themes::decode(br##"{"id":"notte","name":"Notte"}"##).unwrap();
    assert!(serde_json::to_value(&plain)
        .unwrap()
        .get("terminal")
        .is_none());
}
