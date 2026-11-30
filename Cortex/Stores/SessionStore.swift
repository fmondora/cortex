import Foundation
import Observation

/// Sessioni worktree per progetto, persistite in `sessions.json` (separato da `projects.json`).
/// Stato e diff si aggiornano all'attivazione dell'app e sugli eventi FSEvents dei worktree
/// del progetto mostrato (con debounce): nessun polling. Gli agenti avviati nelle sessioni
/// vivono qui (sopravvivono al cambio di vista o progetto, non all'uscita dall'app).
@Observable
@MainActor
final class SessionStore {
    /// Il progetto è un repository git?
    enum RepositoryState: Equatable {
        case unknown
        case notRepository
        case repository
    }

    private(set) var sessions: [WorktreeSession] = []
    private(set) var diffs: [UUID: DiffSummary] = [:]
    /// Sessioni il cui worktree non compare più in `git worktree list` (o la cartella è sparita).
    private(set) var missingWorktrees: Set<UUID> = []
    /// Operazione git in corso sulla sessione (merge, scarto): i pulsanti si disattivano.
    private(set) var busy: Set<UUID> = []
    private(set) var repositories: [UUID: RepositoryState] = [:]
    /// Avvio di una sessione in corso, per progetto.
    private(set) var starting: Set<UUID> = []
    /// Sessioni con un agente in esecuzione.
    private(set) var activeAgents: Set<UUID> = []
    /// Ultime righe del log delle sessioni in errore.
    private(set) var failureLines: [UUID: [String]] = [:]
    /// Ultimo errore di caricamento o salvataggio del file, da mostrare all'utente.
    var lastError: String?

    @ObservationIgnored let logsDirectory: URL
    /// Blocco di scrittura delle chat: un seguito non parte in un worktree in cui una chat scrive.
    @ObservationIgnored weak var editLock: WorkspaceEditLock?
    @ObservationIgnored private let agents: AgentStore?
    @ObservationIgnored private let killTimeout: Duration
    @ObservationIgnored private let drainTimeout: Duration
    @ObservationIgnored private var processes: [UUID: AgentProcess] = [:]
    @ObservationIgnored private var stopWaiters: [CheckedContinuation<Void, Never>] = []
    @ObservationIgnored private var agentWaiters: [UUID: [CheckedContinuation<Void, Never>]] = [:]
    /// Agenti usciti di cui si sta ancora ricalcolando il diff.
    @ObservationIgnored private var exitingAgents: Set<UUID> = []

    @ObservationIgnored let fileURL: URL
    @ObservationIgnored private let makeWatcher: DirectoryWatcherFactory
    @ObservationIgnored private var watchers: [UUID: DirectoryWatcher] = [:]
    @ObservationIgnored private var watchedProject: Project?
    @ObservationIgnored private let debouncer: Debouncer

    /// 1: round 6 (solo worktree). 2: agente, prompt, log, exit code, stati «errore» e «interrotta».
    /// I turni dell'agente (task + messaggi di seguito) sono un'aggiunta compatibile: restano nella
    /// versione 2, così una build precedente legge ancora il file (e, riscrivendolo, perde solo i turni).
    static let fileVersion = 2
    nonisolated static let failureLineCount = 12

    /// ~/Library/Application Support/Cortex
    nonisolated static var defaultDirectory: URL {
        URL.applicationSupportDirectory.appendingPathComponent("Cortex", isDirectory: true)
    }

    private struct StoredFile: Codable {
        var version: Int
        var sessions: [WorktreeSession]
    }

