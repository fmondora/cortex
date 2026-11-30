import AppKit
import Observation

/// Ciò che lo store chiede alla vista di un terminale. L'implementazione vera è
/// `SwiftTermHost` (l'unico file che importa SwiftTerm); lo store non conosce SwiftTerm.
@MainActor
protocol TerminalHosting: AnyObject {
    /// La NSView del terminale: la possiede lo store, il wrapper SwiftUI la riattacca.
    var view: NSView { get }
    /// Pid del processo nel pty (capogruppo e capo sessione); 0 se non c'è.
    var processID: pid_t { get }
    /// Gruppo del job in primo piano nel pty (con una shell interattiva può differire).
    func foregroundProcessGroup() -> pid_t?
    /// Ha il focus in una finestra principale.
    var isFocusedInKeyWindow: Bool { get }
    var callbacks: TerminalHostCallbacks { get set }
    /// Avvia il processo; `false` se il pty non parte.
    func start(_ command: TerminalCommand) -> Bool
    func apply(settings: TerminalSettings)
    func apply(palette: TerminalPalette)
    /// Righe di Cortex scritte nel terminale (non al processo).
    func showNotice(_ text: String)
    func focus()
    /// Testo del buffer (test di fumo).
    func bufferText() -> String
    /// Testo al processo, come se l'avesse digitato l'utente (test).
    func send(text: String)
}

/// Notifiche della vista allo store, tutte sul main thread.
struct TerminalHostCallbacks {
    /// Arrivato output (coalescente: al più un avviso in volo alla volta).
    var output: @MainActor () -> Void = {}
    var bell: @MainActor () -> Void = {}
    /// Il processo è uscito (`nil` = terminato da un segnale).
    var exited: @MainActor (Int32?) -> Void = { _ in }
    /// L'utente ha digitato (`submitted` = ha premuto Invio).
    var userInput: @MainActor (_ submitted: Bool) -> Void = { _ in }
    var focusChanged: @MainActor (Bool) -> Void = { _ in }
    /// Titolo impostato dal programma (OSC 0/2).
    var titleChanged: @MainActor (String) -> Void = { _ in }
    /// ⌘+ (1), ⌘− (−1), ⌘0 (0).
    var zoom: @MainActor (Int) -> Void = { _ in }
}

/// Terminali delle Conversazioni: record per progetto (persistiti in
/// `terminals/<projectID>.json`), processi vivi, attività e Attenzioni. Le viste dei terminali
/// sono possedute qui e sopravvivono al cambio di sezione, progetto o conversazione: la
/// scomparsa di una vista non termina mai il processo. Nessun timer ripetuto: solo un timer
/// one-shot per terminale (`Debouncer`) per il silenzio dopo l'output.
@Observable
@MainActor
final class TerminalStore {
    /// Stato di un processo avviato in questo avvio dell'app.
    struct Runtime: Equatable {
        enum State: Equatable {
            case running
            /// `nil` = terminato da un segnale.
            case exited(code: Int32?)
            case failed(String)
        }

        var state: State
        var activity: TerminalActivity.Phase = .idle
        /// Fissati all'avvio: un processo vivo non cambia cartella.
        var program: TerminalProgram
        var workingPath: String
        var lockKey: String
        var pid: pid_t
        /// Cambia a ogni nuovo processo (nuova vista): il wrapper SwiftUI si ricrea.
        var generation: Int
        /// Titolo impostato dal programma (OSC).
        var processTitle: String?

        var isRunning: Bool { state == .running }
    }

    /// Stato mostrato nell'elenco e nella barra.
    enum Status: Equatable {
        /// Dal riavvio dell'app: nessun processo («Riapri»).
        case notStarted
        case running
        case waiting
        case exited(code: Int32?)
        case failed(String)

        var label: String {
            switch self {
            case .notStarted: "terminato"
            case .running: "in esecuzione"
            case .waiting: "in attesa di te"
            case .exited(let code?): "terminato (codice \(code))"
            case .exited(nil): "terminato (segnale)"
            case .failed: "non avviato"
            }
        }

        var isLive: Bool { self == .running || self == .waiting }
    }

    enum StartOutcome: Equatable {
        case started
        /// Lo spazio è già in scrittura: serve la conferma dell'utente.
        case needsConfirmation(WorkspaceEditLock.Holder)
        case alreadyRunning
        case failed(String)
    }

