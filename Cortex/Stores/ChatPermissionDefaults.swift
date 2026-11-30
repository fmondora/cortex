import Foundation
import Observation

/// Permessi predefiniti delle chat per progetto, in `chat-permissions.json` (versionato,
/// scrittura atomica). File mancante o illeggibile = default sicuri (tutto spento); un file
/// illeggibile viene messo da parte, non sovrascritto. Una chat nuova copia i predefiniti del
/// suo progetto alla creazione; poi è indipendente.
@Observable
@MainActor
final class ChatPermissionDefaults {
    private(set) var byProject: [UUID: ChatPermissions] = [:]
    private(set) var warning: String?

    @ObservationIgnored let fileURL: URL

    static let fileVersion = 1
    static let fileName = "chat-permissions.json"

    private struct StoredFile: Codable {
        var version: Int
        /// Per `projectID.uuidString`.
        var projects: [String: ChatPermissions]
    }

    init(directory: URL) {
        fileURL = directory.appendingPathComponent(Self.fileName)
        load()
    }

    func permissions(for projectID: UUID) -> ChatPermissions {
        byProject[projectID] ?? .safe
    }

    /// Salva i predefiniti del progetto; con problemi (regole non valide) non salva.
    @discardableResult
    func set(_ permissions: ChatPermissions, for projectID: UUID) -> [String] {
        let issues = permissions.issues
        guard issues.isEmpty else { return issues }
        guard self.permissions(for: projectID) != permissions else { return [] }
        byProject[projectID] = permissions == .safe ? nil : permissions
        persist()
        return []
    }

    /// Aggiunge regole (e i server del progetto) ai predefiniti: «Consenti nel progetto».
    func add(rules: [String], projectServers: Bool, for projectID: UUID) {
        var permissions = permissions(for: projectID)
        for rule in rules where ChatPermissionRule.issue(rule) == nil { permissions = permissions.adding(rule) }
        if projectServers { permissions.projectServers = true }
        set(permissions, for: projectID)
    }

    private func load() {
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: fileURL.path) else { return }
        do {
            let stored = try JSONDecoder().decode(StoredFile.self, from: Data(contentsOf: fileURL))
            guard stored.version <= Self.fileVersion else {
                warning = "\(Self.fileName) è di una versione più recente di Cortex: si usano i permessi sicuri."
                return
            }
            for (key, permissions) in stored.projects {
                guard let id = UUID(uuidString: key), permissions.issues.isEmpty else { continue }
                byProject[id] = permissions
            }
        } catch {
            let stamp = Int(Date().timeIntervalSince1970)
            let backup = fileURL.deletingLastPathComponent().appendingPathComponent("chat-permissions.corrotto-\(stamp).json")
            try? fileManager.moveItem(at: fileURL, to: backup)
            warning = "\(Self.fileName) non era leggibile ed è stato rinominato in \(backup.lastPathComponent): si usano i permessi sicuri."
        }
    }

    private func persist() {
        do {
            try FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
            let projects = Dictionary(uniqueKeysWithValues: byProject.map { ($0.key.uuidString, $0.value) })
            try encoder.encode(StoredFile(version: Self.fileVersion, projects: projects)).write(to: fileURL, options: .atomic)
            warning = nil
        } catch {
            warning = "Impossibile salvare \(Self.fileName): \(error.localizedDescription)"
        }
    }
}
