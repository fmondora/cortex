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
    case rateLimited(ChatRateLimit)
    case result(ChatTurnResult)
}

/// Parser puro: una riga → zero o più eventi. Righe vuote, non JSON o di tipo sconosciuto non
/// producono nulla (gli eventi `hook_*`, `status`, `message_*`, `rate_limit_event` allowed,
/// il pensiero e i messaggi dei sotto-agenti sono ignorati di proposito).
enum ClaudeStreamParser {
    static func parse(_ line: String) -> [ChatEvent] {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard trimmed.hasPrefix("{"), let object = json(trimmed) else { return [] }
        // Eventi dei sotto-agenti (strumento Task): non sono la risposta della chat.
        if let parent = object["parent_tool_use_id"], !(parent is NSNull) { return [] }
        switch object["type"] as? String {
        case "system":
            guard object["subtype"] as? String == "init", let id = object["session_id"] as? String else { return [] }
            return [.sessionStarted(id: id, model: object["model"] as? String, permissionMode: object["permissionMode"] as? String)]
        case "stream_event":
            return streamEvent(object["event"] as? [String: Any] ?? [:])
        case "assistant":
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
            return contentBlocks(object).compactMap { block in
                guard block["type"] as? String == "tool_result" else { return nil }
                return .toolResult(
                    id: block["tool_use_id"] as? String ?? "",
                    isError: block["is_error"] as? Bool ?? false,
                    preview: ToolSummary.preview(of: block["content"])
                )
            }
        case "rate_limit_event":
            let info = object["rate_limit_info"] as? [String: Any] ?? [:]
            let status = info["status"] as? String ?? "allowed"
            guard status != "allowed" else { return [] }
            return [.rateLimited(ChatRateLimit(status: status, resetsAt: (info["resetsAt"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }))]
        case "result":
            return [.result(ChatTurnResult(
                sessionID: object["session_id"] as? String,
                subtype: object["subtype"] as? String ?? "",
                isError: object["is_error"] as? Bool ?? false,
                text: object["result"] as? String,
                errors: (object["errors"] as? [Any])?.compactMap { $0 as? String } ?? [],
                numTurns: (object["num_turns"] as? NSNumber)?.intValue,
                durationMS: (object["duration_ms"] as? NSNumber)?.intValue,
                costUSD: (object["total_cost_usd"] as? NSNumber)?.doubleValue,
                terminalReason: object["terminal_reason"] as? String,
                permissionDenials: (object["permission_denials"] as? [Any])?.count ?? 0
            ))]
        default:
            return []
        }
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

    /// Prime righe del contenuto di un `tool_result` (stringa o blocchi di testo).
    static func preview(of content: Any?) -> String {
        let text: String
        if let string = content as? String {
            text = string
        } else if let blocks = content as? [Any] {
            text = blocks.compactMap { ($0 as? [String: Any])?["text"] as? String }.joined(separator: "\n")
        } else {
            text = ""
        }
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

/// Tipo di errore di un turno (decide il suggerimento e le azioni offerte).
enum ChatFailureKind: String, Codable, Hashable, Sendable {
    case generic
    case claudeNotFound
    case notAuthenticated
    case rateLimited
    case sessionNotFound
    case launch
}

extension AgentFailureHint {
    static let claudeNotFound = "Installa Claude Code o impostane il percorso in Impostazioni › Agenti."
    static let claudeLogin = "Esegui `claude` nel Terminale e accedi con /login."
    static let claudeSessionMissing = "La sessione di Claude non esiste più: usa «Nuova sessione» per ripartire senza contesto (la cronologia resta visibile)."

    static func claudeRateLimit(resetsAt: Date?) -> String {
        guard let resetsAt else { return "Limite di utilizzo di Claude raggiunto: riprova più tardi." }
        return "Limite di utilizzo di Claude raggiunto: si ripristina alle \(DateText.time(resetsAt))."
    }

    /// Tipo di errore dalle righe d'uscita di Claude Code.
    static func claudeFailureKind(for lines: [String], rateLimit: ChatRateLimit? = nil) -> ChatFailureKind {
        let text = lines.joined(separator: "\n").lowercased()
        func has(_ fragments: String...) -> Bool { fragments.contains { text.contains($0) } }
        if has("no conversation found with session id") { return .sessionNotFound }
        if has("please run /login", "not logged in", "invalid api key", "authentication_error", "oauth token has expired")
            || text.range(of: #"(?<![0-9])401(?![0-9])"#, options: .regularExpression) != nil {
            return .notAuthenticated
        }
        if rateLimit != nil || has("rate limit", "rate_limit", "usage limit", "limit reached", "429") { return .rateLimited }
        return .generic
    }

    static func claudeHint(for kind: ChatFailureKind, rateLimit: ChatRateLimit? = nil) -> String? {
        switch kind {
        case .claudeNotFound: claudeNotFound
        case .notAuthenticated: claudeLogin
        case .rateLimited: claudeRateLimit(resetsAt: rateLimit?.resetsAt)
        case .sessionNotFound: claudeSessionMissing
        case .generic, .launch: nil
        }
    }
}
