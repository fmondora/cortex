import Foundation

/// Bash nella chat. Spento = lo strumento non esiste per Claude (`--disallowedTools Bash`).
enum ChatBashAccess: String, Codable, CaseIterable, Identifiable, Sendable {
    /// Nessun Bash (predefinito).
    case off
    /// Bash disponibile, pre-approvate solo le regole `Bash(…)`: il resto viene negato e finisce
    /// nel riquadro dei rifiuti. Claude Code approva da sé i comandi di sola lettura (`ls`…).
    case rules
    /// Bash disponibile e pre-approvato: qualunque comando senza chiedere.
    case full

    var id: String { rawValue }

    var label: String {
        switch self {
        case .off: "Spento"
        case .rules: "Solo regole…"
        case .full: "Completo"
        }
    }
}

/// Strumenti MCP pre-approvati. Disponibili lo sono comunque (`--tools` limita solo gli
/// strumenti incorporati): senza regola una chiamata viene negata.
enum ChatMCPAccess: String, Codable, CaseIterable, Identifiable, Sendable {
    case none
    /// I server noti (visti da Claude nella chat o nel progetto, più quelli di `.mcp.json`):
    /// non esiste un jolly `mcp__*` (verificato: non pre-approva nulla).
    case all
    /// Solo le regole elencate.
    case allowlist

    var id: String { rawValue }

    var label: String {
        switch self {
        case .none: "Nessuno"
        case .all: "Tutti"
        case .allowlist: "Solo questi…"
        }
    }
}

/// Permessi extra di una chat (o predefiniti di un progetto). Tutto spento = il comportamento
/// del round 8: sole impostazioni dell'utente, niente Bash, nessun MCP pre-approvato.
/// Le regole aggiunte dai rifiuti finiscono in `bashRules` / `mcpRules`.
struct ChatPermissions: Codable, Hashable, Sendable {
    var bash: ChatBashAccess = .off
    /// Regole `Bash(prefisso:*)` o `Bash(comando esatto)`: restano anche con Bash spento, inattive.
    var bashRules: [String] = []
    /// Carica le impostazioni del progetto e locali (`.mcp.json`, plugin, hook, permessi).
    var projectServers = false
    var mcp: ChatMCPAccess = .none
    /// `mcp__server`, `mcp__server__*` o `mcp__server__strumento`.
    var mcpRules: [String] = []

    static let safe = ChatPermissions()

    init(bash: ChatBashAccess = .off, bashRules: [String] = [], projectServers: Bool = false, mcp: ChatMCPAccess = .none, mcpRules: [String] = []) {
        self.bash = bash
        self.bashRules = bashRules
        self.projectServers = projectServers
        self.mcp = mcp
        self.mcpRules = mcpRules
    }

    private enum CodingKeys: String, CodingKey { case bash, bashRules, projectServers, mcp, mcpRules }

