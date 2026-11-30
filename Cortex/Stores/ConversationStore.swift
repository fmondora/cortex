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

        case .sessionStarted, .mcpServers, .rateLimited, .apiError, .result:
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

/// Orologio della chat (salvataggio differito e timeout di inattività): continuo nell'app, manuale
/// nei test. Nessun timer periodico: solo attese una tantum.
struct ChatTimer: Sendable {
    var now: @Sendable () -> Duration
    var sleep: @Sendable (Duration) async throws -> Void

    static var continuous: ChatTimer {
        let start = ContinuousClock.now
        return ChatTimer(now: { ContinuousClock.now - start }, sleep: { try await Task.sleep(for: $0) })
    }
}

/// Chat di progetto con Claude Code. Un file per chat e un indice per progetto
/// (`ConversationArchive`): la lista legge solo l'indice, la storia si carica quando si apre una
/// chat o quando serve per un turno. Un turno per chat; chat diverse girano in parallelo, ognuna
/// col suo processo, il suo testo in sospeso e il suo salvataggio differito.
@Observable
@MainActor
final class ConversationStore {
    /// Righe dell'indice per progetto (tutte, archiviate comprese).
    private(set) var summariesByProject: [UUID: [ChatSummary]] = [:]
    /// Chat con la storia in memoria (aperte o con un turno).
    private(set) var loaded: [UUID: Conversation] = [:]
    /// Conversazioni con un turno in corso.
    private(set) var activeTurns: Set<UUID> = []
    /// Turni senza eventi da più del timeout di inattività.
    private(set) var stalledTurns: Set<UUID> = []
    /// Avvisi di caricamento per progetto (file corrotto messo da parte, indice ricostruito…).
    private(set) var warnings: [UUID: String] = [:]
    var lastError: String?

    let editLock: WorkspaceEditLock
    /// Permessi predefiniti per progetto (`chat-permissions.json` accanto alle conversazioni).
    let permissionDefaults: ChatPermissionDefaults
    @ObservationIgnored let directory: URL
    @ObservationIgnored let files: ConversationArchive
    @ObservationIgnored private let agents: AgentStore?
    @ObservationIgnored private let sessions: SessionStore?
    @ObservationIgnored private let killTimeout: Duration
    @ObservationIgnored private let drainTimeout: Duration
    @ObservationIgnored private let flushInterval: Duration
    @ObservationIgnored let saveInterval: Duration
    @ObservationIgnored let timer: ChatTimer
    @ObservationIgnored private var runners: [UUID: ClaudeChatRunner] = [:]
    @ObservationIgnored private var turns: [UUID: TurnContext] = [:]
    /// «Ferma» (o eliminazione, archiviazione…) arrivato prima che il processo partisse.
    @ObservationIgnored private var stopRequested: Set<UUID> = []
    /// Testo arrivato coi delta e non ancora mostrato, per chat (al massimo ~30 aggiornamenti al secondo).
    @ObservationIgnored private var pendingText: [UUID: String] = [:]
    @ObservationIgnored private var flushTask: Task<Void, Never>?
    /// Salvataggi differiti in attesa, uno per chat al massimo.
    @ObservationIgnored private var pendingSaves: [UUID: (token: UUID, task: Task<Void, Never>)] = [:]
    @ObservationIgnored private var writtenIndex: [UUID: [ChatSummary]] = [:]
    @ObservationIgnored private var turnWaiters: [UUID: [CheckedContinuation<Void, Never>]] = [:]
    @ObservationIgnored private var stopWaiters: [CheckedContinuation<Void, Never>] = []
    /// Scritture dei file delle chat (per i test: nessuna scrittura per delta).
    @ObservationIgnored private(set) var saveCount = 0
    /// Per i test: ogni scrittura di una chat, con l'istante dell'orologio e se era differita.
    @ObservationIgnored private(set) var saveRecords: [(chatID: UUID, at: Duration, deferred: Bool)] = []

    /// SIGTERM, poi SIGKILL: «Ferma» termina il gruppo entro 2 s.
    nonisolated static let defaultKillTimeout: Duration = .milliseconds(1_500)
    nonisolated static let defaultSaveInterval: Duration = .seconds(2)

    init(
        directory: URL = SessionStore.defaultDirectory,
        agents: AgentStore? = nil,
        sessions: SessionStore? = nil,
        editLock: WorkspaceEditLock? = nil,
        killTimeout: Duration = ConversationStore.defaultKillTimeout,
        drainTimeout: Duration = .milliseconds(500),
        flushInterval: Duration = .milliseconds(33),
        saveInterval: Duration = ConversationStore.defaultSaveInterval,
        timer: ChatTimer = .continuous
    ) {
        self.directory = directory.appendingPathComponent("conversations", isDirectory: true)
        files = ConversationArchive(root: self.directory)
        permissionDefaults = ChatPermissionDefaults(directory: directory)
        self.agents = agents
        self.sessions = sessions
        self.editLock = editLock ?? WorkspaceEditLock(sessions: sessions)
        self.killTimeout = killTimeout
        self.drainTimeout = drainTimeout
        self.flushInterval = flushInterval
        self.saveInterval = saveInterval
        self.timer = timer
        observeSessions()
    }

    // MARK: - Query

    /// Chat del progetto non archiviate, dalla più recente.
    func conversations(for projectID: UUID) -> [ChatSummary] {
        sorted((summariesByProject[projectID] ?? []).filter { !$0.archived })
    }

    func archivedConversations(for projectID: UUID) -> [ChatSummary] {
        sorted((summariesByProject[projectID] ?? []).filter(\.archived))
    }