    private(set) var terminalsByProject: [UUID: [TerminalRecord]] = [:]
    private(set) var runtimes: [UUID: Runtime] = [:]
    private(set) var settings: TerminalSettings
    private(set) var warnings: [UUID: String] = [:]
    /// Terminale mostrato nella colonna di dettaglio.
    private(set) var visibleTerminalID: UUID?
    var lastError: String?

    let editLock: WorkspaceEditLock
    @ObservationIgnored weak var activity: ActivityStore?
    @ObservationIgnored let directory: URL
    @ObservationIgnored let settingsURL: URL
    @ObservationIgnored private let agents: AgentStore?
    @ObservationIgnored private let sessions: SessionStore?
    @ObservationIgnored private let makeHost: @MainActor () -> TerminalHosting
    @ObservationIgnored private let makeSilenceTimer: @MainActor () -> Debouncer
    @ObservationIgnored private let terminationInterval: Duration
    @ObservationIgnored private let baseEnvironment: [String: String]
    @ObservationIgnored private let isAppActive: @MainActor () -> Bool
    @ObservationIgnored private var hosts: [UUID: TerminalHosting] = [:]
    @ObservationIgnored private var activities: [UUID: TerminalActivity] = [:]
    @ObservationIgnored private var silenceTimers: [UUID: Debouncer] = [:]
    @ObservationIgnored private var exitWaiters: [UUID: [CheckedContinuation<Void, Never>]] = [:]
    @ObservationIgnored private var closing: Set<UUID> = []
    /// Terminali appena creati che la loro vista deve avviare (lì si chiede l'eventuale conferma).
    @ObservationIgnored private var startRequests: Set<UUID> = []
    /// Righe di Cortex da mostrare nel prossimo terminale avviato (es. worktree sparito).
    @ObservationIgnored private var pendingNotices: [UUID: [String]] = [:]
    @ObservationIgnored private var palette: TerminalPalette?
    @ObservationIgnored private var nextGeneration = 0
    @ObservationIgnored private let terminationQueue = DispatchQueue(label: "it.sacredspace.cortex.terminal")
    /// Scritture del file (test).
    @ObservationIgnored private(set) var saveCount = 0

    static let fileVersion = 1

    struct StoredFile: Codable {
        var version: Int
        var projectID: UUID
        var terminals: [TerminalRecord]
    }

    init(
        directory: URL = SessionStore.defaultDirectory,
        agents: AgentStore? = nil,
        sessions: SessionStore? = nil,
        editLock: WorkspaceEditLock? = nil,
        makeHost: @escaping @MainActor () -> TerminalHosting = { SwiftTermHost() },
        makeSilenceTimer: @escaping @MainActor () -> Debouncer = { Debouncer(delay: TerminalActivity.defaultSilence) },
        terminationInterval: Duration = .seconds(2),
        baseEnvironment: [String: String] = ProcessInfo.processInfo.environment,
        isAppActive: @escaping @MainActor () -> Bool = { NSApp?.isActive ?? false }
    ) {
        self.directory = directory.appendingPathComponent("terminals", isDirectory: true)
        settingsURL = directory.appendingPathComponent("terminal-settings.json")
        self.agents = agents
        self.sessions = sessions
        self.makeHost = makeHost
        self.makeSilenceTimer = makeSilenceTimer
        self.terminationInterval = terminationInterval
        self.baseEnvironment = baseEnvironment
        self.isAppActive = isAppActive
        settings = Self.loadSettings(from: directory.appendingPathComponent("terminal-settings.json"))
        let lock = editLock ?? WorkspaceEditLock(sessions: sessions)
        self.editLock = lock
        lock.terminals = self
    }

    // MARK: - Query

    func terminals(for projectID: UUID) -> [TerminalRecord] {
        (terminalsByProject[projectID] ?? []).sorted { ($0.createdAt, $0.id.uuidString) > ($1.createdAt, $1.id.uuidString) }
    }

    func terminal(id: UUID) -> TerminalRecord? {
        for list in terminalsByProject.values {
            if let found = list.first(where: { $0.id == id }) { return found }
        }
        return nil
    }

    func runtime(_ id: UUID) -> Runtime? { runtimes[id] }

    func isRunning(_ id: UUID) -> Bool { runtimes[id]?.isRunning == true }

