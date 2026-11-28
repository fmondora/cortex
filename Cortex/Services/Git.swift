import Foundation

/// Esito di un comando git.
struct GitResult: Sendable {
    var status: Int32
    var stdout: String
    var stderr: String

    var succeeded: Bool { status == 0 }
}

enum GitError: LocalizedError, Equatable {
    /// Il comando è terminato con errore: messaggio di git (stderr, o stdout se vuoto).
    case failed(command: String, message: String)
    /// `/usr/bin/git` non si avvia (Command Line Tools assenti).
    case unavailable(String)

    var errorDescription: String? {
        switch self {
        case .failed(let command, let message):
            message.isEmpty ? "«git \(command)» non è riuscito." : "«git \(command)» non è riuscito: \(message)"
        case .unavailable(let message):
            "Impossibile eseguire git: \(message)"
        }
    }
}

/// Esecuzione di git: `/usr/bin/git` con argomenti in array (mai una shell), fuori dal main
/// thread, stdout e stderr catturati. Nessuna richiesta interattiva (credenziali, editor).
enum Git {
    static let executable = URL(fileURLWithPath: "/usr/bin/git")

    /// Esegue `git <arguments>` nella cartella indicata e restituisce l'esito, anche se fallisce.
    static func run(_ arguments: [String], in directory: URL) async throws -> GitResult {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(with: Result { try runBlocking(arguments, in: directory) })
            }
        }
    }

    /// Come `run`, ma un esito non zero diventa `GitError.failed` con il messaggio di git.
    @discardableResult
    static func check(_ arguments: [String], in directory: URL) async throws -> GitResult {
        let result = try await run(arguments, in: directory)
        guard result.succeeded else {
            throw GitError.failed(command: arguments.first ?? "", message: message(of: result))
        }
        return result
    }

    /// Messaggio leggibile: stderr, altrimenti stdout (i conflitti di merge escono su stdout).
    static func message(of result: GitResult) -> String {
        let stderr = result.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        let stdout = result.stdout.trimmingCharacters(in: .whitespacesAndNewlines)
        return [stdout, stderr].filter { !$0.isEmpty }.joined(separator: "\n")
    }

    private final class Output: @unchecked Sendable {
        var data = Data()
    }

    private static func runBlocking(_ arguments: [String], in directory: URL) throws -> GitResult {
        let process = Process()
        process.executableURL = executable
        process.arguments = arguments
        process.currentDirectoryURL = directory
        var environment = ProcessInfo.processInfo.environment
        environment["GIT_TERMINAL_PROMPT"] = "0"
        environment["GIT_EDITOR"] = "true"
        environment["GIT_MERGE_AUTOEDIT"] = "no"
        // Niente lock opzionali per i comandi di sola lettura (status) mentre altri lavorano.
        environment["GIT_OPTIONAL_LOCKS"] = "0"
        process.environment = environment
        let out = Pipe()
        let err = Pipe()
        process.standardOutput = out
        process.standardError = err
        process.standardInput = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            throw GitError.unavailable(error.localizedDescription)
        }
        // Le due pipe si leggono in parallelo: una piena bloccherebbe git per sempre.
        let stdout = Output()
        let group = DispatchGroup()
        DispatchQueue.global(qos: .userInitiated).async(group: group) {
            stdout.data = out.fileHandleForReading.readDataToEndOfFile()
        }
        let stderr = err.fileHandleForReading.readDataToEndOfFile()
        group.wait()
        process.waitUntilExit()
        return GitResult(
            status: process.terminationStatus,
            stdout: String(decoding: stdout.data, as: UTF8.self),
            stderr: String(decoding: stderr, as: UTF8.self)
        )
    }
}
