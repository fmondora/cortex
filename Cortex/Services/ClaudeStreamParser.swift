import Foundation

/// Righe da blocchi di byte: una riga spezzata fra due blocchi (anche a metà di un carattere
/// UTF-8 multibyte) si ricompone, perché si divide sui byte `\n` e si decodifica solo la riga
/// intera. Nessun limite di lunghezza per riga.
struct LineBuffer: Sendable {
    private var pending = Data()

    /// Righe complete contenute nel blocco (senza `\n` né `\r` finale).
    mutating func append(_ data: Data) -> [String] {
        pending.append(data)
        var lines: [String] = []
        var start = pending.startIndex
        while let newline = pending[start...].firstIndex(of: 0x0A) {
            lines.append(Self.decode(pending[start..<newline]))
            start = pending.index(after: newline)
        }
        pending = Data(pending[start...])
        return lines
    }

    /// A fine flusso: l'ultima riga senza `\n`, se c'è.
    mutating func finish() -> String? {
        defer { pending = Data() }
        return pending.isEmpty ? nil : Self.decode(pending[...])
    }

    private static func decode(_ bytes: Data.SubSequence) -> String {
        var line = String(decoding: bytes, as: UTF8.self)
        if line.hasSuffix("\r") { line.removeLast() }
        return line
    }
}

/// Esito di un turno, dall'evento `result` di Claude Code.
struct ChatTurnResult: Hashable, Sendable {
    var sessionID: String?
    var subtype: String
    var isError: Bool
    var text: String?
    var errors: [String]
    var numTurns: Int?
    var durationMS: Int?
    var costUSD: Double?
    var terminalReason: String?
    var permissionDenials: Int
    /// I `permission_denials` del `result`, tipizzati.
    var denials: [ChatPermissionDenial] = []
}

/// Limite di utilizzo da `rate_limit_event` (solo quando non è `allowed`).
struct ChatRateLimit: Hashable, Sendable {
    var status: String
    var resetsAt: Date?
}

/// Evento di dominio della chat, da una riga di `--output-format stream-json`.
enum ChatEvent: Hashable, Sendable {
    /// `system/init`: la sessione esiste (session id confermato).
    case sessionStarted(id: String, model: String?, permissionMode: String?)
    /// Testo parziale dell'assistente (`text_delta`): si accoda.
    case textDelta(String)
    /// Blocco di testo completo (evento `assistant`): sostituisce quello accumulato coi delta.
    case assistantText(String)
    /// Inizia un blocco strumento (`content_block_start` tool_use).
    case toolStarted(id: String, name: String)
    /// Strumento con l'input completo (evento `assistant`).
    case toolInput(id: String, name: String, summary: String)
    case toolResult(id: String, isError: Bool, preview: String)
    /// Il risultato (dopo `toolResult`) dice che manca il permesso: la riga diventa «negato».
    case toolDenied(id: String)
    /// Il risultato dice che lo strumento non esiste in questa sessione.
    case toolUnavailable(id: String, name: String)
    /// Prefissi dei server MCP disponibili (`mcp__server`), dagli strumenti di `system/init`.
    case mcpServers([String])
    /// I rifiuti del turno (dopo `result`): riconciliano le righe strumento per tool_use_id.
    case permissionDenials([ChatPermissionDenial])
    case rateLimited(ChatRateLimit)
    /// Messaggio d'errore dell'API al posto della risposta (`assistant` con `is_api_error_message`,
    /// es. «Not logged in · Please run /login» con `error: authentication_failed`): non è testo di
    /// Claude, decide il tipo d'errore del turno.
    case apiError(code: String, text: String)
    case result(ChatTurnResult)
}

/// Una riga d'uscita classificata: eventi, JSON noto ma senza eventi per la chat, JSON
/// malformato o di tipo sconosciuto (saltati e contati), testo semplice (stderr), vuota.
enum ClaudeStreamLine: Equatable {
    case events([ChatEvent])
    case ignored
    case malformed
    case unknown
    case plain
    case empty
}

