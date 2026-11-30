import Foundation

/// Un agente in esecuzione nel worktree di una sessione. `Process` con percorso assoluto e
/// argomenti in array (nessuna shell), stdin chiuso, stdout e stderr scritti in streaming sul
/// log della sessione con intestazione e piè. Il figlio ha un suo gruppo di processi (Process
/// lo crea così): «Ferma» manda SIGTERM a tutto il gruppo e, se dopo `killTimeout` è ancora
/// vivo, SIGKILL. Nessun timer ricorrente: solo attese una tantum.
///
/// stdout e stderr del figlio sono la STESSA pipe (come `2>&1`): è il kernel a ordinare le
/// scritture, quindi il log riporta le righe esattamente nell'ordine in cui l'agente le ha
/// scritte. Con due pipe l'ordine fra i flussi lo decideva lo scheduling dei due
/// `readabilityHandler`, non l'agente. Il prezzo: nel log non si distingue più da quale
/// flusso arriva una riga (non lo si faceva neppure prima). Il piè e `onExit` arrivano solo
/// dopo l'EOF della pipe, con il log già scritto e chiuso; l'unica eccezione è un nipote che
/// tiene aperta la pipe oltre `drainTimeout` dall'uscita del figlio.
///
/// Senza `logURL` (chat) non si scrive nessun file: l'uscita arriva solo a `onOutput`, a blocchi
/// grezzi e in ordine, sulla coda del processo, sempre prima di `onExit`.
final class AgentProcess: @unchecked Sendable {
    struct Outcome: Sendable, Equatable {
        /// Codice d'uscita, `nil` se terminato da un segnale.
        var exitCode: Int32?
        var signal: Int32?
        /// L'utente ha chiesto di fermarlo.
        var stopped: Bool
        /// Ci è voluto SIGKILL.
        var killed: Bool
        var duration: TimeInterval
    }

    enum LaunchError: LocalizedError {
        case cannotOpenLog(String)
        case cannotStart(String)

        var errorDescription: String? {
            switch self {
            case .cannotOpenLog(let message): "Impossibile scrivere il log dell'agente: \(message)"
            case .cannotStart(let message): "Impossibile avviare l'agente: \(message)"
            }
        }
    }

    let command: AgentCommand
    let logURL: URL?
    private let killTimeout: Duration
    private let drainTimeout: Duration
    private let onOutput: (@Sendable (Data) -> Void)?
    private let onExit: @Sendable (Outcome) -> Void

    /// Tutto lo stato mutabile si tocca solo su questa coda, e ogni scrittura sul log
    /// (intestazione, uscita, piè) passa di qui: una sola coda seriale, in ordine FIFO.
    private let queue = DispatchQueue(label: "it.sacredspace.cortex.agent")
    private let process = Process()
    /// stdout e stderr insieme.
    private let output = Pipe()
    private var log: FileHandle?
    private var startedAt = Date()
    private var outputAtEOF = false
    private var termination: (status: Int32, reason: Process.TerminationReason)?
    private var stopRequested = false
    private var killed = false
    private var finished = false
    private var pid: pid_t = 0

    init(
        command: AgentCommand,
        logURL: URL?,
        killTimeout: Duration = .seconds(5),
        drainTimeout: Duration = .seconds(2),
        onOutput: (@Sendable (Data) -> Void)? = nil,
        onExit: @escaping @Sendable (Outcome) -> Void
    ) {
        self.command = command
        self.logURL = logURL
        self.killTimeout = killTimeout
        self.drainTimeout = drainTimeout
        self.onOutput = onOutput
        self.onExit = onExit
    }

    var processIdentifier: pid_t { queue.sync { pid } }

    // MARK: - Avvio

