import Foundation

/// Impostazioni della chat (Impostazioni › Chat), persistite in `agents.json` accanto al
/// registro degli agenti. Gli argomenti extra non possono saltare i permessi né toccare
/// sessione, modalità o strumenti: quelli li decide Cortex.
struct ChatSettings: Codable, Hashable, Sendable {
    /// Modalità delle nuove chat. Sulla cartella principale `edit` non vale: lì la scrittura si
    /// attiva solo dalla chat, con la conferma.
    var defaultMode: ChatMode = .readOnly
    /// `--model`; vuoto = predefinito di Claude Code.
    var model: String = ""
    /// Un elemento = un argomento.
    var extraArguments: [String] = []
    /// Nasconde il marcatore «◇» di fine risposta (di default discreto nel piede della bolla).
    var hideEndMarker = false
    /// Secondi senza eventi dallo stream dopo cui il turno mostra «Nessuna risposta da …» (non
    /// uccide nulla: l'utente sceglie «Ferma» o «Continua ad aspettare»).
    var inactivityTimeout: Int = ChatSettings.defaultInactivityTimeout

    static let defaultInactivityTimeout = 120
    static let inactivityRange = 30...3_600

    init(defaultMode: ChatMode = .readOnly, model: String = "", extraArguments: [String] = [], hideEndMarker: Bool = false, inactivityTimeout: Int = ChatSettings.defaultInactivityTimeout) {
        self.defaultMode = defaultMode
        self.model = model
        self.extraArguments = extraArguments
        self.hideEndMarker = hideEndMarker
        self.inactivityTimeout = inactivityTimeout
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        defaultMode = (try? container.decodeIfPresent(ChatMode.self, forKey: .defaultMode)) ?? .readOnly
        model = try container.decodeIfPresent(String.self, forKey: .model) ?? ""
        extraArguments = try container.decodeIfPresent([String].self, forKey: .extraArguments) ?? []
        hideEndMarker = try container.decodeIfPresent(Bool.self, forKey: .hideEndMarker) ?? false
        let timeout = (try? container.decodeIfPresent(Int.self, forKey: .inactivityTimeout)) ?? Self.defaultInactivityTimeout
        inactivityTimeout = Self.inactivityRange.contains(timeout) ? timeout : Self.defaultInactivityTimeout
    }

    private enum CodingKeys: String, CodingKey { case defaultMode, model, extraArguments, hideEndMarker, inactivityTimeout }

    /// «2 min», «90 s».
    static func durationText(seconds: Int) -> String {
        seconds % 60 == 0 ? "\(seconds / 60) min" : "\(seconds) s"
    }

    /// Problemi che impediscono di salvare e di lanciare.
    var issues: [String] {
        var issues: [String] = []
        let dangerous = AgentSafety.dangerousArguments(in: extraArguments + [model])
        if !dangerous.isEmpty {
            issues.append("Argomenti non ammessi nella chat (saltano i permessi): \(dangerous.joined(separator: " ")).")
        }
        let reserved = ChatInvocation.reservedArguments(in: extraArguments)
        if !reserved.isEmpty {
            issues.append("Argomenti gestiti da Cortex, non modificabili qui: \(reserved.joined(separator: " ")).")
        }
        if model.contains(where: \.isWhitespace) || model.hasPrefix("-") {
            issues.append("Il modello deve essere un solo nome, senza spazi (es. sonnet, opus).")
        }
        if !Self.inactivityRange.contains(inactivityTimeout) {
            issues.append("Il timeout di inattività va da \(Self.inactivityRange.lowerBound) a \(Self.inactivityRange.upperBound) secondi.")
        }
        return issues
    }
}

