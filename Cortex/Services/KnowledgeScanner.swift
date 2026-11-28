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
    /// Byte letti da ogni file per titolo e tag: il corpo completo si legge solo all'apertura.
    var metadataReadLimit: Int = 16 * 1024

    struct ScanResult: Sendable {
        var notes: [KnowledgeNote]
        /// `true` se la cartella contiene altre note oltre `maxNotes`, non lette.
        var isTruncated: Bool
    }

    /// - Parameter previous: metadati della scansione precedente; i file con stessa data di
    ///   modifica e dimensione non vengono riletti.
    func scan(root: URL, previous: [KnowledgeNote] = []) throws -> ScanResult {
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

        let cache = Dictionary(previous.map { ($0.relativePath, $0) }, uniquingKeysWith: { first, _ in first })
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
            let relativePath = Self.relativePath(of: url, under: resolvedRoot)
            let modifiedAt = values?.contentModificationDate ?? .distantPast
            let size = values?.fileSize ?? 0
            if let cached = cache[relativePath], cached.modifiedAt == modifiedAt, cached.fileSize == size {
                notes.append(cached)
                continue
            }
            guard let head = Self.readPrefix(at: url, limit: metadataReadLimit) else { continue }
            notes.append(Self.makeNote(relativePath: relativePath, content: head, modifiedAt: modifiedAt, fileSize: size))
        }

        let sorted = notes.sorted { $0.relativePath.localizedStandardCompare($1.relativePath) == .orderedAscending }
        return ScanResult(notes: sorted, isTruncated: isTruncated)
    }

    /// UTF-8 se valido, poi Windows-1252, infine Latin-1 (che accetta qualunque sequenza di byte).
    static func readText(at url: URL) -> String? {
        guard let data = try? Data(contentsOf: url) else { return nil }
        return decode(data).text
    }

    /// Decodifica con la stessa cascata di `readText`, riportando la codifica usata
    /// (serve all'editor per riscrivere il file nella codifica originale).
    static func decode(_ data: Data) -> (text: String, encoding: String.Encoding) {
        if let text = String(data: data, encoding: .utf8) { return (text, .utf8) }
        if let text = String(data: data, encoding: .windowsCP1252) { return (text, .windowsCP1252) }
        // Latin-1 mappa ogni byte su un carattere: non fallisce.
        return (String(data: data, encoding: .isoLatin1) ?? "", .isoLatin1)
    }

    /// Primi `limit` byte del file, decodificati. Un taglio a metà di un carattere UTF-8
    /// non deve far scivolare la decodifica su Latin-1: si scartano fino a 3 byte finali.
    static func readPrefix(at url: URL, limit: Int) -> String? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        // `read(upToCount:)` restituisce nil a fine file (file vuoto).
        let read: Data?
        do { read = try handle.read(upToCount: limit) } catch { return nil }
        guard let data = read else { return "" }
        if data.count == limit {
            for drop in 0...3 where data.count > drop {
                if let text = String(data: data.dropLast(drop), encoding: .utf8) { return text }
            }
        }
        return decode(data).text
    }

    /// Metadati da un testo (intero o solo l'inizio del file).
    static func makeNote(relativePath: String, content: String, modifiedAt: Date, fileSize: Int = 0) -> KnowledgeNote {
        let stem = ((relativePath as NSString).lastPathComponent as NSString).deletingPathExtension
        return KnowledgeNote(
            title: NoteParser.title(of: content, fallback: stem),
            relativePath: relativePath,
            modifiedAt: modifiedAt,
            fileSize: fileSize,
            tags: NoteParser.tags(in: content)
        )
    }

    /// Rilegge i metadati di un solo file (dopo salvataggio, creazione o rinomina).
    func metadata(at url: URL, relativePath: String) -> KnowledgeNote? {
        let values = try? url.resourceValues(forKeys: [.contentModificationDateKey, .fileSizeKey])
        guard let head = Self.readPrefix(at: url, limit: metadataReadLimit) else { return nil }
        return Self.makeNote(
            relativePath: relativePath,
            content: head,
            modifiedAt: values?.contentModificationDate ?? .now,
            fileSize: values?.fileSize ?? 0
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
