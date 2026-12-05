//! PTY nostro su `portable-pty`: il figlio è capo sessione e capogruppo (`setsid` nello spawn),
//! dimensioni iniziali impostate **prima** dell'avvio del programma (`openpty` con la griglia vera),
//! resize, byte verso la UI accorpati (~8 ms) e mai tagliati a metà di un carattere UTF-8,
//! campanella e silenzio riconosciuti nel flusso, uscita notificata dopo l'ultimo byte, chiusura
//! gentile a scalare (SIGHUP → SIGTERM → SIGKILL) al gruppo e al job in primo piano.
//!
//! Thread: uno legge il master, uno aspetta l'uscita, uno accorpa e consegna (dorme sul canale:
//! nessun polling), uno scrive (una scrittura bloccata non ferma mai chi chiama).

use crate::process_group;
use crate::terminal::activity::BellScanner;
use crate::terminal::command::TerminalCommand;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Accorpamento dei byte verso la UI.
pub const COALESCE: Duration = Duration::from_millis(8);
/// Dopo l'uscita, quanto si aspetta l'ultimo byte (un nipote può tenere aperto il PTY).
pub const DRAIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtyEvent {
    /// Byte del programma, UTF-8 integri (un carattere non è mai diviso fra due eventi).
    Data(Vec<u8>),
    /// Campanella vera (non quella che chiude un OSC).
    Bell,
    /// Silenzio dopo dell'output (una volta, finché non arriva altro output).
    Silence,
    /// Il processo è uscito; arriva dopo l'ultimo `Data`. `code` `None` = segnale.
    Exited { code: Option<i32>, signal: bool },
}

pub type OnEvent = Arc<dyn Fn(PtyEvent) + Send + Sync>;

#[derive(Debug, Clone, Copy)]
pub struct PtyOptions {
    pub coalesce: Duration,
    /// `None` = nessun evento di silenzio.
    pub silence: Option<Duration>,
    pub drain: Duration,
}

impl Default for PtyOptions {
    fn default() -> Self {
        PtyOptions {
            coalesce: COALESCE,
            silence: Some(crate::terminal::activity::SILENCE),
            drain: DRAIN,
        }
    }
}

/// Tiene da parte la coda incompleta di un carattere UTF-8 fino al blocco successivo.
#[derive(Debug, Default, Clone)]
pub struct Utf8Chunker {
    tail: Vec<u8>,
}

/// Lunghezza attesa di una sequenza dal suo primo byte (0 = non è un inizio valido).
fn seq_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 0,
    }
}

impl Utf8Chunker {
    /// I byte pronti da consegnare: tutto tranne un'eventuale sequenza iniziata e non finita in
    /// coda. Byte non validi passano così come sono (non si trattengono per sempre).
    pub fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut buf = std::mem::take(&mut self.tail);
        buf.extend_from_slice(bytes);
        // Cerca l'ultimo inizio di sequenza negli ultimi 3 byte.
        let n = buf.len();
        let from = n.saturating_sub(3);
        for i in (from..n).rev() {
            let b = buf[i];
            if b & 0xC0 == 0x80 {
                continue; // byte di continuazione
            }
            let need = seq_len(b);
            if need > 1 && n - i < need {
                self.tail = buf.split_off(i);
            }
            break;
        }
        buf
    }

    /// Alla fine del flusso: quello che resta, anche incompleto.
    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.tail)
    }
}

enum Msg {
    Data(Vec<u8>),
    Eof,
    Exited { code: Option<i32>, signal: bool },
}

#[derive(Default)]
struct ExitState {
    exited: bool,
    /// Uscita consegnata (dopo l'ultimo byte).
    delivered: bool,
}

pub struct PtyProcess {
    pid: i32,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Sender<Vec<u8>>,
    exit: Arc<(Mutex<ExitState>, Condvar)>,
}

