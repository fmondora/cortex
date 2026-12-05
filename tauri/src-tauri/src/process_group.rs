//! Segnali a un gruppo di processi (porta di `ProcessGroup.swift`): lo usano i terminali e gli
//! agenti delle Sessioni. Il figlio è capogruppo (`setsid` nel PTY, `process_group(0)` per gli
//! agenti), quindi `kill(-pid, …)` raggiunge anche i nipoti. Nessun timer ricorrente: ogni passo
//! dell'escalation è un'attesa una tantum su un thread.

use std::sync::Arc;
use std::time::Duration;

/// Al gruppo e al capogruppo (se il gruppo non c'è più, almeno al processo).
pub fn signal(pid: i32, sig: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: segnali a un gruppo che abbiamo creato noi; chi chiama garantisce che il pid non sia
    // ancora stato raccolto (quindi non riusato).
    unsafe {
        libc::kill(-pid, sig);
        libc::kill(pid, sig);
    }
}

/// Qualche membro del gruppo è ancora vivo (anche zombie non ancora raccolti).
pub fn is_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    // SAFETY: segnale 0 = solo controllo d'esistenza.
    unsafe { libc::kill(-pid, 0) == 0 || libc::kill(pid, 0) == 0 }
}

/// Il gruppo intero (non il capogruppo) ha ancora membri.
pub fn group_alive(pid: i32) -> bool {
    // SAFETY: come sopra.
    pid > 0 && unsafe { libc::kill(-pid, 0) == 0 }
}

pub type IsDone = Arc<dyn Fn() -> bool + Send + Sync>;
pub type WillSend = Arc<dyn Fn(i32) + Send + Sync>;

/// Al gruppo; al capogruppo solo finché non è stato raccolto (`reaped()` falso): dopo la raccolta
/// il suo pid può essere di un altro processo.
fn send(pid: i32, sig: i32, reaped: &Option<IsDone>) {
    if reaped.as_ref().is_some_and(|r| r()) {
        // SAFETY: solo il gruppo che abbiamo creato noi; se non c'è più, ESRCH.
        unsafe {
            libc::kill(-pid, sig);
        }
    } else {
        signal(pid, sig);
    }
}

/// Manda i segnali in sequenza: il primo subito, ciascuno dei successivi dopo `interval` e solo se
/// `is_done()` è ancora falso. `will_send` è chiamato prima di ogni segnale dopo il primo.
/// `reaped`: vero quando il capogruppo può essere già stato raccolto (da lì solo il gruppo).
/// Terminali: `[SIGHUP, SIGTERM, SIGKILL]`; agenti: `[SIGTERM, SIGKILL]`.
pub fn escalate(
    pid: i32,
    signals: &[i32],
    interval: Duration,
    is_done: IsDone,
    will_send: Option<WillSend>,
    reaped: Option<IsDone>,
) {
    let Some((&first, rest)) = signals.split_first() else {
        return;
    };
    if pid <= 0 {
        return;
    }
    send(pid, first, &reaped);
    if rest.is_empty() {
        return;
    }
    let rest = rest.to_vec();
    std::thread::spawn(move || {
        for sig in rest {
            std::thread::sleep(interval);
            if is_done() {
                return;
            }
            if let Some(w) = &will_send {
                w(sig);
            }
            send(pid, sig, &reaped);
        }
    });
}
