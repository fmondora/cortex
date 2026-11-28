import Foundation

/// Sessione di lavoro su un task: un branch `cortex/<slug>` e un git worktree dedicato, creati
/// dal branch corrente del repository. Persistita in `sessions.json`.
struct WorktreeSession: Codable, Identifiable, Hashable, Sendable {
    enum Status: String, Codable, CaseIterable, Sendable {
        case running
        /// Pronta per la review: tocca all'utente.
        case waiting
        case completed
        /// L'agente è uscito con un codice diverso da zero (o non è partito).
        case failed
        /// L'agente è stato fermato dall'utente, o l'app si è chiusa mentre girava.
        case interrupted

        var label: String {
            switch self {
            case .running: "In corso"
            case .waiting: "Ti aspetta"
            case .completed: "Completata"
            case .failed: "Errore"
            case .interrupted: "Interrotta"
            }
        }

        var accessibilityLabel: String {
            switch self {
            case .running: "Stato: in corso"
            case .waiting: "Stato: ti aspetta, pronta per la review"
            case .completed: "Stato: completata, unita nel branch base"
            case .failed: "Stato: errore, l'agente non è terminato correttamente"
            case .interrupted: "Stato: interrotta, l'agente è stato fermato"
            }
        }

        /// Richiede l'intervento dell'utente (conta fra i «ti aspetta» della sidebar).
        var needsUser: Bool { self == .waiting || self == .failed || self == .interrupted }
    }

    /// L'agente che lavora (o ha lavorato) nel worktree. `nil` = solo worktree.
    struct AgentRun: Codable, Hashable, Sendable {
        var provider: AgentProvider.Kind
        var providerName: String
        var prompt: String
        /// `~/Library/Application Support/Cortex/logs/<id-sessione>.log`.
        var logPath: String
        /// Ultima esecuzione: codice d'uscita (`nil` se in corso, mai finita o terminata da un segnale).
        var exitCode: Int32?
        var signal: Int32?
        var startedAt: Date?
        var endedAt: Date?

        var logURL: URL { URL(fileURLWithPath: logPath) }
    }

    var id: UUID
    var projectID: UUID
    var title: String
    var slug: String
    /// `cortex/<slug>`.
    var branch: String
    /// Branch da cui è partita e in cui si unisce.
    var baseBranch: String
    /// Cartella principale del repository (toplevel, percorso reale).
    var repositoryPath: String
    var worktreePath: String
    var createdAt: Date
    var status: Status
    var completedAt: Date?
    /// Commit di merge sul branch base, dopo «Approva e unisci».
    var mergeCommit: String?
    /// Dalla versione 2 di sessions.json.
    var agent: AgentRun?

    var repositoryURL: URL { URL(fileURLWithPath: repositoryPath, isDirectory: true) }
    var worktreeURL: URL { URL(fileURLWithPath: worktreePath, isDirectory: true) }
}

/// Riepilogo delle differenze di una sessione rispetto al branch base.
struct DiffSummary: Hashable, Sendable {
    struct File: Hashable, Sendable {
        var path: String
        /// `nil` per i file binari.
        var added: Int?
        var removed: Int?
    }

    var files: [File] = []

    var added: Int { files.reduce(0) { $0 + ($1.added ?? 0) } }
    var removed: Int { files.reduce(0) { $0 + ($1.removed ?? 0) } }
    var isEmpty: Bool { files.isEmpty }

    /// «3 file · +12 −4», «Nessuna modifica».
    var text: String {
        guard !files.isEmpty else { return "Nessuna modifica" }
        return "\(files.count) file · +\(added) −\(removed)"
    }

    var accessibilityText: String {
        guard !files.isEmpty else { return "Nessuna modifica rispetto al branch base" }
        let fileText = files.count == 1 ? "1 file cambiato" : "\(files.count) file cambiati"
        return "\(fileText), \(added) righe aggiunte, \(removed) righe rimosse"
    }

    /// Righe di `git diff --numstat`: «aggiunte<TAB>rimosse<TAB>percorso» («-» per i binari).
    static func parseNumstat(_ output: String) -> [File] {
        output.split(whereSeparator: \.isNewline).compactMap { line in
            let parts = line.split(separator: "\t", maxSplits: 2, omittingEmptySubsequences: false)
            guard parts.count == 3, !parts[2].isEmpty else { return nil }
            return File(path: String(parts[2]), added: Int(parts[0]), removed: Int(parts[1]))
        }
    }
}
