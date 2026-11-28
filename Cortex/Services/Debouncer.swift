import Foundation

/// Esegue un'azione dopo `delay` dall'ultima chiamata a `schedule` (debounce).
/// Una sola attesa alla volta, nessun timer ricorrente. Il clock è iniettabile per i test.
@MainActor
final class Debouncer {
    let delay: Duration
    /// Crea l'attesa fino alla scadenza calcolata *adesso* (al momento di `schedule`).
    private let makeSleep: () -> @Sendable () async throws -> Void
    private var task: Task<Void, Never>?
    private var pendingAction: (@MainActor () -> Void)?

    convenience init(delay: Duration) {
        self.init(delay: delay, clock: ContinuousClock())
    }

    init<C: Clock<Duration>>(delay: Duration, clock: C) {
        self.delay = delay
        makeSleep = {
            let deadline = clock.now.advanced(by: delay)
            return { try await clock.sleep(until: deadline, tolerance: nil) }
        }
    }

    var isPending: Bool { pendingAction != nil }

    /// (Ri)programma l'azione: la scadenza riparte da adesso.
    func schedule(_ action: @escaping @MainActor () -> Void) {
        task?.cancel()
        pendingAction = action
        let sleep = makeSleep()
        task = Task { [weak self] in
            do { try await sleep() } catch { return }
            guard !Task.isCancelled else { return }
            self?.fire()
        }
    }

    /// Esegue subito l'azione in attesa, se c'è.
    func flush() {
        task?.cancel()
        task = nil
        fire()
    }

    func cancel() {
        task?.cancel()
        task = nil
        pendingAction = nil
    }

    /// Per i test: aspetta che l'attesa corrente finisca (o venga annullata).
    func waitUntilIdle() async {
        await task?.value
    }

    private func fire() {
        guard let action = pendingAction else { return }
        pendingAction = nil
        action()
    }
}