/// Parser puro: una riga → zero o più eventi. Righe vuote, non JSON o di tipo sconosciuto non
/// producono nulla (gli eventi `hook_*`, `status`, `message_*`, `rate_limit_event` allowed,
/// il pensiero e i messaggi dei sotto-agenti sono ignorati di proposito).
enum ClaudeStreamParser {
    /// Tipi di riga che Claude Code 2.1.332 scrive con `stream-json` (verificati sui campioni).
    static let knownTypes: Set<String> = ["system", "stream_event", "assistant", "user", "rate_limit_event", "result"]

    static func parse(_ line: String) -> [ChatEvent] {
        if case .events(let events) = classify(line) { return events }
        return []
    }

    static func classify(_ line: String) -> ClaudeStreamLine {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty { return .empty }
        guard trimmed.hasPrefix("{") else { return .plain }
        guard let object = json(trimmed) else { return .malformed }
        guard let type = object["type"] as? String, knownTypes.contains(type) else { return .unknown }
        let events = events(of: object, type: type)
        return events.isEmpty ? .ignored : .events(events)
    }

    private static func events(of object: [String: Any], type: String) -> [ChatEvent] {
        // Eventi dei sotto-agenti (strumento Task): non sono la risposta della chat.
        if let parent = object["parent_tool_use_id"], !(parent is NSNull) { return [] }
        switch type {
        case "system":
            guard object["subtype"] as? String == "init", let id = object["session_id"] as? String else { return [] }
            var events: [ChatEvent] = [.sessionStarted(id: id, model: object["model"] as? String, permissionMode: object["permissionMode"] as? String)]
            let servers = Set(((object["tools"] as? [Any]) ?? []).compactMap { ($0 as? String).flatMap(ChatPermissionRule.mcpServer(ofTool:)) })
            if !servers.isEmpty { events.append(.mcpServers(servers.sorted())) }
            return events
        case "stream_event":
            return streamEvent(object["event"] as? [String: Any] ?? [:])
        case "assistant":
            if object["is_api_error_message"] as? Bool == true || object["error"] is String {
                let text = contentBlocks(object).compactMap { $0["text"] as? String }.joined(separator: "\n")
                return [.apiError(code: object["error"] as? String ?? "", text: text)]
            }
            return contentBlocks(object).compactMap { block in
                switch block["type"] as? String {
                case "text":
                    return .assistantText(block["text"] as? String ?? "")
                case "tool_use":
                    let name = block["name"] as? String ?? "?"
                    let input = block["input"] as? [String: Any] ?? [:]
                    return .toolInput(id: block["id"] as? String ?? "", name: name, summary: ToolSummary.summary(name: name, input: input))
                default:
                    return nil
                }
            }
        case "user":
            return contentBlocks(object).flatMap { block -> [ChatEvent] in
                guard block["type"] as? String == "tool_result" else { return [] }
                let id = block["tool_use_id"] as? String ?? ""
                let isError = block["is_error"] as? Bool ?? false
                var events: [ChatEvent] = [.toolResult(id: id, isError: isError, preview: ToolSummary.preview(of: block["content"]))]
                if isError {
                    let text = ToolSummary.text(of: block["content"])
                    if let missing = DenialText.unavailableTool(in: text) {
                        events.append(.toolUnavailable(id: id, name: missing))
                    } else if DenialText.isPermissionDenial(text) {
                        events.append(.toolDenied(id: id))
                    }
                }
                return events
            }
        case "rate_limit_event":
            let info = object["rate_limit_info"] as? [String: Any] ?? [:]
            let status = info["status"] as? String ?? "allowed"
            guard status != "allowed" else { return [] }
            return [.rateLimited(ChatRateLimit(status: status, resetsAt: (info["resetsAt"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }))]
        case "result":
            let denials = ((object["permission_denials"] as? [Any]) ?? []).compactMap { $0 as? [String: Any] }.map(denial)
            let events: [ChatEvent] = [.result(ChatTurnResult(
                sessionID: object["session_id"] as? String,
                subtype: object["subtype"] as? String ?? "",
                isError: object["is_error"] as? Bool ?? false,
                text: object["result"] as? String,
                errors: (object["errors"] as? [Any])?.compactMap { $0 as? String } ?? [],
                numTurns: (object["num_turns"] as? NSNumber)?.intValue,
                durationMS: (object["duration_ms"] as? NSNumber)?.intValue,
                costUSD: (object["total_cost_usd"] as? NSNumber)?.doubleValue,
                terminalReason: object["terminal_reason"] as? String,
                permissionDenials: (object["permission_denials"] as? [Any])?.count ?? 0,
                denials: denials
            ))]
            return denials.isEmpty ? events : events + [.permissionDenials(denials)]
        default:
            return []
        }
    }

    /// `{tool_name, tool_use_id, tool_input}` → rifiuto con il dettaglio utile.
    static func denial(_ object: [String: Any]) -> ChatPermissionDenial {
        let name = object["tool_name"] as? String ?? "?"
        let input = object["tool_input"] as? [String: Any] ?? [:]
        let detail: String
        switch name {
        case "Bash": detail = input["command"] as? String ?? ""
        case "Write", "Edit", "MultiEdit", "Read": detail = input["file_path"] as? String ?? ""
        case "NotebookEdit": detail = input["notebook_path"] as? String ?? ""
        default: detail = name.hasPrefix("mcp__") ? name : ToolSummary.summary(name: name, input: input)
        }
        return ChatPermissionDenial(toolName: name, toolUseID: object["tool_use_id"] as? String ?? "", detail: detail)
    }

    private static func streamEvent(_ event: [String: Any]) -> [ChatEvent] {
        switch event["type"] as? String {
        case "content_block_start":
            guard let block = event["content_block"] as? [String: Any], block["type"] as? String == "tool_use" else { return [] }
            return [.toolStarted(id: block["id"] as? String ?? "", name: block["name"] as? String ?? "?")]
        case "content_block_delta":
            guard let delta = event["delta"] as? [String: Any], delta["type"] as? String == "text_delta",
                  let text = delta["text"] as? String, !text.isEmpty
            else { return [] }
            return [.textDelta(text)]
        default:
            return []
        }
    }

    private static func contentBlocks(_ object: [String: Any]) -> [[String: Any]] {
        let message = object["message"] as? [String: Any] ?? [:]
        return (message["content"] as? [Any])?.compactMap { $0 as? [String: Any] } ?? []
    }

    private static func json(_ line: String) -> [String: Any]? {
        guard let data = line.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }
}

/// Riassunto compatto di uno strumento e del suo risultato.
enum ToolSummary {
    static let summaryLength = 80
    static let previewLines = 12
    static let previewCharacters = 2_000

