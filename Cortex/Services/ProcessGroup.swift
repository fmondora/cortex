import Foundation

/// Segnali a un gruppo di processi: lo usano gli agenti delle Sessioni (`AgentProcess`) e i
/// terminali delle Conversazioni. Il figlio è capogruppo (Process e forkpty lo creano così),
/// quindi `kill(-pid, …)` raggiunge anche i nipoti. Nessun timer ricorrente: ogni passo è
/// un'attesa una tantum sulla coda data.
enum ProcessGroup {
    /// Al gruppo e al capogruppo (se il gruppo non c'è più, almeno al processo).
    static func signal(_ pid: pid_t, _ signal: Int32) {
        guard pid > 0 else { return }
        kill(-pid, signal)
        kill(pid, signal)
    }

    /// Qualche membro del gruppo è ancora vivo (anche zombie non ancora raccolti).
    static func isAlive(_ pid: pid_t) -> Bool {
        guard pid > 0 else { return false }
        return kill(-pid, 0) == 0 || kill(pid, 0) == 0
    }

    /// Manda i segnali in sequenza: il primo subito, ciascuno dei successivi dopo `interval`
    /// e solo se `isDone()` è ancora falso. `willSend` è chiamato sulla `queue` prima di ogni
    /// segnale dopo il primo (es. per segnare «ci è voluto SIGKILL»).
    /// - Agenti: `[SIGTERM, SIGKILL]`. Terminali: `[SIGHUP, SIGTERM, SIGKILL]` (come la chiusura
    ///   di una finestra di Terminal.app: prima l'«hang up», che le shell inoltrano ai job).
    static func escalate(
        _ pid: pid_t,
        signals: [Int32],
        interval: Duration,
        queue: DispatchQueue,
        isDone: @escaping @Sendable () -> Bool,
        willSend: (@Sendable (Int32) -> Void)? = nil
    ) {
        guard pid > 0, let first = signals.first else { return }
        signal(pid, first)
        let rest = Array(signals.dropFirst())
        guard !rest.isEmpty else { return }
        queue.asyncAfter(deadline: .now() + interval.timeInterval) {
            guard !isDone() else { return }
            willSend?(rest[0])
            escalate(pid, signals: rest, interval: interval, queue: queue, isDone: isDone, willSend: willSend)
        }
    }
}