    /// Apre il log (in coda a quello delle esecuzioni precedenti), scrive l'intestazione e avvia.
    func start() throws {
        try queue.sync {
            if let logURL {
                let fileManager = FileManager.default
                do {
                    try fileManager.createDirectory(at: logURL.deletingLastPathComponent(), withIntermediateDirectories: true)
                    if !fileManager.fileExists(atPath: logURL.path) {
                        fileManager.createFile(atPath: logURL.path, contents: nil)
                    }
                    let handle = try FileHandle(forWritingTo: logURL)
                    try handle.seekToEnd()
                    log = handle
                } catch {
                    throw LaunchError.cannotOpenLog(error.localizedDescription)
                }
            }
            startedAt = Date()
            write(AgentLog.header(command: command, startedAt: startedAt))

            process.executableURL = command.executableURL
            process.arguments = command.arguments
            process.environment = command.environment
            process.currentDirectoryURL = command.workingDirectory
            process.standardInput = FileHandle.nullDevice
            process.standardOutput = output
            process.standardError = output
            // Il gestore di una stessa FileHandle non gira mai in parallelo con sé stesso, e
            // `queue.async` conserva l'ordine: i blocchi arrivano al log come escono dalla pipe.
            output.fileHandleForReading.readabilityHandler = { [weak self] handle in
                let data = handle.availableData
                self?.queue.async { self?.received(data) }
            }
            process.terminationHandler = { [weak self] process in
                let status = process.terminationStatus
                let reason = process.terminationReason
                self?.queue.async { self?.terminated(status: status, reason: reason) }
            }
            do {
                try process.run()
            } catch {
                output.fileHandleForReading.readabilityHandler = nil
                write("Impossibile avviare: \(error.localizedDescription)\n")
                write(AgentLog.footer(text: "non avviato", duration: 0))
                try? log?.close()
                log = nil
                finished = true
                throw LaunchError.cannotStart(error.localizedDescription)
            }
            pid = process.processIdentifier
        }
    }

    // MARK: - Arresto

    /// SIGTERM al gruppo; SIGKILL dopo `killTimeout` se qualcuno è ancora vivo.
    func stop() {
        queue.async { [self] in
            guard !finished, pid > 0 else { return }
            stopRequested = true
            guard termination == nil else { return }
            Self.signalGroup(pid, SIGTERM)
            queue.asyncAfter(deadline: .now() + killTimeout.timeInterval) { [self] in
                // Il capogruppo è uscito ma altri membri del gruppo possono restare: anche loro.
                guard termination == nil || kill(-pid, 0) == 0 else { return }
                killed = true
                Self.signalGroup(pid, SIGKILL)
            }
        }
    }

    private static func signalGroup(_ pid: pid_t, _ signal: Int32) {
        kill(-pid, signal)
        kill(pid, signal)
    }

    // MARK: - Flusso

    private func received(_ data: Data) {
        guard !outputAtEOF else { return }
        if data.isEmpty {
            // EOF: nessun processo tiene più aperta la pipe e tutto è già stato scritto.
            output.fileHandleForReading.readabilityHandler = nil
            outputAtEOF = true
            finishIfDone()
        } else {
            write(data)
            onOutput?(data)
        }
    }

    private func terminated(status: Int32, reason: Process.TerminationReason) {
        termination = (status, reason)
        finishIfDone()
        // Un nipote può tenere aperte le pipe: si chiude comunque dopo un po'.
        queue.asyncAfter(deadline: .now() + drainTimeout.timeInterval) { [self] in finish() }
    }

    private func finishIfDone() {
        if termination != nil, outputAtEOF { finish() }
    }

    private func finish() {
        guard !finished, let termination else { return }
        finished = true
        output.fileHandleForReading.readabilityHandler = nil
        let duration = Date().timeIntervalSince(startedAt)
        let outcome = Outcome(
            exitCode: termination.reason == .exit ? termination.status : nil,
            signal: termination.reason == .uncaughtSignal ? termination.status : nil,
            stopped: stopRequested,
            killed: killed,
            duration: duration
        )
        write(AgentLog.footer(text: AgentLog.outcomeText(outcome), duration: duration))
        try? log?.synchronize()
        try? log?.close()
        log = nil
        onExit(outcome)
    }

    private func write(_ text: String) {
        write(Data(text.utf8))
    }

    private func write(_ data: Data) {
        try? log?.write(contentsOf: data)
    }
}

extension Duration {
    var timeInterval: TimeInterval {
        Double(components.seconds) + Double(components.attoseconds) / 1e18
    }
}

/// Formato del log di una sessione e sua lettura.
enum AgentLog {
    /// Righe scritte da Cortex (intestazione e piè): cominciano tutte così.
    static let marker = "── Cortex · "