    static func summary(name: String, input: [String: Any]) -> String {
        func string(_ key: String) -> String? {
            (input[key] as? String).flatMap { $0.isEmpty ? nil : $0 }
        }
        let value: String?
        switch name {
        case "Read", "Write", "Edit", "MultiEdit", "NotebookEdit":
            value = (string("file_path") ?? string("notebook_path")).map { ($0 as NSString).lastPathComponent == $0 ? $0 : abbreviated($0) }
        case "Bash":
            value = string("command")
        case "Grep":
            value = string("pattern").map { pattern in string("path").map { "\(pattern) in \(abbreviated($0))" } ?? pattern }
        case "Glob":
            value = string("pattern")
        case "WebFetch":
            value = string("url")
        case "WebSearch":
            value = string("query")
        case "Task", "Agent":
            value = string("description")
        default:
            value = input.keys.sorted().lazy.compactMap { string($0) }.first
        }
        return truncate(oneLine(value ?? ""), to: summaryLength)
    }

    /// Percorso con la home abbreviata in `~`.
    static func abbreviated(_ path: String) -> String {
        (path as NSString).abbreviatingWithTildeInPath
    }

    /// Testo di un `tool_result` (stringa o blocchi di testo).
    static func text(of content: Any?) -> String {
        if let string = content as? String { return string }
        if let blocks = content as? [Any] {
            return blocks.compactMap { ($0 as? [String: Any])?["text"] as? String }.joined(separator: "\n")
        }
        return ""
    }

