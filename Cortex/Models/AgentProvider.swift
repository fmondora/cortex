import Foundation

/// Un agente da riga di comando che lavora nel worktree di una sessione: eseguibile e
/// argomenti in array (con i segnaposto `{prompt}` e `{worktree}`), più variabili d'ambiente.
/// Mai interpretato da una shell. Modificabile in Impostazioni › Agenti, persistito in `agents.json`.
struct AgentProvider: Codable, Identifiable, Hashable, Sendable {
    enum Kind: String, Codable, CaseIterable, Sendable {
        case claude, codex, qwen, gemini, grok, custom
    }

    var kind: Kind
    var name: String
    /// Nome da cercare nel PATH risolto (`claude`) oppure percorso assoluto (anche con `~`).
    var executable: String
    /// Un elemento = un argomento, così com'è (spazi compresi), con i segnaposto sostituiti.
    var arguments: [String]
    var environment: [String: String]

    var id: String { kind.rawValue }

    static let promptPlaceholder = "{prompt}"
    static let worktreePlaceholder = "{worktree}"

    /// Default verificati sul Mac di sviluppo il 28/11/2026 (Gemini: dalla documentazione).
    /// Nessuno salta i permessi: un test lo verifica.
    static func defaults(for kind: Kind) -> AgentProvider {
        switch kind {
        case .claude:
            AgentProvider(
                kind: .claude, name: "Claude Code", executable: "claude",
                arguments: ["-p", promptPlaceholder, "--permission-mode", "acceptEdits", "--allowedTools", "Bash Edit Write Read Glob Grep"],
                environment: ["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS": "60000"]
            )
        case .codex:
            AgentProvider(
                kind: .codex, name: "Codex", executable: "codex",
                arguments: ["exec", "--sandbox", "workspace-write", "--color", "never", "-C", worktreePlaceholder, promptPlaceholder],
                environment: [:]
            )
        case .qwen:
            AgentProvider(
                kind: .qwen, name: "Qwen Code", executable: "qwen",
                arguments: ["--approval-mode", "auto-edit", "--output-format", "text", promptPlaceholder],
                environment: [:]
            )
        case .gemini:
            AgentProvider(
                kind: .gemini, name: "Gemini CLI", executable: "gemini",
                arguments: ["-p", promptPlaceholder, "--approval-mode", "auto_edit"],
                environment: [:]
            )
        case .grok:
            AgentProvider(
                kind: .grok, name: "Grok Build", executable: "grok",
                arguments: ["-p", promptPlaceholder, "--permission-mode", "acceptEdits", "--cwd", worktreePlaceholder, "--output-format", "plain", "--no-alt-screen"],
                environment: [:]
            )
        case .custom:
            AgentProvider(kind: .custom, name: "Personalizzato", executable: "", arguments: [promptPlaceholder], environment: [:])
        }
    }

    static var allDefaults: [AgentProvider] { Kind.allCases.map(defaults(for:)) }

    var isDefault: Bool { self == Self.defaults(for: kind) }

    /// Cartelle d'installazione note, cercate dopo il PATH quando l'eseguibile è un nome
    /// (l'installer di Grok Build mette `grok` in `~/.grok/bin`, non sempre nel PATH dell'app).
    static func knownDirectories(for kind: Kind, home: String) -> [String] {
        switch kind {
        case .grok: [(home as NSString).appendingPathComponent(".grok/bin")]
        case .claude, .codex, .qwen, .gemini, .custom: []
        }
    }

    // MARK: - Argomenti

    /// Argomenti finali: ogni segnaposto è sostituito in un solo passaggio (un `{worktree}`
    /// scritto nel prompt resta testo). Il prompt resta un singolo argomento qualunque cosa
    /// contenga; se comincia con «-» gli si antepone uno spazio, così la CLI non lo scambia per
    /// un'opzione.
    func resolvedArguments(prompt: String, worktree: String) -> [String] {
        let values = [Self.promptPlaceholder: Self.safePrompt(prompt), Self.worktreePlaceholder: worktree]
        return arguments.map { Self.substitute($0, values: values) }
    }

    static func safePrompt(_ prompt: String) -> String {
        prompt.hasPrefix("-") ? " " + prompt : prompt
    }

    static func substitute(_ template: String, values: [String: String]) -> String {
        var result = ""
        var rest = Substring(template)
        outer: while !rest.isEmpty {
            for (placeholder, value) in values where rest.hasPrefix(placeholder) {
                result += value
                rest = rest.dropFirst(placeholder.count)
                continue outer
            }
            result.append(rest.removeFirst())
        }
        return result
    }

