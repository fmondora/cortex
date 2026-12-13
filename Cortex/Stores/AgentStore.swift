import Foundation
import Observation

/// Registro degli agenti (persistito in `agents.json`) e rilevamento sul Mac: lazy, una sola
/// volta per avvio dell'app, fuori dal main thread, con cache in memoria. «Rileva di nuovo»
/// in Impostazioni lo ripete.
@Observable
@MainActor
final class AgentStore {
    private(set) var providers: [AgentProvider] = AgentProvider.allDefaults
    /// Impostazioni della chat di progetto (modalità iniziale, modello, argomenti extra).
    private(set) var chatSettings = ChatSettings()
    private(set) var detections: [AgentProvider.Kind: AgentDetection] = [:]
    private(set) var isDetecting = false
    /// PATH usato per cercare e lanciare gli agenti (`nil` prima del primo rilevamento).
    private(set) var searchPath: String?
    private(set) var pathSource: AgentDetector.PathSource?
    var lastError: String?

    @ObservationIgnored let fileURL: URL
    @ObservationIgnored private let shell: String
    @ObservationIgnored private let pathTimeout: Duration
    @ObservationIgnored private let versionTimeout: Duration
    /// PATH già noto (test): salta la login shell.
    @ObservationIgnored private let fixedSearchPath: String?
    /// Home in cui cercare le cartelle d'installazione note (`~/.grok/bin`); `nil` le salta.
    @ObservationIgnored private let home: String?
    @ObservationIgnored private var detection: Task<Void, Never>?

    static let fileVersion = 1

    private struct StoredFile: Codable {
        var version: Int
        var providers: [AgentProvider]
        /// Facoltativo: i file scritti prima della chat non lo hanno.
        var chat: ChatSettings?
    }

    init(
        directory: URL = SessionStore.defaultDirectory,
        autoload: Bool = true,
        shell: String? = nil,
        searchPath: String? = nil,
        pathTimeout: Duration = .seconds(4),
        versionTimeout: Duration = .seconds(4),
        home: String? = nil
    ) {
        fileURL = directory.appendingPathComponent("agents.json")
        self.shell = shell ?? ProcessInfo.processInfo.environment["SHELL"].flatMap { $0.isEmpty ? nil : $0 } ?? "/bin/zsh"
        fixedSearchPath = searchPath
        // Con un PATH fisso (test) le cartelle note si cercano solo in una home passata
        // esplicitamente: i test non devono mai trovare (e lanciare) gli agenti veri.
        self.home = home ?? (searchPath == nil ? NSHomeDirectory() : nil)
        self.pathTimeout = pathTimeout
        self.versionTimeout = versionTimeout
        if autoload { load() }
    }

    // MARK: - Query

    func provider(_ kind: AgentProvider.Kind) -> AgentProvider {
        providers.first { $0.kind == kind } ?? .defaults(for: kind)
    }

    func detection(for kind: AgentProvider.Kind) -> AgentDetection? {
        detections[kind]
    }

    var hasDetected: Bool { searchPath != nil && !isDetecting }

    enum LaunchError: LocalizedError, Equatable {
        case notDetected
        case unavailable(name: String, reason: String)
        case cannotContinue(name: String)

        var errorDescription: String? {
            switch self {
            case .notDetected: "Rilevamento degli agenti non ancora concluso."
            case .unavailable(let name, let reason): "\(name) non è disponibile: \(reason)."
            case .cannotContinue(let name): "\(name) non ha argomenti per continuare la conversazione: impostali in Impostazioni › Agenti."
            }
        }
    }

    /// Comando per lanciare `kind` su un worktree, dal rilevamento in cache. Con `continuing`
    /// usa gli argomenti che riprendono l'ultima conversazione dell'agente nel worktree.
    func command(for kind: AgentProvider.Kind, prompt: String, worktree: URL, continuing: Bool = false) throws -> AgentCommand {
        let provider = provider(kind)
        if continuing, !provider.canContinue { throw LaunchError.cannotContinue(name: provider.name) }
        guard let searchPath, let detection = detections[kind] else { throw LaunchError.notDetected }
        guard let path = detection.path else {
            throw LaunchError.unavailable(name: provider.name, reason: detection.summary)
        }
        let launchPath = Self.launchPath(searchPath: searchPath, executablePath: path, provider: provider)
        return provider.command(prompt: prompt, worktree: worktree, executablePath: path, searchPath: launchPath, continuing: continuing)
    }

    /// Trovato in una cartella nota fuori dal PATH (es. ~/.grok/bin): la si aggiunge in coda.
    private static func launchPath(searchPath: String, executablePath path: String, provider: AgentProvider) -> String {
        let directory = (path as NSString).deletingLastPathComponent
        let components = searchPath.split(separator: ":").map(String.init)
        let foundOutsidePATH = !provider.executable.contains("/") && !components.contains(directory)
        return foundOutsidePATH ? (components + [directory]).joined(separator: ":") : searchPath
    }

    /// Comando di Claude Code per un turno della chat: eseguibile e variabili del provider Claude
    /// dal registro, argomenti costruiti dalla chat. Rifiuta i flag pericolosi anche qui.
    func chatCommand(arguments: [String], workingDirectory: URL) throws -> AgentCommand {
        let provider = provider(.claude)
        let dangerous = AgentSafety.dangerousArguments(in: arguments)
        guard dangerous.isEmpty else {
            throw LaunchError.unavailable(name: provider.name, reason: "argomenti non ammessi nella chat (\(dangerous.joined(separator: " ")))")
        }
        guard let searchPath, let detection = detections[.claude] else { throw LaunchError.notDetected }
        guard let path = detection.path else {
            throw LaunchError.unavailable(name: provider.name, reason: detection.summary)
        }
        let launchPath = Self.launchPath(searchPath: searchPath, executablePath: path, provider: provider)
        return provider.command(arguments: arguments, workingDirectory: workingDirectory, executablePath: path, searchPath: launchPath)
    }

