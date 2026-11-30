import Foundation
import Observation

/// Applica gli eventi di un turno ai messaggi. Puro: lavora sempre in coda alla cronologia
/// (i turni precedenti sono già completi e non si toccano).
enum ChatTranscript {
    /// - Returns: `true` se un messaggio si è completato (momento di salvare).
    @discardableResult
    static func apply(_ event: ChatEvent, to messages: inout [Conversation.Message], now: Date) -> Bool {
        switch event {
        case .textDelta(let text):
            if let last = messages.indices.last, messages[last].role == .assistant, messages[last].status == .streaming {
                messages[last].text += text
            } else {
                messages.append(.init(role: .assistant, text: text, date: now, status: .streaming))
            }
            return false

        case .assistantText(let text):
            // Il blocco completo riconcilia (e sostituisce) il testo arrivato coi delta.
            if let last = messages.indices.last, messages[last].role == .assistant, messages[last].status == .streaming {
                messages[last].text = text
                messages[last].status = .complete
            } else if !text.isEmpty {
                messages.append(.init(role: .assistant, text: text, date: now))
            }
            return true

        case .toolStarted(let id, let name):
            completeStreamingText(&messages)
            if toolIndex(id, in: messages) == nil {
                messages.append(.init(role: .tool, text: "", date: now, status: .streaming, tool: .init(id: id, name: name, summary: "")))
            }
            return false

        case .toolInput(let id, let name, let summary):
            completeStreamingText(&messages)
            if let index = toolIndex(id, in: messages) {
                messages[index].tool?.name = name
                messages[index].tool?.summary = summary
            } else {
                messages.append(.init(role: .tool, text: "", date: now, status: .streaming, tool: .init(id: id, name: name, summary: summary)))
            }
            return false

        case .toolResult(let id, let isError, let preview):
            guard let index = toolIndex(id, in: messages) else { return false }
            messages[index].tool?.isError = isError
            messages[index].tool?.resultPreview = preview
            messages[index].status = isError ? .error : .complete
            return true

        case .toolDenied(let id):
            return markDenied(id, kind: .denied, in: &messages)

        case .toolUnavailable(let id, _):
            return markDenied(id, kind: .unavailable, in: &messages)

        case .permissionDenials(let denials):
            // Riconcilia per tool_use_id: la riga dello strumento diventa «negato».
            var changed = false
            for denial in denials where !denial.toolUseID.isEmpty {
                if markDenied(denial.toolUseID, kind: denial.kind, in: &messages) { changed = true }
            }
            return changed

        case .sessionStarted, .mcpServers, .rateLimited, .result:
            return false
        }
    }

    private static func markDenied(_ id: String, kind: ChatPermissionDenial.Kind, in messages: inout [Conversation.Message]) -> Bool {
        guard let index = toolIndex(id, in: messages) else { return false }
        if messages[index].tool?.denial == .unavailable, kind == .denied { return false }
        messages[index].tool?.denial = kind
        messages[index].tool?.isError = true
        messages[index].status = .error
        return true
    }

    /// Rifiuti del turno: quelli del `result` più gli strumenti inesistenti visti nelle righe
    /// strumento nuove, una volta ciascuno.
    static func denials(result: [ChatPermissionDenial], newMessages: [Conversation.Message]) -> [ChatPermissionDenial] {
        var denials: [ChatPermissionDenial] = []
        var seen = Set<String>()
        for denial in result where seen.insert(denial.id).inserted { denials.append(denial) }
        for message in newMessages {
            guard let tool = message.tool, tool.denial == .unavailable, seen.insert(tool.id).inserted else { continue }
            denials.append(ChatPermissionDenial(toolName: tool.name, toolUseID: tool.id, detail: tool.name, kind: .unavailable))
        }
        return denials
    }

    /// A fine turno: ciò che era ancora in corso diventa completo (o interrotto).
    static func finishTurn(_ messages: inout [Conversation.Message], interrupted: Bool) {
        for index in messages.indices where messages[index].status == .streaming {
            // Uno strumento senza risultato non è mai «completo».
            messages[index].status = interrupted || messages[index].role == .tool ? .interrupted : .complete
        }
    }

    private static func completeStreamingText(_ messages: inout [Conversation.Message]) {
        if let last = messages.indices.last, messages[last].role == .assistant, messages[last].status == .streaming {
            messages[last].status = .complete
        }
    }

    private static func toolIndex(_ id: String, in messages: [Conversation.Message]) -> Int? {
        messages.lastIndex { $0.tool?.id == id }
    }
}

