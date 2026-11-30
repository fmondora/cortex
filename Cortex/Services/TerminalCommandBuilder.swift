import Foundation

/// Comando di un terminale: cosa lanciare nel pty (sempre la login shell dell'utente),
/// argomenti, ambiente completo e cartella.
struct TerminalCommand: Hashable, Sendable {
    var executable: String
    var arguments: [String]
    var environment: [String: String]
    var workingDirectory: String
    /// Il programma vero (per la riga «$ …» e i test): eseguibile e argomenti dell'agente.
    var program: [String]

    /// «KEY=valore», ordinato: il formato del pty.
    var environmentList: [String] {
        environment.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }
    }

    var displayString: String {
        program.map(ShellQuoting.quote).joined(separator: " ")
    }
}

/// Costruisce il comando di un terminale. Funzione pura (nessun accesso a disco o al PATH:
/// eseguibili già risolti dal registro agenti).
///
/// Scelta di lancio (documentata nel README): tutto passa dalla login shell dell'utente.
/// - Shell: `$SHELL -l` in un pty, quindi interattiva: legge `.zprofile` e `.zshrc` come
///   Terminal.app (PATH di Homebrew, nvm…).
/// - Agenti: `$SHELL -l -i -c 'exec "$@"' cortex <eseguibile> <argomenti…>`. `-i` serve perché
///   molti PATH (nvm, ~/.local/bin) stanno in `.zshrc`, che una shell solo `-l -c` non legge
///   (verificato con un ambiente vuoto: `zsh -l -c` non trova `node` né `claude`, `zsh -l -i -c`
///   sì). `exec` sostituisce la shell con l'agente: quando l'agente esce il processo del pty
///   finisce e il terminale mostra «Processo terminato». Eseguibile e argomenti arrivano come
///   parametri posizionali (`"$@"`): nessuna stringa dell'utente viene interpolata nella riga
///   di shell, quindi nessun quoting da sbagliare. In più il PATH dell'ambiente è quello
///   risolto dal registro, e l'eseguibile è un percorso assoluto (niente alias).
enum TerminalCommandBuilder {
    enum ClaudeLaunch: Hashable, Sendable {
        /// Nuova sessione con l'id generato da Cortex (`--session-id`).
        case new(String)
        /// Riprende quella sessione (`--resume <id>`).
        case resume(String)
        /// Id ignoto: l'ultima conversazione della cartella (`--continue`).
        case continueLatest
    }

    enum BuildError: LocalizedError, Equatable {
        case missingExecutable(String)
        case dangerousArguments([String])

        var errorDescription: String? {
            switch self {
            case .missingExecutable(let name): "\(name) non è disponibile: controlla Impostazioni › Agenti."
            case .dangerousArguments(let arguments): "Argomenti non ammessi nel terminale: \(arguments.joined(separator: " "))."
            }
        }
    }

    /// Nome di `$0` per lo script `-c` (compare in `ps`).
    static let scriptName = "cortex-terminal"
    static let agentScript = #"exec "$@""#
    /// fish non ha `"$@"`: `$argv` è già una lista (nessuna divisione in parole).
    static let fishAgentScript = "exec $argv"

    /// Shell note che accettano `-l -i -c`; con un'altra shell gli agenti partono da /bin/zsh.
    static let supportedShells: Set<String> = ["zsh", "bash", "sh", "ksh", "dash", "fish"]
    static let fallbackShell = "/bin/zsh"

    /// Marcatori di sessione che Claude Code mette nell'ambiente dei suoi figli: se Cortex è
    /// stato lanciato da dentro Claude Code, un `claude` nel terminale si crederebbe un figlio
    /// (es. «Transcript saving is off»). Le variabili di configurazione dell'utente restano.
    static let inheritedSessionMarkers: Set<String> = [
        "CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_CHILD_NOTES_DIR",
        "CLAUDE_CODE_EXECPATH", "CLAUDE_CODE_MESSAGING_SOCKET", "CLAUDE_CODE_MESSAGING_TOKEN",
        "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_SESSION_ATTENDED", "CLAUDE_PID",
        // Identità del terminale da cui è partito Cortex: non è più vera.
        "TERM_PROGRAM", "TERM_PROGRAM_VERSION", "TERM_SESSION_ID", "ITERM_SESSION_ID",
    ]