    /// Tollerante: valori sconosciuti tornano spenti, le regole non valide si scartano.
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        bash = (try? container.decodeIfPresent(ChatBashAccess.self, forKey: .bash)) ?? .off
        bashRules = ((try? container.decodeIfPresent([String].self, forKey: .bashRules)) ?? []).filter { ChatPermissionRule.issue(bash: $0) == nil }
        projectServers = (try? container.decodeIfPresent(Bool.self, forKey: .projectServers)) ?? false
        mcp = (try? container.decodeIfPresent(ChatMCPAccess.self, forKey: .mcp)) ?? .none
        mcpRules = ((try? container.decodeIfPresent([String].self, forKey: .mcpRules)) ?? []).filter { ChatPermissionRule.issue(mcp: $0) == nil }
    }

    /// Bash su una cartella equivale a poterci scrivere: prende il blocco di scrittura.
    var writes: Bool { bash != .off }

    var hasExtras: Bool { bash != .off || projectServers || mcp != .none }

    var activeBashRules: [String] { bash == .rules ? bashRules : [] }
    var activeMCPRules: [String] { mcp == .none ? [] : mcpRules }

    /// Regole MCP pre-approvate, con i server noti per «Tutti».
    func mcpAllowed(knownServers: [String]) -> [String] {
        var rules: [String] = []
        if mcp == .all { rules += knownServers }
        rules += activeMCPRules
        var seen = Set<String>()
        return rules.filter { seen.insert($0).inserted }
    }

    /// Problemi che impediscono di salvare e di lanciare.
    var issues: [String] {
        var issues: [String] = []
        for rule in bashRules {
            if let issue = ChatPermissionRule.issue(bash: rule) { issues.append("\(rule): \(issue)") }
        }
        for rule in mcpRules {
            if let issue = ChatPermissionRule.issue(mcp: rule) { issues.append("\(rule): \(issue)") }
        }
        return issues
    }

    /// Aggiunge una regola (Bash o MCP) attivando la categoria se era spenta.
    func adding(_ rule: String) -> ChatPermissions {
        var copy = self
        let rule = rule.trimmingCharacters(in: .whitespaces)
        if ChatPermissionRule.isBash(rule) {
            if !copy.bashRules.contains(rule) { copy.bashRules.append(rule) }
            if copy.bash == .off { copy.bash = .rules }
        } else if ChatPermissionRule.isMCP(rule) {
            if !copy.mcpRules.contains(rule) { copy.mcpRules.append(rule) }
            if copy.mcp == .none { copy.mcp = .allowlist }
        }
        return copy
    }

    /// Il comando Bash è già pre-approvato?
    func allowsBash(_ command: String) -> Bool {
        switch bash {
        case .off: false
        case .full: true
        case .rules: bashRules.contains { ChatPermissionRule.bashRule($0, covers: command) }
        }
    }

    /// Lo strumento MCP è già pre-approvato?
    func allowsMCP(_ tool: String, knownServers: [String]) -> Bool {
        mcpAllowed(knownServers: knownServers).contains { ChatPermissionRule.mcpRule($0, covers: tool) }
    }

    /// Chip sempre visibili nell'intestazione della chat (solo le abilitazioni extra).
    struct Badge: Hashable, Sendable {
        var text: String
        var systemImage: String
        var isDanger: Bool
        var help: String
    }

    var badges: [Badge] {
        var badges: [Badge] = []
        switch bash {
        case .off: break
        case .rules:
            badges.append(.init(text: "Bash: regole (\(bashRules.count))", systemImage: "terminal", isDanger: false,
                                help: bashRules.isEmpty ? "Bash disponibile, nessun comando pre-approvato" : "Comandi pre-approvati: " + bashRules.joined(separator: ", ")))
        case .full:
            badges.append(.init(text: "Bash: completo", systemImage: "exclamationmark.octagon.fill", isDanger: true,
                                help: "Claude esegue qualunque comando senza chiedere"))
        }
        switch mcp {
        case .none: break
        case .all:
            badges.append(.init(text: "MCP: tutti", systemImage: "puzzlepiece.extension", isDanger: false,
                                help: "Strumenti MCP dei server noti pre-approvati"))
        case .allowlist:
            badges.append(.init(text: "MCP: regole (\(mcpRules.count))", systemImage: "puzzlepiece.extension", isDanger: false,
                                help: "Strumenti MCP pre-approvati: " + mcpRules.joined(separator: ", ")))
        }
        if projectServers {
            badges.append(.init(text: "Progetto: impostazioni caricate", systemImage: "gearshape.2", isDanger: false,
                                help: "Carica .mcp.json, plugin, hook e permessi del progetto"))
        }
        return badges
    }

    /// Riassunto di una riga (elenco delle chat, accessibilità).
    var summary: String { badges.map(\.text).joined(separator: " · ") }
}

/// Sintassi e validazione delle regole inserite dall'utente o proposte dai rifiuti.
/// Verificato a mano (Claude Code 2.1.332): `Bash(prefisso:*)` e `Bash(prefisso *)` pre-approvano
/// i comandi che iniziano con il prefisso; `mcp__server`, `mcp__server__*` e
/// `mcp__server__strumento` funzionano; `mcp__*` non pre-approva nulla.
enum ChatPermissionRule {
    /// Metacaratteri di shell non ammessi nel prefisso (l'unico `*` ammesso è quello di `:*`).
    static let shellMetacharacters = CharacterSet(charactersIn: ";&|<>$`(){}[]*?!\\\"'#")

