//! T2 criterion 1 (first part): building the terminals' command, port of the cases of
//! `CortexTests/TerminalCommandBuilderTests.swift`. Intended difference: `TERM_PROGRAM=Cortex`
//! instead of removing the variable (bot spec §12.4). The tests with a real shell use only
//! `/bin/sh` with a temporary HOME in /tmp.

mod common;

use cortex_tauri_lib::agents::provider::{
    dangerous_arguments, AgentProvider, DEFAULT_LOCAL_MODEL, OLLAMA_BASE_URL,
};
use cortex_tauri_lib::agents::AgentKind;
use cortex_tauri_lib::lock::LockOwner;
use cortex_tauri_lib::terminal::command::{
    build, default_locale, dropped_paths, environment, has_control_characters, quote,
    quote_for_fish, shell_path, BuildError, BuildInput, ClaudeRenderer, TerminalCommand,
};
use cortex_tauri_lib::terminal::model::{ClaudeLaunch, TerminalProgram, TerminalRecord};
use cortex_tauri_lib::terminal::store::{close_confirmation, conflict_message};
use std::collections::BTreeMap;
use std::process::{Command, Stdio};

const PATH: &str = "/opt/homebrew/bin:/usr/bin:/bin:/Users/prova/.local/bin";
const WORKSPACE: &str = "/tmp/progetto con spazi";