    /// Delle variabili d'ambiente compaiono solo quelle del provider, con i valori segreti
    /// mascherati: nessun valore di una variabile sensibile finisce mai nel log.
    static func header(command: AgentCommand, startedAt: Date) -> String {
        let environment = AgentEnvironment.displayLines(command.providerEnvironment)
            .map { "\(marker)env \(oneLine($0))\n" }
            .joined()
        return """
        \(marker)avvio \(timestamp(startedAt))
        \(marker)$ \(oneLine(command.displayString))
        \(environment)\(marker)cartella \(command.workingDirectory.path)

        """
    }

    /// Ogni a capo resta dentro le righe di Cortex.
    private static func oneLine(_ text: String) -> String {
        text.replacingOccurrences(of: "\n", with: "\n\(marker)  ")
    }

    static func footer(text: String, duration: TimeInterval) -> String {
        "\n\(marker)fine: \(text) · durata \(durationText(duration))\n"
    }

    static func outcomeText(_ outcome: AgentProcess.Outcome) -> String {
        if outcome.stopped {
            return outcome.killed ? "interrotta dall'utente (SIGKILL dopo il timeout)" : "interrotta dall'utente (SIGTERM)"
        }
        if let code = outcome.exitCode { return "exit code \(code)" }
        return "terminata dal segnale \(outcome.signal ?? 0)"
    }

    /// «2026-11-28 18:20:01», ora locale.
    static func timestamp(_ date: Date, timeZone: TimeZone = .current) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = timeZone
        formatter.dateFormat = "yyyy-MM-dd HH:mm:ss"
        return formatter.string(from: date)
    }

    static func durationText(_ seconds: TimeInterval) -> String {
        if seconds < 60 {
            return seconds.formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "it_IT"))) + " s"
        }
        let total = Int(seconds.rounded())
        return "\(total / 60) min \(total % 60) s"
    }

    /// Ultime righe d'uscita dell'ultima esecuzione (senza le righe di Cortex).
    static func lastOutputLines(in text: String, count: Int) -> [String] {
        var lines = text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        if let header = lines.lastIndex(where: { $0.hasPrefix(marker + "avvio ") }) {
            lines.removeFirst(header)
        }
        let output = lines.filter { !$0.hasPrefix(marker) }
        let trimmed = Array(output.reversed().drop { $0.trimmingCharacters(in: .whitespaces).isEmpty }.reversed())
        return Array(trimmed.drop { $0.trimmingCharacters(in: .whitespaces).isEmpty }.suffix(count))
    }

    /// Legge solo la coda del file (ultimi `maxBytes`).
    static func tail(of url: URL, maxBytes: Int = 64 * 1024) -> String? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        guard let size = try? handle.seekToEnd() else { return nil }
        let start = size > UInt64(maxBytes) ? size - UInt64(maxBytes) : 0
        try? handle.seek(toOffset: start)
        guard let data = try? handle.readToEnd() else { return "" }
        return String(decoding: data, as: UTF8.self)
    }
}

/// Suggerimento per lo stato «errore», dalle ultime righe del log: autenticazione, modello non
/// disponibile, Ollama spento. Funzione pura; `nil` se non si riconosce nulla.
enum AgentFailureHint {
    static let model = "Il modello configurato non è disponibile con questo account: in Impostazioni › Agenti usa un modello locale (es. \(AgentProvider.defaultLocalModel))."
    static let authentication = "Autenticazione mancante: per un modello locale imposta OPENAI_BASE_URL e una OPENAI_API_KEY fittizia in Impostazioni › Agenti."
    static let ollamaDown = "Ollama non risponde su 127.0.0.1:11434: avvialo e riprova."

    static func hint(for lines: [String]) -> String? {
        hint(for: lines.joined(separator: "\n"))
    }

    /// In ordine: il modello prima di tutto (la causa più specifica), poi la connessione
    /// (un server spento può far comparire anche errori d'autenticazione), poi le credenziali.
    static func hint(for log: String) -> String? {
        let text = log.lowercased()
        func has(_ fragments: String...) -> Bool { fragments.contains { text.contains($0) } }
        if has("not supported when using") || text.range(of: #"model\b.*\bnot supported"#, options: .regularExpression) != nil {
            return model
        }
        if has("connection refused", "econnrefused", "failed to connect") { return ollamaDown }
        if has("missing api key", "api key", "not logged in", "unauthorized")
            || text.range(of: #"(?<![0-9])401(?![0-9])"#, options: .regularExpression) != nil {
            return authentication
        }
        return nil
    }
}
