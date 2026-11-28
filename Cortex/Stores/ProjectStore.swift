import Foundation
import Observation

/// Elenco dei progetti, persistito in JSON.
@Observable
@MainActor
final class ProjectStore {
    private(set) var projects: [Project] = []
    /// Ultimo errore di caricamento/salvataggio, da mostrare all'utente.
    var lastError: String?

    @ObservationIgnored let fileURL: URL

    /// ~/Library/Application Support/Cortex/projects.json
    nonisolated static var defaultFileURL: URL {
        URL.applicationSupportDirectory
            .appendingPathComponent("Cortex", isDirectory: true)
            .appendingPathComponent("projects.json")
    }

    /// Formato su disco, versionato per eventuali migrazioni.
    private struct StoredFile: Codable {
        var version: Int
        var projects: [Project]
    }

    init(fileURL: URL = ProjectStore.defaultFileURL, autoload: Bool = true) {
        self.fileURL = fileURL
        if autoload { load() }
    }

    // MARK: - Query

    func project(id: UUID?) -> Project? {
        guard let id else { return nil }
        return projects.first { $0.id == id }
    }

    // MARK: - Modifiche

    /// Aggiunge la cartella come progetto. Se è già presente restituisce quello esistente.
    @discardableResult
    func addProject(at folder: URL) -> Project {
        let candidate = Project(folder: folder)
        if let existing = projects.first(where: { $0.rootPath == candidate.rootPath }) {
            return existing
        }
        projects.append(candidate)
        persist()
        return candidate
    }

    /// Imposta il tema del progetto (`nil` = tema dell'app).
    func setTheme(_ themeID: String?, for projectID: UUID) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        projects[index].themeID = themeID
        persist()
    }

    /// Rimuove il progetto dalla lista. Non tocca i file su disco.
    func removeProject(id: UUID) {
        projects.removeAll { $0.id == id }
        persist()
    }

    // MARK: - Persistenza

    func load() {
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: fileURL.path) else {
            projects = []
            return
        }
        do {
            let data = try Data(contentsOf: fileURL)
            projects = try Self.decoder.decode(StoredFile.self, from: data).projects
        } catch {
            // Non sovrascrivere un file illeggibile al prossimo salvataggio: mettilo da parte.
            projects = []
            let backup = fileURL.deletingPathExtension()
                .appendingPathExtension("corrupt-\(Int(Date.now.timeIntervalSince1970)).json")
            do {
                try fileManager.moveItem(at: fileURL, to: backup)
                lastError = "projects.json illeggibile, spostato in \(backup.lastPathComponent): \(error.localizedDescription)"
            } catch {
                // Se non riesco a metterlo da parte, non salvo affatto: meglio perdere le modifiche
                // di questa sessione che il file originale.
                savingDisabled = true
                lastError = "projects.json illeggibile e non spostabile: le modifiche non verranno salvate. \(error.localizedDescription)"
            }
        }
    }

    /// Vero se il file su disco è illeggibile e non è stato possibile metterlo da parte.
    @ObservationIgnored private(set) var savingDisabled = false

    func save() throws {
        guard !savingDisabled else { return }
        try FileManager.default.createDirectory(
            at: fileURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        let data = try Self.encoder.encode(StoredFile(version: 1, projects: projects))
        try data.write(to: fileURL, options: .atomic)
    }

    private func persist() {
        do {
            try save()
        } catch {
            lastError = "Salvataggio progetti non riuscito: \(error.localizedDescription)"
        }
    }

    private static var encoder: JSONEncoder {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        encoder.dateEncodingStrategy = .iso8601
        return encoder
    }

    private static var decoder: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return decoder
    }
}