    /// Programmi che lanciano un altro comando: qualunque regola che comincia con loro è Bash
    /// completo (`Bash(sudo rm:*)`, `Bash(env x:*)`, `find -exec`).
    static let wrappers: Set<String> = [
        "env", "sudo", "su", "doas", "eval", "exec", "xargs", "nohup", "time", "command", "builtin",
        "nice", "timeout", "watch", "osascript", "find", "script", "caffeinate", "source", ".", "claude", "xcrun",
        "arch", "sandbox-exec", "screen", "tmux", "stdbuf", "flock", "parallel", "unbuffer", "jrunscript", "open",
    ]

    /// Interpreti: con un prefisso senza script (`python3:*`, `bash -c:*`, `node -e:*`) eseguono
    /// codice arbitrario.
    static let interpreters: Set<String> = [
        "sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "pwsh", "tclsh", "wish", "expect",
        "python", "python3", "node", "ruby", "perl", "php", "lua", "deno", "bun", "awk", "gawk", "npx", "bunx", "uvx", "pipx",
    ]

    static var launchers: Set<String> { wrappers.union(interpreters) }

    /// Sottocomandi che eseguono un comando o un pacchetto qualunque: con `:*` sono Bash completo.
    static let codeRunningSubcommands: Set<String> = [
        "npm exec", "npm x", "pnpm exec", "pnpm dlx", "yarn exec", "yarn dlx", "uv run", "uv tool", "poetry run",
        "pip install", "pip3 install", "go run", "docker run", "docker exec", "kubectl exec", "git config", "gh alias",
        "swift package", "git submodule", "gh extension",
    ]

    /// Sottocomandi git che parlano con i remoti: opzioni come `--upload-pack` eseguono comandi,
    /// quindi si propone solo il comando esatto.
    static let exactSubcommands: Set<String> = ["git push", "git pull", "git fetch", "git clone", "git ls-remote"]

    /// Nome confrontabile del programma: ultima componente, in minuscolo (APFS non distingue
    /// maiuscole: `SUDO` trova `sudo`).
    static func programName(_ program: String) -> String {
        (program as NSString).lastPathComponent.lowercased()
    }

    static func isBash(_ rule: String) -> Bool { rule.hasPrefix("Bash(") }
    static func isMCP(_ rule: String) -> Bool { rule.hasPrefix("mcp__") }

    /// `nil` = regola Bash valida.
    static func issue(bash rule: String) -> String? {
        if let issue = commonIssue(rule) { return issue }
        guard rule.hasPrefix("Bash("), rule.hasSuffix(")"), rule.count > 6 else {
            return "una regola Bash si scrive Bash(prefisso:*) o Bash(comando)."
        }
        let inner = String(rule.dropFirst(5).dropLast())
        let wildcard = inner.hasSuffix(":*") || inner.hasSuffix(" *")
        let prefix = wildcard ? String(inner.dropLast(2)) : inner
        let trimmed = prefix.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty || trimmed == "*" || trimmed == ":" {
            return "Bash(*) è Bash completo: sceglilo come «Completo», non come regola."
        }
        if trimmed != prefix { return "niente spazi all'inizio o alla fine del comando." }
        if prefix.unicodeScalars.contains(where: shellMetacharacters.contains) {
            return "metacaratteri di shell non ammessi: usa Bash(prefisso:*) con un comando semplice."
        }
        let words = prefix.split(separator: " ").map(String.init)
        let program = words.first ?? prefix
        let name = programName(program)
        if program.contains("=") {
            return "comincia con un'assegnazione di variabile (\(program)): cambia l'ambiente del comando, non ammessa."
        }
        if wrappers.contains(name) {
            return "«\(program)» esegue altri comandi: una regola che comincia con «\(program)» equivale a Bash completo."
        }
        if wildcard, interpreters.contains(name), words.count == 1 || words[1].hasPrefix("-") {
            return "«\(program)» senza uno script esegue codice arbitrario: equivale a Bash completo. Indica lo script (es. Bash(\(program) scripts/x:*))."
        }
        if wildcard, ChatPermissionAdvisor.subcommandPrograms.contains(name) {
            if words.count == 1 || words[1].hasPrefix("-") {
                return "troppo larga: indica il sottocomando subito dopo «\(program)» (es. Bash(\(program) status:*))."
            }
            let pair = "\(name) \(words[1].lowercased())"
            if codeRunningSubcommands.contains(pair) {
                return "«\(program) \(words[1])» esegue comandi o pacchetti qualunque: equivale a Bash completo."
            }
            if exactSubcommands.contains(pair) {
                return "«\(program) \(words[1])» parla con i remoti (opzioni come --upload-pack eseguono comandi): consenti solo il comando esatto."
            }
        }
        if wildcard, ChatPermissionAdvisor.exactPrograms.contains(name) {
            return "«\(program)» modifica o cancella: consenti solo il comando esatto, senza «:*»."
        }
        return nil
    }