    /// Prime righe del contenuto di un `tool_result` (stringa o blocchi di testo).
    static func preview(of content: Any?) -> String {
        let text = text(of: content)
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        var preview = lines.prefix(previewLines).joined(separator: "\n")
        if preview.count > previewCharacters { preview = String(preview.prefix(previewCharacters)) }
        if lines.count > previewLines || text.count > preview.count { preview += "\n…" }
        return preview
    }

    static func oneLine(_ text: String) -> String {
        text.split(whereSeparator: \.isNewline).joined(separator: " ⏎ ")
    }

    static func truncate(_ text: String, to length: Int) -> String {
        text.count > length ? String(text.prefix(length - 1)) + "…" : text
    }
}

/// Testi dei `tool_result` di un rifiuto (Claude Code 2.1.332, verificati a mano): «Claude
/// requested permissions to write to … but you haven't granted it yet.», «… to use mcp__x__y,
/// but you haven't granted it yet.», «This command requires approval», «touch in '…' needs
/// approval…», «This Bash command contains multiple operations. The following part requires
/// approval: …». Strumento inesistente: «No such tool available: X» (formato noto, non
/// riprodotto: con lo strumento assente Claude di solito non lo chiama).
enum DenialText {
    static func isPermissionDenial(_ text: String) -> Bool {
        let lowered = text.lowercased()
        return ["haven't granted it yet", "requested permissions to", "requires approval", "needs approval"].contains { lowered.contains($0) }
    }

    static func unavailableTool(in text: String) -> String? {
        guard let range = text.range(of: "No such tool available: ") else { return nil }
        let name = text[range.upperBound...].prefix { !$0.isWhitespace && $0 != "<" }
        return name.isEmpty ? nil : String(name)
    }
}

/// Tipo di errore di un turno (decide il suggerimento e le azioni offerte).
enum ChatFailureKind: String, Codable, Hashable, Sendable {
    case generic
    case claudeNotFound
    case notAuthenticated
    case rateLimited
    case sessionNotFound
    case launch
    /// Uscito con codice diverso da zero senza `result`.
    case exitCode
    /// Ucciso da un segnale (non per «Ferma»).
    case signal
    /// Solo testo non JSON (stderr), nessun evento.
    case stderrOnly
    /// La cartella di lavoro non c'è (più).
    case workspaceMissing
    /// `--session-id` di una sessione che Claude Code ha già («is already in use»).
    case sessionInUse
}

extension AgentFailureHint {
    static let claudeNotFound = "Installa Claude Code o impostane il percorso in Impostazioni › Agenti."
    static let claudeLogin = "Esegui `claude` nel Terminale e accedi con /login."
    static let claudeSessionMissing = "La sessione di Claude non esiste più: «Riparti con un riassunto» apre una sessione nuova e le passa gli ultimi scambi; «Nuova sessione» riparte senza contesto (la cronologia resta visibile in entrambi i casi)."
    static let claudeStderrOnly = "Claude Code ha scritto solo messaggi d'errore, senza eventi: controlla la versione in Impostazioni › Agenti e gli argomenti extra in Impostazioni › Chat, poi «Riprova»."
    static let claudeSessionInUse = "Claude Code ha già una sessione con questo id: «Riprova» la riprende (--resume)."
    static let workspaceMissing = "La cartella di lavoro non esiste più: passa alla cartella principale o scegli un altro worktree, poi «Riprova»."

