import Foundation
import Observation

/// Sessioni worktree per progetto, persistite in `sessions.json` (separato da `projects.json`).
/// Stato e diff si aggiornano all'attivazione dell'app e sugli eventi FSEvents dei worktree
/// del progetto mostrato (con debounce): nessun polling.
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
    /// Ultimo errore di caricamento o salvataggio del file, da mostrare all'utente.
    var lastError: String?

    @ObservationIgnored let fileURL: URL
    @ObservationIgnored private let makeWatcher: DirectoryWatcherFactory
    @ObservationIgnored private var watchers: [UUID: DirectoryWatcher] = [:]
    @ObservationIgnored private var watchedProject: Project?
    @ObservationIgnored private let debouncer: Debouncer

    static let fileVersion = 1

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
        debouncer: Debouncer = Debouncer(delay: .seconds(1))
    ) {
        fileURL = directory.appendingPathComponent("sessions.json")
        self.makeWatcher = makeWatcher
        self.debouncer = debouncer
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
        return ProjectStatus(waiting: mine.count { $0.status == .waiting }, running: mine.count { $0.status == .running })
    }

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

    /// Crea branch e worktree e aggiunge la sessione («in corso»).
    @discardableResult
    func start(title: String, in project: Project) async throws -> WorktreeSession {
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
        sessions.append(session)
        persist()
        diffs[session.id] = DiffSummary()
        updateWatchers()
        return session
    }

    func setStatus(_ status: WorktreeSession.Status, for id: UUID) {
        guard let index = sessions.firstIndex(where: { $0.id == id }), sessions[index].status != .completed else { return }
        sessions[index].status = status
        persist()
    }

    /// «Approva e unisci» (dopo la conferma dell'utente). In caso di errore non cambia nulla.
    /// - Returns: un avviso se il merge è riuscito ma la pulizia no.
    @discardableResult
    func approve(_ id: UUID) async throws -> String? {
        guard let session = session(id: id), session.status != .completed, !busy.contains(id) else { return nil }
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
        guard let session = session(id: id), !busy.contains(id) else { return }
        busy.insert(id)
        defer { busy.remove(id) }
        try await WorktreeService.discard(session)
        sessions.removeAll { $0.id == id }
        diffs[id] = nil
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

    /// Per i test: esegue subito il ricalcolo in attesa.
    func flushPendingRefresh() {
        debouncer.flush()
    }
}