impl PtyProcess {
    /// Avvia `cmd` in un PTY di `cols`×`rows`. Errore leggibile se il PTY non parte.
    pub fn spawn(
        cmd: &TerminalCommand,
        cols: u16,
        rows: u16,
        opts: PtyOptions,
        on_event: OnEvent,
    ) -> Result<PtyProcess, String> {
        let system = native_pty_system();
        let pair = system
            .openpty(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("PTY non disponibile: {e}"))?;
        let mut builder = CommandBuilder::new(&cmd.executable);
        builder.args(&cmd.arguments);
        builder.env_clear();
        for (k, v) in &cmd.environment {
            builder.env(k, v);
        }
        builder.cwd(&cmd.working_directory);
        let mut child = pair
            .slave
            .spawn_command(builder)
            .map_err(|e| format!("Il terminale non è partito: {e}"))?;
        // Lo slave resta solo al figlio: così la lettura finisce quando il programma chiude.
        drop(pair.slave);
        let pid = child.process_id().map(|p| p as i32).unwrap_or(0);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("PTY non leggibile: {e}"))?;
        let mut pty_writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("PTY non scrivibile: {e}"))?;

        let (tx, rx) = std::sync::mpsc::channel::<Msg>();
        let exit: Arc<(Mutex<ExitState>, Condvar)> = Arc::default();

        // Lettura.
        let tx_read = tx.clone();
        std::thread::Builder::new()
            .name("pty-lettura".into())
            .spawn(move || {
                let mut chunk = vec![0u8; 64 * 1024];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx_read.send(Msg::Data(chunk[..n].to_vec())).is_err() {
                                return;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break, // EIO: nessuno tiene più aperto lo slave
                    }
                }
                let _ = tx_read.send(Msg::Eof);
            })
            .map_err(|e| e.to_string())?;

        // Attesa dell'uscita senza raccogliere (WNOWAIT): finché il pid non è raccolto, un segnale
        // concorrente non può colpire un processo riusato.
        let tx_wait = tx;
        let exit_w = Arc::clone(&exit);
        std::thread::Builder::new()
            .name("pty-attesa".into())
            .spawn(move || {
                if pid > 0 {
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
                            if rc == 0
                                || std::io::Error::last_os_error().raw_os_error()
                                    != Some(libc::EINTR)
                            {
                                break;
                            }
                        }
                    }
                }
                if let Ok(mut s) = exit_w.0.lock() {
                    s.exited = true;
                }
                let (code, signal) = match child.wait() {
                    Ok(st) if st.signal().is_some() => (None, true),
                    Ok(st) => (Some(st.exit_code() as i32), false),
                    Err(_) => (None, true),
                };
                let _ = tx_wait.send(Msg::Exited { code, signal });
            })
            .map_err(|e| e.to_string())?;

        // Accorpamento e consegna.
        let exit_p = Arc::clone(&exit);
        std::thread::Builder::new()
            .name("pty-consegna".into())
            .spawn(move || pump(rx, opts, on_event, exit_p))
            .map_err(|e| e.to_string())?;

        // Scrittura.
        let (wtx, wrx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("pty-scrittura".into())
            .spawn(move || {
                for bytes in wrx {
                    if pty_writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = pty_writer.flush();
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(PtyProcess {
            pid,
            master: Mutex::new(pair.master),
            writer: wtx,
            exit,
        })
    }

    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// Byte al programma, come se li avesse digitati l'utente.
    pub fn write(&self, bytes: &[u8]) {
        let _ = self.writer.send(bytes.to_vec());
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let m = self.master.lock().map_err(|_| "PTY non disponibile")?;
        m.resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())
    }

    pub fn size(&self) -> Option<(u16, u16)> {
        let m = self.master.lock().ok()?;
        m.get_size().ok().map(|s| (s.cols, s.rows))
    }

    /// Gruppo del job in primo piano nel PTY (con una shell interattiva può differire dal figlio).
    pub fn foreground_group(&self) -> Option<i32> {
        let m = self.master.lock().ok()?;
        m.process_group_leader().filter(|p| *p > 0)
    }

    pub fn has_exited(&self) -> bool {
        self.exit.0.lock().map(|s| s.exited).unwrap_or(true)
    }

    /// Segnali a scalare al gruppo del figlio e a quello del job in primo piano.
    pub fn terminate(&self, signals: &[i32], interval: Duration) {
        if self.has_exited() && !process_group::group_alive(self.pid) {
            return;
        }
        let mut groups = vec![self.pid];
        if let Some(fg) = self.foreground_group() {
            if !groups.contains(&fg) {
                groups.push(fg);
            }
        }
        for g in groups {
            let (is_done, reaped): (process_group::IsDone, process_group::IsDone) = if g == self.pid
            {
                let exit = Arc::clone(&self.exit);
                let exit2 = Arc::clone(&self.exit);
                (
                    Arc::new(move || {
                        exit.0.lock().map(|s| s.exited).unwrap_or(true)
                            && !process_group::group_alive(g)
                    }),
                    Arc::new(move || exit2.0.lock().map(|s| s.exited).unwrap_or(true)),
                )
            } else {
                // Il job in primo piano: conta solo il suo gruppo, e solo il gruppo si segnala.
                (
                    Arc::new(move || !process_group::group_alive(g)),
                    Arc::new(|| true),
                )
            };
            process_group::escalate(g, signals, interval, is_done, None, Some(reaped));
        }
    }

    /// SIGKILL subito (all'uscita dall'app, scaduta l'attesa): ai gruppi, al figlio se non raccolto.
    pub fn kill_now(&self) {
        let mut groups = vec![self.pid];
        if let Some(fg) = self.foreground_group() {
            if !groups.contains(&fg) {
                groups.push(fg);
            }
        }
        for g in groups {
            // SAFETY: gruppi del nostro PTY; se non ci sono più, ESRCH.
            unsafe {
                libc::kill(-g, libc::SIGKILL);
            }
        }
        if !self.has_exited() {
            process_group::signal(self.pid, libc::SIGKILL);
        }
    }

    /// Aspetta che l'uscita sia stata consegnata (dopo l'ultimo byte). `false` allo scadere.
    pub fn wait_exit(&self, timeout: Duration) -> bool {
        let (m, cv) = &*self.exit;
        let guard = m.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = cv
            .wait_timeout_while(guard, timeout, |s| !s.delivered)
            .unwrap_or_else(|e| e.into_inner());
        g.delivered
    }
}

fn pump(
    rx: Receiver<Msg>,
    opts: PtyOptions,
    on_event: OnEvent,
    exit: Arc<(Mutex<ExitState>, Condvar)>,
) {
    let mut utf8 = Utf8Chunker::default();
    let mut bells = BellScanner::default();
    let mut pending: Vec<u8> = Vec::new();
    let mut flush_at: Option<Instant> = None;
    let mut last_output: Option<Instant> = None;
    let mut eof = false;
    let mut exited: Option<(Option<i32>, bool, Instant)> = None;

    let flush = |pending: &mut Vec<u8>, on_event: &OnEvent| {
        if !pending.is_empty() {
            on_event(PtyEvent::Data(std::mem::take(pending)));
        }
    };

    loop {
        if let Some((code, signal, at)) = exited {
            if eof || at.elapsed() >= opts.drain {
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                on_event(PtyEvent::Exited { code, signal });
                let (m, cv) = &*exit;
                if let Ok(mut s) = m.lock() {
                    s.delivered = true;
                }
                cv.notify_all();
                return;
            }
        }
        // La prossima scadenza: accorpamento, poi fine dell'attesa dopo l'uscita, poi silenzio.
        let now = Instant::now();
        let deadline = [
            flush_at,
            exited.map(|(_, _, at)| at + opts.drain),
            match (opts.silence, last_output) {
                (Some(s), Some(t)) => Some(t + s),
                _ => None,
            },
        ]
        .into_iter()
        .flatten()
        .min();
        let msg = match deadline {
            Some(d) => rx.recv_timeout(d.saturating_duration_since(now)),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Msg::Data(bytes)) => {
                if bells.scan(&bytes) {
                    flush(&mut pending, &on_event);
                    on_event(PtyEvent::Bell);
                }
                pending.extend(utf8.push(&bytes));
                last_output = Some(Instant::now());
                if flush_at.is_none() {
                    flush_at = Some(Instant::now() + opts.coalesce);
                }
            }
            Ok(Msg::Eof) => {
                eof = true;
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                flush_at = None;
            }
            Ok(Msg::Exited { code, signal }) => {
                exited = Some((code, signal, Instant::now()));
                last_output = None;
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if flush_at.is_some_and(|f| f <= now) {
                    flush(&mut pending, &on_event);
                    flush_at = None;
                }
                if let (Some(s), Some(t)) = (opts.silence, last_output) {
                    if t + s <= now {
                        last_output = None;
                        if exited.is_none() {
                            on_event(PtyEvent::Silence);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // Tutti i mittenti chiusi senza uscita (non dovrebbe accadere): si chiude.
                pending.extend(utf8.finish());
                flush(&mut pending, &on_event);
                if exited.is_none() {
                    on_event(PtyEvent::Exited {
                        code: None,
                        signal: true,
                    });
                }
                let (m, cv) = &*exit;
                if let Ok(mut s) = m.lock() {
                    s.delivered = true;
                }
                cv.notify_all();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_a_quattro_byte_spezzato_fra_due_letture() {
        let s = "a😀b".as_bytes(); // 😀 = F0 9F 98 80
        let mut c = Utf8Chunker::default();
        let first = c.push(&s[..3]); // «a», F0, 9F
        assert_eq!(first, b"a");
        let second = c.push(&s[3..]);
        assert_eq!(second, "😀b".as_bytes());
        assert!(std::str::from_utf8(&first).is_ok() && std::str::from_utf8(&second).is_ok());
        assert!(c.finish().is_empty());
    }

    #[test]
    fn utf8_ogni_taglio_possibile() {
        let s = "è→😀ok".as_bytes();
        for cut in 0..=s.len() {
            let mut c = Utf8Chunker::default();
            let a = c.push(&s[..cut]);
            let b = c.push(&s[cut..]);
            assert!(std::str::from_utf8(&a).is_ok(), "taglio {cut}");
            assert!(std::str::from_utf8(&b).is_ok(), "taglio {cut}");
            assert_eq!([a, b].concat(), s);
        }
    }

    #[test]
    fn byte_non_validi_passano() {
        let mut c = Utf8Chunker::default();
        assert_eq!(c.push(&[0xFF, b'a']), vec![0xFF, b'a']);
        assert_eq!(c.push(&[0xE2]), Vec::<u8>::new());
        assert_eq!(c.finish(), vec![0xE2]);
    }
}