/// Argomenti di Claude Code per un turno della chat. Il messaggio è l'argomento dopo `-p`
/// (nessuna shell: nessun escaping); se comincia con «-» gli si antepone uno spazio.
/// `--setting-sources user`: le impostazioni del repository (`.claude/settings*.json`, con i loro
/// permessi e hook) non vengono caricate; verificato a mano che senza il flag un hook
/// `SessionStart` del progetto parte anche in una cartella non fidata.
///
/// Permessi (verificati a mano con Claude Code 2.1.332, 30/11/2026, fixture in /tmp):
/// - `--tools` è l'elenco chiuso dei soli strumenti incorporati: gli strumenti MCP (plugin
///   dell'utente, `.mcp.json`) restano disponibili; senza regola in `--allowedTools` una loro
///   chiamata finisce in `permission_denials`.
/// - `--allowedTools` non aggiunge strumenti fuori da `--tools` (`Bash` lì senza `--tools …,Bash`
///   non c'è); `--disallowedTools` vince su entrambi e toglie lo strumento (anche MCP).
/// - `Bash(prefisso:*)` e `Bash(prefisso *)` pre-approvano i comandi col prefisso, anche con
///   spazi dentro le parentesi nell'unico argomento separato da spazi; gli altri comandi
///   vengono negati, tranne quelli di sola lettura che Claude Code approva da sé (`ls`).
/// - MCP: `mcp__server`, `mcp__server__*` e `mcp__server__strumento` funzionano (anche per i
///   server dei plugin, `mcp__plugin_<plugin>_<server>`); `mcp__*` non pre-approva nulla.
/// - `--setting-sources user,project,local` carica `.mcp.json` (anche senza approvazione, in
///   una cartella non fidata), i plugin e gli hook del progetto; i `permissions.allow` del
///   progetto vengono ignorati finché la cartella non è fidata (avviso di Claude Code).
enum ChatInvocation {
    /// Flag che decide Cortex: sessione, formato d'uscita, modalità, strumenti, cartelle.
    static let reservedFlags: Set<String> = [
        "-p", "--print", "--output-format", "--input-format", "--verbose", "--include-partial-messages",
        "--session-id", "--resume", "-r", "--continue", "-c", "--fork-session",
        "--permission-mode", "--allowedtools", "--allowed-tools", "--disallowedtools", "--disallowed-tools",
        "--tools", "--add-dir", "--settings", "--setting-sources", "--permission-prompt-tool", "--model",
    ]

    static func reservedArguments(in arguments: [String]) -> [String] {
        arguments.filter { argument in
            let flag = argument.split(separator: "=", maxSplits: 1).first.map { String($0).lowercased() } ?? ""
            return reservedFlags.contains(flag)
        }
    }

    enum InvalidSettings: LocalizedError, Equatable {
        case issues([String])
        var errorDescription: String? {
            if case .issues(let issues) = self { return "Impostazioni della chat non valide: " + issues.joined(separator: " ") }
            return nil
        }
    }

    static let userSettingSources = "user"
    static let projectSettingSources = "user,project,local"

    static func arguments(
        prompt: String,
        sessionID: String,
        resume: Bool,
        mode: ChatMode,
        permissions: ChatPermissions = .safe,
        knownMCPServers: [String] = [],
        settings: ChatSettings
    ) throws -> [String] {
        let issues = settings.issues + permissions.issues
        guard issues.isEmpty else { throw InvalidSettings.issues(issues) }
        var arguments = [
            "-p", AgentProvider.safePrompt(prompt),
            "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            resume ? "--resume" : "--session-id", sessionID,
            "--permission-mode", mode.permissionMode,
            // Di default solo le impostazioni dell'utente: quelle del repository (permessi, hook,
            // .mcp.json) solo con «Server MCP del progetto».
            "--setting-sources", permissions.projectServers ? projectSettingSources : userSettingSources,
        ]
        arguments += toolArguments(mode: mode, permissions: permissions, knownMCPServers: knownMCPServers)
        let model = settings.model.trimmingCharacters(in: .whitespaces)
        if !model.isEmpty { arguments += ["--model", model] }
        // I flag pericolosi li rifiuta anche `AgentStore.chatCommand`, su tutti gli argomenti.
        return arguments + settings.extraArguments
    }

