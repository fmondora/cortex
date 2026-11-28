import Foundation

/// Esito del rilevamento di un provider.
struct AgentDetection: Hashable, Sendable {
    enum Version: Hashable, Sendable {
        case found(String)
        /// `--version` non ha risposto entro il timeout.
        case timedOut
        /// Uscita vuota o con errore.
        case unknown
    }

    enum State: Hashable, Sendable {
        case available(path: String, version: Version)
        case unavailable(reason: String)
    }

    var state: State

    var isAvailable: Bool {
        if case .available = state { return true }
        return false
    }

    var path: String? {
        if case .available(let path, _) = state { return path }
        return nil
    }

    /// «2.1.332 (Claude Code)», «versione non letta (timeout)», «non trovato nel PATH».
    var summary: String {
        switch state {
        case .available(_, .found(let version)): version
        case .available(_, .timedOut): "versione non letta (timeout)"
        case .available(_, .unknown): "versione sconosciuta"
        case .unavailable(let reason): reason
        }
    }

    static let notFoundReason = "non trovato nel PATH"
}

/// Rilevamento degli agenti: PATH reale dell'utente (dalla login shell, una volta), ricerca
/// degli eseguibili, `--version` con timeout. Tutto fuori dal main thread.
enum AgentDetector {
    static let beginMarker = "__CORTEX_PATH_BEGIN__"
    static let endMarker = "__CORTEX_PATH_END__"

    /// Da dove viene il PATH usato per cercare e lanciare gli agenti.
    enum PathSource: Hashable, Sendable {
        case loginShell(String)
        case fallback
    }

    /// PATH della login shell dell'utente. Prima interattiva (`-l -i -c`, per i PATH impostati
    /// in `.zshrc`, es. nvm), poi solo login (`-l -c`). `nil` se nessuna risponde entro il timeout.
    static func loginShellPATH(shell: String, timeout: Duration) async -> String? {
        let script = "printf '%s%s%s' \(beginMarker) \"$PATH\" \(endMarker)"
        for flags in [["-l", "-i", "-c"], ["-l", "-c"]] {
            guard let result = await ShortProcess.run(URL(fileURLWithPath: shell), flags + [script], environment: nil, timeout: timeout),
                  !result.timedOut, let path = extractPATH(from: result.output)
            else { continue }
            return path
        }
        return nil
    }

    /// Il PATH fra i marcatori (la shell interattiva può stampare altro prima e dopo).
    static func extractPATH(from output: String) -> String? {
        guard let begin = output.range(of: beginMarker),
              let end = output.range(of: endMarker, range: begin.upperBound..<output.endIndex)
        else { return nil }
        let path = output[begin.upperBound..<end.lowerBound].trimmingCharacters(in: .whitespacesAndNewlines)
        return path.isEmpty ? nil : path
    }

    /// Se la login shell non risponde: il PATH dell'app più le cartelle tipiche.
    static func fallbackPATH(appPATH: String?, home: String = NSHomeDirectory()) -> String {
        var parts = (appPATH ?? "").split(separator: ":").map(String.init)
        for extra in ["/opt/homebrew/bin", "/usr/local/bin", "\(home)/.local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        where !parts.contains(extra) {
            parts.append(extra)
        }
        return parts.joined(separator: ":")
    }

    /// Percorso assoluto dell'eseguibile: cercato nel PATH (poi nelle cartelle note) se è un
    /// nome, controllato se è un percorso.
    static func locate(_ executable: String, searchPath: String, knownDirectories: [String] = []) -> String? {
        let name = executable.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty else { return nil }
        let fileManager = FileManager.default
        func isExecutable(_ path: String) -> Bool {
            var isDirectory: ObjCBool = false
            return fileManager.fileExists(atPath: path, isDirectory: &isDirectory) && !isDirectory.boolValue
                && fileManager.isExecutableFile(atPath: path)
        }
        if name.contains("/") {
            let path = (name as NSString).expandingTildeInPath
            return path.hasPrefix("/") && isExecutable(path) ? path : nil
        }
        for directory in searchPath.split(separator: ":").map(String.init) + knownDirectories where !directory.isEmpty {
            let candidate = (directory as NSString).appendingPathComponent(name)
            if isExecutable(candidate) { return candidate }
        }
        return nil
    }

