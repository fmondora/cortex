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
}