    /// Shell da usare: impostazione esplicita, poi `$SHELL`, poi /bin/zsh.
    static func shellPath(setting: String, environment: [String: String]) -> String {
        let configured = setting.trimmingCharacters(in: .whitespaces)
        if !configured.isEmpty { return (configured as NSString).expandingTildeInPath }
        if let shell = environment["SHELL"], !shell.isEmpty { return shell }
        return fallbackShell
    }

    /// Argomenti interattivi di un agente, dal registro: mai `-p` né il prompt. Dagli argomenti
    /// del registro si tengono solo quelli che scelgono il modello locale (default del round
    /// 7d per Codex e Qwen), da un elenco chiuso; mai sandbox, approvazioni o permessi.
    static func interactiveArguments(for program: TerminalProgram, provider: AgentProvider?, claude: ClaudeLaunch) -> [String] {
        switch program {
        case .shell:
            return []
        case .claude:
            switch claude {
            case .new(let id): return ["--session-id", id]
            case .resume(let id): return ["--resume", id]
            case .continueLatest: return ["--continue"]
            }
        case .codex:
            return modelArguments(in: provider?.arguments ?? [], flags: ["--oss"], options: ["--local-provider", "-m", "--model"])
        case .qwen:
            return modelArguments(in: provider?.arguments ?? [], flags: [], options: ["--auth-type", "-m", "--model"])
        case .grok, .gemini:
            return []
        }
    }

    /// Gli argomenti dell'elenco chiuso, nell'ordine in cui compaiono (con il loro valore).
    static func modelArguments(in arguments: [String], flags: Set<String>, options: Set<String>) -> [String] {
        var result: [String] = []
        var index = 0
        while index < arguments.count {
            let argument = arguments[index]
            if flags.contains(argument) {
                result.append(argument)
            } else if options.contains(argument), index + 1 < arguments.count,
                      !arguments[index + 1].contains(AgentProvider.promptPlaceholder),
                      !arguments[index + 1].contains(AgentProvider.worktreePlaceholder) {
                result += [argument, arguments[index + 1]]
                index += 1
            }
            index += 1
        }
        return result
    }

    /// Ambiente del pty: quello dell'app senza i marcatori ereditati, PATH risolto dal
    /// registro, terminale xterm a 256 colori e truecolor, locale UTF-8 se manca, variabili
    /// del provider per ultime.
    static func environment(
        base: [String: String],
        searchPath: String?,
        provider: [String: String],
        defaultLocale: String
    ) -> [String: String] {
        var environment = base.filter { !inheritedSessionMarkers.contains($0.key) }
        if let searchPath, !searchPath.isEmpty { environment["PATH"] = searchPath }
        environment["TERM"] = "xterm-256color"
        environment["COLORTERM"] = "truecolor"
        if !isUTF8(environment["LANG"]) { environment["LANG"] = defaultLocale }
        if let all = environment["LC_ALL"], !isUTF8(all) { environment["LC_ALL"] = environment["LANG"] }
        if let ctype = environment["LC_CTYPE"], !isUTF8(ctype) { environment["LC_CTYPE"] = environment["LANG"] }
        environment.merge(provider) { _, provider in provider }
        return environment
    }

    static func isUTF8(_ locale: String?) -> Bool {
        guard let locale, !locale.isEmpty else { return false }
        let lowered = locale.lowercased()
        return lowered.hasSuffix(".utf-8") || lowered.hasSuffix(".utf8")
    }

    /// «it_IT.UTF-8» dal locale dell'utente; «en_US.UTF-8» se non è una coppia lingua_PAESE
    /// installata (es. «en_IT» non esiste in /usr/share/locale).
    static func defaultLocale(
        identifier: String = Locale.current.identifier,
        isInstalled: (String) -> Bool = { FileManager.default.fileExists(atPath: "/usr/share/locale/\($0)") }
    ) -> String {
        let fallback = "en_US.UTF-8"
        let base = identifier.split(separator: "@").first.map(String.init) ?? identifier
        let parts = base.split(separator: "_")
        guard parts.count == 2, parts[0].count == 2, parts[1].count == 2 else { return fallback }
        let candidate = "\(base).UTF-8"
        return isInstalled(candidate) ? candidate : fallback
    }