    /// `nil` = regola MCP valida.
    static func issue(mcp rule: String) -> String? {
        if let issue = commonIssue(rule) { return issue }
        if rule == "mcp__*" || rule == "mcp__" {
            return "non esiste un jolly per tutti i server: scegli «Tutti»."
        }
        guard rule.hasPrefix("mcp__") else { return "una regola MCP si scrive mcp__server o mcp__server__strumento." }
        var body = String(rule.dropFirst(5))
        if body.hasSuffix("__*") { body = String(body.dropLast(3)) }
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
        guard !body.isEmpty, !body.hasPrefix("_"), body.unicodeScalars.allSatisfy(allowed.contains) else {
            return "nome non valido: solo lettere, cifre, «_» e «-» (es. mcp__server__strumento)."
        }
        return nil
    }

    /// Qualunque regola (per l'editor: Bash o MCP).
    static func issue(_ rule: String) -> String? {
        let rule = rule.trimmingCharacters(in: .whitespaces)
        if isBash(rule) { return issue(bash: rule) }
        if isMCP(rule) { return issue(mcp: rule) }
        if let issue = commonIssue(rule) { return issue }
        return "regola non riconosciuta: usa Bash(prefisso:*) o mcp__server[__strumento]."
    }

    private static func commonIssue(_ rule: String) -> String? {
        if rule.trimmingCharacters(in: .whitespaces).isEmpty { return "regola vuota." }
        if rule.unicodeScalars.contains(where: { CharacterSet.newlines.contains($0) || CharacterSet.controlCharacters.contains($0) }) {
            return "la regola non può andare a capo né contenere caratteri di controllo."
        }
        if !AgentSafety.dangerousArguments(in: [rule]).isEmpty { return "non ammessa: salta i permessi." }
        return nil
    }

    /// Server di uno strumento MCP: `mcp__fx__ping` → `mcp__fx`.
    static func mcpServer(ofTool name: String) -> String? {
        guard name.hasPrefix("mcp__") else { return nil }
        let body = name.dropFirst(5)
        guard let separator = body.range(of: "__") else { return nil }
        let server = body[..<separator.lowerBound]
        return server.isEmpty ? nil : "mcp__" + server
    }

    /// Nome con cui Claude Code espone un server di `.mcp.json` (caratteri fuori da
    /// `[A-Za-z0-9_-]` diventano `_`).
    static func mcpPrefix(forServerName name: String) -> String {
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
        return "mcp__" + String(String.UnicodeScalarView(name.unicodeScalars.map { allowed.contains($0) ? $0 : "_" }))
    }

    static func mcpRule(_ rule: String, covers tool: String) -> Bool {
        if rule == tool { return true }
        let server = rule.hasSuffix("__*") ? String(rule.dropLast(3)) : rule
        return mcpServer(ofTool: tool) == server && !server.dropFirst(5).contains("__")
    }

    /// Emulazione (per decidere se basta rimandare): prefisso con `:*`/` *`, altrimenti esatto.
    static func bashRule(_ rule: String, covers command: String) -> Bool {
        guard rule.hasPrefix("Bash("), rule.hasSuffix(")") else { return false }
        let inner = String(rule.dropFirst(5).dropLast())
        let command = command.trimmingCharacters(in: .whitespacesAndNewlines)
        if inner.hasSuffix(":*") || inner.hasSuffix(" *") {
            let prefix = String(inner.dropLast(2))
            return command == prefix || command.hasPrefix(prefix + " ")
        }
        return command == inner
    }

    /// Server dichiarati nel `.mcp.json` della cartella (prefissi `mcp__…`). File assente o
    /// illeggibile = nessuno.
    static func projectMCPServers(in directory: String) -> [String] {
        let url = URL(fileURLWithPath: directory).appendingPathComponent(".mcp.json")
        guard let data = try? Data(contentsOf: url),
              let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let servers = object["mcpServers"] as? [String: Any]
        else { return [] }
        return servers.keys.sorted().map(mcpPrefix(forServerName:))
    }
}