    init(
        directory: URL = SessionStore.defaultDirectory,
        autoload: Bool = true,
        makeWatcher: @escaping DirectoryWatcherFactory = FSEventsWatcher.factory,
        debouncer: Debouncer = Debouncer(delay: .seconds(1)),
        agents: AgentStore? = nil,
        logsDirectory: URL? = nil,
        killTimeout: Duration = .seconds(5),
        drainTimeout: Duration = .seconds(2)
    ) {
        fileURL = directory.appendingPathComponent("sessions.json")
        self.logsDirectory = logsDirectory ?? directory.appendingPathComponent("logs", isDirectory: true)
        self.makeWatcher = makeWatcher
        self.debouncer = debouncer
        self.agents = agents
        self.killTimeout = killTimeout
        self.drainTimeout = drainTimeout
        if autoload { load() }
    }

    // MARK: - Query

    func sessions(for projectID: UUID) -> [WorktreeSession] {
        sessions.filter { $0.projectID == projectID }
    }

    func session(id: UUID) -> WorktreeSession? {
        sessions.first { $0.id == id }
    }

    func repositoryState(for projectID: UUID) -> RepositoryState {
        repositories[projectID] ?? .unknown
    }

    /// Per la riga di stato della sidebar: sessioni che ti aspettano e in corso.
    func status(for projectID: UUID) -> ProjectStatus {
        let mine = sessions(for: projectID)
        return ProjectStatus(waiting: mine.count { $0.status.needsUser }, running: mine.count { $0.status == .running })
    }

    func isAgentRunning(_ id: UUID) -> Bool {
        activeAgents.contains(id)
    }

    var hasActiveAgents: Bool { !activeAgents.isEmpty }

    // MARK: - Persistenza

