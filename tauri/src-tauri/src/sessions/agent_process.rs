//! L'agente di una Sessione (porta di `AgentProcess.swift` e `AgentLog`): percorso assoluto e
//! argomenti in array (nessuna shell), stdin chiuso, stdout e stderr sulla **stessa** pipe (l'ordine
//! lo decide il kernel), log in coda con intestazione e piè, gruppo di processi proprio: «Ferma» =
//! SIGTERM al gruppo e SIGKILL dopo il timeout. Il piè e l'uscita arrivano dopo l'ultimo byte (o
//! dopo `drain` se un nipote tiene aperta la pipe).

use crate::agents::provider::environment::display_lines;
use crate::agents::AgentCommand;
use crate::process_group;
use crate::pty::Utf8Chunker;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MARKER: &str = "── Cortex · ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    /// `None` se terminato da un segnale.
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub stopped: bool,
    pub killed: bool,
    pub duration: Duration,
}

pub type OnOutput = Arc<dyn Fn(&str) + Send + Sync>;
pub type OnExit = Box<dyn FnOnce(Outcome) + Send>;

#[derive(Default)]
struct State {
    exited: bool,
    stopped: bool,
    killed: bool,
    finished: bool,
}

pub struct AgentProcess {
    pid: i32,
    state: Arc<Mutex<State>>,
    kill_timeout: Duration,
    /// Il «via» alla consegna: l'uscita non arriva prima che chi ha avviato l'abbia registrato.
    ready: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

/// Ogni a capo resta dentro le righe di Cortex.
fn one_line(text: &str) -> String {
    text.replace('\n', &format!("\n{MARKER}  "))
}

/// «2026-11-28 18:20:01», ora locale.
pub fn timestamp(d: chrono::DateTime<chrono::Local>) -> String {
    d.format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn header(cmd: &AgentCommand, started: chrono::DateTime<chrono::Local>) -> String {
    let env: String = display_lines(&cmd.provider_environment)
        .into_iter()
        .map(|l| format!("{MARKER}env {}\n", one_line(&l)))
        .collect();
    format!(
        // The markers («avvio», «cartella», «fine», «durata») are a log format the Swift app reads.
        "{MARKER}avvio {}\n{MARKER}$ {}\n{env}{MARKER}cartella {}\n",
        timestamp(started),
        one_line(&cmd.display_string()),
        cmd.working_directory
    )
}

/// «0,4 s», «2 min 5 s».
pub fn duration_text(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s < 60.0 {
        return format!("{:.1} s", s).replace('.', ",");
    }
    let total = s.round() as u64;
    format!("{} min {} s", total / 60, total % 60)
}

pub fn footer(text: &str, d: Duration) -> String {
    format!("\n{MARKER}fine: {text} · durata {}\n", duration_text(d))
}

pub fn outcome_text(o: &Outcome) -> String {
    if o.stopped {
        return if o.killed {
            "interrupted by the user (SIGKILL after the timeout)".into()
        } else {
            "interrupted by the user (SIGTERM)".into()
        };
    }
    match o.exit_code {
        Some(c) => format!("exit code {c}"),
        None => format!("terminated by signal {}", o.signal.unwrap_or(0)),
    }
}

/// Ultime righe d'uscita dell'ultima esecuzione (senza le righe di Cortex).
pub fn last_output_lines(text: &str, count: usize) -> Vec<String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if let Some(h) = lines
        .iter()
        .rposition(|l| l.starts_with(&format!("{MARKER}avvio ")))
    {
        lines.drain(..h);
    }
    let out: Vec<&str> = lines
        .into_iter()
        .filter(|l| !l.starts_with(MARKER))
        .collect();
    let start = out
        .iter()
        .position(|l| !l.trim().is_empty())
        .unwrap_or(out.len());
    let end = out
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map(|i| i + 1)
        .unwrap_or(start);
    let trimmed = &out[start..end.max(start)];
    trimmed[trimmed.len().saturating_sub(count)..]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// La coda del file (ultimi `max` byte).
pub fn tail(path: &str, max: u64) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let size = f.seek(SeekFrom::End(0)).ok()?;
    let start = size.saturating_sub(max);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

enum Msg {
    Data(Vec<u8>),
    Eof,
    /// `None`: l'esito non si è potuto leggere (es. figlio raccolto altrove).
    Exited(Option<std::process::ExitStatus>),
}

impl AgentProcess {
    /// Apre il log (in coda), scrive l'intestazione e avvia. `on_output` riceve i blocchi (testo
    /// UTF-8 integro, anche le righe di Cortex) in ordine; `on_exit` arriva per ultimo. Uscita e
    /// blocchi successivi all'intestazione partono solo dopo `release()` (o se il processo cade).
    pub fn start(
        cmd: &AgentCommand,
        log_path: &str,
        kill_timeout: Duration,
        drain: Duration,
        on_output: OnOutput,
        on_exit: OnExit,
    ) -> Result<AgentProcess, String> {
        if let Some(dir) = std::path::Path::new(log_path).parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Cannot write the agent log: {e}"))?;
        }
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .map_err(|e| format!("Cannot write the agent log: {e}"))?;
        let started = Instant::now();
        let head = header(cmd, chrono::Local::now());
        let _ = log.write_all(head.as_bytes());
        on_output(&head);

        let (mut reader, writer) =
            std::io::pipe().map_err(|e| format!("Cannot start the agent: {e}"))?;
        let writer2 = writer
            .try_clone()
            .map_err(|e| format!("Cannot start the agent: {e}"))?;
        let mut c = Command::new(&cmd.executable);
        c.args(&cmd.arguments)
            .current_dir(&cmd.working_directory)
            .env_clear()
            .envs(&cmd.environment)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(writer2)
            .process_group(0);
        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(e) => {
                let msg = format!("Cannot start: {e}\n");
                let foot = footer("not started", Duration::ZERO);
                let _ = log.write_all(msg.as_bytes());
                let _ = log.write_all(foot.as_bytes());
                return Err(format!("Cannot start the agent: {e}"));
            }
        };
        drop(c);
        let pid = child.id() as i32;
        let state: Arc<Mutex<State>> = Arc::default();
        let (tx, rx) = std::sync::mpsc::channel::<Msg>();

        let tx_r = tx.clone();
        std::thread::spawn(move || {
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx_r.send(Msg::Data(chunk[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            let _ = tx_r.send(Msg::Eof);
        });

        let st_w = Arc::clone(&state);
        std::thread::spawn(move || {
            // SAFETY: attesa senza raccogliere (WNOWAIT) del nostro figlio, poi «uscito», poi wait.
            unsafe {
                let mut info: libc::siginfo_t = std::mem::zeroed();
                loop {
                    let rc = libc::waitid(
                        libc::P_PID,
                        pid as libc::id_t,
                        &mut info,
                        libc::WEXITED | libc::WNOWAIT,
                    );
                    if rc == 0
                        || std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR)
                    {
                        break;
                    }
                }
            }
            if let Ok(mut s) = st_w.lock() {
                s.exited = true;
            }
            // Sempre un'uscita, anche senza esito: la Sessione non deve restare «in corso».
            let _ = tx.send(Msg::Exited(child.wait().ok()));
        });

        let st_p = Arc::clone(&state);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            // Finché chi ha avviato non ha registrato il processo (`release`), si accumula.
            let _ = ready_rx.recv();
            let mut utf8 = Utf8Chunker::default();
            let mut eof = false;
            let mut status: Option<(Option<std::process::ExitStatus>, Instant)> = None;
            loop {
                if let Some((st, at)) = status {
                    if eof || at.elapsed() >= drain {
                        let rest = utf8.finish();
                        if !rest.is_empty() {
                            on_output(&String::from_utf8_lossy(&rest));
                        }
                        let (stopped, killed) = {
                            let mut s = st_p.lock().unwrap_or_else(|e| e.into_inner());
                            s.finished = true;
                            (s.stopped, s.killed)
                        };
                        let outcome = Outcome {
                            exit_code: st.and_then(|s| s.code()),
                            signal: st.and_then(|s| s.signal()),
                            stopped,
                            killed,
                            duration: started.elapsed(),
                        };
                        let foot = footer(&outcome_text(&outcome), outcome.duration);
                        let _ = log.write_all(foot.as_bytes());
                        let _ = log.sync_all();
                        drop(log);
                        on_output(&foot);
                        on_exit(outcome);
                        return;
                    }
                }
                let msg = match status {
                    Some((_, at)) => rx.recv_timeout(drain.saturating_sub(at.elapsed())),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match msg {
                    Ok(Msg::Data(d)) => {
                        let _ = log.write_all(&d);
                        let ready = utf8.push(&d);
                        if !ready.is_empty() {
                            on_output(&String::from_utf8_lossy(&ready));
                        }
                    }
                    Ok(Msg::Eof) => eof = true,
                    Ok(Msg::Exited(st)) => status = Some((st, Instant::now())),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        // Lettore e attesa finiti senza un'uscita: si chiude comunque, esito ignoto.
                        if status.is_none() {
                            status = Some((None, Instant::now()));
                        }
                        eof = true;
                    }
                }
            }
        });

        Ok(AgentProcess {
            pid,
            state,
            kill_timeout,
            ready: Mutex::new(Some(ready_tx)),
        })
    }