    private func sorted(_ list: [ChatSummary]) -> [ChatSummary] {
        list.sorted { ($0.updatedAt, $0.id.uuidString) > ($1.updatedAt, $1.id.uuidString) }
    }

    func summary(id: UUID) -> ChatSummary? {
        for list in summariesByProject.values {
            if let found = list.first(where: { $0.id == id }) { return found }
        }
        return nil
    }

    func projectID(of id: UUID) -> UUID? {
        loaded[id]?.projectID ?? summariesByProject.first { $0.value.contains { $0.id == id } }?.key
    }

    /// La chat con la storia (la carica dal disco se serve). Nelle viste usare
    /// `loadedConversation(id:)` dopo `open(_:)`: niente letture dal disco durante il disegno.
    func conversation(id: UUID) -> Conversation? {
        loaded[id] ?? open(id)
    }

    func loadedConversation(id: UUID) -> Conversation? { loaded[id] }

    func isActive(_ id: UUID) -> Bool { activeTurns.contains(id) }

    func isStalled(_ id: UUID) -> Bool { stalledTurns.contains(id) }

    var hasActiveTurns: Bool { !activeTurns.isEmpty }

    /// Turni in corso del progetto, per la riga di stato della sidebar.
    func status(for projectID: UUID) -> ProjectStatus {
        ProjectStatus(waiting: 0, running: (summariesByProject[projectID] ?? []).count { activeTurns.contains($0.id) })
    }

    func chatFileURL(_ id: UUID) -> URL? {
        projectID(of: id).map { files.chatURL(projectID: $0, chatID: id) }
    }

    func indexURL(for projectID: UUID) -> URL { files.indexURL(projectID) }

    /// Il file unico dei round precedenti (si migra all'apertura del progetto).
    func legacyFileURL(for projectID: UUID) -> URL { files.legacyURL(projectID) }

    /// Cartella in cui gira Claude per la conversazione.
    func workingPath(of conversation: Conversation, project: Project) -> String {
        conversation.workspace.path.flatMap { conversation.workspace.isMain ? nil : $0 } ?? project.rootPath
    }

    /// Il percorso mostrato nell'intestazione: lo stesso passato al processo come cartella.
    func displayedPath(of conversation: Conversation, project: Project) -> String {
        (workingPath(of: conversation, project: project) as NSString).abbreviatingWithTildeInPath
    }

    /// Spazi di lavoro scegliibili: la cartella principale e i worktree delle sessioni aperte.
    func availableWorkspaces(for project: Project) -> [ChatWorkspace] {
        ChatWorkspace.available(for: project, sessions: sessions)
    }

