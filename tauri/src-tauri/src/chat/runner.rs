//! Un turno di Claude Code (porta di `ClaudeChatRunner`/`ChatInvocation`/`AgentProcess`):
//! argomenti, eseguibile, processo nel suo gruppo con stdout e stderr sulla stessa pipe (come
//! Swift), lettura a righe, attesa dell'uscita senza raccogliere il processo finché non si sa che
//! è uscito (così uno Stop non segnala mai un pid riusato), Stop = SIGTERM al gruppo e SIGKILL dopo
//! il timeout. Nessuna shell: gli argomenti passano separati, il prompt è l'argomento dopo `-p`.

use super::model::ChatMode;
use super::permissions::{dangerous_arguments, BashAccess, ChatPermissions};
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const ENV_CLAUDE_BIN: &str = "CORTEX_CLAUDE_BIN";

pub const USER_SETTING_SOURCES: &str = "user";
pub const PROJECT_SETTING_SOURCES: &str = "user,project,local";

/// Il prompt dopo `-p`: se comincia con «-» gli si antepone uno spazio.
pub fn safe_prompt(prompt: &str) -> String {
    if prompt.starts_with('-') {
        format!(" {prompt}")
    } else {
        prompt.to_string()
    }
}

/// `--tools`/`--allowedTools`/`--disallowedTools`: la modalità decide Edit/Write, i permessi Bash e MCP.
pub fn tool_arguments(mode: ChatMode, p: &ChatPermissions, known_mcp: &[String]) -> Vec<String> {
    let mut tools: Vec<String> = mode.tools().into_iter().map(String::from).collect();
    let mut allowed = tools.clone();
    let mut disallowed: Vec<String> = mode
        .disallowed_tools()
        .into_iter()
        .map(String::from)
        .collect();
    match p.bash {
        BashAccess::Off => {}
        BashAccess::Rules => {
            tools.push("Bash".into());
            allowed.extend(p.bash_rules.iter().cloned());
            disallowed.retain(|t| t != "Bash");
        }
        BashAccess::Full => {
            tools.push("Bash".into());
            allowed.push("Bash".into());
            disallowed.retain(|t| t != "Bash");
        }
    }
    allowed.extend(p.mcp_allowed(known_mcp));
    vec![
        "--tools".into(),
        tools.join(","),
        "--allowedTools".into(),
        allowed.join(" "),
        "--disallowedTools".into(),
        disallowed.join(" "),
    ]
}

/// Argomenti di un turno. `Err` con i problemi (regole non valide, modello non valido).
pub fn arguments(
    prompt: &str,
    session_id: &str,
    resume: bool,
    mode: ChatMode,
    permissions: &ChatPermissions,
    known_mcp: &[String],
    model: Option<&str>,
) -> Result<Vec<String>, Vec<String>> {
    let mut issues = permissions.issues();
    let model = model.map(str::trim).filter(|m| !m.is_empty());
    if let Some(m) = model {
        if m.contains(char::is_whitespace) || m.starts_with('-') {
            issues.push(
                "Il modello deve essere un solo nome, senza spazi (es. sonnet, opus).".into(),
            );
        }
        if !dangerous_arguments(&[m.to_string()]).is_empty() {
            issues.push(format!(
                "Argomenti non ammessi nella chat (saltano i permessi): {m}."
            ));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut args: Vec<String> = vec![
        "-p".into(),
        safe_prompt(prompt),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        if resume { "--resume" } else { "--session-id" }.into(),
        session_id.into(),
        "--permission-mode".into(),
        mode.permission_mode().into(),
        "--setting-sources".into(),
        if permissions.project_servers {
            PROJECT_SETTING_SOURCES
        } else {
            USER_SETTING_SOURCES
        }
        .into(),
    ];
    args.extend(tool_arguments(mode, permissions, known_mcp));
    if let Some(m) = model {
        args.push("--model".into());
        args.push(m.into());
    }
    Ok(args)
}

/* ---------- Eseguibile ---------- */

static LOGIN_SHELL_CLAUDE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `claude` nel PATH della shell di login, una volta sola, con timeout (come `AgentDetector`:
/// si chiede solo `command -v`, nessun ambiente stampato, `claude` non viene eseguito).
fn claude_from_login_shell() -> Option<PathBuf> {
    LOGIN_SHELL_CLAUDE
        .get_or_init(|| {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let child = Command::new(shell)
                .args(["-l", "-c", "command -v claude"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .ok()?;
            let pid = child.id() as i32;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(child.wait_with_output());
            });
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(out)) if out.status.success() => {
                    let line = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .last()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let p = PathBuf::from(line);
                    (p.is_absolute() && p.is_file()).then_some(p)
                }
                Ok(_) => None,
                Err(_) => {
                    // SAFETY: segnale al gruppo della shell che abbiamo lanciato noi.
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                    }
                    None
                }
            }
        })
        .clone()
}