/// Un'azione che Claude non ha potuto fare: dai `permission_denials` del `result`, o da un
/// `tool_result` «No such tool available» (strumento inesistente).
struct ChatPermissionDenial: Codable, Hashable, Sendable, Identifiable {
    enum Kind: String, Codable, Hashable, Sendable {
        /// Esiste ma non è consentito.
        case denied
        /// Non esiste in questa sessione.
        case unavailable
    }

    var toolName: String
    var toolUseID: String
    /// Bash: il comando; Write/Edit: il percorso; MCP: il nome completo.
    var detail: String
    var kind: Kind = .denied

    var id: String { toolUseID.isEmpty ? "\(toolName)|\(detail)" : toolUseID }

    var isFileEdit: Bool { ["Write", "Edit", "MultiEdit", "NotebookEdit"].contains(toolName) }

    /// «Bash (./bin/x.sh gmail)», «mcp__fx__ping», «Write (b.txt)».
    var title: String {
        if toolName.hasPrefix("mcp__") || detail.isEmpty || detail == toolName { return toolName }
        let shown = isFileEdit ? ToolSummary.abbreviated(detail) : detail
        return "\(toolName) (\(ToolSummary.truncate(ToolSummary.oneLine(shown), to: 80)))"
    }
}

/// Riquadro inline sotto la risposta: le azioni negate del turno e cosa è stato fatto.
struct PermissionNotice: Codable, Hashable, Sendable {
    enum State: String, Codable, Hashable, Sendable {
        case pending
        /// Permessi aggiunti: si può rimandare l'ultimo messaggio.
        case allowed
        case dismissed
        /// Ultimo messaggio rimandato.
        case resent
    }

    var denials: [ChatPermissionDenial]
    var state: State = .pending
    /// Cosa è stato aggiunto («Bash(./bin/x:*)», «Server MCP del progetto», «Modifica»).
    var added: [String] = []
}

/// Cosa proporre per un'azione negata. Puro: decide solo dal rifiuto e dai permessi.
enum ChatPermissionSuggestion: Hashable, Sendable {
    /// Una regola (modificabile prima di confermare); per MCP un'alternativa più larga (il server).
    case rule(String, alternative: String?, note: String?)
    /// Lo strumento arriva dalle impostazioni del progetto (conferma come nel menu Permessi).
    case enableProjectServers(server: String)
    /// Scrittura di file: passa alla modalità Modifica.
    case switchToEdit
    /// Già consentito (es. «MCP: tutti» con un server appena scoperto): basta rimandare.
    case alreadyAllowed(String)
    /// Nessuna azione utile: solo una spiegazione.
    case explain(String)

    var rule: String? {
        if case .rule(let rule, _, _) = self { return rule }
        return nil
    }
}

enum ChatPermissionAdvisor {
    /// Programmi con sottocomandi: una regola a prefisso deve nominare il sottocomando.
    static let subcommandPrograms: Set<String> = [
        "git", "gh", "npm", "pnpm", "yarn", "cargo", "docker", "kubectl", "brew", "go", "uv", "pip", "pip3",
        "terraform", "gcloud", "az", "aws", "make", "just", "poetry", "swift",
    ]

    /// Programmi distruttivi: solo il comando esatto (anche il validatore rifiuta il prefisso).
    static let exactPrograms: Set<String> = [
        "rm", "rmdir", "mv", "cp", "chmod", "chown", "dd", "kill", "killall", "pkill", "curl", "wget", "ssh", "scp", "rsync", "launchctl", "defaults", "tar",
    ]

    /// Gli unici sottocomandi proposti con il prefisso (`Bash(git status:*)`): leggono, o
    /// compilano e testano il progetto. Tutto il resto si propone come comando esatto.
    static let prefixSafeSubcommands: Set<String> = [
        "git status", "git blame", "swift build", "swift test", "cargo build", "cargo test", "npm test",
    ]

    struct BashProposal: Hashable, Sendable {
        var rule: String?
        var note: String?
    }