    static func claudeExitCode(_ code: Int32) -> String {
        "Claude Code è uscito con codice \(code) senza concludere il turno: «Riprova»; se si ripete, «Copia diagnostica» dal menu della chat."
    }

    static func claudeSignal(_ signal: Int32) -> String {
        "Claude Code è stato terminato dal segnale \(signal)\(signalName(signal).map { " (\($0))" } ?? "") senza concludere il turno: «Riprova»."
    }

    static func signalName(_ signal: Int32) -> String? {
        switch signal {
        case SIGKILL: "SIGKILL"
        case SIGTERM: "SIGTERM"
        case SIGINT: "SIGINT"
        case SIGHUP: "SIGHUP"
        case SIGSEGV: "SIGSEGV"
        case SIGABRT: "SIGABRT"
        case SIGBUS: "SIGBUS"
        default: nil
        }
    }

    static func claudeRateLimit(resetsAt: Date?) -> String {
        guard let resetsAt else { return "Limite di utilizzo di Claude raggiunto: riprova più tardi." }
        return "Limite di utilizzo di Claude raggiunto: si ripristina alle \(DateText.time(resetsAt))."
    }

    /// Tipo di errore dalle righe d'uscita di Claude Code. Testi veri (Claude Code 2.1.332,
    /// verificati a mano in /tmp il 30/11/2026, campioni in `ClaudeFailureSamples`):
    /// - `--resume <uuid inesistente>`: exit 1, stderr «No conversation found with session ID: <uuid>»
    ///   e un `result` `error_during_execution` con lo stesso testo in `errors`;
    /// - `--session-id` di una sessione esistente: exit 1, solo stderr «Error: Session ID <uuid> is
    ///   already in use.», nessun JSON;
    /// - senza login: `assistant` con `error: authentication_failed` e «Not logged in · Please run
    ///   /login», poi `result` con `is_error: true` e lo stesso testo, exit 1.
    /// Il limite d'uso non si è potuto riprodurre: restano `rate_limit_event` non `allowed` e i
    /// frammenti noti.
    static func claudeFailureKind(for lines: [String], rateLimit: ChatRateLimit? = nil, apiError: String? = nil) -> ChatFailureKind {
        let text = lines.joined(separator: "\n").lowercased()
        func has(_ fragments: String...) -> Bool { fragments.contains { text.contains($0) } }
        if has("no conversation found with session id") { return .sessionNotFound }
        if has("is already in use") { return .sessionInUse }
        if apiError == "authentication_failed" { return .notAuthenticated }
        if apiError == "rate_limit" { return .rateLimited }
        if has("please run /login", "not logged in", "invalid api key", "authentication_error", "authentication_failed", "oauth token has expired")
            || text.range(of: #"(?<![0-9])401(?![0-9])"#, options: .regularExpression) != nil {
            return .notAuthenticated
        }
        if rateLimit != nil || has("rate limit", "rate_limit", "usage limit", "limit reached", "429") { return .rateLimited }
        return .generic
    }

    static func claudeHint(for kind: ChatFailureKind, rateLimit: ChatRateLimit? = nil, exitCode: Int32? = nil, signal: Int32? = nil) -> String? {
        switch kind {
        case .claudeNotFound: claudeNotFound
        case .notAuthenticated: claudeLogin
        case .rateLimited: claudeRateLimit(resetsAt: rateLimit?.resetsAt)
        case .sessionNotFound: claudeSessionMissing
        case .exitCode: claudeExitCode(exitCode ?? 1)
        case .signal: claudeSignal(signal ?? 0)
        case .stderrOnly: claudeStderrOnly
        case .workspaceMissing: workspaceMissing
        case .sessionInUse: claudeSessionInUse
        case .generic, .launch: nil
        }
    }
}