fn base() -> BTreeMap<String, String> {
    [
        ("HOME", "/Users/prova"),
        ("SHELL", "/bin/zsh"),
        ("PATH", "/usr/bin:/bin"),
        ("LANG", "it_IT.UTF-8"),
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", "x"),
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
        ("TERM_PROGRAM", "vscode"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

struct B {
    program: TerminalProgram,
    provider: Option<AgentProvider>,
    executable: Option<&'static str>,
    claude: ClaudeLaunch,
    shell: &'static str,
    renderer: ClaudeRenderer,
}

impl B {
    fn new(program: TerminalProgram) -> Self {
        B {
            program,
            provider: program.agent_kind().map(AgentProvider::defaults),
            executable: Some("/usr/local/bin/agente"),
            claude: ClaudeLaunch::ContinueLatest,
            shell: "/bin/zsh",
            renderer: ClaudeRenderer::Auto,
        }
    }
    fn run(self) -> Result<TerminalCommand, BuildError> {
        let base = base();
        build(BuildInput {
            program: self.program,
            working_directory: WORKSPACE,
            shell: self.shell,
            provider: self.provider.as_ref(),
            executable_path: self.executable,
            search_path: Some(PATH),
            claude: self.claude,
            claude_extra: vec![],
            claude_renderer: self.renderer,
            base_environment: &base,
            default_locale: "it_IT.UTF-8",
            app_version: "0.1.0",
        })
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn prefix(rest: &[&str]) -> Vec<String> {
    let mut v = s(&["-l", "-i", "-c", r#"exec "$@""#, "cortex-terminal"]);
    v.extend(s(rest));
    v
}

#[test]
fn login_shell_in_the_folder() {
    let c = B {
        executable: None,
        ..B::new(TerminalProgram::Shell)
    }
    .run()
    .unwrap();
    assert_eq!(c.executable, "/bin/zsh");
    assert_eq!(c.arguments, s(&["-l"]));
    assert_eq!(c.working_directory, WORKSPACE);
    assert_eq!(c.program, s(&["/bin/zsh", "-l"]));
}

#[test]
fn claude_new_resume_and_continue() {
    let id = "6f1c3c1e-2b1a-4c55-9a0e-1d2c3b4a5f60";
    let with = |l: ClaudeLaunch| {
        B {
            claude: l,
            ..B::new(TerminalProgram::Claude)
        }
        .run()
        .unwrap()
        .arguments
    };
    assert_eq!(
        with(ClaudeLaunch::New(id.into())),
        prefix(&["/usr/local/bin/agente", "--session-id", id])
    );
    assert_eq!(
        with(ClaudeLaunch::Resume(id.into())),
        prefix(&["/usr/local/bin/agente", "--resume", id])
    );
    assert_eq!(
        with(ClaudeLaunch::ContinueLatest),
        prefix(&["/usr/local/bin/agente", "--continue"])
    );
    assert!(!with(ClaudeLaunch::New(id.into())).contains(&"-p".to_string()));
}

#[test]
fn codex_and_qwen_keep_only_the_local_model() {
    let m = DEFAULT_LOCAL_MODEL;
    assert_eq!(
        B::new(TerminalProgram::Codex).run().unwrap().program,
        s(&[
            "/usr/local/bin/agente",
            "--oss",
            "--local-provider",
            "ollama",
            "-m",
            m
        ])
    );
    assert_eq!(
        B::new(TerminalProgram::Qwen).run().unwrap().program,
        s(&["/usr/local/bin/agente", "--auth-type", "openai", "-m", m])
    );
    let mut codex = AgentProvider::defaults(AgentKind::Codex);
    codex.arguments = s(&["exec", "--sandbox", "workspace-write", "{prompt}"]);
    assert_eq!(
        B {
            provider: Some(codex),
            ..B::new(TerminalProgram::Codex)
        }
        .run()
        .unwrap()
        .program,
        s(&["/usr/local/bin/agente"])
    );
}

#[test]
fn grok_and_gemini_start_bare() {
    for p in [TerminalProgram::Grok, TerminalProgram::Gemini] {
        assert_eq!(
            B::new(p).run().unwrap().arguments,
            prefix(&["/usr/local/bin/agente"])
        );
    }
}

#[test]
fn no_program_skips_permissions() {
    for p in TerminalProgram::ALL {
        let c = B {
            claude: ClaudeLaunch::New("id".into()),
            ..B::new(p)
        }
        .run()
        .unwrap();
        assert!(dangerous_arguments(&c.program).is_empty(), "{p:?}");
    }
    let mut codex = AgentProvider::defaults(AgentKind::Codex);
    codex.arguments = s(&[
        "--dangerously-bypass-approvals-and-sandbox",
        "--oss",
        "-s",
        "danger-full-access",
        "--yolo",
    ]);
    assert_eq!(
        B {
            provider: Some(codex),
            ..B::new(TerminalProgram::Codex)
        }
        .run()
        .unwrap()
        .program,
        s(&["/usr/local/bin/agente", "--oss"])
    );
    let mut qwen = AgentProvider::defaults(AgentKind::Qwen);
    qwen.arguments = s(&["-m", "yolo"]);
    assert_eq!(
        B {
            provider: Some(qwen),
            ..B::new(TerminalProgram::Qwen)
        }
        .run(),
        Err(BuildError::DangerousArguments(s(&["yolo"])))
    );
}

#[test]
fn agent_without_executable_refused() {
    for exe in [None, Some("claude")] {
        assert_eq!(
            B {
                executable: exe,
                ..B::new(TerminalProgram::Claude)
            }
            .run(),
            Err(BuildError::MissingExecutable("Claude Code".into()))
        );
    }
}

#[test]
fn environment_with_path_term_locale_and_provider_without_markers() {
    let q = B::new(TerminalProgram::Qwen).run().unwrap().environment;
    assert_eq!(q["PATH"], PATH);
    assert_eq!(q["TERM"], "xterm-256color");
    assert_eq!(q["COLORTERM"], "truecolor");
    assert_eq!(q["LANG"], "it_IT.UTF-8");
    assert_eq!(q["OPENAI_BASE_URL"], OLLAMA_BASE_URL);
    assert!(!q.contains_key("CLAUDECODE"));
    assert!(!q.contains_key("CLAUDE_CODE_SESSION_ID"));
    // Intended deviation from Swift: Cortex declares itself.
    assert_eq!(q["TERM_PROGRAM"], "Cortex");
    assert_eq!(q["TERM_PROGRAM_VERSION"], "0.1.0");
    assert_eq!(q["CLAUDE_CODE_USE_BEDROCK"], "1");
    assert_eq!(q["HOME"], "/Users/prova");
    let sh = B {
        executable: None,
        ..B::new(TerminalProgram::Shell)
    }
    .run()
    .unwrap();
    assert!(!sh.environment.contains_key("OPENAI_BASE_URL"));
}

#[test]
fn claude_renderer_only_for_claude() {
    let full = B {
        renderer: ClaudeRenderer::Fullscreen,
        ..B::new(TerminalProgram::Claude)
    }
    .run()
    .unwrap();
    assert_eq!(full.environment["CLAUDE_CODE_NO_FLICKER"], "1");
    let classic = B {
        renderer: ClaudeRenderer::Classic,
        ..B::new(TerminalProgram::Claude)
    }
    .run()
    .unwrap();
    assert_eq!(
        classic.environment["CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN"],
        "1"
    );
    let auto = B::new(TerminalProgram::Claude).run().unwrap();
    assert!(!auto.environment.contains_key("CLAUDE_CODE_NO_FLICKER"));
    let codex = B {
        renderer: ClaudeRenderer::Fullscreen,
        ..B::new(TerminalProgram::Codex)
    }
    .run()
    .unwrap();
    assert!(!codex.environment.contains_key("CLAUDE_CODE_NO_FLICKER"));
}

#[test]
fn missing_or_non_utf8_locale_fixed() {
    let m = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let fixed = environment(
        &m(&[("LC_ALL", "C"), ("LC_CTYPE", "C")]),
        None,
        &BTreeMap::new(),
        "it_IT.UTF-8",
        "0",
    );
    assert_eq!(fixed["LANG"], "it_IT.UTF-8");
    assert_eq!(fixed["LC_ALL"], "it_IT.UTF-8");
    assert_eq!(fixed["LC_CTYPE"], "it_IT.UTF-8");
    let kept = environment(
        &m(&[("LANG", "en_GB.utf8")]),
        None,
        &BTreeMap::new(),
        "it_IT.UTF-8",
        "0",
    );
    assert_eq!(kept["LANG"], "en_GB.utf8");
    assert!(!kept.contains_key("LC_ALL"));
    let yes = |_: &str| true;
    assert_eq!(default_locale("it_IT", yes), "it_IT.UTF-8");
    assert_eq!(default_locale("it_IT@rg=itzzzz", yes), "it_IT.UTF-8");
    assert_eq!(default_locale("it", yes), "en_US.UTF-8");
    assert_eq!(default_locale("en_IT", |_| false), "en_US.UTF-8");
    assert_eq!(
        default_locale("en_IT", |c| c == "en_IT.UTF-8"),
        "en_IT.UTF-8"
    );
}

#[test]
fn shell_choice_and_unsupported_shells() {
    let env = |k: &str, v: &str| BTreeMap::from([(k.to_string(), v.to_string())]);
    assert_eq!(shell_path("", &env("SHELL", "/bin/bash")), "/bin/bash");
    assert_eq!(shell_path("  ", &BTreeMap::new()), "/bin/zsh");
    assert_eq!(
        shell_path("~/bin/myshell", &env("HOME", "/Users/prova")),
        "/Users/prova/bin/myshell"
    );
    let with_shell = |sh: &'static str| {
        B {
            shell: sh,
            ..B::new(TerminalProgram::Grok)
        }
        .run()
        .unwrap()
    };
    assert_eq!(with_shell("/usr/local/bin/nu").executable, "/bin/zsh");
    assert_eq!(with_shell("/bin/bash").executable, "/bin/bash");
    let fish = B {
        claude: ClaudeLaunch::New("id".into()),
        shell: "/opt/homebrew/bin/fish",
        ..B::new(TerminalProgram::Claude)
    }
    .run()
    .unwrap();
    assert_eq!(
        fish.arguments,
        s(&[
            "-l",
            "-i",
            "-c",
            "exec $argv",
            "/usr/local/bin/agente",
            "--session-id",
            "id"
        ])
    );
}

#[test]
fn posix_and_fish_quoting() {
    assert_eq!(quote("/tmp/semplice.txt"), "/tmp/semplice.txt");
    assert_eq!(quote(""), "''");
    assert_eq!(
        quote("/tmp/con spazi/l'apice"),
        r"'/tmp/con spazi/l'\''apice'"
    );
    assert_eq!(quote("$HOME `x` ; rm"), "'$HOME `x` ; rm'");
    assert_eq!(quote_for_fish(r"a\b'c d"), r"'a\\b\'c d'");
    assert_eq!(
        dropped_paths(&s(&["/tmp/a b", "/tmp/c"]), false),
        "'/tmp/a b' /tmp/c "
    );
    assert_eq!(dropped_paths(&[], false), "");
    assert_eq!(dropped_paths(&s(&[r"/tmp/a\b c"]), true), r"'/tmp/a\\b c' ");
    assert_eq!(
        dropped_paths(
            &s(&["/tmp/a\nrm -rf ~", "/tmp/ok", "/tmp/\u{1b}[31m"]),
            false
        ),
        "/tmp/ok "
    );
    assert_eq!(dropped_paths(&s(&["/tmp/x\ry"]), false), "");
    assert!(!has_control_characters("/tmp/àèì ✓"));
}

#[test]
fn quoting_holds_with_a_real_shell() {
    let samples = [
        "semplice",
        "con spazi",
        "l'apice",
        r#"doppie "virgolette""#,
        "$HOME e `cmd` e $(cmd)",
        "a\\b",
        "tab\tnewline\nfine",
        "àèìòù ✓",
    ];
    let script = format!(
        "printf '%s\\0' {}",
        samples
            .iter()
            .map(|x| quote(x))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let out = Command::new("/bin/sh")
        .args(["-c", &script])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let parts: Vec<&str> = text.split('\0').collect();
    assert_eq!(&parts[..parts.len() - 1], &samples);
}

#[cfg(unix)]
/// The launch script passes executable and arguments without interpolating them (`exec "$@"`).
#[test]
fn launch_script_passes_arguments_literally() {
    let temp = common::tmp();
    let agent = temp.path().join("agente finto");
    std::fs::write(&agent, "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$@\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
    let work = temp.path().join("cartella con spazi");
    std::fs::create_dir(&work).unwrap();
    let mut qwen = AgentProvider::defaults(AgentKind::Qwen);
    qwen.arguments = s(&["-m", "modello con 'apici' e $HOME"]);
    let base: BTreeMap<String, String> = [
        ("HOME".to_string(), temp.path().display().to_string()),
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
    ]
    .into();
    let c = build(BuildInput {
        program: TerminalProgram::Qwen,
        working_directory: work.to_str().unwrap(),
        shell: "/bin/sh",
        provider: Some(&qwen),
        executable_path: agent.to_str(),
        search_path: Some("/usr/bin:/bin"),
        claude: ClaudeLaunch::ContinueLatest,
        claude_extra: vec![],
        claude_renderer: ClaudeRenderer::Auto,
        base_environment: &base,
        default_locale: "en_US.UTF-8",
        app_version: "0",
    })
    .unwrap();
    let out = Command::new(&c.executable)
        .args(&c.arguments)
        .env_clear()
        .envs(&c.environment)
        .current_dir(&c.working_directory)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let real = std::fs::canonicalize(&work).unwrap();
    let tail = &lines[lines.len() - 3..];
    assert!(
        tail[0] == work.to_str().unwrap() || tail[0] == real.to_str().unwrap(),
        "{lines:?}"
    );
    assert_eq!(&tail[1..], &["-m", "modello con 'apici' e $HOME"]);
}

#[test]
fn titles_launch_and_pure_rules() {
    let rec = |used: bool, id: Option<&str>| TerminalRecord {
        id: "1".into(),
        project_id: "p".into(),
        title: "C".into(),
        program: TerminalProgram::Claude,
        workspace: Default::default(),
        claude_session_id: id.map(String::from),
        claude_session_used: used,
        created_at: chrono::Utc::now(),
        last_activity: chrono::Utc::now(),
        chat_id: None,
        stop_reason: None,
        permission_mode: None,
        main_folder_write_confirmed: false,
        extra: Default::default(),
    };
    assert_eq!(
        rec(false, Some("id-1")).claude_launch(),
        ClaudeLaunch::New("id-1".into())
    );
    assert_eq!(
        rec(true, Some("id-1")).claude_launch(),
        ClaudeLaunch::Resume("id-1".into())
    );
    assert_eq!(
        rec(true, None).claude_launch(),
        ClaudeLaunch::ContinueLatest
    );
    let mut shell = rec(false, None);
    shell.program = TerminalProgram::Shell;
    assert_eq!(
        TerminalRecord::default_title(TerminalProgram::Shell, &[]),
        "Shell"
    );
    assert_eq!(
        TerminalRecord::default_title(TerminalProgram::Shell, std::slice::from_ref(&shell)),
        "Shell 2"
    );
    assert_eq!(
        TerminalRecord::default_title(TerminalProgram::Claude, &[shell]),
        "Claude Code"
    );
    assert_eq!(
        close_confirmation(true),
        Some("The program is still running: close it?")
    );
    assert_eq!(close_confirmation(false), None);
    assert_eq!(
        conflict_message(&LockOwner::chat("x", "Refactor")),
        "Another chat is writing in this folder (“Refactor”): start anyway?"
    );
    assert_eq!(
        LockOwner::terminal("x", "Claude Code").by_description(),
        "by the terminal “Claude Code”"
    );
}
