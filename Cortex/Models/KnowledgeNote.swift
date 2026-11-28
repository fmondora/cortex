import Foundation

/// Un file Markdown dentro la cartella di un progetto.
struct KnowledgeNote: Identifiable, Hashable, Sendable {
    /// Il percorso relativo è unico dentro il progetto: lo usiamo come id.
    var id: String { relativePath }

    let title: String
    /// Percorso relativo alla root del progetto, separato da "/".
    let relativePath: String
    let modifiedAt: Date
    /// Contenuto grezzo del file, frontmatter incluso.
    let content: String
    /// Destinazioni dei `[[wikilink]]`, senza alias né heading, nell'ordine in cui compaiono.
    let wikilinks: [String]
    /// Tag stile Obsidian (`#tag` nel testo e `tags:` nel frontmatter), senza `#`.
    let tags: [String]

    var fileName: String { (relativePath as NSString).lastPathComponent }
    var fileStem: String { (fileName as NSString).deletingPathExtension }
    var folder: String {
        let dir = (relativePath as NSString).deletingLastPathComponent
        return dir.isEmpty ? "" : dir
    }

    /// Corpo del file senza frontmatter: è quello che va renderizzato.
    var body: String { NoteParser.splitFrontmatter(content).body }

    /// Note che contengono `query` nel titolo, nel percorso o nei tag (maiuscole ignorate).
    static func filter(_ notes: [KnowledgeNote], query: String) -> [KnowledgeNote] {
        let query = query.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return notes }
        return notes.filter {
            $0.title.localizedCaseInsensitiveContains(query)
                || $0.relativePath.localizedCaseInsensitiveContains(query)
                || $0.tags.contains { $0.localizedCaseInsensitiveContains(query) }
        }
    }
}
