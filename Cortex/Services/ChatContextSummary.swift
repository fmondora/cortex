import Foundation

/// Riassunto della storia di una chat costruito LOCALMENTE (nessun modello): gli ultimi scambi
/// utente/assistente, testo troncato, al massimo ~4.000 caratteri. Serve a «Riparti con un
/// riassunto» (la sessione di Claude non esiste più) e a «Duplica come nuova chat».
/// Deterministico: stessi messaggi, stesso testo.
enum ChatContextSummary {
    static let header = "[Contesto ripreso da Cortex]"
    static let footer = "[Fine del contesto ripreso]"
    static let intro = "La sessione precedente di questa chat non è disponibile: questi sono gli ultimi scambi, riassunti da Cortex (testo troncato). Tienine conto per rispondere al messaggio che segue."
    static let maxCharacters = 4_000
    static let maxExchanges = 6
    static let messageCharacters = 600

    struct Exchange: Equatable {
        var user: String
        var assistant: String
    }

    /// Scambi utente → risposte (le righe strumento e di sistema non contano).
    static func exchanges(in messages: [Conversation.Message]) -> [Exchange] {
        var exchanges: [Exchange] = []
        for message in messages {
            let text = normalized(message.role == .assistant ? ChatEndMarker.split(message.text).body : message.text)
            guard !text.isEmpty else { continue }
            switch message.role {
            case .user:
                exchanges.append(Exchange(user: text, assistant: ""))
            case .assistant:
                guard !exchanges.isEmpty else { continue }
                let suffix = message.status == .interrupted ? " (interrotto)" : ""
                let current = exchanges[exchanges.count - 1].assistant
                exchanges[exchanges.count - 1].assistant = current.isEmpty ? text + suffix : current + " " + text + suffix
            case .system, .tool:
                continue
            }
        }
        return exchanges
    }

    /// Il riassunto, o `nil` se non c'è nessuno scambio.
    static func build(from messages: [Conversation.Message], maxExchanges: Int = maxExchanges, maxCharacters: Int = maxCharacters) -> String? {
        var selected = Array(exchanges(in: messages).suffix(maxExchanges))
        guard !selected.isEmpty else { return nil }
        func render(_ exchanges: [Exchange]) -> String {
            let body = exchanges.map { exchange in
                var lines = ["Utente: \(truncate(exchange.user, to: messageCharacters))"]
                if !exchange.assistant.isEmpty { lines.append("Claude: \(truncate(exchange.assistant, to: messageCharacters))") }
                return lines.joined(separator: "\n")
            }.joined(separator: "\n\n")
            return "\(header)\n\(intro)\n\n\(body)\n\(footer)"
        }
        var text = render(selected)
        // Gli scambi più vecchi escono per primi; se uno solo non entra, si tronca.
        while text.count > maxCharacters, selected.count > 1 {
            selected.removeFirst()
            text = render(selected)
        }
        if text.count > maxCharacters {
            let overhead = render([Exchange(user: "", assistant: "")]).count
            let room = max(40, (maxCharacters - overhead) / 2)
            selected = selected.map { Exchange(user: truncate($0.user, to: room), assistant: truncate($0.assistant, to: room)) }
            text = render(selected)
            if text.count > maxCharacters { text = String(text.prefix(maxCharacters - footer.count - 2)) + "…\n" + footer }
        }
        return text
    }

    /// Messaggio per Claude: riassunto, riga vuota, prompt.
    static func prompt(_ prompt: String, after messages: [Conversation.Message]) -> String {
        guard let summary = build(from: messages) else { return prompt }
        return summary + "\n\n" + prompt
    }

    /// Spazi e a capo compressi in uno spazio.
    static func normalized(_ text: String) -> String {
        text.split(whereSeparator: { $0.isWhitespace || $0.isNewline }).joined(separator: " ")
    }

    static func truncate(_ text: String, to length: Int) -> String {
        text.count > length ? String(text.prefix(max(1, length - 1))) + "…" : text
    }
}

/// «Copia diagnostica»: testo per gli appunti. Versioni, argomenti dell'ultimo turno (prompt
/// troncato, valori che sembrano segreti nascosti), esito, ultime righe di stderr, spazio di
/// lavoro, detentore del blocco. Mai variabili d'ambiente.
enum ChatDiagnostics {
    static let hidden = "‹nascosto›"
    static let promptCharacters = 200

    static func text(
        conversation: Conversation,
        cortexVersion: String,
        claudeVersion: String,
        workingDirectory: String,
        currentLockHolder: String?
    ) -> String {
        var lines: [String] = [
            "Cortex — diagnostica della chat «\(conversation.title)»",
            "Cortex: \(cortexVersion)",
            "Claude Code: \(claudeVersion)",
            "Chat: \(conversation.id.uuidString)",
            "Sessione di Claude: \(conversation.claudeSessionID ?? "nessuna")\(conversation.sessionStarted ? " (avviata)" : "")",
            "Modalità: \(conversation.mode.label) (--permission-mode \(conversation.mode.permissionMode))",
            "Spazio di lavoro: \(ConversationStore.workspaceDescription(conversation.workspace)) → \(workingDirectory)\(conversation.workspaceLost ? " (non esiste più)" : "")",
            "Scrittura ora: \(currentLockHolder ?? "libera")",
        ]
        guard let run = conversation.lastRun else {
            lines.append("Ultimo turno: nessuno")
            return lines.joined(separator: "\n") + "\n"
        }
        lines.append("Ultimo turno: \(DateText.time(run.startedAt))\(run.endedAt.map { " → \(DateText.time($0))" } ?? " (in corso o interrotto)")")
        lines.append("Cartella del turno: \(run.workingDirectory)")
        lines.append("Scrittura all'avvio del turno: \(run.lockHolder ?? "libera")")
        lines.append("Argomenti: \(redacted(run.arguments).map(quoted).joined(separator: " "))")
        lines.append("Esito: \(outcome(run))")
        if run.unrecognizedLines > 0 { lines.append("Righe JSON malformate o sconosciute: \(run.unrecognizedLines)") }
        lines.append("Ultime righe di stderr (\(run.stderrTail.count)):")
        lines += run.stderrTail.isEmpty ? ["  (nessuna)"] : run.stderrTail.map { "  " + redactedText($0) }
        return lines.joined(separator: "\n") + "\n"
    }