    /// Server MCP noti per «MCP: tutti»: visti da Claude in questa chat o nelle altre del
    /// progetto (dall'indice), più quelli del `.mcp.json` dello spazio di lavoro se le
    /// impostazioni del progetto sono caricate.
    func knownMCPServers(for conversation: Conversation, directory: String) -> [String] {
        var servers = conversation.knownMCPServers
        for other in summariesByProject[conversation.projectID] ?? [] where other.id != conversation.id {
            servers += loaded[other.id]?.knownMCPServers ?? other.knownMCPServers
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

    /// Apre il progetto (una volta): migra il file unico dei round precedenti, legge l'indice
    /// (ricostruito se manca o è illeggibile). La storia delle chat non si legge qui.
    func ensureLoaded(_ projectID: UUID) {
        guard summariesByProject[projectID] == nil else { return }
        if let migration = files.migrateIfNeeded(projectID), let warning = migration.warning {
            addWarning(warning, for: projectID)
        }
        let index = files.loadIndex(projectID)
        index.warnings.forEach { addWarning($0, for: projectID) }
        // Un turno «in corso» nell'indice senza processo: Cortex si è chiuso durante il turno.
        summariesByProject[projectID] = index.chats.map { summary in
            var summary = summary
            if summary.lastTurn == .running, !activeTurns.contains(summary.id) { summary.lastTurn = .interrupted }
            return summary
        }
        writtenIndex[projectID] = index.chats
    }

    /// Carica la storia della chat. Un file illeggibile si mette da parte con un avviso nella
    /// lista e la chat esce dall'indice; le altre non ne risentono.
    @discardableResult
    func open(_ id: UUID) -> Conversation? {
        if let conversation = loaded[id] { return conversation }
        guard let projectID = projectID(of: id) else { return nil }
        switch files.loadChat(projectID: projectID, chatID: id) {
        case .success(var conversation):
            var changed = false
            // L'indice tiene le date al millisecondo, il file della chat al secondo: stessa
            // attività, stesso ordine nella lista.
            if let indexed = summary(id: id), Int(indexed.updatedAt.timeIntervalSince1970) == Int(conversation.updatedAt.timeIntervalSince1970) {
                conversation.updatedAt = indexed.updatedAt
            }
            if conversation.turnActive || conversation.messages.contains(where: { $0.status == .streaming }) {
                // Nessun processo sopravvive all'uscita: ciò che era in corso è stato interrotto.
                ChatTranscript.finishTurn(&conversation.messages, interrupted: true)
                if conversation.turnActive {
                    conversation.messages.append(.init(role: .system, text: "Turno interrotto: Cortex si è chiuso mentre Claude rispondeva. Il testo arrivato fin lì è stato salvato.", date: .now, status: .interrupted))
                    if conversation.lastRun?.endedAt == nil { conversation.lastRun?.endedAt = .now }
                    conversation.turnActive = false
                }
                changed = true
            }
            loaded[id] = conversation
            updateSummary(conversation)
            if changed { saveNow(id) }
            refreshWorkspaceState(id)
            return loaded[id]
        case .failure(let failure):
            switch failure {
            case .corrupt(let backup): addWarning(ConversationArchive.corruptWarning(backup), for: projectID)
            case .newer(_, let backup): addWarning(ConversationArchive.newerWarning(backup), for: projectID)
            case .missing: addWarning("Una chat non aveva più il suo file: è stata tolta dall'elenco.", for: projectID)
            }
            summariesByProject[projectID]?.removeAll { $0.id == id }
            writeIndexIfChanged(projectID)
            return nil
        }
    }

    private func addWarning(_ warning: String, for projectID: UUID) {
        if let current = warnings[projectID], !current.isEmpty {
            guard !current.contains(warning) else { return }
            warnings[projectID] = current + "\n" + warning
        } else {
            warnings[projectID] = warning
        }
    }

    func clearWarning(for projectID: UUID) { warnings[projectID] = nil }

    /// L'indice in memoria segue la chat (stato «in corso» compreso).
    private func updateSummary(_ conversation: Conversation) {
        var summary = conversation.summary
        if activeTurns.contains(conversation.id) { summary.lastTurn = .running }
        var list = summariesByProject[conversation.projectID] ?? []
        if let index = list.firstIndex(where: { $0.id == conversation.id }) {
            guard list[index] != summary else { return }
            list[index] = summary
        } else {
            list.append(summary)
        }
        summariesByProject[conversation.projectID] = list
    }

    /// Scrive subito la chat (e l'indice se cambia), annullando un salvataggio differito.
    private func saveNow(_ id: UUID, deferred: Bool = false) {
        if let pending = pendingSaves.removeValue(forKey: id), !deferred { pending.task.cancel() }
        guard let conversation = loaded[id] else { return }
        do {
            try files.writeChat(conversation)
            saveCount += 1
            saveRecords.append((id, timer.now(), deferred))
        } catch {
            lastError = "Impossibile salvare la chat «\(conversation.title)»: \(error.localizedDescription)"
        }
        writeIndexIfChanged(conversation.projectID)
    }

    /// Salvataggio differito: al massimo una scrittura ogni `saveInterval` per chat. Un'attesa
    /// una tantum, riarmata alla prima modifica dopo la scrittura (nessun timer periodico).
    private func scheduleSave(_ id: UUID) {
        guard pendingSaves[id] == nil else { return }
        let token = UUID()
        let interval = saveInterval
        let sleep = timer.sleep
        let task = Task { [weak self] in
            try? await sleep(interval)
            guard let self, !Task.isCancelled, self.pendingSaves[id]?.token == token else { return }
            self.saveNow(id, deferred: true)
        }
        pendingSaves[id] = (token, task)
    }

    /// Per i test: il salvataggio differito in attesa della chat.
    func pendingSave(for id: UUID) -> Task<Void, Never>? { pendingSaves[id]?.task }

    /// Scrive subito tutto ciò che aspetta (uscita dall'app).
    func flushPendingSaves() {
        flushPendingText()
        for id in Array(pendingSaves.keys) { saveNow(id) }
    }

    private func writeIndexIfChanged(_ projectID: UUID) {
        let current = summariesByProject[projectID] ?? []
        guard writtenIndex[projectID] != current else { return }
        do {
            try files.writeIndex(projectID, current)
            writtenIndex[projectID] = current
        } catch {
            lastError = "Impossibile salvare l'indice delle chat: \(error.localizedDescription)"
        }
    }

    // MARK: - Modifiche

    private enum Save {
        case now
        case deferred
        case none
    }

    /// Modifica sul posto (nessuna copia della storia), poi indice in memoria e salvataggio.
    private func mutate(_ id: UUID, save: Save = .now, _ body: (inout Conversation) -> Void) {
        guard loaded[id] != nil || open(id) != nil, loaded[id] != nil else { return }
        body(&loaded[id]!)
        updateSummary(loaded[id]!)
        switch save {
        case .now: saveNow(id)
        case .deferred: scheduleSave(id)
        case .none: break
        }
    }

    /// Nuova conversazione (cartella principale, modalità iniziale dalle impostazioni; sulla
    /// cartella principale mai con la scrittura). Copia i permessi predefiniti del progetto.
    @discardableResult
    func create(in project: Project, workspace: ChatWorkspace = .main) -> Conversation {
        ensureLoaded(project.id)
        var mode = agents?.chatSettings.defaultMode ?? .readOnly
        if mode.writes && workspace.isMain { mode = .readOnly }
        let conversation = Conversation(
            projectID: project.id, title: Conversation.defaultTitle, mode: mode, workspace: workspace,
            permissions: permissionDefaults.permissions(for: project.id)
        )
        loaded[conversation.id] = conversation
        updateSummary(conversation)
        saveNow(conversation.id)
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

    /// Ferma il turno in corso (anche prima che il processo parta) e rilascia subito il blocco.
    private func interruptTurn(_ id: UUID, reason: String?) {
        guard activeTurns.contains(id) else { return }
        if let reason, let turn = turns[id], turn.interruption == nil { turn.interruption = reason }
        if let runner = runners[id] { runner.stop() } else { stopRequested.insert(id) }
        editLock.release(chatID: id)
    }

    /// Elimina (dopo la conferma dell'utente): ferma il turno, rilascia il blocco, toglie file e voce.
    func delete(_ id: UUID) {
        guard let projectID = projectID(of: id) else { return }
        interruptTurn(id, reason: "Chat eliminata durante il turno.")
        editLock.release(chatID: id)
        pendingText[id] = nil
        pendingSaves.removeValue(forKey: id)?.task.cancel()
        loaded[id] = nil
        summariesByProject[projectID]?.removeAll { $0.id == id }
        files.deleteChat(projectID: projectID, chatID: id)
        writeIndexIfChanged(projectID)
    }

    /// «Archivia»: la chat va nella sezione «Archiviate». Un turno in corso viene fermato e il
    /// blocco rilasciato subito.
    func archive(_ id: UUID) {
        interruptTurn(id, reason: "Turno interrotto: la chat è stata archiviata.")
        mutate(id) {
            $0.archived = true
        }
    }

    /// «Ripristina» dall'archivio.
    func unarchive(_ id: UUID) {
        mutate(id) {
            $0.archived = false
            $0.updatedAt = .now
        }
    }

    /// «Duplica come nuova chat»: stessa storia visibile (senza i riquadri dei permessi), stessi
    /// spazio, modalità e permessi, nuova sessione di Claude; il primo turno antepone il riassunto.
    @discardableResult
    func duplicate(_ id: UUID) -> Conversation? {
        guard let source = conversation(id: id) else { return nil }
        var copy = Conversation(
            projectID: source.projectID, title: Self.copyTitle(source.title), mode: source.mode,
            workspace: source.workspace, permissions: source.permissions,
            messages: source.messages.filter { $0.permissionNotice == nil }.map { message in
                var message = Conversation.Message(id: UUID(), role: message.role, text: message.text, date: message.date, status: message.status, tool: message.tool, failure: message.failure)
                if message.status == .streaming { message.status = .interrupted }
                return message
            }
        )
        copy.knownMCPServers = source.knownMCPServers
        copy.workspaceLost = source.workspaceLost
        copy.resumeSummaryPending = true
        copy.messages.append(.init(role: .system, text: "Duplicata da «\(source.title)». Al primo messaggio Claude parte con una sessione nuova e riceve un riassunto degli ultimi scambi.", date: .now))
        loaded[copy.id] = copy
        updateSummary(copy)
        saveNow(copy.id)
        return copy
    }

    static func copyTitle(_ title: String) -> String {
        title.hasSuffix("(copia)") ? title : "\(title) (copia)"
    }

    /// Cambia modalità. La scrittura sulla cartella principale richiede la conferma esplicita.
    /// Un turno in corso viene fermato (il blocco si rilascia all'uscita del processo).
    /// - Returns: `false` se non cambiata (manca la conferma).
    @discardableResult
    func setMode(_ mode: ChatMode, for id: UUID, confirmingMainFolderWrite: Bool = false) -> Bool {
        guard let conversation = conversation(id: id), conversation.mode != mode else { return true }
        if mode.writes && conversation.workspace.isMain && !confirmingMainFolderWrite { return false }
        stop(id)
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
        stop(id)
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) {
            $0.permissions = permissions
            let summary = permissions.hasExtras ? permissions.summary : "nessun permesso extra"
            $0.messages.append(.init(role: .system, text: "Permessi della chat: \(summary).", date: .now))
            $0.updatedAt = .now
        }
        return []
    }

    /// «Usa i predefiniti del progetto»: l'unico modo in cui i predefiniti cambiano una chat esistente.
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
        stop(id)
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

    /// Il riquadro è il più recente (nessun messaggio dell'utente dopo): «Rimanda» ha senso.
    func isLatestNotice(_ messageID: UUID, in conversation: Conversation) -> Bool {
        guard let index = conversation.messages.firstIndex(where: { $0.id == messageID }) else { return false }
        return !conversation.messages[(index + 1)...].contains { $0.role == .user }
    }

    /// «Consenti» dal riquadro: aggiunge e, se il riquadro è l'ultimo e ora ogni rifiuto è
    /// coperto, rilancia subito l'ultimo messaggio (`--resume`, stesso id di sessione).
    /// - Returns: i problemi (vuoto = aggiunti).
    @discardableResult
    func grantAndResend(_ grants: [PermissionGrant], notice messageID: UUID, in id: UUID, project: Project, inProject: Bool = false) async -> [String] {
        let issues = grant(grants, notice: messageID, in: id, inProject: inProject)
        guard issues.isEmpty, let conversation = conversation(id: id), isLatestNotice(messageID, in: conversation),
              let notice = conversation.messages.first(where: { $0.id == messageID })?.permissionNotice,
              notice.denials.allSatisfy({ PermissionNoticeCoverage.isGranted($0, added: notice.added) })
        else { return issues }
        await waitForTurn(id)
        await resendAfterGrant(notice: messageID, in: id, project: project)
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
        await launch(id, prompt: "[Nota di Cortex: permessi aggiunti in questa chat: \(added). Riprova la richiesta.]\n\n" + prompt, project: project)
    }

    // MARK: - Spazio di lavoro

    /// Cambia spazio di lavoro, anche a metà conversazione: la sessione di Claude continua
    /// (`--resume` funziona da un'altra cartella; verificato con Claude Code 2.1.332, anche da
    /// fuori del repository) e il messaggio successivo dice a Claude la nuova cartella. La
    /// scrittura non passa da uno spazio all'altro: si torna in sola lettura e Bash si spegne.
    func setWorkspace(_ workspace: ChatWorkspace, for id: UUID) {
        guard let conversation = conversation(id: id), conversation.workspace != workspace || conversation.workspaceLost else { return }
        stop(id)
        if !activeTurns.contains(id) { editLock.release(chatID: id) }
        mutate(id) {
            $0.workspace = workspace
            $0.workspaceLost = false
            if $0.mode.writes { $0.mode = .readOnly }
            let bash = $0.permissions.writes ? " Bash è stato spento (le regole restano)." : ""
            $0.permissions.bash = .off
            let readOnly = workspace.isMain ? " in sola lettura" : ""
            $0.messages.append(.init(role: .system, text: "Spazio di lavoro: \(Self.workspaceDescription(workspace))\(readOnly). Claude continua la stessa conversazione.\(bash)", date: .now))
            $0.updatedAt = .now
        }
    }

    nonisolated static func workspaceDescription(_ workspace: ChatWorkspace) -> String {
        guard !workspace.isMain else { return "cartella principale del progetto" }
        let path = (workspace.path.map { ($0 as NSString).abbreviatingWithTildeInPath }) ?? ""
        return "worktree «\(workspace.title ?? "sessione")» (\(path))"
    }

    /// Perché il worktree della chat non è utilizzabile (`nil` = lo è, o è la cartella principale).
    func workspaceIssue(of conversation: Conversation) -> String? {
        guard let sessionID = conversation.workspace.sessionID else { return nil }
        let title = conversation.workspace.title ?? "sessione"
        let path = conversation.workspace.path ?? ""
        guard let sessions else {
            return FileManager.default.fileExists(atPath: path) ? nil : "Il worktree «\(title)» non esiste più (\((path as NSString).abbreviatingWithTildeInPath))."
        }
        guard let session = sessions.session(id: sessionID) else {
            return "La Sessione «\(title)» è stata scartata o eliminata: il suo worktree non c'è più."
        }
        if session.status == .completed { return "La Sessione «\(title)» è stata unita: il suo worktree non c'è più." }
        if sessions.missingWorktrees.contains(sessionID) || !FileManager.default.fileExists(atPath: session.worktreePath) {
            return "Il worktree della Sessione «\(title)» non esiste più (\((session.worktreePath as NSString).abbreviatingWithTildeInPath))."
        }
        return nil
    }

    /// Se il worktree non c'è più la chat lo scrive (una volta) e blocca l'invio. NON cambia
    /// cartella da sola: l'utente sceglie la cartella principale o un altro worktree. Un turno in
    /// corso lì viene fermato e finisce «interrotto» con la spiegazione.
    func refreshWorkspaceState(_ id: UUID) {
        guard let conversation = loaded[id], !conversation.workspaceLost, let issue = workspaceIssue(of: conversation) else { return }
        interruptTurn(id, reason: "Turno interrotto: \(issue)")
        mutate(id) {
            $0.workspaceLost = true
            $0.messages.append(.init(role: .system, text: "\(issue) L'invio è bloccato: passa alla cartella principale (sola lettura) o scegli un altro worktree.", date: .now, status: .interrupted))
        }
    }

    /// Osserva le Sessioni (non è polling): quando una viene unita, scartata o eliminata, le chat
    /// aperte sul suo worktree lo scrivono subito.
    private func observeSessions() {
        guard let sessions else { return }
        withObservationTracking {
            for session in sessions.sessions {
                _ = session.status
                _ = session.worktreePath
            }
            _ = sessions.missingWorktrees
        } onChange: { [weak self] in
            Task { @MainActor [weak self] in
                guard let self else { return }
                for id in Array(self.loaded.keys) { self.refreshWorkspaceState(id) }
                self.observeSessions()
            }
        }
    }

    // MARK: - Turni

    enum SendError: LocalizedError, Equatable {
        case busy
        case empty
        case missing
        case workspaceMissing

        var errorDescription: String? {
            switch self {
            case .busy: "Claude sta già rispondendo in questa chat."
            case .empty: "Scrivi un messaggio."
            case .missing: "Conversazione non trovata."
            case .workspaceMissing: "Il worktree di questa chat non esiste più: passa alla cartella principale o scegli un altro worktree."
            }
        }
    }

    /// Perché non si può inviare (`nil` = si può). Non legge il disco: va bene nelle viste.
    func sendUnavailableReason(_ id: UUID, project: Project) -> String? {
        if activeTurns.contains(id) { return "Claude sta rispondendo: aspetta o fermalo." }
        if !project.folderExists { return "La cartella del progetto non esiste più." }
        if loaded[id]?.workspaceLost == true { return SendError.workspaceMissing.errorDescription }
        return nil
    }

    /// Invia un messaggio: lo aggiunge alla cronologia e lancia il turno.
    func send(_ text: String, in id: UUID, project: Project) async throws {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { throw SendError.empty }
        guard !activeTurns.contains(id) else { throw SendError.busy }
        guard conversation(id: id) != nil else { throw SendError.missing }
        refreshWorkspaceState(id)
        guard loaded[id]?.workspaceLost != true else { throw SendError.workspaceMissing }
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
        refreshWorkspaceState(id)
        await launch(id, prompt: prompt, project: project)
    }

    /// «Nuova sessione»: riparte senza contesto per Claude (nuovo session id), la cronologia
    /// resta visibile. Con `resend` rilancia l'ultimo messaggio.
    func startNewSession(_ id: UUID, project: Project, resend: Bool = true) async {
        await restart(id, project: project, withSummary: false, resend: resend)
    }

    /// «Riparti con un riassunto»: nuova sessione di Claude e, davanti all'ultimo messaggio, il
    /// riassunto locale degli scambi precedenti (`ChatContextSummary`).
    func restartWithSummary(_ id: UUID, project: Project) async {
        await restart(id, project: project, withSummary: true, resend: true)
    }

    private func restart(_ id: UUID, project: Project, withSummary: Bool, resend: Bool) async {
        guard !activeTurns.contains(id) else { return }
        mutate(id) { conversation in
            while let last = conversation.messages.last, last.failure != nil { conversation.messages.removeLast() }
            conversation.claudeSessionID = nil
            conversation.sessionStarted = false
            conversation.lastTurnDirectory = nil
            conversation.resumeSummaryPending = withSummary
            conversation.messages.append(.init(role: .system, text: withSummary
                ? "Nuova sessione di Claude con un riassunto degli ultimi scambi (costruito da Cortex, senza modello)."
                : "Nuova sessione di Claude: i messaggi precedenti restano qui, ma Claude non li ricorda.", date: .now))
        }
        if resend, let prompt = conversation(id: id)?.lastUserMessage?.text {
            await launch(id, prompt: prompt, project: project)
        }
    }

    /// «Ferma»: SIGTERM al gruppo, SIGKILL dopo il timeout; il parziale resta «interrotto». Vale
    /// per tutta la durata del turno, anche prima che il processo sia partito.
    func stop(_ id: UUID) {
        guard activeTurns.contains(id) else { return }
        if let runner = runners[id] { runner.stop() } else { stopRequested.insert(id) }
    }

    /// «Continua ad aspettare»: toglie l'avviso di inattività e riarma il timer.
    func continueWaiting(_ id: UUID) {
        guard let turn = turns[id] else { return }
        stalledTurns.remove(id)
        turn.lastActivity = timer.now()
        armInactivityTimer(id, turn: turn)
    }

    var inactivityTimeout: Duration { .seconds(agents?.chatSettings.inactivityTimeout ?? ChatSettings.defaultInactivityTimeout) }

    /// «Nessuna risposta da 2 min».
    var inactivityText: String {
        "Nessuna risposta da \(ChatSettings.durationText(seconds: agents?.chatSettings.inactivityTimeout ?? ChatSettings.defaultInactivityTimeout))"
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
        stopRequested.remove(id)
        updateSummary(conversation)
        let directory = workingPath(of: conversation, project: project)
        var mode = conversation.mode

        func fail(_ lines: [String], _ kind: ChatFailureKind, _ hint: String?) {
            activeTurns.remove(id)
            stopRequested.remove(id)
            editLock.release(chatID: id)
            appendFailure(id, lines: lines, kind: kind, hint: hint)
            turnEnded(id)
        }

        if conversation.workspaceLost {
            fail([workspaceIssue(of: conversation) ?? "Il worktree di questa chat non esiste più."], .workspaceMissing, AgentFailureHint.workspaceMissing)
            return
        }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: directory, isDirectory: &isDirectory), isDirectory.boolValue else {
            fail(["La cartella di lavoro non esiste: \(directory)"], .workspaceMissing, AgentFailureHint.workspaceMissing)
            return
        }
        guard let agents else {
            fail([AgentError.noRegistry], .launch, nil)
            return
        }
        await agents.ensureDetected()
        // Nel frattempo la conversazione può essere stata eliminata, archiviata o fermata.
        guard let current = self.conversation(id: id), !stopRequested.contains(id) else {
            activeTurns.remove(id)
            if stopRequested.remove(id) != nil {
                mutate(id) { $0.messages.append(.init(role: .system, text: "Interrotto prima dell'avvio.", date: .now, status: .interrupted)) }
            }
            turnEnded(id)
            return
        }

        // Scrittura (Modifica o Bash): solo col blocco; occupato → questo turno in sola lettura,
        // senza Bash, e lo si dice indicando chi lo tiene.
        var permissions = current.permissions
        var lockHolder: String?
        if mode.writes || permissions.writes {
            if let holder = editLock.acquire(path: directory, chatID: id, title: current.title) {
                let withoutBash = permissions.writes ? ", senza Bash" : ""
                if mode.writes { mode = .readOnly }
                permissions.bash = .off
                lockHolder = holder.description
                mutate(id, save: .none) {
                    $0.messages.append(.init(role: .system, text: "La scrittura in questa cartella è occupata \(holder.byDescription): questo turno parte in sola lettura\(withoutBash). Quando si libera, il turno successivo torna a scrivere da solo.", date: .now))
                }
            } else {
                lockHolder = "questa chat"
            }
        }

        // Riassunto: una sessione nuova che non è ancora partita riceve gli scambi precedenti.
        let withSummary = current.resumeSummaryPending && !current.sessionStarted
        let sessionID = current.claudeSessionID ?? UUID().uuidString.lowercased()
        let resume = current.sessionStarted
        var message = prompt
        if withSummary {
            let lastUser = current.messages.lastIndex { $0.role == .user } ?? current.messages.endIndex
            message = ChatContextSummary.prompt(prompt, after: Array(current.messages[..<lastUser]))
        }
        if resume, let previous = current.lastTurnDirectory, Self.normalized(previous) != Self.normalized(directory) {
            message = "[Nota di Cortex: la cartella di lavoro ora è \(directory). Lavora qui.]\n\n" + message
        }
        let command: AgentCommand
        let arguments: [String]
        do {
            arguments = try ChatInvocation.arguments(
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
        let turn = TurnContext(
            directory: directory,
            previousMessages: Set(current.messages.map(\.id)),
            lastActivity: timer.now()
        )
        turns[id] = turn
        mutate(id) {
            $0.claudeSessionID = sessionID
            $0.turnActive = true
            // Su disco già ripuliti (prompt troncato, segreti nascosti): mai l'ambiente.
            $0.lastRun = ChatRunDiagnostics(
                arguments: ChatDiagnostics.redacted(command.arguments), workingDirectory: directory, startedAt: .now, endedAt: nil,
                exitCode: nil, signal: nil, stopped: false, killed: false, stderrTail: [], lockHolder: lockHolder, unrecognizedLines: 0
            )
            $0.updatedAt = .now
        }
        armInactivityTimer(id, turn: turn)
        Task { [weak self] in
            for await item in runner.items {
                self?.handle(item, for: id, turn: turn)
            }
        }
    }

    private enum AgentError {
        static let noRegistry = "Registro degli agenti non disponibile."
    }

    @MainActor
    private final class TurnContext {
        let directory: String
        /// Messaggi che c'erano prima del turno (per i rifiuti del turno).
        let previousMessages: Set<UUID>
        var lastActivity: Duration
        /// Perché il turno è stato fermato da Cortex (worktree sparito, chat archiviata…).
        var interruption: String?
        var timerTask: Task<Void, Never>?

        init(directory: String, previousMessages: Set<UUID>, lastActivity: Duration) {
            self.directory = directory
            self.previousMessages = previousMessages
            self.lastActivity = lastActivity
        }
    }

    private static func normalized(_ path: String) -> String {
        WorkspaceEditLock.key(for: path)
    }

    /// Un solo timer per turno: dorme fino a `ultimo evento + timeout`; se nel frattempo è
    /// arrivato qualcosa ricalcola la scadenza, altrimenti segna il turno come «senza risposta».
    /// Non uccide nulla.
    private func armInactivityTimer(_ id: UUID, turn: TurnContext) {
        turn.timerTask?.cancel()
        let timeout = inactivityTimeout
        let timer = timer
        turn.timerTask = Task { [weak self, weak turn] in
            while !Task.isCancelled {
                guard let self, let turn, self.turns[id] === turn else { return }
                let remaining = turn.lastActivity + timeout - timer.now()
                if remaining <= .zero {
                    self.stalledTurns.insert(id)
                    return
                }
                try? await timer.sleep(remaining)
            }
        }
    }

    private func handle(_ item: ChatStreamItem, for id: UUID, turn: TurnContext) {
        guard turns[id] === turn else { return }
        turn.lastActivity = timer.now()
        if stalledTurns.remove(id) != nil { armInactivityTimer(id, turn: turn) }
        switch item {
        case .activity:
            break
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
            mutate(id, save: .deferred) {
                $0.claudeSessionID = sessionID
                $0.sessionStarted = true
                $0.resumeSummaryPending = false
                if let model { $0.model = model }
            }
        case .result(let result):
            if let sessionID = result.sessionID, !result.isError {
                mutate(id, save: .none) { $0.claudeSessionID = sessionID }
            }
        case .mcpServers(let servers):
            mutate(id, save: .none) { conversation in
                for server in servers where !conversation.knownMCPServers.contains(server) { conversation.knownMCPServers.append(server) }
            }
        case .apiError, .rateLimited:
            // Decidono il tipo d'errore a fine turno (il `result` porta il testo).
            break
        default:
            var completed = false
            mutate(id, save: .none) { completed = ChatTranscript.apply(event, to: &$0.messages, now: .now) }
            if completed { scheduleSave(id) }
        }
    }

    /// Coalescenza dei delta: un aggiornamento ogni `flushInterval` al massimo (attesa una
    /// tantum, solo quando c'è testo in sospeso). Il testo parziale si salva col salvataggio
    /// differito (al massimo ogni `saveInterval`), mai per delta.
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
            mutate(id, save: .deferred) { ChatTranscript.apply(.textDelta(text), to: &$0.messages, now: .now) }
        }
    }

    private func finish(_ id: UUID, end: ChatRunEnd, turn: TurnContext) {
        turns[id] = nil
        turn.timerTask?.cancel()
        stalledTurns.remove(id)
        runners[id] = nil
        activeTurns.remove(id)
        stopRequested.remove(id)
        // Rilascio del blocco: qualunque sia l'esito del processo.
        editLock.release(chatID: id)
        var isDirectory: ObjCBool = false
        let directoryGone = !(FileManager.default.fileExists(atPath: turn.directory, isDirectory: &isDirectory) && isDirectory.boolValue)
        mutate(id) {
            let interrupted = end.wasStopped || end.failure != nil || turn.interruption != nil || directoryGone
            ChatTranscript.finishTurn(&$0.messages, interrupted: interrupted)
            if let reason = turn.interruption {
                $0.messages.append(.init(role: .system, text: reason, date: .now, status: .interrupted))
            } else if end.wasStopped {
                $0.messages.append(.init(role: .system, text: "Interrotto.", date: .now, status: .interrupted))
            } else if directoryGone {
                let failure = Conversation.Message.Failure(
                    lines: ["La cartella di lavoro non esiste più: \(turn.directory)"] + (end.failure?.lines ?? []).prefix(ChatRunEnd.failureLineCount - 1),
                    hint: AgentFailureHint.workspaceMissing, kind: .workspaceMissing
                )
                $0.messages.append(.init(role: .system, text: failure.lines.joined(separator: "\n"), date: .now, status: .error, failure: failure))
            } else if let failure = end.failure {
                $0.messages.append(.init(role: .system, text: failure.lines.joined(separator: "\n"), date: .now, status: .error, failure: failure))
            } else {
                Self.appendDenialNotice(to: &$0.messages, result: end.result?.denials ?? [], previous: turn.previousMessages)
            }
            if end.unrecognizedLines >= ChatRunEnd.unrecognizedWarningThreshold {
                $0.messages.append(.init(role: .system, text: "Claude Code ha scritto \(end.unrecognizedLines) righe JSON malformate o di tipo sconosciuto: sono state saltate. Se si ripete, «Copia diagnostica» dal menu della chat.", date: .now))
            }
            $0.lastTurnDirectory = turn.directory
            // L'id era già stato usato (la sessione esiste per Claude): d'ora in poi --resume.
            if end.failure?.lines.contains(where: { $0.lowercased().contains("already in use") }) == true { $0.sessionStarted = true }
            $0.turnActive = false
            $0.lastRun?.endedAt = .now
            $0.lastRun?.exitCode = end.process.exitCode
            $0.lastRun?.signal = end.process.signal
            $0.lastRun?.stopped = end.process.stopped
            $0.lastRun?.killed = end.process.killed
            $0.lastRun?.stderrTail = end.stderrTail.map(ChatDiagnostics.redactedText)
            $0.lastRun?.unrecognizedLines = end.unrecognizedLines
            $0.updatedAt = .now
        }
        if directoryGone { refreshWorkspaceState(id) }
        turnEnded(id)
    }

    /// Riquadro dei rifiuti del turno, sotto la risposta. I riquadri precedenti dello stesso
    /// turno (stesso messaggio dell'utente: «Riprova» e «Rimanda» lo rilanciano) restano nella
    /// storia ma si mostrano compatti (`noticeBoxIDs`): un solo riquadro per turno.
    static func appendDenialNotice(to messages: inout [Conversation.Message], result: [ChatPermissionDenial], previous: Set<UUID>) {
        let newMessages = messages.filter { !previous.contains($0.id) }
        let denials = ChatTranscript.denials(result: result, newMessages: newMessages)
        guard !denials.isEmpty else { return }
        let names = denials.map(\.title).joined(separator: ", ")
        messages.append(.init(
            role: .system, text: "Permessi negati: Claude non ha potuto usare \(names).", date: .now,
            permissionNotice: PermissionNotice(denials: denials)
        ))
    }

    /// I riquadri da mostrare per intero: per ogni turno solo l'ultimo; gli altri sono superati.
    nonisolated static func noticeBoxIDs(in messages: [Conversation.Message]) -> Set<UUID> {
        var boxes = Set<UUID>()
        var latestInTurn: UUID?
        for message in messages {
            if message.role == .user {
                if let latestInTurn { boxes.insert(latestInTurn) }
                latestInTurn = nil
            } else if message.permissionNotice != nil {
                latestInTurn = message.id
            }
        }
        if let latestInTurn { boxes.insert(latestInTurn) }
        return boxes
    }

    private func turnEnded(_ id: UUID) {
        if let conversation = loaded[id] { updateSummary(conversation) }
        if let projectID = projectID(of: id) { writeIndexIfChanged(projectID) }
        turnWaiters.removeValue(forKey: id)?.forEach { $0.resume() }
        if activeTurns.isEmpty {
            let waiters = stopWaiters
            stopWaiters = []
            waiters.forEach { $0.resume() }
        }
    }

    /// Attende la fine del turno in corso (subito se non ce n'è).
    func waitForTurn(_ id: UUID) async {
        guard activeTurns.contains(id) else { return }
        await withCheckedContinuation { turnWaiters[id, default: []].append($0) }
    }

    /// All'uscita dall'app: ferma tutti i turni e aspetta che i processi escano (al massimo il
    /// timeout del SIGKILL più qualche secondo), poi scrive ciò che aspettava. Nessun blocco resta.
    func stopAll() async {
        guard hasActiveTurns else {
            editLock.releaseAll()
            flushPendingSaves()
            return
        }
        for id in activeTurns { stop(id) }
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
        flushPendingSaves()
    }

    // MARK: - Diagnostica

    /// «Copia diagnostica»: versioni, argomenti dell'ultimo turno, esito, stderr, spazio, blocco.
    func diagnostics(for id: UUID, project: Project) -> String? {
        guard let conversation = conversation(id: id) else { return nil }
        let info = Bundle.main.infoDictionary ?? [:]
        let version = "\(info["CFBundleShortVersionString"] as? String ?? "?") (\(info["CFBundleVersion"] as? String ?? "?"))"
        let claude = agents?.detection(for: .claude)?.summary ?? "non rilevato"
        return ChatDiagnostics.text(
            conversation: conversation, cortexVersion: version, claudeVersion: claude,
            workingDirectory: workingPath(of: conversation, project: project),
            currentLockHolder: writeHolder(for: conversation, project: project).map { holder in
                if case .chat(let holderID, _) = holder, holderID == id { return "questa chat" }
                return holder.description
            }
        )
    }

    /// Per i test: pid del processo del turno in corso.
    func processIdentifierForTesting(_ id: UUID) -> pid_t? {
        runners[id]?.processIdentifier
    }
}

/// Un rifiuto è coperto da ciò che è già stato aggiunto da un riquadro.
enum PermissionNoticeCoverage {
    static func isGranted(_ denial: ChatPermissionDenial, added: [String]) -> Bool {
        added.contains { item in
            if item == ConversationStore.PermissionGrant.projectServers.label { return denial.kind == .unavailable && denial.toolName.hasPrefix("mcp__") }
            if item == ConversationStore.PermissionGrant.editMode.label { return denial.isFileEdit }
            if ChatPermissionRule.isBash(item) { return denial.toolName == "Bash" && ChatPermissionRule.bashRule(item, covers: denial.detail) }
            if ChatPermissionRule.isMCP(item) { return ChatPermissionRule.mcpRule(item, covers: denial.toolName) }
            return false
        }
    }
}