    /// Strumenti disponibili, pre-approvati ed esclusi: la modalità decide Edit/Write, i permessi
    /// Bash e MCP.
    static func toolArguments(mode: ChatMode, permissions: ChatPermissions, knownMCPServers: [String]) -> [String] {
        var tools = mode.tools
        var allowed = mode.tools
        var disallowed = mode.disallowedTools
        switch permissions.bash {
        case .off:
            break
        case .rules:
            tools.append("Bash")
            allowed += permissions.bashRules
            disallowed.removeAll { $0 == "Bash" }
        case .full:
            tools.append("Bash")
            allowed.append("Bash")
            disallowed.removeAll { $0 == "Bash" }
        }
        allowed += permissions.mcpAllowed(knownServers: knownMCPServers)
        return [
            "--tools", tools.joined(separator: ","),
            "--allowedTools", allowed.joined(separator: " "),
            "--disallowedTools", disallowed.joined(separator: " "),
        ]
    }
}

/// Fine di un turno: esito del processo, ultimo `result`, righe non JSON (ultime) e limite.
struct ChatRunEnd: Sendable, Equatable {
    var process: AgentProcess.Outcome
    var result: ChatTurnResult?
    /// Ultime righe d'uscita che non erano eventi JSON (messaggi d'errore della CLI).
    var plainLines: [String]
    var rateLimit: ChatRateLimit?
    /// Ultime 20 righe non JSON (stderr: stdout e stderr sono la stessa pipe), per la diagnostica.
    var stderrTail: [String] = []
    /// È arrivato almeno un evento per la chat (`nil` = non si sa: fine costruita a mano).
    var sawEvents: Bool?
    /// Righe JSON malformate o di tipo sconosciuto, saltate.
    var unrecognizedLines = 0
    /// Codice di un `assistant` d'errore dell'API (`authentication_failed`, `rate_limit`…).
    var apiError: String?

    static let failureLineCount = 12
    /// Oltre questo numero di righe non riconosciute il turno lo segnala con un avviso.
    static let unrecognizedWarningThreshold = 3

    var wasStopped: Bool { process.stopped }

    /// Errore da mostrare (`nil` = turno riuscito o fermato dall'utente).
    var failure: Conversation.Message.Failure? {
        guard !process.stopped else { return nil }
        let failed = process.exitCode != 0 || result == nil || result?.isError == true
        guard failed else { return nil }
        var lines: [String] = []
        if let result, result.isError {
            lines += result.errors
            if let text = result.text, !text.isEmpty, !lines.contains(text) { lines.append(text) }
        }
        lines += plainLines.filter { !lines.contains($0) }
        if lines.isEmpty {
            if let code = process.exitCode, code != 0 {
                lines = ["Claude Code è uscito con exit code \(code)."]
            } else if let signal = process.signal {
                lines = ["Claude Code è stato terminato dal segnale \(signal)."]
            } else {
                lines = ["Claude Code è uscito senza concludere il turno."]
            }
        }
        lines = Array(lines.suffix(Self.failureLineCount))
        var kind = AgentFailureHint.claudeFailureKind(for: lines, rateLimit: rateLimit, apiError: apiError)
        if kind == .generic, result == nil {
            if sawEvents == false && !plainLines.isEmpty {
                kind = .stderrOnly
            } else if process.signal != nil {
                kind = .signal
            } else if let code = process.exitCode, code != 0, plainLines.isEmpty {
                kind = .exitCode
            }
        }
        var hint = AgentFailureHint.claudeHint(for: kind, rateLimit: rateLimit, exitCode: process.exitCode, signal: process.signal)
        // Uscito con un codice d'errore e le sue righe, senza `result`: le righe sono l'errore,
        // il suggerimento dice cosa fare.
        if hint == nil, result == nil, let code = process.exitCode, code != 0 { hint = AgentFailureHint.claudeExitCode(code) }
        return .init(lines: lines, hint: hint, kind: kind)
    }
}