    func status(of id: UUID) -> Status {
        guard let runtime = runtimes[id] else { return .notStarted }
        switch runtime.state {
        case .running: return runtime.activity == .waiting ? .waiting : .running
        case .exited(let code): return .exited(code: code)
        case .failed(let message): return .failed(message)
        }
    }

    /// La vista del terminale: sempre la stessa istanza per lo stesso processo.
    func host(for id: UUID) -> TerminalHosting? { hosts[id] }

    /// Terminali con un processo vivo (conferma d'uscita dall'app).
    var liveTerminalCount: Int { runtimes.values.count { $0.isRunning } }

    /// Agenti in esecuzione per progetto (riga di stato della sidebar; le attese sono Attenzioni).
    func status(for projectID: UUID) -> ProjectStatus {
        let running = (terminalsByProject[projectID] ?? []).count { record in
            guard let runtime = runtimes[record.id] else { return false }
            return runtime.isRunning && runtime.program.isAgent && runtime.activity != .waiting
        }
        return ProjectStatus(waiting: 0, running: running)
    }

    /// Detentore del blocco di scrittura per quella chiave: un terminale con un agente vivo.
    func writeHolder(forKey key: String, excluding excluded: UUID? = nil) -> WorkspaceEditLock.Holder? {
        for list in terminalsByProject.values {
            for record in list where record.id != excluded {
                guard let runtime = runtimes[record.id], runtime.isRunning, runtime.program.isAgent, runtime.lockKey == key else { continue }
                return .terminal(id: record.id, title: record.title)
            }
        }
        return nil
    }

    /// Cartella in cui partirà (o gira) il terminale.
    func workingPath(of record: TerminalRecord, project: Project) -> String {
        if let runtime = runtimes[record.id], runtime.isRunning { return runtime.workingPath }
        return record.workspace.path.flatMap { record.workspace.isMain ? nil : $0 } ?? project.rootPath
    }

    /// Spazi di lavoro sceglibili (come la chat): cartella principale e worktree delle Sessioni aperte.
    func availableWorkspaces(for project: Project) -> [ChatWorkspace] {
        ChatWorkspace.available(for: project, sessions: sessions)
    }

    // MARK: - Logica pura

    /// Testo della conferma di chiusura (`nil` = si chiude senza chiedere).
    nonisolated static func closeConfirmation(isRunning: Bool) -> String? {
        isRunning ? "Il programma è ancora in esecuzione: chiuderlo?" : nil
    }

    /// Avviso prima di avviare un agente in uno spazio già in scrittura.
    nonisolated static func conflictMessage(_ holder: WorkspaceEditLock.Holder) -> String {
        switch holder {
        case .chat(_, let title): "Un'altra chat sta scrivendo in questa cartella («\(title)»): avviare comunque?"
        case .agentSession(_, let title): "La sessione «\(title)» ha un agente al lavoro in questa cartella: avviare comunque?"
        case .terminal(_, let title): "Il terminale «\(title)» ha un agente al lavoro in questa cartella: avviare comunque?"
        }
    }

    /// Un processo vivo non cambia cartella: cambiare spazio richiede il riavvio.
    nonisolated static func workspaceChangeNeedsRestart(isRunning: Bool) -> Bool { isRunning }

    // MARK: - Persistenza

    func fileURL(for projectID: UUID) -> URL {
        directory.appendingPathComponent("\(projectID.uuidString).json")
    }

    /// Carica i terminali del progetto (una volta). Mancante = nessuno; corrotto o di una
    /// versione più recente = messo da parte (.bak) e si riparte vuoti con un avviso. I
    /// terminali caricati compaiono «terminati» (nessun processo sopravvive all'uscita).
    func ensureLoaded(_ projectID: UUID) {
        guard terminalsByProject[projectID] == nil else { return }
        terminalsByProject[projectID] = load(projectID)
    }

