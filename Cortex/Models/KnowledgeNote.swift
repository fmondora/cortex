import Foundation

/// Metadati di un file Markdown dentro la cartella di un progetto.
///
/// Leggerezza: qui non c'è il contenuto. Titolo e tag vengono da una lettura limitata
/// (`KnowledgeScanner.metadataReadLimit`) all'inizio del file; il corpo si carica solo
/// quando la nota viene aperta (`NoteDocument`).
struct KnowledgeNote: Identifiable, Hashable, Sendable {
    /// Il percorso relativo è unico dentro il progetto: lo usiamo come id.
    var id: String { relativePath }

    let title: String
    /// Percorso relativo alla root del progetto, separato da "/".
    let relativePath: String
    let modifiedAt: Date
    /// Dimensione in byte: con `modifiedAt` permette di riusare i metadati alla scansione successiva.
    let fileSize: Int
    /// Tag stile Obsidian (`#tag` nel testo letto e `tags:` nel frontmatter), senza `#`.
    let tags: [String]

    init(title: String, relativePath: String, modifiedAt: Date, fileSize: Int = 0, tags: [String]) {
        self.title = title
        self.relativePath = relativePath
        self.modifiedAt = modifiedAt
        self.fileSize = fileSize
        self.tags = tags
    }

    /// Stessa nota sotto un altro percorso (sottoalbero riscandito a parte).
    func moved(to relativePath: String) -> KnowledgeNote {
        KnowledgeNote(title: title, relativePath: relativePath, modifiedAt: modifiedAt, fileSize: fileSize, tags: tags)
    }

    var fileName: String { (relativePath as NSString).lastPathComponent }
    var fileStem: String { (fileName as NSString).deletingPathExtension }
    var folder: String {
        let dir = (relativePath as NSString).deletingLastPathComponent
        return dir.isEmpty ? "" : dir
    }

    func matches(_ query: String) -> Bool {
        title.localizedCaseInsensitiveContains(query)
            || relativePath.localizedCaseInsensitiveContains(query)
            || tags.contains { $0.localizedCaseInsensitiveContains(query) }
    }

    /// Note che contengono `query` nel titolo, nel percorso o nei tag (maiuscole ignorate).
    static func filter(_ notes: [KnowledgeNote], query: String) -> [KnowledgeNote] {
        let query = query.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return notes }
        return notes.filter { $0.matches(query) }
    }
}
