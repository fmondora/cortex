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
    /// Una conversazione a turni: il primo è il task, i successivi sono messaggi di seguito
    /// lanciati con gli argomenti che riprendono la conversazione dell'agente nel worktree.
    struct AgentRun: Codable, Hashable, Sendable {
        /// Un'esecuzione dell'agente.
        struct Turn: Codable, Hashable, Sendable {
            var prompt: String
            /// Messaggio di seguito: lanciato con gli argomenti per continuare.
            var isFollowUp: Bool
            var startedAt: Date?
            var endedAt: Date?
            /// Codice d'uscita (`nil` se in corso, mai partito o terminato da un segnale).
            var exitCode: Int32?
            var signal: Int32?
        }

        var provider: AgentProvider.Kind
        var providerName: String
        /// Il task iniziale.
        var prompt: String
        /// `~/Library/Application Support/Cortex/logs/<id-sessione>.log` (tutti i turni in coda).
        var logPath: String
        /// Mai vuoto: il primo è il task.
        private(set) var turns: [Turn]

        init(provider: AgentProvider.Kind, providerName: String, prompt: String, logPath: String) {
            self.provider = provider
            self.providerName = providerName
            self.prompt = prompt
            self.logPath = logPath
            turns = [Turn(prompt: prompt, isFollowUp: false)]
        }

        var logURL: URL { URL(fileURLWithPath: logPath) }

        /// Ultimo turno (quello che «Riprova» rilancia).
        var lastTurn: Turn {
            get { turns[turns.count - 1] }
            set { turns[turns.count - 1] = newValue }
        }

        var followUpCount: Int { turns.count { $0.isFollowUp } }

        mutating func appendFollowUp(_ prompt: String) {
            turns.append(Turn(prompt: prompt, isFollowUp: true))
        }

        // Ultima esecuzione (come nella versione 2 del file).
        var exitCode: Int32? { get { lastTurn.exitCode } set { lastTurn.exitCode = newValue } }
        var signal: Int32? { get { lastTurn.signal } set { lastTurn.signal = newValue } }
        var startedAt: Date? { get { lastTurn.startedAt } set { lastTurn.startedAt = newValue } }
        var endedAt: Date? { get { lastTurn.endedAt } set { lastTurn.endedAt = newValue } }

        private enum CodingKeys: String, CodingKey {
            case provider, providerName, prompt, logPath, turns
            // Esito dell'ultimo turno al primo livello: com'era prima dei turni, così una build
            // precedente legge ancora il file.
            case exitCode, signal, startedAt, endedAt
        }

        init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            provider = try container.decode(AgentProvider.Kind.self, forKey: .provider)
            providerName = try container.decode(String.self, forKey: .providerName)
            prompt = try container.decode(String.self, forKey: .prompt)
            logPath = try container.decode(String.self, forKey: .logPath)
            if let turns = try container.decodeIfPresent([Turn].self, forKey: .turns), !turns.isEmpty {
                self.turns = turns
            } else {
                turns = [Turn(
                    prompt: prompt,
                    isFollowUp: false,
                    startedAt: try container.decodeIfPresent(Date.self, forKey: .startedAt),
                    endedAt: try container.decodeIfPresent(Date.self, forKey: .endedAt),
                    exitCode: try container.decodeIfPresent(Int32.self, forKey: .exitCode),
                    signal: try container.decodeIfPresent(Int32.self, forKey: .signal)
                )]
            }
        }

        func encode(to encoder: Encoder) throws {
            var container = encoder.container(keyedBy: CodingKeys.self)
            try container.encode(provider, forKey: .provider)
            try container.encode(providerName, forKey: .providerName)
            try container.encode(prompt, forKey: .prompt)
            try container.encode(logPath, forKey: .logPath)
            try container.encode(turns, forKey: .turns)
            try container.encodeIfPresent(exitCode, forKey: .exitCode)
            try container.encodeIfPresent(signal, forKey: .signal)
            try container.encodeIfPresent(startedAt, forKey: .startedAt)
            try container.encodeIfPresent(endedAt, forKey: .endedAt)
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
    /// Dalla versione 2 di sessions.json (con i turni dai messaggi di seguito).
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