    /// Regola più stretta ragionevole per un comando negato, da un elenco di ammessi: il prefisso
    /// (`:*`) solo per uno script relativo allo spazio di lavoro (`./bin/x.sh`) o per un
    /// sottocomando sicuro; altrimenti il comando esatto. Mai `Bash(*)`, mai interpreti o
    /// programmi che lanciano altri comandi; per i comandi composti solo il primo comando
    /// semplice (con una nota).
    static func bashProposal(for command: String) -> BashProposal {
        let command = command.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !command.isEmpty else { return .init(rule: nil, note: "Comando vuoto.") }
        if command.contains("$(") || command.contains("`") {
            return .init(rule: nil, note: "Il comando contiene sostituzioni ($(…) o `…`): scrivi la regola a mano nei Permessi.")
        }
        guard let parts = simpleCommands(command) else {
            return .init(rule: nil, note: "Virgolette non chiuse: scrivi la regola a mano nei Permessi.")
        }
        // `cd cartella && comando`: conta il comando.
        let meaningful = parts.filter { $0.first != "cd" }
        guard let first = meaningful.first, let program = first.first else {
            return .init(rule: nil, note: "Nessun comando da consentire.")
        }
        if program.contains("=") {
            return .init(rule: nil, note: "Il comando imposta variabili d'ambiente (\(program)): scrivi la regola a mano nei Permessi.")
        }
        let name = ChatPermissionRule.programName(program)
        if ChatPermissionRule.launchers.contains(name) {
            return .init(rule: nil, note: "«\(program)» esegue altri comandi: una regola su «\(program)» equivarrebbe a Bash completo. Scrivi a mano una regola più stretta nei Permessi.")
        }
        let prefix: String
        let rule: String
        if isWorkspaceScript(program) {
            prefix = program
            rule = "Bash(\(prefix):*)"
        } else if first.count >= 2, prefixSafeSubcommands.contains("\(name) \(first[1].lowercased())") {
            prefix = "\(program) \(first[1])"
            rule = "Bash(\(prefix):*)"
        } else {
            // Il comando esatto si ricompone dalle parole: con virgolette o escape non sarebbe
            // lo stesso comando.
            guard !command.contains(where: { $0 == "'" || $0 == "\"" || $0 == "\\" }) else {
                return .init(rule: nil, note: "Per «\(program)» si propone solo il comando esatto, e questo ha virgolette o escape. Scrivi la regola a mano nei Permessi.")
            }
            prefix = first.joined(separator: " ")
            rule = "Bash(\(prefix))"
        }
        if let issue = ChatPermissionRule.issue(bash: rule) {
            return .init(rule: nil, note: "Nessuna regola sicura da proporre (\(issue)) Scrivila a mano nei Permessi.")
        }
        let note = meaningful.count > 1
            ? "Comando composto: la regola copre solo «\(prefix)»; le altre parti possono richiedere altre regole."
            : nil
        return .init(rule: rule, note: note)
    }

    /// Script relativo dentro lo spazio di lavoro: `./bin/x.sh`, `bin/x.sh` (non assoluto, non
    /// `~`, senza `..`).
    static func isWorkspaceScript(_ program: String) -> Bool {
        program.contains("/") && !program.hasPrefix("/") && !program.hasPrefix("~")
            && !program.split(separator: "/").contains("..")
    }

    /// Divide su `&&`, `||`, `;`, `|` e a capo (rispettando le virgolette) e spezza in parole.
    /// `nil` = virgolette non chiuse.
    static func simpleCommands(_ command: String) -> [[String]]? {
        var commands: [[String]] = []
        var words: [String] = []
        var word = ""
        var hasWord = false
        var quote: Character?
        func endWord() {
            if hasWord { words.append(word) }
            word = ""
            hasWord = false
        }
        func endCommand() {
            endWord()
            if !words.isEmpty { commands.append(words) }
            words = []
        }
        let characters = Array(command)
        var index = 0
        while index < characters.count {
            let character = characters[index]
            if let open = quote {
                if character == open { quote = nil } else { word.append(character) }
            } else if character == "'" || character == "\"" {
                quote = character
                hasWord = true
            } else if character == "\\", index + 1 < characters.count {
                index += 1
                word.append(characters[index])
                hasWord = true
            } else if character == ";" || character == "|" || character == "&" || character.isNewline {
                endCommand()
                // `&&`, `||`: salta il secondo carattere.
                if index + 1 < characters.count, characters[index + 1] == character { index += 1 }
            } else if character.isWhitespace {
                endWord()
            } else {
                word.append(character)
                hasWord = true
            }
            index += 1
        }
        guard quote == nil else { return nil }
        endCommand()
        return commands
    }

