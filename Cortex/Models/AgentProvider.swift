import Foundation

/// Un agente da riga di comando che lavora nel worktree di una sessione: eseguibile e
/// argomenti in array (con i segnaposto `{prompt}` e `{worktree}`), più variabili d'ambiente.
/// `continueArguments` riprende l'ultima conversazione dell'agente nella cartella di lavoro
/// (ogni worktree è una cartella sua, quindi «l'ultima» è quella della sessione): servono per
/// i messaggi di seguito. Mai interpretato da una shell. Modificabile in Impostazioni › Agenti,
/// persistito in `agents.json`.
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
    /// Argomenti per continuare la conversazione (messaggi di seguito); vuoto = non si può.
    var continueArguments: [String]
    var environment: [String: String]

    var id: String { kind.rawValue }

    init(kind: Kind, name: String, executable: String, arguments: [String], continueArguments: [String] = [], environment: [String: String]) {
        self.kind = kind
        self.name = name
        self.executable = executable
        self.arguments = arguments
        self.continueArguments = continueArguments
        self.environment = environment
    }

    private enum CodingKeys: String, CodingKey {
        case kind, name, executable, arguments, continueArguments, environment
    }

    /// Un file senza `environment` vale come ambiente vuoto. Senza `continueArguments` (scritto
    /// prima dei messaggi di seguito) prende quelli predefiniti del tipo solo se gli argomenti
    /// sono i predefiniti: con argomenti personalizzati (permessi, sandbox, modello) i default
    /// per continuare potrebbero allargare i permessi, quindi restano vuoti finché l'utente non
    /// li imposta.
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        kind = try container.decode(Kind.self, forKey: .kind)
        name = try container.decode(String.self, forKey: .name)
        executable = try container.decode(String.self, forKey: .executable)
        arguments = try container.decode([String].self, forKey: .arguments)
        let fallback = Self.defaults(for: kind)
        continueArguments = try container.decodeIfPresent([String].self, forKey: .continueArguments)
            ?? (arguments == fallback.arguments ? fallback.continueArguments : [])
        environment = try container.decodeIfPresent([String: String].self, forKey: .environment) ?? [:]
    }

    var canContinue: Bool { !continueArguments.isEmpty }

    static let promptPlaceholder = "{prompt}"
    static let worktreePlaceholder = "{worktree}"

    /// Modello locale (Ollama) del default di Qwen; si cambia negli argomenti.
    static let defaultLocalModel = "gemma4:26b-a4b-it-q8_0"
    /// Endpoint OpenAI-compatibile di Ollama sul Mac.
    static let ollamaBaseURL = "http://127.0.0.1:11434/v1"

    /// Default verificati sul Mac di sviluppo il 28/11/2026 (Gemini: dalla documentazione).
    /// Qwen usa un modello locale via Ollama. Codex usa l'account e il modello di `~/.codex`.
    /// Per continuare: `--continue` (Claude Code, Qwen, Grok Build), `exec resume --last`
    /// (Codex: `resume` non accetta `--sandbox` e `-C`, quindi la sandbox passa da `-c`
    /// e la cartella è quella di lavoro), `--resume latest` (Gemini, dalla documentazione).
    /// Nessuno salta i permessi: un test lo verifica.
    static func defaults(for kind: Kind) -> AgentProvider {
        switch kind {
        case .claude:
            AgentProvider(
                kind: .claude, name: "Claude Code", executable: "claude",
                arguments: ["-p", promptPlaceholder, "--permission-mode", "acceptEdits", "--allowedTools", "Bash Edit Write Read Glob Grep"],
                continueArguments: ["-p", promptPlaceholder, "--continue", "--permission-mode", "acceptEdits", "--allowedTools", "Bash Edit Write Read Glob Grep"],
                environment: ["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS": "60000"]
            )
        case .codex:
            AgentProvider(
                kind: .codex, name: "Codex", executable: "codex",
                arguments: [
                    "exec", "--sandbox", "workspace-write", "--color", "never", "-C", worktreePlaceholder, promptPlaceholder,
                ],
                continueArguments: [
                    "exec", "resume", "--last", "-c", "sandbox_mode=workspace-write", promptPlaceholder,
                ],
                environment: [:]
            )
        case .qwen:
            AgentProvider(
                kind: .qwen, name: "Qwen Code", executable: "qwen",
                arguments: ["--auth-type", "openai", "-m", defaultLocalModel, "--approval-mode", "auto-edit", "--output-format", "text", promptPlaceholder],
                continueArguments: ["--continue", "--auth-type", "openai", "-m", defaultLocalModel, "--approval-mode", "auto-edit", "--output-format", "text", promptPlaceholder],
                // Ollama non controlla la chiave: il valore è fittizio, ma resta trattato come segreto.
                environment: ["OPENAI_BASE_URL": ollamaBaseURL, "OPENAI_API_KEY": "local"]
            )
        case .gemini:
            AgentProvider(
                kind: .gemini, name: "Gemini CLI", executable: "gemini",
                arguments: ["-p", promptPlaceholder, "--approval-mode", "auto_edit"],
                continueArguments: ["--resume", "latest", "-p", promptPlaceholder, "--approval-mode", "auto_edit"],
                environment: [:]
            )
        case .grok:
            AgentProvider(
                kind: .grok, name: "Grok Build", executable: "grok",
                arguments: ["-p", promptPlaceholder, "--permission-mode", "acceptEdits", "--cwd", worktreePlaceholder, "--output-format", "plain", "--no-alt-screen"],
                continueArguments: ["-p", promptPlaceholder, "--continue", "--permission-mode", "acceptEdits", "--cwd", worktreePlaceholder, "--output-format", "plain", "--no-alt-screen"],
                environment: [:]
            )
        case .custom:
            AgentProvider(kind: .custom, name: "Personalizzato", executable: "", arguments: [promptPlaceholder], environment: [:])
        }
    }

    static var allDefaults: [AgentProvider] { Kind.allCases.map(defaults(for:)) }

    /// Default delle versioni precedenti: un `agents.json` che li contiene ancora tali e quali
    /// (cioè mai personalizzati) passa ai default attuali al caricamento. Codex partiva su Ollama
    /// (`--oss`); con o senza i `continueArguments` di quella versione torna all'account in `~/.codex`.
    /// Senza `continueArguments`, argomenti non predefiniti restano con la lista vuota.
    static func legacyDefaults(for kind: Kind) -> [AgentProvider] {
        switch kind {
        case .codex:
            [
                AgentProvider(
                    kind: .codex, name: "Codex", executable: "codex",
                    arguments: [
                        "exec", "--oss", "--local-provider", "ollama", "-m", defaultLocalModel,
                        "--sandbox", "workspace-write", "--color", "never", "-C", worktreePlaceholder, promptPlaceholder,
                    ],
                    continueArguments: [
                        "exec", "resume", "--last", "-m", defaultLocalModel,
                        "-c", "model_provider=ollama", "-c", "sandbox_mode=workspace-write", promptPlaceholder,
                    ],
                    environment: [:]
                ),
                AgentProvider(
                    kind: .codex, name: "Codex", executable: "codex",
                    arguments: [
                        "exec", "--oss", "--local-provider", "ollama", "-m", defaultLocalModel,
                        "--sandbox", "workspace-write", "--color", "never", "-C", worktreePlaceholder, promptPlaceholder,
                    ],
                    environment: [:]
                ),
            ]
        case .qwen:
            [AgentProvider(
                kind: .qwen, name: "Qwen Code", executable: "qwen",
                arguments: ["--approval-mode", "auto-edit", "--output-format", "text", promptPlaceholder],
                environment: [:]
            )]
        case .claude, .gemini, .grok, .custom: []
        }
    }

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
    func resolvedArguments(prompt: String, worktree: String, continuing: Bool = false) -> [String] {
        let values = [Self.promptPlaceholder: Self.safePrompt(prompt), Self.worktreePlaceholder: worktree]
        return (continuing ? continueArguments : arguments).map { Self.substitute($0, values: values) }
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
        continuing: Bool = false,
        baseEnvironment: [String: String] = ProcessInfo.processInfo.environment
    ) -> AgentCommand {
        command(
            arguments: resolvedArguments(prompt: prompt, worktree: worktree.path, continuing: continuing),
            workingDirectory: worktree,
            executablePath: executablePath,
            searchPath: searchPath,
            baseEnvironment: baseEnvironment
        )
    }

    /// Comando con argomenti già pronti (la chat costruisce i suoi): stesso ambiente e PATH.
    func command(
        arguments: [String],
        workingDirectory: URL,
        executablePath: String,
        searchPath: String,
        baseEnvironment: [String: String] = ProcessInfo.processInfo.environment
    ) -> AgentCommand {
        var environment = baseEnvironment
        environment["PATH"] = searchPath
        environment.merge(self.environment) { _, provider in provider }
        return AgentCommand(
            executableURL: URL(fileURLWithPath: executablePath),
            arguments: arguments,
            environment: environment,
            workingDirectory: workingDirectory,
            providerEnvironment: self.environment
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

    // MARK: - Controlli

    /// Argomenti che saltano permessi o sandbox: mai nei default, avviso rosso se aggiunti.
    var dangerousArguments: [String] {
        let both = AgentSafety.dangerousArguments(in: arguments) + AgentSafety.dangerousArguments(in: continueArguments)
        var seen: Set<String> = []
        return both.filter { seen.insert($0).inserted }
    }

    /// Problemi di configurazione da mostrare in Impostazioni (non bloccano).
    var configurationIssues: [String] {
        var issues: [String] = []
        if executable.trimmingCharacters(in: .whitespaces).isEmpty {
            issues.append("Manca l'eseguibile.")
        }
        if !arguments.contains(where: { $0.contains(Self.promptPlaceholder) }) {
            issues.append("Nessun argomento contiene {prompt}: il prompt non verrà passato all'agente.")
        }
        if canContinue, !continueArguments.contains(where: { $0.contains(Self.promptPlaceholder) }) {
            issues.append("Nessun argomento per continuare contiene {prompt}: i messaggi di seguito non verranno passati all'agente.")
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
    /// Solo le variabili del provider (sottoinsieme di `environment`): le uniche mostrate nel log.
    var providerEnvironment: [String: String] = [:]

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

/// Variabili d'ambiente di un provider: nomi validi, valori sensibili, righe dell'editor.
enum AgentEnvironment {
    /// Un nome che contiene uno di questi frammenti (maiuscole o minuscole) ha un valore segreto.
    /// Oltre a KEY, TOKEN, SECRET e PASSWORD, per prudenza: PASS (PASSWD, DB_PASS), AUTH, CRED,
    /// COOKIE, PRIVATE.
    static let sensitiveFragments = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASS", "AUTH", "CRED", "COOKIE", "PRIVATE"]
    /// Al posto di un valore segreto; lunghezza fissa, per non rivelare quella vera.
    static let mask = "••••••"

    static func isSensitive(_ name: String) -> Bool {
        let upper = name.uppercased()
        return sensitiveFragments.contains { upper.contains($0) }
    }

    /// Valore da mostrare nel log: maschera per i nomi sensibili; negli altri, un URL perde
    /// utente e password (`http://u:p@host` → `http://••••••@host`).
    static func displayValue(name: String, value: String) -> String {
        if isSensitive(name) { return mask }
        guard let scheme = value.range(of: "://"),
              let at = value[scheme.upperBound...].prefix(while: { $0 != "/" && $0 != "?" && $0 != "#" }).lastIndex(of: "@")
        else { return value }
        return String(value[..<scheme.upperBound]) + mask + String(value[at...])
    }

    /// `[A-Za-z_][A-Za-z0-9_]*`, solo ASCII.
    static func isValidName(_ name: String) -> Bool {
        guard let first = name.unicodeScalars.first else { return false }
        func letter(_ c: Unicode.Scalar) -> Bool { ("a"..."z").contains(c) || ("A"..."Z").contains(c) || c == "_" }
        return letter(first) && name.unicodeScalars.allSatisfy { letter($0) || ("0"..."9").contains($0) }
    }

    /// «NOME=valore» in ordine alfabetico, con i valori segreti mascherati (intestazione del log).
    static func displayLines(_ environment: [String: String]) -> [String] {
        environment.sorted { $0.key < $1.key }.map { "\($0.key)=\(displayValue(name: $0.key, value: $0.value))" }
    }

    /// Una riga dell'editor in Impostazioni.
    struct Row: Identifiable, Hashable, Sendable {
        var id = UUID()
        var name: String
        var value: String
    }

    static func rows(_ environment: [String: String]) -> [Row] {
        environment.sorted { $0.key < $1.key }.map { Row(name: $0.key, value: $0.value) }
    }

    /// Ambiente dalle righe (nomi senza spazi ai lati; righe del tutto vuote ignorate) e
    /// problemi che impediscono di salvare.
    static func validate(_ rows: [Row]) -> (environment: [String: String], issues: [String]) {
        var environment: [String: String] = [:]
        var issues: [String] = []
        var seen: Set<String> = []
        for row in rows {
            let name = row.name.trimmingCharacters(in: .whitespaces)
            if name.isEmpty {
                if !row.value.isEmpty { issues.append("Una variabile ha un valore ma nessun nome.") }
                continue
            }
            guard isValidName(name) else {
                issues.append("Nome di variabile non valido: «\(name)» (solo lettere, cifre e _, non all'inizio una cifra).")
                continue
            }
            guard seen.insert(name).inserted else {
                issues.append("Variabile ripetuta: \(name).")
                continue
            }
            environment[name] = row.value
        }
        var unique: Set<String> = []
        return (environment, issues.filter { unique.insert($0).inserted })
    }
}