    func load() {
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: fileURL.path) else { return }
        do {
            let data = try Data(contentsOf: fileURL)
            let decoder = JSONDecoder()
            decoder.dateDecodingStrategy = .iso8601
            let stored = try decoder.decode(StoredFile.self, from: data)
            guard stored.version <= Self.fileVersion else {
                // Scritto da una versione più nuova: non lo si sovrascrive.
                lastError = "sessions.json è di una versione più recente di Cortex: le sessioni non sono state caricate."
                return
            }
            sessions = stored.sessions
            // Gli agenti non sopravvivono all'uscita dall'app: chi risultava in corso è stato interrotto.
            var changed = stored.version < Self.fileVersion
            for index in sessions.indices where sessions[index].status == .running && sessions[index].agent != nil {
                sessions[index].status = .interrupted
                changed = true
            }
            // Migrazione dalla v1 (i campi nuovi sono facoltativi): si riscrive nel formato attuale.
            // Un agente senza turni (scritto prima dei seguiti) ha l'esito come primo turno.
            if changed { persist() }
        } catch {
            // Illeggibile: lo si mette da parte invece di sovrascriverlo.
            let stamp = Int(Date().timeIntervalSince1970)
            let backup = fileURL.deletingLastPathComponent().appendingPathComponent("sessions.corrupt-\(stamp).json")
            try? fileManager.moveItem(at: fileURL, to: backup)
            lastError = "sessions.json non era leggibile ed è stato rinominato in \(backup.lastPathComponent)."
        }
    }

    private func persist() {
        do {
            try FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            encoder.dateEncodingStrategy = .iso8601
            try encoder.encode(StoredFile(version: Self.fileVersion, sessions: sessions)).write(to: fileURL, options: .atomic)
        } catch {
            lastError = "Impossibile salvare le sessioni: \(error.localizedDescription)"
        }
    }

    // MARK: - Azioni

    @discardableResult
    func checkRepository(_ project: Project) async -> RepositoryState {
        let state: RepositoryState = await WorktreeService.repositoryRoot(of: project.rootURL) == nil ? .notRepository : .repository
        repositories[project.id] = state
        return state
    }

    /// Richiesta di un agente all'avvio di una sessione.
    struct AgentRequest: Equatable, Sendable {
        var provider: AgentProvider.Kind
        var prompt: String
    }

    enum AgentError: LocalizedError, Equatable {
        case noAgentRegistry
        case emptyPrompt
        case emptyFollowUp
        case noAgent
        case launchFailed(String)
        case workspaceLocked(String)

        var errorDescription: String? {
            switch self {
            case .noAgentRegistry: "Registro degli agenti non disponibile."
            case .emptyPrompt: "Scrivi il prompt del task per l'agente."
            case .emptyFollowUp: "Scrivi il messaggio per l'agente."
            case .noAgent: "La sessione non ha un agente."
            case .launchFailed(let reason): "L'agente non è partito: \(reason)"
            case .workspaceLocked(let holder): "\(holder.prefix(1).uppercased() + holder.dropFirst()) sta modificando questo worktree: aspetta che abbia finito."
            }
        }
    }

    /// Crea branch e worktree e aggiunge la sessione («in corso»). Con `agent` lancia subito
    /// l'agente nel worktree; l'agente deve essere disponibile, altrimenti non si crea nulla.
    @discardableResult
    func start(title: String, in project: Project, agent: AgentRequest? = nil) async throws -> WorktreeSession {
        if let agent {
            guard let agents else { throw AgentError.noAgentRegistry }
            await agents.ensureDetected()
            guard !agent.prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw AgentError.emptyPrompt }
            // Verifica prima di creare il worktree (il percorso vero arriva dopo).
            _ = try agents.command(for: agent.provider, prompt: agent.prompt, worktree: project.rootURL)
        }
        starting.insert(project.id)
        defer { starting.remove(project.id) }
        let taken = Set(sessions.map(\.slug))
        let session = try await WorktreeService.createSession(
            title: title,
            projectID: project.id,
            projectName: project.name,
            directory: project.rootURL,
            isSlugTaken: { taken.contains($0) }
        )
        var created = session
        if let agent, let agents {
            created.agent = WorktreeSession.AgentRun(
                provider: agent.provider,
                providerName: agents.provider(agent.provider).name,
                prompt: agent.prompt,
                logPath: logsDirectory.appendingPathComponent("\(session.id.uuidString).log").path
            )
        }
        sessions.append(created)
        persist()
        diffs[created.id] = DiffSummary()
        updateWatchers()
        if created.agent != nil { launchAgent(created.id) }
        return self.session(id: created.id) ?? created
    }

    // MARK: - Agenti

    /// Lancia (o rilancia, con lo stesso prompt) l'ultimo turno dell'agente della sessione: il
    /// task con gli argomenti normali, un messaggio di seguito con quelli per continuare.
    private func launchAgent(_ id: UUID) {
        guard let index = sessions.firstIndex(where: { $0.id == id }), var run = sessions[index].agent,
              !activeAgents.contains(id)
        else { return }
        let session = sessions[index]
        run.startedAt = WorktreeService.wholeSecondsNow()
        run.endedAt = nil
        run.exitCode = nil
        run.signal = nil
        failureLines[id] = nil
        do {
            guard let agents else { throw AgentError.noAgentRegistry }
            let turn = run.lastTurn
            let command = try agents.command(for: run.provider, prompt: turn.prompt, worktree: session.worktreeURL, continuing: turn.isFollowUp)
            let logURL = run.logURL
            let process = AgentProcess(command: command, logURL: logURL, killTimeout: killTimeout, drainTimeout: drainTimeout) { [weak self] outcome in
                // Siamo sulla coda dell'agente, a pipe esaurita e log chiuso: le ultime righe si
                // leggono qui, fuori dal main thread, e arrivano insieme al cambio di stato.
                let lines = Self.isFailure(outcome) ? Self.lastLines(of: logURL) : nil
                Task { @MainActor in self?.agentDidExit(id, outcome, failureLines: lines) }
            }
            try process.start()
            processes[id] = process
            activeAgents.insert(id)
            sessions[index].status = .running
        } catch {
            sessions[index].status = .failed
            failureLines[id] = [error.localizedDescription]
        }
        sessions[index].agent = run
        persist()
    }

    /// «Riprova»: stesso agente, stesso prompt dell'ultimo turno, nello stesso worktree.
    func retryAgent(_ id: UUID) async throws {
        guard let session = session(id: id), session.status != .completed, !activeAgents.contains(id), !busy.contains(id) else { return }
        guard let run = session.agent else { throw AgentError.noAgent }
        guard let agents else { throw AgentError.noAgentRegistry }
        // Dopo un riavvio il rilevamento può non essere ancora stato fatto.
        await agents.ensureDetected()
        // Nell'attesa può essere partito un merge o un altro turno.
        guard self.session(id: id)?.status != .completed, !activeAgents.contains(id), !busy.contains(id) else { return }
        if let holder = editLock?.chatHolder(for: session.worktreePath) ?? editLock?.terminalHolder(for: session.worktreePath) { throw AgentError.workspaceLocked(holder.description) }
        let turn = run.lastTurn
        _ = try agents.command(for: run.provider, prompt: turn.prompt, worktree: session.worktreeURL, continuing: turn.isFollowUp)
        launchAgent(id)
    }

    /// Messaggio di seguito: riprende la conversazione dell'agente nel worktree con un nuovo
    /// prompt (nuovo turno, stesso log). Se l'agente non parte non cambia nulla (errore).
    /// - Returns: `false` se la sessione nel frattempo non accetta più messaggi (unita, agente
    ///   già al lavoro, operazione git in corso): il seguito non è stato aggiunto.
    @discardableResult
    func continueAgent(_ id: UUID, prompt: String) async throws -> Bool {
        guard let session = session(id: id), session.status != .completed, !activeAgents.contains(id), !busy.contains(id) else { return false }
        guard let run = session.agent else { throw AgentError.noAgent }
        guard !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw AgentError.emptyFollowUp }
        guard let agents else { throw AgentError.noAgentRegistry }
        await agents.ensureDetected()
        // Nell'attesa del rilevamento può essere partito un merge o un altro turno.
        guard self.session(id: id)?.status != .completed, !activeAgents.contains(id), !busy.contains(id),
              let index = sessions.firstIndex(where: { $0.id == id })
        else { return false }
        if let holder = editLock?.chatHolder(for: session.worktreePath) ?? editLock?.terminalHolder(for: session.worktreePath) { throw AgentError.workspaceLocked(holder.description) }
        _ = try agents.command(for: run.provider, prompt: prompt, worktree: session.worktreeURL, continuing: true)
        let previous = sessions[index]
        let previousFailure = failureLines[id]
        sessions[index].agent?.appendFollowUp(prompt)
        launchAgent(id)
        guard activeAgents.contains(id) else {
            // Il processo non è partito (worktree sparito, log non scrivibile…): via il turno.
            let reason = failureLines[id]?.joined(separator: "\n") ?? ""
            if let index = sessions.firstIndex(where: { $0.id == id }) { sessions[index] = previous }
            failureLines[id] = previousFailure
            persist()
            throw AgentError.launchFailed(reason)
        }
        return true
    }

    /// Perché non si può mandare un messaggio di seguito alla sessione (`nil` = si può).
    func followUpUnavailableReason(_ id: UUID) -> String? {
        guard let session = session(id: id), let run = session.agent else { return AgentError.noAgent.errorDescription }
        if session.status == .completed { return "La sessione è già unita nel branch base." }
        if activeAgents.contains(id) { return "L'agente sta lavorando: aspetta che finisca o fermalo." }
        if busy.contains(id) { return "Operazione git in corso." }
        if missingWorktrees.contains(id) { return "Il worktree della sessione non esiste più." }
        if let holder = editLock?.chatHolder(for: session.worktreePath) ?? editLock?.terminalHolder(for: session.worktreePath) { return AgentError.workspaceLocked(holder.description).errorDescription }
        guard let agents else { return AgentError.noAgentRegistry.errorDescription }
        let provider = agents.provider(run.provider)
        return provider.canContinue ? nil : AgentStore.LaunchError.cannotContinue(name: provider.name).errorDescription
    }

    /// «Ferma»: SIGTERM al gruppo dell'agente, SIGKILL dopo il timeout. Lo stato diventa «interrotta».
    func stopAgent(_ id: UUID) {
        processes[id]?.stop()
    }

    /// All'uscita dall'app: ferma tutti gli agenti e aspetta che escano (al massimo il timeout
    /// del SIGKILL più 3 s: un processo bloccato nel kernel non deve impedire l'uscita).
    func stopAllAgents() async {
        guard hasActiveAgents else { return }
        for process in processes.values { process.stop() }
        let limit = killTimeout + drainTimeout + .seconds(3)
        let deadline = Task { [weak self] in
            try? await Task.sleep(for: limit)
            guard let self, !Task.isCancelled else { return }
            let waiters = self.stopWaiters
            self.stopWaiters = []
            waiters.forEach { $0.resume() }
        }
        await withCheckedContinuation { continuation in
            if activeAgents.isEmpty { continuation.resume() } else { stopWaiters.append(continuation) }
        }
        deadline.cancel()
    }

    nonisolated private static func isFailure(_ outcome: AgentProcess.Outcome) -> Bool {
        !outcome.stopped && outcome.exitCode != 0
    }

    nonisolated private static func lastLines(of logURL: URL) -> [String]? {
        AgentLog.tail(of: logURL).map { AgentLog.lastOutputLines(in: $0, count: failureLineCount) }
    }

    private func agentDidExit(_ id: UUID, _ outcome: AgentProcess.Outcome, failureLines lines: [String]?) {
        processes[id] = nil
        activeAgents.remove(id)
        defer {
            if activeAgents.isEmpty {
                let waiters = stopWaiters
                stopWaiters = []
                waiters.forEach { $0.resume() }
            }
        }
        guard let index = sessions.firstIndex(where: { $0.id == id }) else {
            agentWaiters.removeValue(forKey: id)?.forEach { $0.resume() }
            return
        }
        sessions[index].agent?.exitCode = outcome.exitCode
        sessions[index].agent?.signal = outcome.signal
        sessions[index].agent?.endedAt = WorktreeService.wholeSecondsNow()
        if sessions[index].status == .completed {
            // Unita mentre l'agente usciva: lo stato finale resta quello.
        } else if outcome.stopped {
            sessions[index].status = .interrupted
        } else if outcome.exitCode == 0 {
            sessions[index].status = .waiting
        } else {
            sessions[index].status = .failed
            failureLines[id] = lines
        }
        persist()
        let session = sessions[index]
        exitingAgents.insert(id)
        Task {
            if let diff = try? await WorktreeService.diffSummary(of: session) { diffs[id] = diff }
            exitingAgents.remove(id)
            agentWaiters.removeValue(forKey: id)?.forEach { $0.resume() }
        }
    }

    /// Legge (fuori dal main thread) le ultime righe del log di una sessione in errore.
    func loadFailureLines(_ id: UUID) {
        guard let url = session(id: id)?.agent?.logURL else { return }
        Task {
            let lines = await Task.detached { Self.lastLines(of: url) }.value
            if let lines { failureLines[id] = lines }
        }
    }

    /// Attende che l'agente della sessione esca e che il diff sia ricalcolato (subito se non gira).
    func waitForAgent(_ id: UUID) async {
        guard activeAgents.contains(id) || exitingAgents.contains(id) else { return }
        await withCheckedContinuation { agentWaiters[id, default: []].append($0) }
    }

    func setStatus(_ status: WorktreeSession.Status, for id: UUID) {
        guard let index = sessions.firstIndex(where: { $0.id == id }), sessions[index].status != .completed,
              !activeAgents.contains(id)
        else { return }
        sessions[index].status = status
        persist()
    }

    /// «Approva e unisci» (dopo la conferma dell'utente). In caso di errore non cambia nulla.
    /// - Returns: un avviso se il merge è riuscito ma la pulizia no.
    @discardableResult
    func approve(_ id: UUID) async throws -> String? {
        guard let session = session(id: id), session.status != .completed, !busy.contains(id), !activeAgents.contains(id) else { return nil }
        busy.insert(id)
        defer { busy.remove(id) }
        let (commit, warning) = try await WorktreeService.merge(session)
        if let index = sessions.firstIndex(where: { $0.id == id }) {
            sessions[index].status = .completed
            sessions[index].completedAt = WorktreeService.wholeSecondsNow()
            sessions[index].mergeCommit = commit
        }
        missingWorktrees.remove(id)
        persist()
        updateWatchers()
        return warning
    }

    /// «Scarta» (dopo la conferma): rimuove worktree e branch, e la sessione dall'elenco.
    func discard(_ id: UUID) async throws {
        guard let session = session(id: id), !busy.contains(id), !activeAgents.contains(id) else { return }
        busy.insert(id)
        defer { busy.remove(id) }
        try await WorktreeService.discard(session)
        sessions.removeAll { $0.id == id }
        diffs[id] = nil
        failureLines[id] = nil
        if let log = session.agent?.logURL { try? FileManager.default.removeItem(at: log) }
        missingWorktrees.remove(id)
        persist()
        updateWatchers()
    }

    /// Riconcilia con `git worktree list --porcelain` e ricalcola i diff delle sessioni aperte.
    func refresh(_ project: Project) async {
        guard await checkRepository(project) == .repository else { return }
        let open = sessions(for: project.id).filter { $0.status != .completed }
        var registered: [String: Set<String>] = [:]
        for repository in Set(open.map(\.repositoryPath)) {
            registered[repository] = try? await WorktreeService.worktreePaths(in: URL(fileURLWithPath: repository))
        }
        for session in open {
            let listed = registered[session.repositoryPath]?.contains(WorktreeService.standardized(session.worktreePath)) ?? false
            if listed && FileManager.default.fileExists(atPath: session.worktreePath) {
                missingWorktrees.remove(session.id)
            } else {
                missingWorktrees.insert(session.id)
            }
            if let diff = try? await WorktreeService.diffSummary(of: session) {
                diffs[session.id] = diff
            }
        }
        if watchedProject?.id == project.id { updateWatchers() }
    }

    // MARK: - Osservazione dei worktree

    /// Osserva i worktree delle sessioni aperte di `project` (o nessuno con `nil`): un evento
    /// rinvia di 1 s il ricalcolo, così una raffica di salvataggi costa un solo aggiornamento.
    func watch(_ project: Project?) {
        watchedProject = project
        if project == nil { debouncer.cancel() }
        updateWatchers()
    }

    var watchedWorktreeCount: Int { watchers.count }

    private func updateWatchers() {
        let wanted = Dictionary(
            uniqueKeysWithValues: (watchedProject.map { sessions(for: $0.id) } ?? [])
                .filter { $0.status != .completed && FileManager.default.fileExists(atPath: $0.worktreePath) }
                .map { ($0.id, $0) }
        )
        for (id, watcher) in watchers where wanted[id] == nil {
            watcher.stop()
            watchers[id] = nil
        }
        for (id, session) in wanted where watchers[id] == nil {
            let watcher = makeWatcher(session.worktreeURL) { [weak self] _ in self?.worktreeDidChange() }
            watcher.start()
            watchers[id] = watcher
        }
    }

    private func worktreeDidChange() {
        guard let project = watchedProject else { return }
        debouncer.schedule { [weak self] in
            Task { await self?.refresh(project) }
        }
    }

    /// Per i test: la sessione risulta unita (simula un merge concluso mentre l'agente esce).
    func markCompletedForTesting(_ id: UUID) {
        guard let index = sessions.firstIndex(where: { $0.id == id }) else { return }
        sessions[index].status = .completed
    }

    /// Per i test: esegue subito il ricalcolo in attesa.
    func flushPendingRefresh() {
        debouncer.flush()
    }
}