/// Chat di progetto con Claude Code: conversazioni per progetto (caricate alla prima apertura
/// del progetto, salvate in `conversations/<projectID>.json`), turni in corso, blocco di
/// scrittura. Un turno per conversazione; conversazioni diverse girano in parallelo.
@Observable
@MainActor
final class ConversationStore {
    private(set) var conversationsByProject: [UUID: [Conversation]] = [:]
    /// Conversazioni con un turno in corso.
    private(set) var activeTurns: Set<UUID> = []
    /// Avvisi di caricamento per progetto (file corrotto rinominato…).
    private(set) var warnings: [UUID: String] = [:]
    var lastError: String?

    let editLock: WorkspaceEditLock
    /// Permessi predefiniti per progetto (`chat-permissions.json` accanto alle conversazioni).
    let permissionDefaults: ChatPermissionDefaults
    @ObservationIgnored let directory: URL
    @ObservationIgnored private let agents: AgentStore?
    @ObservationIgnored private let sessions: SessionStore?
    @ObservationIgnored private let killTimeout: Duration
    @ObservationIgnored private let drainTimeout: Duration
    @ObservationIgnored private let flushInterval: Duration
    @ObservationIgnored private var runners: [UUID: ClaudeChatRunner] = [:]
    /// Testo arrivato coi delta e non ancora mostrato (al massimo ~30 aggiornamenti al secondo).
    @ObservationIgnored private var pendingText: [UUID: String] = [:]
    @ObservationIgnored private var flushTask: Task<Void, Never>?
    @ObservationIgnored private var turnWaiters: [UUID: [CheckedContinuation<Void, Never>]] = [:]
    @ObservationIgnored private var stopWaiters: [CheckedContinuation<Void, Never>] = []
    /// Scritture del file (per i test: nessuna scrittura per delta).
    @ObservationIgnored private(set) var saveCount = 0

    static let fileVersion = 1

    struct StoredFile: Codable {
        var version: Int
        var projectID: UUID
        var conversations: [Conversation]
    }

    init(
        directory: URL = SessionStore.defaultDirectory,
        agents: AgentStore? = nil,
        sessions: SessionStore? = nil,
        editLock: WorkspaceEditLock? = nil,
        killTimeout: Duration = .seconds(5),
        drainTimeout: Duration = .seconds(2),
        flushInterval: Duration = .milliseconds(33)
    ) {
        self.directory = directory.appendingPathComponent("conversations", isDirectory: true)
        permissionDefaults = ChatPermissionDefaults(directory: directory)
        self.agents = agents
        self.sessions = sessions
        self.editLock = editLock ?? WorkspaceEditLock(sessions: sessions)
        self.killTimeout = killTimeout
        self.drainTimeout = drainTimeout
        self.flushInterval = flushInterval
    }

    // MARK: - Query

    func conversations(for projectID: UUID) -> [Conversation] {
        (conversationsByProject[projectID] ?? []).sorted { ($0.updatedAt, $0.id.uuidString) > ($1.updatedAt, $1.id.uuidString) }
    }

    func conversation(id: UUID) -> Conversation? {
        for list in conversationsByProject.values {
            if let found = list.first(where: { $0.id == id }) { return found }
        }
        return nil
    }

    func isActive(_ id: UUID) -> Bool { activeTurns.contains(id) }

    var hasActiveTurns: Bool { !activeTurns.isEmpty }

    /// Turni in corso del progetto, per la riga di stato della sidebar.
    func status(for projectID: UUID) -> ProjectStatus {
        ProjectStatus(waiting: 0, running: (conversationsByProject[projectID] ?? []).count { activeTurns.contains($0.id) })
    }

    func fileURL(for projectID: UUID) -> URL {
        directory.appendingPathComponent("\(projectID.uuidString).json")
    }

    /// Cartella in cui gira Claude per la conversazione.
    func workingPath(of conversation: Conversation, project: Project) -> String {
        conversation.workspace.path.flatMap { conversation.workspace.isMain ? nil : $0 } ?? project.rootPath
    }

    /// Spazi di lavoro scegliibili: la cartella principale e i worktree delle sessioni aperte.
    func availableWorkspaces(for project: Project) -> [ChatWorkspace] {
        let worktrees = (sessions?.sessions(for: project.id) ?? [])
            .filter { $0.status != .completed && FileManager.default.fileExists(atPath: $0.worktreePath) }
            .map(ChatWorkspace.session)
        return [.main] + worktrees
    }