/// Elemento dello stream di un turno: eventi in ordine, poi una sola fine. `activity` = una riga
/// senza eventi per la chat (hook, pensiero, JSON sconosciuto, stderr): conta per il timeout di
/// inattività ma non cambia la cronologia.
enum ChatStreamItem: Sendable, Equatable {
    case event(ChatEvent)
    case activity
    case finished(ChatRunEnd)
}

/// Un turno della chat: lancia Claude Code con `AgentProcess` (gruppo di processi, SIGTERM poi
/// SIGKILL, una sola pipe, nessun log su disco), legge l'uscita a righe e produce gli eventi.
/// Nessun polling: i blocchi arrivano dal `readabilityHandler` della pipe.
final class ClaudeChatRunner: Sendable {
    let items: AsyncStream<ChatStreamItem>
    let command: AgentCommand
    private let process: AgentProcess

    /// Stato del lettore, toccato solo sulla coda (seriale) del processo.
    private final class Reader: @unchecked Sendable {
        let continuation: AsyncStream<ChatStreamItem>.Continuation
        var buffer = LineBuffer()
        var plainLines: [String] = []
        var stderrTail: [String] = []
        var result: ChatTurnResult?
        var rateLimit: ChatRateLimit?
        var apiError: String?
        var sawEvents = false
        var unrecognized = 0

        init(continuation: AsyncStream<ChatStreamItem>.Continuation) {
            self.continuation = continuation
        }

        func consume(_ data: Data) {
            buffer.append(data).forEach(line)
        }

        func line(_ line: String) {
            switch ClaudeStreamParser.classify(line) {
            case .events(let events):
                sawEvents = true
                for event in events {
                    switch event {
                    case .result(let value): result = value
                    case .rateLimited(let value): rateLimit = value
                    case .apiError(let code, _): apiError = code
                    default: break
                    }
                    continuation.yield(.event(event))
                }
            case .ignored:
                // Hook, pensiero, eventi di servizio: attività, non risposta.
                continuation.yield(.activity)
            case .malformed, .unknown:
                // Saltate senza crash; contate per l'avviso.
                unrecognized += 1
                continuation.yield(.activity)
            case .plain:
                plainLines.append(line)
                if plainLines.count > ChatRunEnd.failureLineCount { plainLines.removeFirst() }
                stderrTail.append(line)
                if stderrTail.count > ChatRunDiagnostics.stderrLineCount { stderrTail.removeFirst() }
                continuation.yield(.activity)
            case .empty:
                break
            }
        }

        func finish(_ outcome: AgentProcess.Outcome) {
            if let last = buffer.finish() { line(last) }
            var end = ChatRunEnd(process: outcome, result: result, plainLines: plainLines, rateLimit: rateLimit)
            end.stderrTail = stderrTail
            end.sawEvents = sawEvents
            end.unrecognizedLines = unrecognized
            end.apiError = apiError
            continuation.yield(.finished(end))
            continuation.finish()
        }
    }

    init(command: AgentCommand, killTimeout: Duration = ConversationStore.defaultKillTimeout, drainTimeout: Duration = .milliseconds(400)) {
        self.command = command
        let (stream, continuation) = AsyncStream.makeStream(of: ChatStreamItem.self)
        items = stream
        let reader = Reader(continuation: continuation)
        process = AgentProcess(
            command: command,
            logURL: nil,
            killTimeout: killTimeout,
            drainTimeout: drainTimeout,
            onOutput: { reader.consume($0) },
            onExit: { reader.finish($0) }
        )
    }

    func start() throws {
        try process.start()
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout.
    func stop() {
        process.stop()
    }

    var processIdentifier: pid_t { process.processIdentifier }
}
