import Foundation

/// Modalità della chat: quali strumenti ha Claude. Solo opzioni sicure, mai
/// `bypassPermissions`. Verificato a mano con Claude Code 2.1.332 in /tmp (30/11/2026): in `-p`
/// la modalità `default` nega le scritture non autorizzate (`permission_denials` nel `result`),
/// `plan` non modifica il progetto ma scriverebbe il piano in ~/.claude/plans (per questo anche lì
/// gli strumenti di modifica sono esclusi), `acceptEdits` scrive nella cartella di lavoro.
/// `--tools` (elenco chiuso) e `--setting-sources user` (niente impostazioni né hook del
/// repository) verificati nella stessa prova: un hook `SessionStart` del progetto non parte.
enum ChatMode: String, Codable, CaseIterable, Identifiable, Sendable {
    /// `default` con i soli strumenti di lettura: il predefinito.
    case readOnly
    /// `plan`: propone senza modificare.
    case plan
    /// `acceptEdits` con Edit e Write: modifica i file dello spazio di lavoro.
    case edit

    var id: String { rawValue }

    var label: String {
        switch self {
        case .readOnly: "Sola lettura"
        case .plan: "Proponi (plan)"
        case .edit: "Modifica"
        }
    }

    var shortLabel: String {
        switch self {
        case .readOnly: "Lettura"
        case .plan: "Plan"
        case .edit: "Modifica"
        }
    }

    var systemImage: String {
        switch self {
        case .readOnly: "eye"
        case .plan: "list.bullet.clipboard"
        case .edit: "pencil"
        }
    }

    var permissionMode: String {
        switch self {
        case .readOnly: "default"
        case .plan: "plan"
        case .edit: "acceptEdits"
        }
    }

    var writes: Bool { self == .edit }

    /// Strumenti disponibili (`--tools`, elenco chiuso: gli altri non esistono per Claude),
    /// pre-approvati (`--allowedTools`) ed esclusi (`--disallowedTools`, per sicurezza in più).
    var tools: [String] {
        switch self {
        case .readOnly, .plan: ["Read", "Glob", "Grep"]
        case .edit: ["Read", "Glob", "Grep", "Edit", "Write"]
        }
    }

    var disallowedTools: [String] {
        switch self {
        case .readOnly, .plan: ["Edit", "Write", "MultiEdit", "NotebookEdit", "Bash"]
        case .edit: ["MultiEdit", "NotebookEdit", "Bash"]
        }
    }

    var toolArguments: [String] {
        [
            "--tools", tools.joined(separator: ","),
            "--allowedTools", tools.joined(separator: " "),
            "--disallowedTools", disallowedTools.joined(separator: " "),
        ]
    }
}

/// Dove lavora la chat: la cartella del progetto o il worktree di una sessione aperta.
struct ChatWorkspace: Codable, Hashable, Sendable {
    /// `nil` = cartella principale del progetto.
    var sessionID: UUID?
    /// Percorso del worktree (per mostrarlo anche se la sessione non c'è più).
    var path: String?
    /// Titolo della sessione al momento della scelta.
    var title: String?

    static let main = ChatWorkspace()

    var isMain: Bool { sessionID == nil }

    static func session(_ session: WorktreeSession) -> ChatWorkspace {
        ChatWorkspace(sessionID: session.id, path: session.worktreePath, title: session.title)
    }

    var label: String {
        isMain ? "Cartella principale" : (title ?? "Worktree")
    }
}

/// Chat di progetto con Claude Code. Persistita in `conversations/<projectID>.json`.
struct Conversation: Identifiable, Hashable, Sendable, Codable {
    struct Message: Identifiable, Hashable, Sendable, Codable {
        enum Role: String, Hashable, Sendable, Codable {
            case user
            case assistant
            case system
            case tool

            var label: String {
                switch self {
                case .user: "Tu"
                case .assistant: "Claude"
                case .system: "Sistema"
                case .tool: "Strumento"
                }
            }
        }

        enum Status: String, Hashable, Sendable, Codable {
            case streaming
            case complete
            case interrupted
            case error
        }

        /// Uno strumento usato da Claude: riga compatta, risultato espandibile.
        struct Tool: Hashable, Sendable, Codable {
            var id: String
            var name: String
            /// «Package.swift», «git status», un pattern…
            var summary: String
            /// `nil` finché non arriva il risultato.
            var isError: Bool?
            /// Prime righe del risultato, troncate.
            var resultPreview: String?
            /// Negato per i permessi o inesistente (riga «negato», non «errore»).
            var denial: ChatPermissionDenial.Kind?
        }

        /// Messaggio di sistema rosso: errore del turno.
        struct Failure: Hashable, Sendable, Codable {
            var lines: [String]
            var hint: String?
            var kind: ChatFailureKind
        }

