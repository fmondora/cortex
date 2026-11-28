import Foundation

/// Trova ricorsivamente i file Markdown nella cartella di un progetto.
struct KnowledgeScanner: Sendable {
    enum ScanError: LocalizedError, Equatable {
        case rootNotFound(String)
        case unreadable(String)

        var errorDescription: String? {
            switch self {
            case .rootNotFound(let path): "La cartella \(path) non esiste."
            case .unreadable(let path): "Impossibile leggere la cartella \(path)."
            }
        }
    }

    static let defaultExcludedDirectories: Set<String> = [".git", "node_modules", ".obsidian"]
    static let markdownExtensions: Set<String> = ["md", "markdown"]

    /// Nomi di cartella saltati a qualunque profondità.
    var excludedDirectories: Set<String> = Self.defaultExcludedDirectories
    /// File più grandi di così vengono ignorati.
    var maxFileSize: Int = 2_000_000
    /// Tetto di sicurezza sul numero di note lette.
    var maxNotes: Int = 5_000

    struct ScanResult: Sendable {
        var notes: [KnowledgeNote]
        /// `true` se la cartella contiene altre note oltre `maxNotes`, non lette.
        var isTruncated: Bool
    }

    func scan(root: URL) throws -> ScanResult {
        let fileManager = FileManager.default
        var isDirectory: ObjCBool = false
        guard fileManager.fileExists(atPath: root.path, isDirectory: &isDirectory), isDirectory.boolValue else {
            throw ScanError.rootNotFound(root.path)
        }

        let resolvedRoot = root.standardizedFileURL.resolvingSymlinksInPath()
        let keys: [URLResourceKey] = [
            .isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey, .contentModificationDateKey, .fileSizeKey,
        ]
        guard let enumerator = fileManager.enumerator(
            at: resolvedRoot,
            includingPropertiesForKeys: keys,
            options: [.skipsPackageDescendants],
            errorHandler: { _, _ in true }
        ) else {
            throw ScanError.unreadable(root.path)
        }

        var notes: [KnowledgeNote] = []
        var isTruncated = false
        while let url = enumerator.nextObject() as? URL {
            var values = try? url.resourceValues(forKeys: Set(keys))
            if values?.isDirectory == true {
                if excludedDirectories.contains(url.lastPathComponent) {
                    enumerator.skipDescendants()
                }
                continue
            }
            guard Self.markdownExtensions.contains(url.pathExtension.lowercased()) else { continue }
            // Un .md symlink (es. CLAUDE.md -> AGENTS.md) conta, ma solo se punta a un file
            // Markdown dentro il progetto: una cartella clonata non deve poter far leggere e
            // mostrare file arbitrari dell'utente. Le cartelle symlink non vengono seguite (cicli).
            if values?.isSymbolicLink == true {
                let target = url.resolvingSymlinksInPath()
                guard target.path.hasPrefix(resolvedRoot.path + "/"),
                      Self.markdownExtensions.contains(target.pathExtension.lowercased())
                else { continue }
                values = try? target.resourceValues(forKeys: Set(keys))
            }
            guard values?.isRegularFile == true else { continue }
            if let size = values?.fileSize, size > maxFileSize { continue }
            if notes.count >= maxNotes {
                isTruncated = true
                break
            }
            guard let content = Self.readText(at: url) else { continue }

            let relativePath = Self.relativePath(of: url, under: resolvedRoot)
            notes.append(Self.makeNote(
                relativePath: relativePath,
                content: content,
                modifiedAt: values?.contentModificationDate ?? .distantPast
            ))
        }

        let sorted = notes.sorted { $0.relativePath.localizedStandardCompare($1.relativePath) == .orderedAscending }
        return ScanResult(notes: sorted, isTruncated: isTruncated)
    }

    /// UTF-8 se valido, poi Windows-1252, infine Latin-1 (che accetta qualunque sequenza di byte).
    static func readText(at url: URL) -> String? {
        guard let data = try? Data(contentsOf: url) else { return nil }
        return String(data: data, encoding: .utf8)
            ?? String(data: data, encoding: .windowsCP1252)
            ?? String(data: data, encoding: .isoLatin1)
    }

    static func makeNote(relativePath: String, content: String, modifiedAt: Date) -> KnowledgeNote {
        let stem = ((relativePath as NSString).lastPathComponent as NSString).deletingPathExtension
        return KnowledgeNote(
            title: NoteParser.title(of: content, fallback: stem),
            relativePath: relativePath,
            modifiedAt: modifiedAt,
            content: content,
            wikilinks: NoteParser.wikilinks(in: content),
            tags: NoteParser.tags(in: content)
        )
    }

    /// Le cartelle intermedie non sono mai link simbolici seguiti dall'enumerator, quindi
    /// risolvere solo la cartella padre basta a confrontare il percorso con la root risolta
    /// (gestisce anche /var ↔ /private/var).
    static func relativePath(of file: URL, under resolvedRoot: URL) -> String {
        let parent = file.deletingLastPathComponent().resolvingSymlinksInPath().path
        let rootPath = resolvedRoot.path
        var relativeDir = ""
        if parent.count > rootPath.count, parent.hasPrefix(rootPath + "/") {
            relativeDir = String(parent.dropFirst(rootPath.count + 1))
        }
        return relativeDir.isEmpty ? file.lastPathComponent : relativeDir + "/" + file.lastPathComponent
    }
}
