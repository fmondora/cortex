import Foundation

/// Un progetto è una cartella su disco che Cortex tiene d'occhio.
struct Project: Identifiable, Codable, Hashable, Sendable {
    let id: UUID
    var name: String
    /// Percorso assoluto della cartella root.
    var rootPath: String
    var dateAdded: Date
    /// Tema del progetto; `nil` = usa il tema dell'app. Opzionale: i projects.json
    /// scritti prima di questo campo si leggono senza migrazione.
    var themeID: String?

    init(id: UUID = UUID(), name: String, rootPath: String, dateAdded: Date = .now, themeID: String? = nil) {
        self.id = id
        self.name = name
        self.rootPath = rootPath
        self.dateAdded = dateAdded
        self.themeID = themeID
    }

    /// Crea un progetto a partire da una cartella; il nome è quello della cartella.
    init(folder: URL, dateAdded: Date = .now) {
        let standardized = folder.standardizedFileURL
        self.init(name: standardized.lastPathComponent, rootPath: standardized.path, dateAdded: dateAdded)
    }

    var rootURL: URL { URL(fileURLWithPath: rootPath, isDirectory: true) }

    var abbreviatedPath: String { (rootPath as NSString).abbreviatingWithTildeInPath }

    var folderExists: Bool {
        var isDirectory: ObjCBool = false
        return FileManager.default.fileExists(atPath: rootPath, isDirectory: &isDirectory) && isDirectory.boolValue
    }
}