    /// Server MCP noti per «MCP: tutti»: visti da Claude in questa chat o nelle altre del
    /// progetto, più quelli del `.mcp.json` dello spazio di lavoro se le impostazioni del
    /// progetto sono caricate.
    func knownMCPServers(for conversation: Conversation, directory: String) -> [String] {
        var servers = conversation.knownMCPServers
        for other in conversationsByProject[conversation.projectID] ?? [] where other.id != conversation.id {
            servers += other.knownMCPServers
        }
        if conversation.permissions.projectServers { servers += ChatPermissionRule.projectMCPServers(in: directory) }
        var seen = Set<String>()
        return servers.filter { seen.insert($0).inserted }
    }

    /// Proposte per i rifiuti di un riquadro, dallo stato attuale della chat.
    func suggestions(for notice: PermissionNotice, in conversation: Conversation, project: Project) -> [ChatPermissionSuggestion] {
        let directory = workingPath(of: conversation, project: project)
        // Il disco (.mcp.json) si legge solo se serve: il riquadro si ridisegna spesso.
        let hasMCP = notice.denials.contains { $0.toolName.hasPrefix("mcp__") }
        let known = hasMCP ? knownMCPServers(for: conversation, directory: directory) : []
        let declared = notice.denials.contains { $0.kind == .unavailable } ? ChatPermissionRule.projectMCPServers(in: directory) : []
        return notice.denials.map {
            ChatPermissionAdvisor.suggestion(for: $0, permissions: conversation.permissions, mode: conversation.mode, knownServers: known, projectServersDeclared: declared)
        }
    }

    /// Detentore del blocco di scrittura dello spazio della conversazione.
    func writeHolder(for conversation: Conversation, project: Project) -> WorkspaceEditLock.Holder? {
        editLock.holder(for: workingPath(of: conversation, project: project))
    }

    // MARK: - Persistenza

    /// Carica le conversazioni del progetto (una volta). File mancante = nessuna conversazione;
    /// corrotto o di una versione sconosciuta = messo da parte, si riparte vuoti con un avviso.
    func ensureLoaded(_ projectID: UUID) {
        guard conversationsByProject[projectID] == nil else { return }
        conversationsByProject[projectID] = load(projectID)
    }

