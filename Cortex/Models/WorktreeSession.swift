import Foundation

/// Sessione di lavoro su un task: un branch `cortex/<slug>` e un git worktree dedicato, creati
/// dal branch corrente del repository. Persistita in `sessions.json`.
struct WorktreeSession: Codable, Identifiable, Hashable, Sendable {
    enum Status: String, Codable, CaseIterable, Sendable {
        case running
        /// Pronta per la review: tocca all'utente.
        case waiting
        case completed

        var label: String {
            switch self {
            case .running: "In corso"
            case .waiting: "Ti aspetta"
            case .completed: "Completata"
            }
        }

        var accessibilityLabel: String {
            switch self {
            case .running: "Stato: in corso"
            case .waiting: "Stato: ti aspetta, pronta per la review"
            case .completed: "Stato: completata, unita nel branch base"
            }
        }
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