    /// Il comando completo.
    /// - Parameters:
    ///   - executablePath: percorso assoluto dell'agente dal registro (ignorato per la Shell).
    ///   - searchPath: PATH della login shell dal registro (`nil` = quello dell'app).
    static func build(
        program: TerminalProgram,
        workingDirectory: String,
        shell: String,
        provider: AgentProvider?,
        executablePath: String?,
        searchPath: String?,
        claude: ClaudeLaunch = .continueLatest,
        baseEnvironment: [String: String],
        defaultLocale: String = TerminalCommandBuilder.defaultLocale()
    ) throws -> TerminalCommand {
        let providerEnvironment = program.isAgent ? (provider?.environment ?? [:]) : [:]
        let environment = environment(base: baseEnvironment, searchPath: searchPath, provider: providerEnvironment, defaultLocale: defaultLocale)
        guard program.isAgent else {
            return TerminalCommand(executable: shell, arguments: ["-l"], environment: environment, workingDirectory: workingDirectory, program: [shell, "-l"])
        }
        guard let executablePath, executablePath.hasPrefix("/") else {
            throw BuildError.missingExecutable(provider?.name ?? program.label)
        }
        let arguments = interactiveArguments(for: program, provider: provider, claude: claude)
        let dangerous = AgentSafety.dangerousArguments(in: arguments)
        guard dangerous.isEmpty else { throw BuildError.dangerousArguments(dangerous) }
        let name = (shell as NSString).lastPathComponent
        let launchShell = supportedShells.contains(name) ? shell : fallbackShell
        let isFish = (launchShell as NSString).lastPathComponent == "fish"
        let script = isFish ? fishAgentScript : agentScript
        // fish: gli argomenti dopo lo script finiscono tutti in $argv (niente $0).
        let shellArguments = ["-l", "-i", "-c", script] + (isFish ? [] : [scriptName]) + [executablePath] + arguments
        return TerminalCommand(
            executable: launchShell,
            arguments: shellArguments,
            environment: environment,
            workingDirectory: workingDirectory,
            program: [executablePath] + arguments
        )
    }
}

/// Quoting da shell POSIX (zsh, bash, sh): testo sicuro così com'è, altrimenti tra apici
/// singoli con «'» reso come `'\''`. Serve per i percorsi trascinati sul terminale e per la
/// riga «$ …» mostrata; il lancio non interpola nulla (parametri posizionali).
enum ShellQuoting {
    static let safeCharacters = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-./=:@%+,")

    static func quote(_ text: String) -> String {
        if !text.isEmpty, text.unicodeScalars.allSatisfy({ safeCharacters.contains($0) }) { return text }
        return "'" + text.replacingOccurrences(of: "'", with: #"'\''"#) + "'"
    }

    /// fish: dentro gli apici singoli sono speciali anche le barre inverse.
    static func quoteForFish(_ text: String) -> String {
        if !text.isEmpty, text.unicodeScalars.allSatisfy({ safeCharacters.contains($0) }) { return text }
        let escaped = text.replacingOccurrences(of: #"\"#, with: #"\\"#).replacingOccurrences(of: "'", with: #"\'"#)
        return "'" + escaped + "'"
    }

    /// Percorsi trascinati: quotati, separati da spazio, con uno spazio finale (come Terminal.app).
    /// Un nome con caratteri di controllo (a capo, CR, ESC…) viene scartato: arriverebbe al
    /// programma come Invio o come sequenza di controllo, anche dentro gli apici.
    static func droppedPaths(_ paths: [String], fish: Bool = false) -> String {
        let safe = paths.filter { !hasControlCharacters($0) }
        guard !safe.isEmpty else { return "" }
        return safe.map(fish ? quoteForFish : quote).joined(separator: " ") + " "
    }

    static func hasControlCharacters(_ text: String) -> Bool {
        text.unicodeScalars.contains { $0.value < 0x20 || $0.value == 0x7F || (0x80...0x9F).contains($0.value) }
    }
}