    /// Proposta per un rifiuto.
    /// - Parameters:
    ///   - projectServersDeclared: i server del `.mcp.json` dello spazio di lavoro.
    static func suggestion(
        for denial: ChatPermissionDenial,
        permissions: ChatPermissions,
        mode: ChatMode,
        knownServers: [String],
        projectServersDeclared: [String]
    ) -> ChatPermissionSuggestion {
        let name = denial.toolName
        if denial.kind == .unavailable {
            if name.hasPrefix("mcp__"), !permissions.projectServers, let server = ChatPermissionRule.mcpServer(ofTool: name),
               projectServersDeclared.contains(server) || name.hasPrefix("mcp__plugin_") {
                return .enableProjectServers(server: server)
            }
            if name == "Bash", permissions.bash == .off {
                return .explain("Bash è spento in questa chat: abilitalo da Permessi (Solo regole… o Completo).")
            }
            return .explain("Lo strumento \(name) non esiste in questa sessione di Claude Code: nessuna regola lo rende disponibile.")
        }
        if name == "Bash" {
            if permissions.allowsBash(denial.detail) {
                return .explain("Claude Code ha chiesto conferma per questo comando anche se le regole lo consentono (controlli propri di Claude Code): Cortex non può approvarlo.")
            }
            let proposal = bashProposal(for: denial.detail)
            guard let rule = proposal.rule else { return .explain(proposal.note ?? "Nessuna regola da proporre.") }
            return .rule(rule, alternative: nil, note: proposal.note)
        }
        if name.hasPrefix("mcp__") {
            if permissions.allowsMCP(name, knownServers: knownServers) {
                return .alreadyAllowed("\(name) ora è consentito (server noto da questo turno): basta rimandare il messaggio.")
            }
            let server = ChatPermissionRule.mcpServer(ofTool: name)
            guard ChatPermissionRule.issue(mcp: name) == nil else {
                return .explain("Nome di strumento MCP non valido: \(name).")
            }
            return .rule(name, alternative: server.flatMap { ChatPermissionRule.issue(mcp: $0) == nil ? $0 : nil }, note: nil)
        }
        if denial.isFileEdit {
            if mode.writes {
                return .explain("La modalità è già Modifica: Claude Code non scrive fuori dallo spazio di lavoro, oppure la scrittura era occupata da un'altra chat o sessione.")
            }
            return .switchToEdit
        }
        return .explain("\(name) non è gestito dai permessi della chat.")
    }
}

/// Marcatore di fine risposta «◇»: lo scrive Claude stesso (istruzione in ~/.claude/CLAUDE.md
/// dell'utente, caricato con `--setting-sources user`), non il renderer. Il testo salvato non si
/// tocca: si separa solo per mostrarlo.
enum ChatEndMarker {
    static let glyph = "◇"

    /// Corpo senza una riga finale composta solo da «◇» (spazi e a capo attorno ammessi), e se
    /// c'era. Un «◇» dentro un blocco di codice aperto o sulla stessa riga del testo resta.
    static func split(_ text: String) -> (body: String, hasMarker: Bool) {
        var end = text.endIndex
        while end > text.startIndex, text[text.index(before: end)].isWhitespace { end = text.index(before: end) }
        let trimmed = text[..<end]
        let lineStart = trimmed.lastIndex(where: \.isNewline).map { trimmed.index(after: $0) } ?? trimmed.startIndex
        guard trimmed[lineStart...].trimmingCharacters(in: .whitespaces) == glyph else { return (text, false) }
        var body = String(trimmed[..<lineStart])
        while let last = body.last, last.isWhitespace { body.removeLast() }
        // Dentro un blocco di codice non chiuso: non è il marcatore.
        let fences = body.split(separator: "\n", omittingEmptySubsequences: false)
            .count { $0.trimmingCharacters(in: .whitespaces).hasPrefix("```") || $0.trimmingCharacters(in: .whitespaces).hasPrefix("~~~") }
        guard fences % 2 == 0 else { return (text, false) }
        return (body, true)
    }
}