    static func outcome(_ run: ChatRunDiagnostics) -> String {
        if run.endedAt == nil { return "non concluso" }
        if run.stopped { return run.killed ? "fermato (SIGKILL dopo il timeout)" : "fermato (SIGTERM)" }
        if let code = run.exitCode { return "exit code \(code)" }
        if let signal = run.signal { return "segnale \(signal)\(AgentFailureHint.signalName(signal).map { " (\($0))" } ?? "")" }
        return "sconosciuto"
    }

    private static let secretFlagFragments = ["key", "token", "secret", "password", "passwd", "auth", "credential", "cookie"]

    /// Argomenti senza segreti, a lista bianca: in chiaro solo i flag che decide Cortex
    /// (`ChatInvocation.reservedFlags`: sessione, modalità, strumenti, modello) con i loro valori;
    /// il valore di ogni altro flag (gli argomenti extra di Impostazioni › Chat) è nascosto,
    /// tranne se è un numero. Il prompt si ripulisce e poi si tronca.
    static func redacted(_ arguments: [String]) -> [String] {
        var result: [String] = []
        /// Il prossimo argomento è il valore di un flag: `true` = va nascosto.
        var valueOfFlag: Bool?
        var promptNext = false
        for argument in arguments {
            if promptNext {
                // Prima si nasconde (anche un segreto a cavallo del taglio), poi si tronca.
                result.append(ChatContextSummary.truncate(redactedText(ChatContextSummary.normalized(argument)), to: promptCharacters))
                promptNext = false
                continue
            }
            if let hide = valueOfFlag {
                valueOfFlag = nil
                // Dopo un flag extra il valore si nasconde anche se comincia con «-», a meno che
                // non sia un flag di Cortex.
                let name = argument.split(separator: "=", maxSplits: 1).first.map { String($0).lowercased() } ?? ""
                let reservedFlag = argument.hasPrefix("-") && ChatInvocation.reservedFlags.contains(name)
                if !reservedFlag, !argument.hasPrefix("-") || hide {
                    result.append(hide && Int(argument) == nil ? hidden : redactedText(argument))
                    continue
                }
            }
            guard argument.hasPrefix("-") else {
                result.append(redactedText(argument))
                continue
            }
            if argument == "-p" || argument == "--print" {
                promptNext = true
                result.append(argument)
                continue
            }
            let parts = argument.split(separator: "=", maxSplits: 1).map(String.init)
            let flag = parts[0].lowercased()
            let trusted = ChatInvocation.reservedFlags.contains(flag) && !secretFlagFragments.contains(where: { flag.contains($0) })
            if parts.count == 2 {
                result.append(redactedText(parts[0]) + "=" + (trusted || Int(parts[1]) != nil ? redactedText(parts[1]) : hidden))
            } else {
                result.append(redactedText(argument))
                valueOfFlag = !trusted
            }
        }
        return result
    }

    private static let secretPatterns: [(pattern: String, template: String)] = [
        (#"sk-[A-Za-z0-9_\-]{8,}"#, hidden),
        (#"(?i)"([^"]*(key|token|secret|password)[^"]*)"\s*:\s*"[^"]*""#, "\"$1\":\"\(hidden)\""),
        (#"(?i)\b([A-Z0-9_]*(KEY|TOKEN|SECRET|PASSWORD)[A-Z0-9_]*)=\S+"#, "$1=\(hidden)"),
        (#"(?i)\b(bearer|basic)\s+\S+"#, "$1 \(hidden)"),
        (#"\b[A-Za-z0-9+_\-]{40,}={0,2}"#, hidden),
    ]

    /// Nasconde ciò che sembra una chiave (`sk-…`, `NOME_KEY=…`, `"token": "…"`, `Bearer …`,
    /// `Basic …`, token lunghi senza spazi).
    static func redactedText(_ text: String) -> String {
        var output = text
        for (pattern, template) in secretPatterns {
            guard let regex = try? NSRegularExpression(pattern: pattern) else { continue }
            let range = NSRange(output.startIndex..., in: output)
            output = regex.stringByReplacingMatches(in: output, range: range, withTemplate: template)
        }
        return output
    }

    private static func quoted(_ argument: String) -> String {
        argument.isEmpty || argument.contains(where: { $0.isWhitespace || $0 == "\"" || $0 == "'" })
            ? "'" + argument.replacingOccurrences(of: "'", with: "'\\''") + "'"
            : argument
    }
}