/// L'eseguibile: quello configurato, poi `CORTEX_CLAUDE_BIN`, poi la shell di login.
/// `Err(percorso cercato)` se non c'è.
pub fn resolve_claude(configured: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = configured {
        return Ok(p.to_path_buf());
    }
    if let Some(v) = std::env::var_os(ENV_CLAUDE_BIN).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(v));
    }
    claude_from_login_shell().ok_or_else(|| "claude (PATH della shell di login)".into())
}

/* ---------- Processo ---------- */

/// Messaggi dal processo al ciclo del turno (più `ContinueWaiting` dalla UI).
#[derive(Debug)]
pub enum RunMsg {
    Line(String),
    Eof,
    Exited {
        code: Option<i32>,
        signal: Option<i32>,
    },
    ContinueWaiting,
}

#[derive(Default)]
struct ProcState {
    exited: bool,
    stopped: bool,
    killed: bool,
}

/// Controllo del processo in corso: Stop e stato.
pub struct ProcControl {
    pid: i32,
    state: Mutex<ProcState>,
    kill_timeout: Duration,
}

fn signal_group(pid: i32, sig: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: segnali al gruppo (e al capogruppo) che abbiamo creato noi; il pid non è ancora
    // stato raccolto, quindi non può essere riusato.
    unsafe {
        libc::kill(-pid, sig);
        libc::kill(pid, sig);
    }
}

impl ProcControl {
    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout se non è ancora uscito.
    pub fn stop(self: &Arc<Self>) {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.exited || s.stopped {
                return;
            }
            s.stopped = true;
            signal_group(self.pid, libc::SIGTERM);
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(me.kill_timeout);
            let mut s = me.state.lock().unwrap_or_else(|e| e.into_inner());
            if !s.exited {
                s.killed = true;
                signal_group(me.pid, libc::SIGKILL);
            }
        });
    }

    pub fn stopped_killed(&self) -> (bool, bool) {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (s.stopped, s.killed)
    }

    pub fn has_exited(&self) -> bool {
        self.state.lock().map(|s| s.exited).unwrap_or(true)
    }
}

pub struct Running {
    pub control: Arc<ProcControl>,
    pub rx: Receiver<RunMsg>,
    pub tx: Sender<RunMsg>,
}

/// Lancia il processo. `Err(NotFound)` = eseguibile assente.
pub fn spawn(
    bin: &Path,
    args: &[String],
    cwd: &str,
    env: &[(String, String)],
    kill_timeout: Duration,
) -> std::io::Result<Running> {
    let (mut reader, writer) = std::io::pipe()?;
    let writer2 = writer.try_clone()?;
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(writer2)
        .process_group(0);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn()?;
    // Le estremità di scrittura stanno nel `Command`: vanno chiuse qui, o la lettura non finisce mai.
    drop(cmd);
    let pid = child.id() as i32;
    let control = Arc::new(ProcControl {
        pid,
        state: Mutex::new(ProcState::default()),
        kill_timeout,
    });
    let (tx, rx) = std::sync::mpsc::channel();

    let tx_read = tx.clone();
    std::thread::spawn(move || {
        let mut buf = super::stream::LineBuffer::default();
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    for l in buf.append(&chunk[..n]) {
                        if tx_read.send(RunMsg::Line(l)).is_err() {
                            return;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if let Some(l) = buf.finish() {
            let _ = tx_read.send(RunMsg::Line(l));
        }
        let _ = tx_read.send(RunMsg::Eof);
    });

    let tx_wait = tx.clone();
    let ctl = Arc::clone(&control);
    std::thread::spawn(move || {
        // Aspetta l'uscita SENZA raccogliere (WNOWAIT): finché il pid non è raccolto uno Stop
        // concorrente non può colpire un processo riusato. Poi si segna «uscito» e si raccoglie.
        // SAFETY: siginfo_t azzerato e riempito da waitid; pid è nostro figlio.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            loop {
                let rc = libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT,
                );
                if rc == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                    break;
                }
            }
        }
        if let Ok(mut s) = ctl.state.lock() {
            s.exited = true;
        }
        let (code, signal) = match child.wait() {
            Ok(st) => (st.code(), st.signal()),
            Err(_) => (None, None),
        };
        let _ = tx_wait.send(RunMsg::Exited { code, signal });
    });

    Ok(Running { control, rx, tx })
}