    /// Eseguibile risolto, PATH di lancio e provider per un agente in un terminale (forma
    /// interattiva: gli argomenti li costruisce `TerminalCommandBuilder`).
    func terminalExecutable(for kind: AgentProvider.Kind) throws -> (provider: AgentProvider, path: String, searchPath: String) {
        let provider = provider(kind)
        guard let searchPath, let detection = detections[kind] else { throw LaunchError.notDetected }
        guard let path = detection.path else {
            throw LaunchError.unavailable(name: provider.name, reason: detection.summary)
        }
        return (provider, path, Self.launchPath(searchPath: searchPath, executablePath: path, provider: provider))
    }

    /// Salva le impostazioni della chat; con problemi (flag pericolosi o riservati) non salva.
    @discardableResult
    func updateChatSettings(_ settings: ChatSettings) -> [String] {
        let issues = settings.issues
        guard issues.isEmpty else { return issues }
        guard settings != chatSettings else { return [] }
        chatSettings = settings
        persist()
        return []
    }

    // MARK: - Rilevamento

    /// Alla prima richiesta (foglio «Avvia sessione», Impostazioni): una volta per avvio.
    func detectIfNeeded() {
        guard searchPath == nil, detection == nil else { return }
        detection = Task { await runDetection(resolvePath: true) }
    }

    /// «Rileva di nuovo»: rilegge anche il PATH della login shell.
    func redetect() async {
        if let detection { await detection.value }
        detection = Task { await runDetection(resolvePath: true) }
        await detection?.value
    }

    /// Attende il rilevamento in corso.
    func waitForDetection() async {
        await detection?.value
    }

    /// Rileva se non è ancora stato fatto (in questo avvio) e aspetta l'esito.
    func ensureDetected() async {
        detectIfNeeded()
        await waitForDetection()
    }

    private func runDetection(resolvePath: Bool) async {
        isDetecting = true
        defer {
            isDetecting = false
            detection = nil
        }
        if resolvePath || searchPath == nil {
            if let fixedSearchPath {
                searchPath = fixedSearchPath
                pathSource = .loginShell(shell)
            } else if let path = await AgentDetector.loginShellPATH(shell: shell, timeout: pathTimeout) {
                searchPath = path
                pathSource = .loginShell(shell)
            } else {
                searchPath = AgentDetector.fallbackPATH(appPATH: ProcessInfo.processInfo.environment["PATH"])
                pathSource = .fallback
            }
        }
        guard let searchPath else { return }
        detections = await AgentDetector.detectAll(providers, searchPath: searchPath, versionTimeout: versionTimeout, home: home)
    }

    /// Ricontrolla un solo provider (dopo una modifica in Impostazioni), col PATH in cache.
    private func redetect(_ kind: AgentProvider.Kind) {
        guard let searchPath else { return }
        let provider = provider(kind)
        let timeout = versionTimeout
        let home = home
        Task {
            let result = await AgentDetector.detect(provider, searchPath: searchPath, versionTimeout: timeout, home: home)
            // Nel frattempo il provider può essere cambiato di nuovo.
            if self.provider(kind) == provider { detections[kind] = result }
        }
    }

    // MARK: - Modifiche

    func update(_ provider: AgentProvider) {
        guard let index = providers.firstIndex(where: { $0.kind == provider.kind }), providers[index] != provider else { return }
        let executableChanged = providers[index].executable != provider.executable
        providers[index] = provider
        persist()
        if executableChanged { redetect(provider.kind) }
    }

    func resetToDefault(_ kind: AgentProvider.Kind) {
        update(.defaults(for: kind))
    }

    // MARK: - Persistenza

    func load() {
        guard FileManager.default.fileExists(atPath: fileURL.path) else { return }
        do {
            let stored = try JSONDecoder().decode(StoredFile.self, from: Data(contentsOf: fileURL))
            guard stored.version <= Self.fileVersion else {
                lastError = "agents.json è di una versione più recente di Cortex: si usano i comandi predefiniti."
                return
            }
            // Impostazioni della chat non valide (scritte a mano): si torna ai default.
            if let chat = stored.chat { chatSettings = chat.issues.isEmpty ? chat : ChatSettings() }
            // Ogni tipo una volta, nell'ordine dei default; i tipi mancanti tornano ai default,
            // e così i default di una versione precedente mai modificati (Qwen sul modello
            // locale; Codex che partiva su Ollama torna all'account in ~/.codex).
            // Quelli personalizzati restano come sono.
            var migrated = false
            providers = AgentProvider.Kind.allCases.map { kind in
                guard let provider = stored.providers.first(where: { $0.kind == kind }) else { return .defaults(for: kind) }
                guard AgentProvider.legacyDefaults(for: kind).contains(provider) else { return provider }
                migrated = true
                return .defaults(for: kind)
            }
            if migrated { persist() }
        } catch {
            let stamp = Int(Date().timeIntervalSince1970)
            let backup = fileURL.deletingLastPathComponent().appendingPathComponent("agents.corrupt-\(stamp).json")
            try? FileManager.default.moveItem(at: fileURL, to: backup)
            lastError = "agents.json non era leggibile ed è stato rinominato in \(backup.lastPathComponent)."
        }
    }

    private func persist() {
        do {
            try FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            try encoder.encode(StoredFile(version: Self.fileVersion, providers: providers, chat: chatSettings)).write(to: fileURL, options: .atomic)
        } catch {
            lastError = "Impossibile salvare gli agenti: \(error.localizedDescription)"
        }
    }
}