    /// Dà il via alla consegna di uscita e fine (dopo aver registrato il processo).
    pub fn release(&self) {
        if let Ok(mut r) = self.ready.lock() {
            if let Some(tx) = r.take() {
                let _ = tx.send(());
            }
        }
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// «Ferma»: SIGTERM al gruppo; SIGKILL dopo `kill_timeout` se qualcuno è ancora vivo.
    pub fn stop(&self) {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            // Già uscito (anche se non ancora consegnato): nessun segnale, esito vero.
            if s.finished || s.stopped || s.exited {
                return;
            }
            s.stopped = true;
        }
        let pid = self.pid;
        let st = Arc::clone(&self.state);
        let st2 = Arc::clone(&self.state);
        let st3 = Arc::clone(&self.state);
        process_group::escalate(
            pid,
            &[libc::SIGTERM, libc::SIGKILL],
            self.kill_timeout,
            Arc::new(move || {
                st.lock().map(|s| s.exited).unwrap_or(true) && !process_group::group_alive(pid)
            }),
            Some(Arc::new(move |_| {
                if let Ok(mut s) = st2.lock() {
                    s.killed = true;
                }
            })),
            Some(Arc::new(move || {
                st3.lock().map(|s| s.exited).unwrap_or(true)
            })),
        );
    }

