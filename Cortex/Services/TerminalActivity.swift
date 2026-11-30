import Foundation

/// Attività di un terminale e decisione «ti aspetta»: funzione pura, testata.
///
/// Euristica (volutamente semplice): un agente che suona il campanello (BEL) o che resta in
/// silenzio per `silence` dopo aver prodotto output è «in attesa di te». Genera un'Attenzione
/// solo se il terminale non è quello visibile e focalizzato. L'Attenzione si risolve quando
/// l'utente digita nel terminale o torna sulla sua conversazione. La Shell non genera mai
/// Attenzioni (un prompt fermo è la normalità).
struct TerminalActivity: Equatable, Sendable {
    enum Phase: Equatable, Sendable {
        /// Nessun output dall'ultimo input dell'utente (o dall'avvio).
        case idle
        /// Sta producendo output.
        case active
        /// In attesa di te (campanello o silenzio dopo l'output).
        case waiting
    }

    enum Event: Equatable, Sendable {
        case output
        case bell
        /// Il timer one-shot del silenzio è scaduto senza nuovo output.
        case silenceElapsed
        case userInput
        /// L'utente è tornato sulla conversazione del terminale.
        case shown
        case exited
    }

    /// Cosa deve fare lo store dopo l'evento.
    struct Effects: Equatable, Sendable {
        /// (Ri)arma il timer one-shot del silenzio.
        var armSilenceTimer = false
        var cancelSilenceTimer = false
        var raiseAttention = false
        var resolveAttention = false

        static let none = Effects()
    }

    static let defaultSilence: Duration = .seconds(8)

    private(set) var phase: Phase = .idle

    /// - Parameters:
    ///   - isAgent: il programma è un agente (la Shell non genera Attenzioni).
    ///   - isFocusedAndVisible: è il terminale a schermo, con il focus, app attiva.
    mutating func handle(_ event: Event, isAgent: Bool, isFocusedAndVisible: Bool) -> Effects {
        var effects = Effects()
        switch event {
        case .output:
            phase = .active
            effects.armSilenceTimer = true
        case .silenceElapsed:
            // Solo dopo dell'output: un terminale mai parlato non «aspetta».
            guard phase == .active else { return .none }
            phase = .waiting
            effects.raiseAttention = isAgent && !isFocusedAndVisible
        case .bell:
            phase = .waiting
            effects.raiseAttention = isAgent && !isFocusedAndVisible
        case .userInput:
            phase = .idle
            effects.resolveAttention = true
        case .shown:
            effects.resolveAttention = true
        case .exited:
            phase = .idle
            effects.cancelSilenceTimer = true
            effects.resolveAttention = true
        }
        return effects
    }
}

/// Contatore dell'output, toccato dal thread di parsing del pty: dice quando serve un salto
/// sul main thread (uno solo in volo alla volta, così un flusso continuo non intasa la coda).
final class TerminalOutputMeter: @unchecked Sendable {
    private let lock = NSLock()
    private var hopPending = false

    /// `true` se il chiamante deve notificare il main thread.
    func noteOutput() -> Bool {
        lock.withLock {
            guard !hopPending else { return false }
            hopPending = true
            return true
        }
    }

    /// Chiamato sul main thread all'arrivo del salto: l'output successivo ne chiederà un altro.
    func hopDelivered() {
        lock.withLock { hopPending = false }
    }
}