        let id: UUID
        var role: Role
        var text: String
        var date: Date
        var status: Status
        var tool: Tool?
        var failure: Failure?
        /// Riquadro dei permessi negati nel turno (messaggio di sistema).
        var permissionNotice: PermissionNotice?

        init(id: UUID = UUID(), role: Role, text: String, date: Date, status: Status = .complete, tool: Tool? = nil, failure: Failure? = nil, permissionNotice: PermissionNotice? = nil) {
            self.id = id
            self.role = role
            self.text = text
            self.date = date
            self.status = status
            self.tool = tool
            self.failure = failure
            self.permissionNotice = permissionNotice
        }

        /// Anteprima di una riga per l'elenco.
        var previewText: String {
            if let tool { return "\(tool.name) · \(tool.summary)" }
            return text.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        }
    }

    let id: UUID
    let projectID: UUID
    var title: String
    /// Generato da Cortex al primo messaggio, confermato dal `session_id` di Claude.
    var claudeSessionID: String?
    /// La sessione esiste per Claude (è arrivato l'evento iniziale): i messaggi successivi usano `--resume`.
    var sessionStarted: Bool
    var createdAt: Date
    var updatedAt: Date
    var mode: ChatMode
    var workspace: ChatWorkspace
    /// Permessi extra (Bash, server MCP del progetto, MCP): copiati dai predefiniti del progetto
    /// alla creazione, poi indipendenti. Assenti nei file precedenti = tutto spento.
    var permissions: ChatPermissions
    /// Server MCP visti da Claude in questa chat (`system/init`): servono a «MCP: tutti».
    var knownMCPServers: [String]
    /// Modello riportato da Claude nell'ultimo turno.
    var model: String?
    /// Cartella dell'ultimo turno: se cambia, il messaggio successivo lo dice a Claude.
    var lastTurnDirectory: String?
    var messages: [Message]

    init(
        id: UUID = UUID(),
        projectID: UUID,
        title: String,
        createdAt: Date = .now,
        mode: ChatMode = .readOnly,
        workspace: ChatWorkspace = .main,
        permissions: ChatPermissions = .safe,
        messages: [Message] = []
    ) {
        self.id = id
        self.projectID = projectID
        self.title = title
        claudeSessionID = nil
        sessionStarted = false
        self.createdAt = createdAt
        updatedAt = createdAt
        self.mode = mode
        self.workspace = workspace
        self.permissions = permissions
        knownMCPServers = []
        model = nil
        lastTurnDirectory = nil
        self.messages = messages
    }

    private enum CodingKeys: String, CodingKey {
        case id, projectID, title, claudeSessionID, sessionStarted, createdAt, updatedAt, mode, workspace, permissions, knownMCPServers, model, lastTurnDirectory, messages
    }

    /// Spazio di lavoro e modalità sono facoltativi (file scritti prima: cartella principale, sola lettura).
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(UUID.self, forKey: .id)
        projectID = try container.decode(UUID.self, forKey: .projectID)
        title = try container.decode(String.self, forKey: .title)
        claudeSessionID = try container.decodeIfPresent(String.self, forKey: .claudeSessionID)
        sessionStarted = try container.decodeIfPresent(Bool.self, forKey: .sessionStarted) ?? false
        createdAt = try container.decode(Date.self, forKey: .createdAt)
        updatedAt = try container.decodeIfPresent(Date.self, forKey: .updatedAt) ?? createdAt
        mode = (try? container.decodeIfPresent(ChatMode.self, forKey: .mode)) ?? .readOnly
        workspace = try container.decodeIfPresent(ChatWorkspace.self, forKey: .workspace) ?? .main
        permissions = (try? container.decodeIfPresent(ChatPermissions.self, forKey: .permissions)) ?? .safe
        knownMCPServers = (try? container.decodeIfPresent([String].self, forKey: .knownMCPServers)) ?? []
        model = try container.decodeIfPresent(String.self, forKey: .model)
        lastTurnDirectory = try container.decodeIfPresent(String.self, forKey: .lastTurnDirectory)
        messages = try container.decodeIfPresent([Message].self, forKey: .messages) ?? []
    }

    var lastMessage: Message? { messages.last }

    /// Ultimo messaggio dell'utente (quello che «Riprova» rilancia).
    var lastUserMessage: Message? { messages.last { $0.role == .user } }

    static let titleLength = 50

    /// Titolo dai primi caratteri del primo messaggio, su una riga.
    static func title(from text: String) -> String {
        let line = text.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
        guard !line.isEmpty else { return defaultTitle }
        return line.count > titleLength ? String(line.prefix(titleLength - 1)).trimmingCharacters(in: .whitespaces) + "…" : line
    }

    static let defaultTitle = "Nuova conversazione"
}