    /// Prima riga non vuota di `<eseguibile> --version`.
    static func version(of path: String, searchPath: String, timeout: Duration) async -> AgentDetection.Version {
        var environment = ProcessInfo.processInfo.environment
        environment["PATH"] = searchPath
        guard let result = await ShortProcess.run(URL(fileURLWithPath: path), ["--version"], environment: environment, timeout: timeout) else {
            return .unknown
        }
        if result.timedOut { return .timedOut }
        guard result.status == 0,
              let line = result.output.split(whereSeparator: \.isNewline).map({ $0.trimmingCharacters(in: .whitespaces) }).first(where: { !$0.isEmpty })
        else { return .unknown }
        return .found(String(line.prefix(80)))
    }

    /// `home`: dove cercare le cartelle d'installazione note (`~/.grok/bin`); `nil` le salta.
    static func detect(_ provider: AgentProvider, searchPath: String, versionTimeout: Duration, home: String? = nil) async -> AgentDetection {
        if provider.executable.trimmingCharacters(in: .whitespaces).isEmpty {
            return AgentDetection(state: .unavailable(reason: "comando non configurato (Impostazioni › Agenti)"))
        }
        let known = home.map { AgentProvider.knownDirectories(for: provider.kind, home: $0) } ?? []
        guard let path = locate(provider.executable, searchPath: searchPath, knownDirectories: known) else {
            let reason: String
            if provider.executable.contains("/") {
                reason = "eseguibile non trovato: \(provider.executable)"
            } else if let home, !known.isEmpty {
                let shown = known.map { $0.hasPrefix(home + "/") ? "~" + $0.dropFirst(home.count) : $0 }
                reason = "\(AgentDetection.notFoundReason) né in \(shown.joined(separator: ", "))"
            } else {
                reason = AgentDetection.notFoundReason
            }
            return AgentDetection(state: .unavailable(reason: reason))
        }
        return AgentDetection(state: .available(path: path, version: await version(of: path, searchPath: searchPath, timeout: versionTimeout)))
    }

    /// Tutti i provider in parallelo.
    static func detectAll(_ providers: [AgentProvider], searchPath: String, versionTimeout: Duration, home: String? = nil) async -> [AgentProvider.Kind: AgentDetection] {
        await withTaskGroup(of: (AgentProvider.Kind, AgentDetection).self) { group in
            for provider in providers {
                group.addTask { (provider.kind, await detect(provider, searchPath: searchPath, versionTimeout: versionTimeout, home: home)) }
            }
            var result: [AgentProvider.Kind: AgentDetection] = [:]
            for await (kind, detection) in group { result[kind] = detection }
            return result
        }
    }
}

/// Processo breve con timeout (PATH della shell, `--version`): stdout e stderr insieme, stdin
/// chiuso, nessuna shell aggiunta. Allo scadere uccide l'intero gruppo di processi.
enum ShortProcess {
    struct Result: Sendable {
        var status: Int32
        var output: String
        var timedOut: Bool
    }

    private final class Buffer: @unchecked Sendable {
        private let lock = NSLock()
        private var stored = Data()
        var data: Data {
            get { lock.withLock { stored } }
            set { lock.withLock { stored = newValue } }
        }
    }

    /// `nil` se il processo non parte.
    static func run(_ executable: URL, _ arguments: [String], environment: [String: String]?, timeout: Duration) async -> Result? {
        await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .utility).async {
                continuation.resume(returning: runBlocking(executable, arguments, environment: environment, timeout: timeout))
            }
        }
    }

    private static func runBlocking(_ executable: URL, _ arguments: [String], environment: [String: String]?, timeout: Duration) -> Result? {
        let process = Process()
        process.executableURL = executable
        process.arguments = arguments
        if let environment { process.environment = environment }
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        process.standardInput = FileHandle.nullDevice
        let exited = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in exited.signal() }
        do { try process.run() } catch { return nil }
        // Il figlio ha un suo gruppo di processi (Process lo crea così): lo si può uccidere tutto.
        let pid = process.processIdentifier

        let buffer = Buffer()
        let reading = DispatchGroup()
        DispatchQueue.global(qos: .utility).async(group: reading) {
            buffer.data = pipe.fileHandleForReading.readDataToEndOfFile()
        }
        let seconds = Double(timeout.components.seconds) + Double(timeout.components.attoseconds) / 1e18
        var timedOut = false
        if exited.wait(timeout: .now() + seconds) == .timedOut {
            timedOut = true
            kill(-pid, SIGKILL)
            kill(pid, SIGKILL)
            exited.wait()
        }
        // Un nipote rimasto vivo può tenere aperta la pipe: non si aspetta all'infinito.
        _ = reading.wait(timeout: .now() + 1)
        return Result(status: process.terminationStatus, output: String(decoding: buffer.data, as: UTF8.self), timedOut: timedOut)
    }
}