    private func load(_ projectID: UUID) -> [Conversation] {
        let url = fileURL(for: projectID)
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: url.path) else { return [] }
        let stamp = Int(Date().timeIntervalSince1970)
        do {
            let data = try Data(contentsOf: url)
            let decoder = JSONDecoder()
            decoder.dateDecodingStrategy = .iso8601
            struct VersionOnly: Decodable { var version: Int }
            let version = try decoder.decode(VersionOnly.self, from: data).version
            guard version <= Self.fileVersion else {
                let backup = url.deletingLastPathComponent().appendingPathComponent("\(projectID.uuidString).v\(version)-\(stamp).bak.json")
                try? fileManager.moveItem(at: url, to: backup)
                warnings[projectID] = "Le conversazioni sono state scritte da una versione più recente di Cortex: il file è stato messo da parte in \(backup.lastPathComponent)."
                return []
            }
            let stored = try decoder.decode(StoredFile.self, from: data)
            // Nessun processo sopravvive all'uscita: ciò che era in corso è stato interrotto.
            return stored.conversations.map { conversation in
                var conversation = conversation
                ChatTranscript.finishTurn(&conversation.messages, interrupted: true)
                return conversation
            }
        } catch {
            let backup = url.deletingLastPathComponent().appendingPathComponent("\(projectID.uuidString).corrotto-\(stamp).json")
            try? fileManager.moveItem(at: url, to: backup)
            warnings[projectID] = "Il file delle conversazioni non era leggibile ed è stato rinominato in \(backup.lastPathComponent)."
            return []
        }
    }

    /// Scrittura atomica, ordine stabile (per data di creazione, poi id), date ISO 8601.
    private func save(_ projectID: UUID) {
        guard let list = conversationsByProject[projectID] else { return }
        do {
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            encoder.dateEncodingStrategy = .iso8601
            let sorted = list.sorted { ($0.createdAt, $0.id.uuidString) < ($1.createdAt, $1.id.uuidString) }
            try encoder.encode(StoredFile(version: Self.fileVersion, projectID: projectID, conversations: sorted))
                .write(to: fileURL(for: projectID), options: .atomic)
            saveCount += 1
        } catch {
            lastError = "Impossibile salvare le conversazioni: \(error.localizedDescription)"
        }
    }

    private func dismissWarning(_ projectID: UUID) {
        warnings[projectID] = nil
    }

    func clearWarning(for projectID: UUID) { dismissWarning(projectID) }

    // MARK: - Modifiche

    private func mutate(_ id: UUID, save shouldSave: Bool = true, _ body: (inout Conversation) -> Void) {
        for (projectID, list) in conversationsByProject {
            guard let index = list.firstIndex(where: { $0.id == id }) else { continue }
            body(&conversationsByProject[projectID]![index])
            if shouldSave { save(projectID) }
            return
        }
    }

    /// Nuova conversazione (cartella principale, modalità iniziale dalle impostazioni; sulla
    /// cartella principale mai con la scrittura).
    @discardableResult
    func create(in project: Project, workspace: ChatWorkspace = .main) -> Conversation {
        ensureLoaded(project.id)
        var mode = agents?.chatSettings.defaultMode ?? .readOnly
        if mode.writes && workspace.isMain { mode = .readOnly }
        let conversation = Conversation(
            projectID: project.id, title: Conversation.defaultTitle, mode: mode, workspace: workspace,
            permissions: permissionDefaults.permissions(for: project.id)
        )
        conversationsByProject[project.id, default: []].append(conversation)
        save(project.id)
        return conversation
    }

    func rename(_ id: UUID, to title: String) {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        mutate(id) { $0.title = trimmed }
    }

    /// Testo della conferma di eliminazione.
    func deletionMessage(for id: UUID) -> String {
        let running = activeTurns.contains(id) ? " Claude sta rispondendo: il turno verrà fermato." : ""
        return "La cronologia di questa chat verrà cancellata da Cortex. La sessione di Claude Code resta sul Mac.\(running)"
    }

    /// Elimina (dopo la conferma dell'utente): ferma il turno, rilascia il blocco, salva.
    func delete(_ id: UUID) {
        runners[id]?.stop()
        editLock.release(chatID: id)
        pendingText[id] = nil
        for (projectID, list) in conversationsByProject where list.contains(where: { $0.id == id }) {
            conversationsByProject[projectID]?.removeAll { $0.id == id }
            save(projectID)
        }
    }

    /// Cambia modalità. La scrittura sulla cartella principale richiede la conferma esplicita.
    /// Un turno in corso viene fermato (il blocco si rilascia all'uscita del processo).
    /// - Returns: `false` se non cambiata (manca la conferma).
    @discardableResult
    func setMode(_ mode: ChatMode, for id: UUID, confirmingMainFolderWrite: Bool = false) -> Bool {
        guard let conversation = conversation(id: id), conversation.mode != mode else { return true }
        if mode.writes && conversation.workspace.isMain && !confirmingMainFolderWrite { return false }
        runners[id]?.stop()
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) { $0.mode = mode }
        return true
    }

    /// Cambia i permessi extra (Bash, server MCP del progetto, MCP). Come modalità e spazio: un
    /// turno in corso viene fermato. Bash completo e le impostazioni del progetto richiedono la
    /// conferma nell'interfaccia; regole non valide non si salvano.
    /// - Returns: i problemi (vuoto = salvati).
    @discardableResult
    func setPermissions(_ permissions: ChatPermissions, for id: UUID) -> [String] {
        let issues = permissions.issues
        guard issues.isEmpty else { return issues }
        guard let conversation = conversation(id: id), conversation.permissions != permissions else { return [] }
        runners[id]?.stop()
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) {
            $0.permissions = permissions
            let summary = permissions.hasExtras ? permissions.summary : "nessun permesso extra"
            $0.messages.append(.init(role: .system, text: "Permessi della chat: \(summary).", date: .now))
            $0.updatedAt = .now
        }
        return []
    }

    /// «Usa i predefiniti del progetto».
    @discardableResult
    func applyProjectDefaults(to id: UUID) -> [String] {
        guard let conversation = conversation(id: id) else { return [] }
        return setPermissions(permissionDefaults.permissions(for: conversation.projectID), for: id)
    }

    /// Cosa si può consentire da un riquadro dei rifiuti.
    enum PermissionGrant: Hashable, Sendable {
        case rule(String)
        case projectServers
        case editMode

        var label: String {
            switch self {
            case .rule(let rule): rule
            case .projectServers: "Server MCP del progetto"
            case .editMode: "Modifica"
            }
        }
    }

    /// «Consenti …»: aggiunge le regole (e/o le impostazioni del progetto, la modalità Modifica)
    /// alla chat e, con `inProject`, ai predefiniti del progetto. Le conferme (Bash, server del
    /// progetto, scrittura sulla cartella principale) le chiede l'interfaccia prima.
    /// - Returns: i problemi (vuoto = aggiunti).
    @discardableResult
    func grant(_ grants: [PermissionGrant], notice messageID: UUID, in id: UUID, inProject: Bool = false) -> [String] {
        guard let conversation = conversation(id: id), !grants.isEmpty else { return [] }
        var permissions = conversation.permissions
        var rules: [String] = []
        for grant in grants {
            switch grant {
            case .rule(let rule):
                let rule = rule.trimmingCharacters(in: .whitespaces)
                if let issue = ChatPermissionRule.issue(rule) { return ["\(rule): \(issue)"] }
                rules.append(rule)
                permissions = permissions.adding(rule)
            case .projectServers:
                permissions.projectServers = true
            case .editMode:
                break
            }
        }
        let issues = permissions.issues
        guard issues.isEmpty else { return issues }
        runners[id]?.stop()
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) {
            $0.permissions = permissions
            if grants.contains(.editMode) { $0.mode = .edit }
            if let index = $0.messages.firstIndex(where: { $0.id == messageID }), $0.messages[index].permissionNotice != nil {
                $0.messages[index].permissionNotice?.state = .allowed
                for grant in grants where !($0.messages[index].permissionNotice?.added.contains(grant.label) ?? true) {
                    $0.messages[index].permissionNotice?.added.append(grant.label)
                }
            }
            $0.updatedAt = .now
        }
        if inProject {
            permissionDefaults.add(rules: rules, projectServers: grants.contains(.projectServers), for: conversation.projectID)
        }
        return []
    }

    /// «Ignora».
    func dismissNotice(_ messageID: UUID, in id: UUID) {
        mutate(id) {
            guard let index = $0.messages.firstIndex(where: { $0.id == messageID }) else { return }
            $0.messages[index].permissionNotice?.state = .dismissed
        }
    }

    /// «Rimanda l'ultimo messaggio» dopo aver consentito: stessa conversazione (`--resume`), il
    /// messaggio non si ripete nella cronologia, una nota di sistema dice cosa è stato aggiunto.
    func resendAfterGrant(notice messageID: UUID, in id: UUID, project: Project) async {
        guard !activeTurns.contains(id), let conversation = conversation(id: id),
              let prompt = conversation.lastUserMessage?.text,
              let notice = conversation.messages.first(where: { $0.id == messageID })?.permissionNotice,
              notice.state == .allowed
        else { return }
        let added = notice.added.joined(separator: ", ")
        mutate(id) {
            if let index = $0.messages.firstIndex(where: { $0.id == messageID }) { $0.messages[index].permissionNotice?.state = .resent }
            $0.messages.append(.init(role: .system, text: "Permesso aggiunto: \(added). Rimando l'ultimo messaggio.", date: .now))
            $0.updatedAt = .now
        }
        validateWorkspace(id)
        await launch(id, prompt: "[Nota di Cortex: permessi aggiunti in questa chat: \(added). Riprova la richiesta.]\n\n" + prompt, project: project)
    }

    /// Cambia spazio di lavoro, anche a metà conversazione: la sessione di Claude continua
    /// (`--resume` funziona da un'altra cartella; verificato con Claude Code 2.1.332) e il
    /// messaggio successivo dice a Claude la nuova cartella. La scrittura non passa da uno
    /// spazio all'altro: si torna in sola lettura e Bash si spegne (le regole restano).
    func setWorkspace(_ workspace: ChatWorkspace, for id: UUID) {
        guard let conversation = conversation(id: id), conversation.workspace != workspace else { return }
        runners[id]?.stop()
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) {
            $0.workspace = workspace
            if $0.mode.writes { $0.mode = .readOnly }
            let bash = $0.permissions.writes ? " Bash è stato spento (le regole restano)." : ""
            $0.permissions.bash = .off
            $0.messages.append(.init(role: .system, text: "Spazio di lavoro: \(Self.workspaceDescription(workspace)). Claude continua la stessa conversazione.\(bash)", date: .now))
            $0.updatedAt = .now
        }
    }

    static func workspaceDescription(_ workspace: ChatWorkspace) -> String {
        guard !workspace.isMain else { return "cartella principale del progetto" }
        let path = (workspace.path.map { ($0 as NSString).abbreviatingWithTildeInPath }) ?? ""
        return "worktree «\(workspace.title ?? "sessione")» (\(path))"
    }

    /// Se il worktree scelto non c'è più (sessione scartata, unita o cartella sparita) la chat
    /// torna alla cartella principale, in sola lettura, e lo dice.
    func validateWorkspace(_ id: UUID) {
        guard let conversation = conversation(id: id), let sessionID = conversation.workspace.sessionID,
              !activeTurns.contains(id)
        else { return }
        let session = sessions?.session(id: sessionID)
        let path = session?.worktreePath ?? conversation.workspace.path ?? ""
        let exists = session != nil && session?.status != .completed && FileManager.default.fileExists(atPath: path)
        guard !exists else { return }
        editLock.release(chatID: id)
        mutate(id) {
            $0.messages.append(.init(role: .system, text: "Il worktree «\($0.workspace.title ?? "sessione")» non esiste più: la chat torna alla cartella principale, in sola lettura.", date: .now))
            $0.workspace = .main
            if $0.mode.writes { $0.mode = .readOnly }
            $0.permissions.bash = .off
        }
    }

    // MARK: - Turni

    enum SendError: LocalizedError, Equatable {
        case busy
        case empty
        case missing

        var errorDescription: String? {
            switch self {
            case .busy: "Claude sta già rispondendo in questa chat."
            case .empty: "Scrivi un messaggio."
            case .missing: "Conversazione non trovata."
            }
        }
    }

    /// Perché non si può inviare (`nil` = si può).
    func sendUnavailableReason(_ id: UUID, project: Project) -> String? {
        if activeTurns.contains(id) { return "Claude sta rispondendo: aspetta o fermalo." }
        if !project.folderExists { return "La cartella del progetto non esiste più." }
        return nil
    }

    /// Invia un messaggio: lo aggiunge alla cronologia e lancia il turno.
    func send(_ text: String, in id: UUID, project: Project) async throws {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { throw SendError.empty }
        guard !activeTurns.contains(id) else { throw SendError.busy }
        guard conversation(id: id) != nil else { throw SendError.missing }
        validateWorkspace(id)
        mutate(id) {
            if !$0.messages.contains(where: { $0.role == .user }), $0.title == Conversation.defaultTitle {
                $0.title = Conversation.title(from: trimmed)
            }
            $0.messages.append(.init(role: .user, text: trimmed, date: .now))
            $0.updatedAt = .now
        }
        await launch(id, prompt: trimmed, project: project)
    }

    /// «Riprova»: rilancia l'ultimo messaggio dell'utente senza duplicarlo (via l'errore).
    func retry(_ id: UUID, project: Project) async {
        guard !activeTurns.contains(id), let prompt = conversation(id: id)?.lastUserMessage?.text else { return }
        mutate(id) { conversation in
            while let last = conversation.messages.last, last.failure != nil { conversation.messages.removeLast() }
        }
        validateWorkspace(id)
        await launch(id, prompt: prompt, project: project)
    }

    /// «Nuova sessione»: riparte senza contesto per Claude (nuovo session id), la cronologia
    /// resta visibile. Con `resend` rilancia l'ultimo messaggio.
    func startNewSession(_ id: UUID, project: Project, resend: Bool = true) async {
        guard !activeTurns.contains(id) else { return }
        mutate(id) { conversation in
            while let last = conversation.messages.last, last.failure != nil { conversation.messages.removeLast() }
            conversation.claudeSessionID = nil
            conversation.sessionStarted = false
            conversation.lastTurnDirectory = nil
            conversation.messages.append(.init(role: .system, text: "Nuova sessione di Claude: i messaggi precedenti restano qui, ma Claude non li ricorda.", date: .now))
        }
        if resend, let prompt = conversation(id: id)?.lastUserMessage?.text {
            await launch(id, prompt: prompt, project: project)
        }
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout; il parziale resta «interrotto».
    func stop(_ id: UUID) {
        runners[id]?.stop()
    }

    private func appendFailure(_ id: UUID, lines: [String], kind: ChatFailureKind, hint: String?) {
        mutate(id) {
            $0.messages.append(.init(role: .system, text: lines.joined(separator: "\n"), date: .now, status: .error, failure: .init(lines: lines, hint: hint, kind: kind)))
            $0.updatedAt = .now
        }
    }

    private func launch(_ id: UUID, prompt: String, project: Project) async {
        guard !activeTurns.contains(id), let conversation = conversation(id: id) else { return }
        activeTurns.insert(id)
        let directory = workingPath(of: conversation, project: project)
        var mode = conversation.mode

        func fail(_ lines: [String], _ kind: ChatFailureKind, _ hint: String?) {
            activeTurns.remove(id)
            editLock.release(chatID: id)
            appendFailure(id, lines: lines, kind: kind, hint: hint)
            resumeWaiters(id)
        }

        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: directory, isDirectory: &isDirectory), isDirectory.boolValue else {
            fail(["La cartella di lavoro non esiste: \(directory)"], .launch, nil)
            return
        }
        guard let agents else {
            fail([AgentError.noRegistry], .launch, nil)
            return
        }
        await agents.ensureDetected()
        // Nel frattempo la conversazione può essere stata eliminata.
        guard let current = self.conversation(id: id) else {
            activeTurns.remove(id)
            resumeWaiters(id)
            return
        }

        // Scrittura (Modifica o Bash): solo col blocco; occupato → questo turno in sola lettura,
        // senza Bash.
        var permissions = current.permissions
        if mode.writes || permissions.writes, let holder = editLock.acquire(path: directory, chatID: id, title: current.title) {
            let withoutBash = permissions.writes ? ", senza Bash" : ""
            if mode.writes { mode = .readOnly }
            permissions.bash = .off
            mutate(id) {
                $0.messages.append(.init(role: .system, text: "La scrittura in questa cartella è occupata \(holder.byDescription): questo turno parte in sola lettura\(withoutBash).", date: .now))
            }
        }

        let sessionID = current.claudeSessionID ?? UUID().uuidString.lowercased()
        let resume = current.sessionStarted
        var message = prompt
        if resume, let previous = current.lastTurnDirectory, Self.normalized(previous) != Self.normalized(directory) {
            message = "[Nota di Cortex: la cartella di lavoro ora è \(directory). Lavora qui.]\n\n" + prompt
        }
        let command: AgentCommand
        do {
            let arguments = try ChatInvocation.arguments(
                prompt: message, sessionID: sessionID, resume: resume, mode: mode, permissions: permissions,
                knownMCPServers: knownMCPServers(for: current, directory: directory), settings: agents.chatSettings
            )
            command = try agents.chatCommand(arguments: arguments, workingDirectory: URL(fileURLWithPath: directory, isDirectory: true))
        } catch let error as AgentStore.LaunchError {
            if case .unavailable = error, agents.detection(for: .claude)?.isAvailable != true {
                fail([error.localizedDescription], .claudeNotFound, AgentFailureHint.claudeNotFound)
            } else {
                fail([error.localizedDescription], .launch, nil)
            }
            return
        } catch {
            fail([error.localizedDescription], .launch, nil)
            return
        }

        let runner = ClaudeChatRunner(command: command, killTimeout: killTimeout, drainTimeout: drainTimeout)
        do {
            try runner.start()
        } catch {
            fail([error.localizedDescription], .launch, nil)
            return
        }
        runners[id] = runner
        mutate(id) {
            $0.claudeSessionID = sessionID
            $0.updatedAt = .now
        }
        let turn = TurnContext(directory: directory, previousMessages: Set((self.conversation(id: id)?.messages ?? []).map(\.id)))
        Task { [weak self] in
            for await item in runner.items {
                self?.handle(item, for: id, turn: turn)
            }
        }
    }

    private enum AgentError {
        static let noRegistry = "Registro degli agenti non disponibile."
    }

    private final class TurnContext {
        let directory: String
        /// Messaggi che c'erano prima del turno (per i rifiuti del turno).
        let previousMessages: Set<UUID>
        init(directory: String, previousMessages: Set<UUID>) {
            self.directory = directory
            self.previousMessages = previousMessages
        }
    }

    private static func normalized(_ path: String) -> String {
        WorkspaceEditLock.key(for: path)
    }

    private func handle(_ item: ChatStreamItem, for id: UUID, turn: TurnContext) {
        switch item {
        case .event(.textDelta(let text)):
            pendingText[id, default: ""] += text
            scheduleFlush()
        case .event(let event):
            flushPendingText()
            apply(event, to: id)
        case .finished(let end):
            flushPendingText()
            finish(id, end: end, turn: turn)
        }
    }

    private func apply(_ event: ChatEvent, to id: UUID) {
        switch event {
        case .sessionStarted(let sessionID, let model, _):
            mutate(id) {
                $0.claudeSessionID = sessionID
                $0.sessionStarted = true
                if let model { $0.model = model }
            }
        case .result(let result):
            if let sessionID = result.sessionID, !result.isError {
                mutate(id, save: false) { $0.claudeSessionID = sessionID }
            }
        case .mcpServers(let servers):
            mutate(id, save: false) { conversation in
                for server in servers where !conversation.knownMCPServers.contains(server) { conversation.knownMCPServers.append(server) }
            }
        default:
            var completed = false
            mutate(id, save: false) { completed = ChatTranscript.apply(event, to: &$0.messages, now: .now) }
            if completed, let projectID = conversation(id: id)?.projectID { save(projectID) }
        }
    }

    /// Coalescenza dei delta: un aggiornamento ogni `flushInterval` al massimo (attesa una
    /// tantum, solo quando c'è testo in sospeso).
    private func scheduleFlush() {
        guard flushTask == nil else { return }
        let interval = flushInterval
        flushTask = Task { [weak self] in
            try? await Task.sleep(for: interval)
            self?.flushTask = nil
            self?.flushPendingText()
        }
    }

    private func flushPendingText() {
        guard !pendingText.isEmpty else { return }
        let pending = pendingText
        pendingText = [:]
        for (id, text) in pending {
            mutate(id, save: false) { ChatTranscript.apply(.textDelta(text), to: &$0.messages, now: .now) }
        }
    }

    private func finish(_ id: UUID, end: ChatRunEnd, turn: TurnContext) {
        runners[id] = nil
        activeTurns.remove(id)
        // Unico punto di rilascio del blocco: qualunque sia l'esito del processo.
        editLock.release(chatID: id)
        mutate(id) {
            ChatTranscript.finishTurn(&$0.messages, interrupted: end.wasStopped || end.failure != nil)
            if end.wasStopped {
                $0.messages.append(.init(role: .system, text: "Interrotto.", date: .now, status: .interrupted))
            }
            if let failure = end.failure {
                $0.messages.append(.init(role: .system, text: failure.lines.joined(separator: "\n"), date: .now, status: .error, failure: failure))
            } else if !end.wasStopped {
                let newMessages = $0.messages.filter { !turn.previousMessages.contains($0.id) }
                let denials = ChatTranscript.denials(result: end.result?.denials ?? [], newMessages: newMessages)
                if !denials.isEmpty {
                    let names = denials.map(\.title).joined(separator: ", ")
                    $0.messages.append(.init(
                        role: .system, text: "Permessi negati: Claude non ha potuto usare \(names).", date: .now,
                        permissionNotice: PermissionNotice(denials: denials)
                    ))
                }
            }
            $0.lastTurnDirectory = turn.directory
            // L'id era già stato usato (la sessione esiste per Claude): d'ora in poi --resume.
            if end.failure?.lines.contains(where: { $0.lowercased().contains("already in use") }) == true { $0.sessionStarted = true }
            $0.updatedAt = .now
        }
        resumeWaiters(id)
        if activeTurns.isEmpty {
            let waiters = stopWaiters
            stopWaiters = []
            waiters.forEach { $0.resume() }
        }
    }

    private func resumeWaiters(_ id: UUID) {
        turnWaiters.removeValue(forKey: id)?.forEach { $0.resume() }
    }

    /// Attende la fine del turno in corso (subito se non ce n'è).
    func waitForTurn(_ id: UUID) async {
        guard activeTurns.contains(id) else { return }
        await withCheckedContinuation { turnWaiters[id, default: []].append($0) }
    }

    /// All'uscita dall'app: ferma tutti i turni e aspetta che i processi escano (al massimo il
    /// timeout del SIGKILL più qualche secondo). Nessun blocco resta tenuto.
    func stopAll() async {
        guard hasActiveTurns else {
            editLock.releaseAll()
            return
        }
        for runner in runners.values { runner.stop() }
        let limit = killTimeout + drainTimeout + .seconds(3)
        let deadline = Task { [weak self] in
            try? await Task.sleep(for: limit)
            guard let self, !Task.isCancelled else { return }
            let waiters = self.stopWaiters
            self.stopWaiters = []
            waiters.forEach { $0.resume() }
        }
        await withCheckedContinuation { continuation in
            if activeTurns.isEmpty { continuation.resume() } else { stopWaiters.append(continuation) }
        }
        deadline.cancel()
        editLock.releaseAll()
    }

    /// Per i test: pid del processo del turno in corso.
    func processIdentifierForTesting(_ id: UUID) -> pid_t? {
        runners[id]?.processIdentifier
    }
}
