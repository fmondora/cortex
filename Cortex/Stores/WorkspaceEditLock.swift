import Foundation
import Observation

/// Permesso di scrittura per spazio di lavoro (cartella del progetto o worktree): più chat
/// possono puntare alla stessa cartella, una sola alla volta ci scrive. La chiave è il percorso
/// canonico (`realpath`: symlink risolti, `/tmp` = `/private/tmp`).
///
/// Il blocco si tiene solo durante un turno con la scrittura attiva e si rilascia alla fine del
/// processo (riuscito, fermato, in errore, ucciso): `ConversationStore` lo rilascia in un solo
/// punto, all'uscita del processo. Una chat che lo trova occupato non aspetta: il turno parte in
/// sola lettura e lo dice (scelta più semplice di una coda: nessuno stato in sospeso che possa
/// restare appeso). Una Sessione agente con l'agente in corso nello stesso worktree conta come
/// detentore; le chat in sola lettura non lo prendono mai.
@Observable
@MainActor
final class WorkspaceEditLock {
    enum Holder: Hashable, Sendable {
        case chat(id: UUID, title: String)
        case agentSession(id: UUID, title: String)

        /// «la chat «Titolo»», «la sessione «Titolo»».
        var description: String {
            switch self {
            case .chat(_, let title): "la chat «\(title)»"
            case .agentSession(_, let title): "la sessione «\(title)»"
            }
        }

        /// «dalla chat «Titolo»», «dalla sessione «Titolo»».
        var byDescription: String {
            switch self {
            case .chat(_, let title): "dalla chat «\(title)»"
            case .agentSession(_, let title): "dalla sessione «\(title)»"
            }
        }

        var title: String {
            switch self {
            case .chat(_, let title), .agentSession(_, let title): title
            }
        }
    }

    /// Chat che scrivono, per chiave.
    private(set) var chatHolders: [String: Holder] = [:]

    /// Per le sessioni agente in corso (detentori esterni).
    @ObservationIgnored weak var sessions: SessionStore?

    init(sessions: SessionStore? = nil) {
        self.sessions = sessions
    }

    /// Percorso canonico: symlink risolti e `/private` esplicito (come lo vede il kernel).
    nonisolated static func key(for path: String) -> String {
        let standardized = URL(fileURLWithPath: path).standardizedFileURL.path
        guard let resolved = realpath(standardized, nil) else { return standardized }
        defer { free(resolved) }
        return String(cString: resolved)
    }

    /// Chi scrive in quella cartella (una Sessione agente in corso ha la precedenza).
    func holder(for path: String) -> Holder? {
        let key = Self.key(for: path)
        return agentHolder(for: key) ?? chatHolders[key]
    }

    /// Solo le chat (per le Sessioni: un seguito non parte mentre una chat scrive lì).
    func chatHolder(for path: String) -> Holder? {
        chatHolders[Self.key(for: path)]
    }

    private func agentHolder(for key: String) -> Holder? {
        guard let sessions else { return nil }
        for session in sessions.sessions where sessions.isAgentRunning(session.id) {
            if Self.key(for: session.worktreePath) == key { return .agentSession(id: session.id, title: session.title) }
        }
        return nil
    }

    /// Prende il blocco per la chat. Idempotente per lo stesso detentore.
    /// - Returns: `nil` se ora è suo, altrimenti chi lo tiene.
    func acquire(path: String, chatID: UUID, title: String) -> Holder? {
        let key = Self.key(for: path)
        if let agent = agentHolder(for: key) { return agent }
        if let current = chatHolders[key] {
            if case .chat(let id, _) = current, id == chatID { return nil }
            return current
        }
        // Una chat scrive in un solo spazio alla volta.
        release(chatID: chatID)
        chatHolders[key] = .chat(id: chatID, title: title)
        return nil
    }

    /// Rilascia tutto ciò che la chat tiene (nessun effetto se non tiene nulla).
    func release(chatID: UUID) {
        for (key, holder) in chatHolders {
            if case .chat(let id, _) = holder, id == chatID { chatHolders[key] = nil }
        }
    }

    func isHeld(by chatID: UUID) -> Bool {
        chatHolders.values.contains {
            if case .chat(let id, _) = $0 { return id == chatID }
            return false
        }
    }

    func releaseAll() {
        chatHolders = [:]
    }
}