    /// All'uscita dall'app, scaduta l'attesa: SIGKILL al gruppo se il figlio non è ancora uscito.
    pub fn kill_now(&self) {
        let exited = self.state.lock().map(|s| s.exited).unwrap_or(true);
        if !exited {
            process_group::signal(self.pid, libc::SIGKILL);
        } else if process_group::group_alive(self.pid) {
            // SAFETY: solo il gruppo (i nipoti rimasti), non il pid del figlio già uscito.
            unsafe {
                libc::kill(-self.pid, libc::SIGKILL);
            }
        }
    }

    pub fn is_finished(&self) -> bool {
        self.state.lock().map(|s| s.finished).unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultime_righe_senza_cortex_e_senza_esecuzioni_vecchie() {
        let log = format!("{MARKER}avvio 1\nvecchia\n{MARKER}fine\n{MARKER}avvio 2\n{MARKER}$ x\n\nriga 1\nriga 2\n\n{MARKER}fine: exit code 1\n");
        assert_eq!(last_output_lines(&log, 12), vec!["riga 1", "riga 2"]);
        assert_eq!(last_output_lines(&log, 1), vec!["riga 2"]);
    }

    #[test]
    fn durata_in_italiano() {
        assert_eq!(duration_text(Duration::from_millis(400)), "0,4 s");
        assert_eq!(duration_text(Duration::from_secs(125)), "2 min 5 s");
    }
}
