import Foundation

/// Programma di un terminale delle Conversazioni: la login shell dell'utente o un agente del
/// registro (Impostazioni › Agenti) in forma interattiva.
enum TerminalProgram: String, Codable, CaseIterable, Identifiable, Sendable {
    case shell, claude, codex, grok, qwen, gemini

    var id: String { rawValue }

    var label: String {
        switch self {
        case .shell: "Shell"
        case .claude: "Claude Code"
        case .codex: "Codex"
        case .grok: "Grok Build"
        case .qwen: "Qwen Code"
        case .gemini: "Gemini"
        }
    }

    /// Tipo del registro agenti (`nil` per la Shell).
    var agentKind: AgentProvider.Kind? {
        switch self {
        case .shell: nil
        case .claude: .claude
        case .codex: .codex
        case .grok: .grok
        case .qwen: .qwen
        case .gemini: .gemini
        }
    }

    /// Un agente (non la Shell): prende il blocco di scrittura e genera Attenzioni.
    var isAgent: Bool { self != .shell }

    var systemImage: String {
        switch self {
        case .shell: "terminal"
        case .claude, .codex, .grok, .qwen, .gemini: "apple.terminal.on.rectangle"
        }
    }
}

/// Un terminale, persistito in `terminals/<projectID>.json`. Lo scrollback non si salva: dopo
/// il riavvio dell'app il terminale compare «terminato» e si riapre con un nuovo processo.
struct TerminalRecord: Codable, Identifiable, Hashable, Sendable {
    let id: UUID
    let projectID: UUID
    var title: String
    var program: TerminalProgram
    /// Spazio di lavoro scelto (stesse regole della chat). Quello del processo vivo è fissato
    /// all'avvio (`TerminalStore.Runtime.workingPath`).
    var workspace: ChatWorkspace
    /// Claude Code: id generato da Cortex e passato con `--session-id`, così è noto fin
    /// dall'inizio (nessuna lettura di ~/.claude).
    var claudeSessionID: String?
    /// L'utente ha inviato almeno una riga a Claude con quell'id: la sessione esiste e «Riapri»
    /// usa `--resume`. Senza invii la sessione non esiste ancora per Claude: si riparte con
    /// lo stesso `--session-id`.
    var claudeSessionUsed: Bool
    var createdAt: Date
    var lastActivity: Date

    init(
        id: UUID = UUID(),
        projectID: UUID,
        title: String,
        program: TerminalProgram,
        workspace: ChatWorkspace = .main,
        claudeSessionID: String? = nil,
        claudeSessionUsed: Bool = false,
        createdAt: Date = .now
    ) {
        self.id = id
        self.projectID = projectID
        self.title = title
        self.program = program
        self.workspace = workspace
        self.claudeSessionID = claudeSessionID
        self.claudeSessionUsed = claudeSessionUsed
        self.createdAt = createdAt
        lastActivity = createdAt
    }

    private enum CodingKeys: String, CodingKey {
        case id, projectID, title, program, workspace, claudeSessionID, claudeSessionUsed, createdAt, lastActivity
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(UUID.self, forKey: .id)
        projectID = try container.decode(UUID.self, forKey: .projectID)
        title = try container.decode(String.self, forKey: .title)
        program = try container.decode(TerminalProgram.self, forKey: .program)
        workspace = try container.decodeIfPresent(ChatWorkspace.self, forKey: .workspace) ?? .main
        claudeSessionID = try container.decodeIfPresent(String.self, forKey: .claudeSessionID)
        claudeSessionUsed = try container.decodeIfPresent(Bool.self, forKey: .claudeSessionUsed) ?? false
        createdAt = try container.decode(Date.self, forKey: .createdAt)
        lastActivity = try container.decodeIfPresent(Date.self, forKey: .lastActivity) ?? createdAt
    }

    /// Come avviare Claude: nuova sessione con l'id di Cortex, ripresa per id o «l'ultima».
    var claudeLaunch: TerminalCommandBuilder.ClaudeLaunch {
        guard let claudeSessionID else { return .continueLatest }
        return claudeSessionUsed ? .resume(claudeSessionID) : .new(claudeSessionID)
    }

    static func defaultTitle(for program: TerminalProgram, existing: [TerminalRecord]) -> String {
        let count = existing.count { $0.program == program }
        return count == 0 ? program.label : "\(program.label) \(count + 1)"
    }
}

/// Impostazioni del terminale (Impostazioni › Terminale), in `terminal-settings.json`.
struct TerminalSettings: Codable, Equatable, Sendable {
    /// Nome di famiglia; `systemFontName` = SF Mono (font monospaziato di sistema).
    var fontName: String
    var fontSize: Double
    var scrollback: Int
    /// ⌥ come Meta (prefisso ESC). Spento: ⌥ compone i caratteri (@ # [ ] sulla tastiera italiana).
    var optionAsMeta: Bool
    /// Vuoto = `$SHELL` dell'utente (ripiego /bin/zsh).
    var shellPath: String
    /// Programma di «Nuovo terminale».
    var defaultProgram: TerminalProgram

    static let systemFontName = "SF Mono"
    static let fallbackFontName = "Menlo"
    static let defaultFontSize: Double = 13
    static let fontSizeRange: ClosedRange<Double> = 8...36
    static let scrollbackRange: ClosedRange<Int> = 1_000...100_000

    init(
        fontName: String = TerminalSettings.systemFontName,
        fontSize: Double = TerminalSettings.defaultFontSize,
        scrollback: Int = 10_000,
        optionAsMeta: Bool = false,
        shellPath: String = "",
        defaultProgram: TerminalProgram = .shell
    ) {
        self.fontName = fontName
        self.fontSize = fontSize
        self.scrollback = scrollback
        self.optionAsMeta = optionAsMeta
        self.shellPath = shellPath
        self.defaultProgram = defaultProgram
    }

    private enum CodingKeys: String, CodingKey {
        case fontName, fontSize, scrollback, optionAsMeta, shellPath, defaultProgram
    }

    /// Chiavi mancanti o valori fuori scala = predefiniti (file scritto a mano o più vecchio).
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let fallback = TerminalSettings()
        fontName = (try? container.decodeIfPresent(String.self, forKey: .fontName)).flatMap { $0?.isEmpty == false ? $0 : nil } ?? fallback.fontName
        fontSize = (try? container.decodeIfPresent(Double.self, forKey: .fontSize)) ?? fallback.fontSize
        scrollback = (try? container.decodeIfPresent(Int.self, forKey: .scrollback)) ?? fallback.scrollback
        optionAsMeta = (try? container.decodeIfPresent(Bool.self, forKey: .optionAsMeta)) ?? fallback.optionAsMeta
        shellPath = (try? container.decodeIfPresent(String.self, forKey: .shellPath)) ?? fallback.shellPath
        defaultProgram = (try? container.decodeIfPresent(TerminalProgram.self, forKey: .defaultProgram)) ?? fallback.defaultProgram
        self = normalized
    }

    /// Dimensione e scrollback dentro le scale ammesse.
    var normalized: TerminalSettings {
        var copy = self
        copy.fontSize = min(max(fontSize.rounded(), Self.fontSizeRange.lowerBound), Self.fontSizeRange.upperBound)
        copy.scrollback = min(max(scrollback, Self.scrollbackRange.lowerBound), Self.scrollbackRange.upperBound)
        return copy
    }

    /// ⌘+ / ⌘− / ⌘0.
    func zoomed(_ step: Int) -> TerminalSettings {
        var copy = self
        copy.fontSize = step == 0 ? Self.defaultFontSize : fontSize + Double(step)
        return copy.normalized
    }
}