    /// Comando completo per `Process`: percorso assoluto, argomenti, ambiente (quello dell'app
    /// + PATH risolto + variabili del provider), cartella di lavoro.
    func command(
        prompt: String,
        worktree: URL,
        executablePath: String,
        searchPath: String,
        baseEnvironment: [String: String] = ProcessInfo.processInfo.environment
    ) -> AgentCommand {
        var environment = baseEnvironment
        environment["PATH"] = searchPath
        environment.merge(self.environment) { _, provider in provider }
        return AgentCommand(
            executableURL: URL(fileURLWithPath: executablePath),
            arguments: resolvedArguments(prompt: prompt, worktree: worktree.path),
            environment: environment,
            workingDirectory: worktree
        )
    }

    // MARK: - Testo modificabile (Impostazioni)

    /// Un argomento per riga.
    static func argumentsText(_ arguments: [String]) -> String {
        arguments.joined(separator: "\n")
    }

    /// Righe vuote ignorate; gli spazi dentro una riga restano (un argomento con gli spazi).
    static func parseArguments(_ text: String) -> [String] {
        // «\r\n» è un solo Character: si divide su ogni a capo.
        text.split(whereSeparator: \.isNewline)
            .map(String.init)
            .filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
    }

    /// «NOME=valore», una per riga, in ordine alfabetico.
    static func environmentText(_ environment: [String: String]) -> String {
        environment.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }.joined(separator: "\n")
    }

    /// Divide al primo «=»; le righe senza nome valido sono restituite come errori.
    static func parseEnvironment(_ text: String) -> (environment: [String: String], invalid: [String]) {
        var environment: [String: String] = [:]
        var invalid: [String] = []
        for raw in text.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty else { continue }
            guard let equals = line.firstIndex(of: "=") else { invalid.append(line); continue }
            let name = line[..<equals].trimmingCharacters(in: .whitespaces)
            let valid = !name.isEmpty && name.allSatisfy { $0 == "_" || ($0.isASCII && ($0.isLetter || $0.isNumber)) } && !(name.first?.isNumber ?? true)
            guard valid else { invalid.append(line); continue }
            environment[name] = String(line[line.index(after: equals)...])
        }
        return (environment, invalid)
    }

    // MARK: - Controlli

    /// Argomenti che saltano permessi o sandbox: mai nei default, avviso rosso se aggiunti.
    var dangerousArguments: [String] { AgentSafety.dangerousArguments(in: arguments) }

    /// Problemi di configurazione da mostrare in Impostazioni (non bloccano).
    var configurationIssues: [String] {
        var issues: [String] = []
        if executable.trimmingCharacters(in: .whitespaces).isEmpty {
            issues.append("Manca l'eseguibile.")
        }
        if !arguments.contains(where: { $0.contains(Self.promptPlaceholder) }) {
            issues.append("Nessun argomento contiene {prompt}: il prompt non verrà passato all'agente.")
        }
        return issues
    }
}

/// Riconoscimento dei flag che saltano tutte le conferme o la sandbox.
enum AgentSafety {
    /// Frammenti che, ovunque compaiano in un argomento, indicano un'esecuzione senza permessi.
    static let dangerousFragments = [
        "dangerously",              // --dangerously-skip-permissions, --dangerously-bypass-approvals-and-sandbox
        "yolo",                     // --yolo, --approval-mode yolo
        "danger-full-access",       // -s danger-full-access, sandbox_mode="danger-full-access"
        "bypasspermissions",        // --permission-mode bypassPermissions (Claude Code, Grok Build)
        "always-approve",           // --always-approve (Grok Build)
        "bypass-approvals",
        "skip-permissions",
    ]

    /// Forme brevi esatte (Gemini e Qwen: `-y` = yolo).
    static let dangerousShortFlags: Set<String> = ["-y"]

    static func dangerousArguments(in arguments: [String]) -> [String] {
        arguments.filter { argument in
            let lowered = argument.lowercased()
            return dangerousShortFlags.contains(argument) || dangerousFragments.contains { lowered.contains($0) }
        }
    }
}

/// Comando pronto per `Process`: niente shell, argomenti già separati.
struct AgentCommand: Hashable, Sendable {
    var executableURL: URL
    var arguments: [String]
    var environment: [String: String]
    var workingDirectory: URL

    /// Per l'intestazione del log: argomenti quotati alla maniera della shell, solo da leggere.
    var displayString: String {
        ([executableURL.path] + arguments).map(Self.quoted).joined(separator: " ")
    }

    static func quoted(_ argument: String) -> String {
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-./=:@%+,")
        if !argument.isEmpty, argument.unicodeScalars.allSatisfy({ plain.contains($0) }) { return argument }
        return "'" + argument.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}