    private func load(_ projectID: UUID) -> [TerminalRecord] {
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
                let backup = url.deletingLastPathComponent().appendingPathComponent("\(projectID.uuidString).v\(version)-\(stamp).bak")
                try? fileManager.moveItem(at: url, to: backup)
                warnings[projectID] = "I terminali sono stati scritti da una versione più recente di Cortex: il file è stato messo da parte in \(backup.lastPathComponent)."
                return []
            }
            return try decoder.decode(StoredFile.self, from: data).terminals
        } catch {
            let backup = url.deletingLastPathComponent().appendingPathComponent("\(projectID.uuidString).corrotto-\(stamp).bak")
            try? fileManager.moveItem(at: url, to: backup)
            warnings[projectID] = "Il file dei terminali non era leggibile ed è stato rinominato in \(backup.lastPathComponent)."
            return []
        }
    }

    /// Scrittura atomica, ordine stabile, date ISO 8601.
    private func save(_ projectID: UUID) {
        guard let list = terminalsByProject[projectID] else { return }
        do {
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            encoder.dateEncodingStrategy = .iso8601
            let sorted = list.sorted { ($0.createdAt, $0.id.uuidString) < ($1.createdAt, $1.id.uuidString) }
            try encoder.encode(StoredFile(version: Self.fileVersion, projectID: projectID, terminals: sorted))
                .write(to: fileURL(for: projectID), options: .atomic)
            saveCount += 1
        } catch {
            lastError = "Impossibile salvare i terminali: \(error.localizedDescription)"
        }
    }

    func clearWarning(for projectID: UUID) { warnings[projectID] = nil }

    private func mutate(_ id: UUID, save shouldSave: Bool = true, _ body: (inout TerminalRecord) -> Void) {
        for (projectID, list) in terminalsByProject {
            guard let index = list.firstIndex(where: { $0.id == id }) else { continue }
            body(&terminalsByProject[projectID]![index])
            if shouldSave { save(projectID) }
            return
        }
    }

    // MARK: - Impostazioni

    private static func loadSettings(from url: URL) -> TerminalSettings {
        guard let data = try? Data(contentsOf: url), let settings = try? JSONDecoder().decode(TerminalSettings.self, from: data) else {
            return TerminalSettings()
        }
        return settings
    }

    /// Salva le impostazioni (normalizzate) e le applica a tutti i terminali aperti.
    func updateSettings(_ newValue: TerminalSettings) {
        let normalized = newValue.normalized
        guard normalized != settings else { return }
        settings = normalized
        do {
            try FileManager.default.createDirectory(at: settingsURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            try encoder.encode(normalized).write(to: settingsURL, options: .atomic)
        } catch {
            lastError = "Impossibile salvare le impostazioni del terminale: \(error.localizedDescription)"
        }
        for host in hosts.values { host.apply(settings: normalized) }
    }

    /// Colori del tema per i terminali nuovi (la vista a schermo applica i suoi).
    func setPalette(_ palette: TerminalPalette) {
        self.palette = palette
    }

    // MARK: - Creazione, rinomina, chiusura

    /// Nuovo terminale (non ancora avviato). Claude riceve subito l'id di sessione di Cortex.
    @discardableResult
    func create(program: TerminalProgram, in project: Project, workspace: ChatWorkspace = .main, autoStart: Bool = true) -> TerminalRecord {
        ensureLoaded(project.id)
        let record = TerminalRecord(
            projectID: project.id,
            title: TerminalRecord.defaultTitle(for: program, existing: terminalsByProject[project.id] ?? []),
            program: program,
            workspace: workspace,
            claudeSessionID: program == .claude ? UUID().uuidString.lowercased() : nil
        )
        terminalsByProject[project.id, default: []].append(record)
        save(project.id)
        if autoStart { startRequests.insert(record.id) }
        return record
    }

    /// Vero una sola volta, per un terminale appena creato con `autoStart`.
    func consumeStartRequest(_ id: UUID) -> Bool {
        startRequests.remove(id) != nil
    }

    func rename(_ id: UUID, to title: String) {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, terminal(id: id)?.title != trimmed else { return }
        mutate(id) { $0.title = trimmed }
    }

    /// Chiude il terminale (dopo la conferma, se il processo è vivo): SIGHUP al gruppo, poi
    /// SIGTERM e SIGKILL se resiste; il record sparisce all'uscita del processo.
    func close(_ id: UUID) {
        guard terminal(id: id) != nil else { return }
        if isRunning(id) {
            closing.insert(id)
            terminate(id)
        } else {
            finalizeClose(id)
        }
    }

    private func finalizeClose(_ id: UUID) {
        closing.remove(id)
        startRequests.remove(id)
        pendingNotices[id] = nil
        silenceTimers.removeValue(forKey: id)?.cancel()
        activities[id] = nil
        hosts[id]?.callbacks = TerminalHostCallbacks()
        hosts[id] = nil
        runtimes[id] = nil
        activity?.removeTerminalAttention(terminalID: id)
        if visibleTerminalID == id { visibleTerminalID = nil }
        for (projectID, list) in terminalsByProject where list.contains(where: { $0.id == id }) {
            terminalsByProject[projectID]?.removeAll { $0.id == id }
            save(projectID)
        }
    }

    /// Chiude (dopo la conferma) e aspetta che il processo esca.
    func closeAndWait(_ id: UUID) async {
        close(id)
        await waitForExit(id)
    }

    // MARK: - Avvio

    /// Avvia il processo del terminale nel suo spazio di lavoro (fissato da qui in poi). Un
    /// agente in uno spazio già in scrittura chiede prima conferma (`force` = confermato).
    @discardableResult
    func start(_ id: UUID, project: Project, force: Bool = false) async -> StartOutcome {
        guard terminal(id: id) != nil else { return .failed("Terminale non trovato.") }
        guard !isRunning(id) else { return .alreadyRunning }
        validateWorkspace(id, project: project)
        guard let record = terminal(id: id) else { return .failed("Terminale non trovato.") }
        let path = workingPath(of: record, project: project)
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory), isDirectory.boolValue else {
            return fail(id, record: record, path: path, "La cartella di lavoro non esiste: \(path)")
        }
        if record.program.isAgent, !force, let holder = conflictingHolder(for: path, excluding: id) {
            return .needsConfirmation(holder)
        }

        let shell = TerminalCommandBuilder.shellPath(setting: settings.shellPath, environment: baseEnvironment)
        var provider: AgentProvider?
        var executable: String?
        var searchPath: String?
        if let kind = record.program.agentKind {
            guard let agents else { return fail(id, record: record, path: path, "Registro degli agenti non disponibile.") }
            await agents.ensureDetected()
            // Nel frattempo il terminale può essere stato chiuso o avviato.
            guard terminal(id: id) != nil, !isRunning(id) else { return .alreadyRunning }
            do {
                let resolved = try agents.terminalExecutable(for: kind)
                (provider, executable, searchPath) = (resolved.provider, resolved.path, resolved.searchPath)
            } catch {
                return fail(id, record: record, path: path, error.localizedDescription)
            }
        }
        let command: TerminalCommand
        do {
            command = try TerminalCommandBuilder.build(
                program: record.program, workingDirectory: path, shell: shell, provider: provider,
                executablePath: executable, searchPath: searchPath, claude: record.claudeLaunch,
                baseEnvironment: baseEnvironment
            )
        } catch {
            return fail(id, record: record, path: path, error.localizedDescription)
        }

        let host = makeHost()
        host.apply(settings: settings)
        if let palette { host.apply(palette: palette) }
        host.callbacks = callbacks(for: id)
        for notice in pendingNotices.removeValue(forKey: id) ?? [] { host.showNotice(notice) }
        hosts[id] = host
        nextGeneration += 1
        activities[id] = TerminalActivity()
        guard host.start(command) else {
            hosts[id] = nil
            return fail(id, record: record, path: path, "Il terminale non è partito (pty non disponibile).")
        }
        runtimes[id] = Runtime(
            state: .running, program: record.program, workingPath: path,
            lockKey: WorkspaceEditLock.key(for: path), pid: host.processID, generation: nextGeneration
        )
        mutate(id) { $0.lastActivity = .now }
        return .started
    }

    private func fail(_ id: UUID, record: TerminalRecord, path: String, _ message: String) -> StartOutcome {
        nextGeneration += 1
        runtimes[id] = Runtime(
            state: .failed(message), program: record.program, workingPath: path,
            lockKey: WorkspaceEditLock.key(for: path), pid: 0, generation: nextGeneration
        )
        return .failed(message)
    }

    /// Chi scrive già nello spazio (chat con scrittura, Sessione agente, altro terminale agente).
    func conflictingHolder(for path: String, excluding id: UUID) -> WorkspaceEditLock.Holder? {
        editLock.agentSessionHolder(for: path) ?? editLock.terminalHolder(for: path, excluding: id) ?? editLock.chatHolder(for: path)
    }

    /// Worktree sparito (sessione scartata, unita, cartella cancellata): si torna alla cartella
    /// principale.
    func validateWorkspace(_ id: UUID, project: Project) {
        guard let record = terminal(id: id), let sessionID = record.workspace.sessionID, !isRunning(id) else { return }
        let session = sessions?.session(id: sessionID)
        let path = session?.worktreePath ?? record.workspace.path ?? ""
        let exists = session != nil && session?.status != .completed && FileManager.default.fileExists(atPath: path)
        guard !exists else { return }
        mutate(id) { $0.workspace = .main }
        pendingNotices[id, default: []].append("Il worktree «\(record.workspace.title ?? "sessione")» non esiste più: il terminale riparte nella cartella principale.")
    }

    /// Cambia lo spazio di lavoro di un terminale fermo (uno vivo va riavviato: `restart`).
    /// - Returns: `false` se il processo è vivo (serve «Riavvia qui»).
    @discardableResult
    func setWorkspace(_ workspace: ChatWorkspace, for id: UUID) -> Bool {
        guard !Self.workspaceChangeNeedsRestart(isRunning: isRunning(id)) else { return false }
        mutate(id) { $0.workspace = workspace }
        return true
    }

    /// «Riavvia» (o «Riavvia qui» con un nuovo spazio): termina il processo vivo, aspetta che
    /// esca, poi ne avvia uno nuovo. Claude riprende la sua sessione se l'aveva usata.
    @discardableResult
    func restart(_ id: UUID, project: Project, workspace: ChatWorkspace? = nil, force: Bool = false) async -> StartOutcome {
        if let workspace, let record = terminal(id: id), record.workspace != workspace,
           let holder = record.program.isAgent && !force ? conflictingHolder(for: path(of: workspace, project: project), excluding: id) : nil {
            return .needsConfirmation(holder)
        }
        if isRunning(id) {
            terminate(id)
            await waitForExit(id)
        }
        if let workspace { mutate(id) { $0.workspace = workspace } }
        return await start(id, project: project, force: force || workspace != nil)
    }

    private func path(of workspace: ChatWorkspace, project: Project) -> String {
        workspace.path.flatMap { workspace.isMain ? nil : $0 } ?? project.rootPath
    }

    // MARK: - Terminazione

    /// SIGHUP al gruppo della shell e a quello del job in primo piano, poi SIGTERM e SIGKILL a
    /// intervalli se resistono (`ProcessGroup.escalate`, la stessa logica degli agenti).
    func terminate(_ id: UUID) {
        guard let runtime = runtimes[id], runtime.isRunning, let host = hosts[id] else { return }
        var groups = [host.processID > 0 ? host.processID : runtime.pid]
        if let foreground = host.foregroundProcessGroup(), foreground > 0, !groups.contains(foreground) { groups.append(foreground) }
        for group in groups where group > 0 {
            ProcessGroup.escalate(
                group, signals: [SIGHUP, SIGTERM, SIGKILL], interval: terminationInterval, queue: terminationQueue,
                isDone: { !ProcessGroup.isAlive(group) }
            )
        }
    }

    /// All'uscita dall'app: chiude tutti i processi (SIGHUP, poi SIGTERM e SIGKILL) e aspetta
    /// che escano, al massimo il tempo dei tre segnali più qualche secondo.
    func terminateAll() async {
        let live = runtimes.filter { $0.value.isRunning }.map(\.key)
        guard !live.isEmpty else { return }
        for id in live { terminate(id) }
        let limit = terminationInterval * 2 + .seconds(3)
        // Chi non è uscito in tempo (bloccato nel kernel) non trattiene l'uscita dall'app.
        let deadline = Task { [weak self] in
            try? await Task.sleep(for: limit)
            guard let self, !Task.isCancelled else { return }
            terminationDeadlinePassed = true
            for id in live { resumeExitWaiters(id) }
        }
        for id in live where !terminationDeadlinePassed { await waitForExit(id) }
        deadline.cancel()
        terminationDeadlinePassed = false
    }

    @ObservationIgnored private var terminationDeadlinePassed = false

    /// Attende l'uscita del processo (subito se non gira).
    func waitForExit(_ id: UUID) async {
        guard isRunning(id) else { return }
        await withCheckedContinuation { exitWaiters[id, default: []].append($0) }
    }

    private func resumeExitWaiters(_ id: UUID) {
        exitWaiters.removeValue(forKey: id)?.forEach { $0.resume() }
    }

    // MARK: - Eventi della vista

    private func callbacks(for id: UUID) -> TerminalHostCallbacks {
        TerminalHostCallbacks(
            output: { [weak self] in self?.handle(.output, for: id) },
            bell: { [weak self] in self?.handle(.bell, for: id) },
            exited: { [weak self] code in self?.processExited(id, code: code) },
            userInput: { [weak self] submitted in self?.userInput(id, submitted: submitted) },
            focusChanged: { [weak self] focused in if focused { self?.handle(.shown, for: id) } },
            titleChanged: { [weak self] title in self?.titleChanged(id, title: title) },
            zoom: { [weak self] step in
                guard let self else { return }
                updateSettings(settings.zoomed(step))
            }
        )
    }

    private func processExited(_ id: UUID, code: Int32?) {
        guard var runtime = runtimes[id], runtime.isRunning else { return }
        handle(.exited, for: id)
        runtime.state = .exited(code: code)
        runtime.activity = .idle
        runtimes[id] = runtime
        let message = code.map { "Processo terminato (codice \($0))" } ?? "Processo terminato (segnale)"
        hosts[id]?.showNotice(message)
        mutate(id) { $0.lastActivity = .now }
        resumeExitWaiters(id)
        if closing.contains(id) { finalizeClose(id) }
    }

    /// L'utente ha digitato nel terminale (`submitted` = Invio).
    func userInput(_ id: UUID, submitted: Bool) {
        handle(.userInput, for: id)
        // Claude: dal primo invio la sessione esiste, «Riapri» la riprende con --resume.
        if submitted, let record = terminal(id: id), record.program == .claude, record.claudeSessionID != nil, !record.claudeSessionUsed,
           runtimes[id]?.isRunning == true {
            mutate(id) {
                $0.claudeSessionUsed = true
                $0.lastActivity = .now
            }
        }
    }

    private func titleChanged(_ id: UUID, title: String) {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard runtimes[id]?.processTitle != trimmed else { return }
        runtimes[id]?.processTitle = trimmed.isEmpty ? nil : trimmed
    }

    /// La vista del terminale è a schermo (`nil` = nessuna): tornarci risolve l'Attenzione.
    func setVisibleTerminal(_ id: UUID?) {
        guard visibleTerminalID != id else { return }
        visibleTerminalID = id
        if let id { handle(.shown, for: id) }
    }

    func isFocusedAndVisible(_ id: UUID) -> Bool {
        visibleTerminalID == id && hosts[id]?.isFocusedInKeyWindow == true && isAppActive()
    }

    /// Applica un evento all'attività del terminale e ne esegue gli effetti.
    func handle(_ event: TerminalActivity.Event, for id: UUID) {
        guard let record = terminal(id: id) else { return }
        var activity = activities[id] ?? TerminalActivity()
        let effects = activity.handle(event, isAgent: record.program.isAgent, isFocusedAndVisible: isFocusedAndVisible(id))
        activities[id] = activity
        if runtimes[id]?.isRunning == true, runtimes[id]?.activity != activity.phase {
            runtimes[id]?.activity = activity.phase
        }
        if effects.armSilenceTimer, runtimes[id]?.isRunning == true {
            let timer = silenceTimers[id] ?? makeSilenceTimer()
            silenceTimers[id] = timer
            timer.schedule { [weak self] in self?.handle(.silenceElapsed, for: id) }
        }
        if effects.cancelSilenceTimer { silenceTimers[id]?.cancel() }
        if effects.raiseAttention {
            let detail = "\(record.program.label) nel terminale «\(record.title)» è fermo: forse aspetta una tua risposta o una conferma."
            self.activity?.raiseTerminalAttention(terminalID: record.id, projectID: record.projectID, title: "«\(record.title)» ti aspetta", detail: detail)
        }
        if effects.resolveAttention { self.activity?.resolveTerminalAttention(terminalID: id) }
    }

    // MARK: - Test

    /// Timer del silenzio armato (test: nessun timer resta dopo la chiusura).
    func hasSilenceTimer(_ id: UUID) -> Bool { silenceTimers[id]?.isPending == true }

    var silenceTimerCount: Int { silenceTimers.count }
}

extension ChatWorkspace {
    /// La cartella principale e i worktree delle Sessioni aperte (chat e terminali).
    @MainActor
    static func available(for project: Project, sessions: SessionStore?) -> [ChatWorkspace] {
        let worktrees = (sessions?.sessions(for: project.id) ?? [])
            .filter { $0.status != .completed && FileManager.default.fileExists(atPath: $0.worktreePath) }
            .map(ChatWorkspace.session)
        return [.main] + worktrees
    }
}
