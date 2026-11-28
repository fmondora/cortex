import CryptoKit
import Foundation

/// Impronta del contenuto su disco, per accorgersi delle modifiche fatte fuori da Cortex.
/// Si confronta il contenuto (SHA-256), non la data: la risoluzione delle date dipende dal
/// filesystem e un `touch` non è una modifica.
struct NoteFingerprint: Hashable, Sendable {
    let size: Int
    let digest: String

    init(data: Data) {
        size = data.count
        digest = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }
}

/// Contenuto di una nota letto dal disco.
struct LoadedNote: Sendable {
    var text: String
    var encoding: String.Encoding
    /// Il file UTF-8 iniziava con la BOM (la decodifica la toglie, la scrittura la rimette).
    var hasBOM: Bool
    /// Byte esatti letti: la base per decidere se c'è qualcosa da scrivere.
    var data: Data
    var fingerprint: NoteFingerprint
}

/// Esito di un salvataggio.
struct SavedNote: Sendable {
    var fingerprint: NoteFingerprint
    var encoding: String.Encoding
    /// Byte ora su disco.
    var data: Data
    /// `false` se su disco c'erano già esattamente questi byte: nessuna scrittura.
    var didWrite: Bool
}

enum NoteFileError: LocalizedError, Equatable {
    /// Il file è cambiato su disco dall'ultima lettura/scrittura.
    case conflict
    case alreadyExists(String)
    case invalidName
    case notFound(String)
    /// Una cartella non può finire dentro sé stessa.
    case invalidDestination

    var errorDescription: String? {
        switch self {
        case .conflict: "La nota è stata modificata fuori da Cortex."
        case .alreadyExists(let name): "Esiste già un elemento chiamato «\(name)»."
        case .invalidName: "Il nome non è valido."
        case .notFound(let name): "«\(name)» non esiste più su disco."
        case .invalidDestination: "Una cartella non può essere spostata dentro sé stessa."
        }
    }
}

/// Lettura e scrittura delle note su disco. Funzioni senza stato, testabili in isolamento.
enum NoteFileService {
    static let defaultExtension = "md"
    static let untitled = "Senza titolo"

    // MARK: - Lettura e scrittura

    static let utf8BOM = Data([0xEF, 0xBB, 0xBF])

    static func load(_ url: URL) throws -> LoadedNote {
        let data = try Data(contentsOf: url)
        let (text, encoding) = KnowledgeScanner.decode(data)
        return LoadedNote(
            text: text,
            encoding: encoding,
            hasBOM: encoding == .utf8 && data.starts(with: utf8BOM),
            data: data,
            fingerprint: NoteFingerprint(data: data)
        )
    }

    /// Byte da scrivere per `text`. Se il testo non è rappresentabile nella codifica originale
    /// (es. emoji in un file Windows-1252) si passa a UTF-8.
    static func encode(_ text: String, encoding: String.Encoding, bom: Bool = false) -> (data: Data, encoding: String.Encoding) {
        if let data = text.data(using: encoding) {
            return (encoding == .utf8 && bom ? utf8BOM + data : data, encoding)
        }
        return (Data(text.utf8), .utf8)
    }

    /// Impronta del file attuale, `nil` se non esiste o non è leggibile.
    static func fingerprint(of url: URL) -> NoteFingerprint? {
        (try? Data(contentsOf: url)).map(NoteFingerprint.init)
    }

    /// Scrive in modo atomico (file temporaneo + rename), nella codifica indicata.
    ///
    /// - Parameter expected: impronta nota all'ultima lettura/scrittura. Se il file su disco
    ///   è diverso lancia `.conflict`, se è stato cancellato `.notFound`, senza scrivere: un
    ///   file cancellato fuori da Cortex non si resuscita in silenzio. `nil` = scrivi comunque
    ///   (scelta esplicita dell'utente: «Mantieni la mia versione», «Ricrea il file»).
    ///   Se su disco ci sono già esattamente i byte da scrivere non scrive nulla (mtime invariato).
    /// - Returns: impronta, codifica e byte effettivamente su disco (vedi `encode`).
    @discardableResult
    static func save(
        _ text: String,
        to url: URL,
        encoding: String.Encoding = .utf8,
        bom: Bool = false,
        expected: NoteFingerprint?
    ) throws -> SavedNote {
        let current = try? Data(contentsOf: url)
        if let expected {
            guard let current else {
                if FileManager.default.fileExists(atPath: url.path) { throw CocoaError(.fileReadNoPermission) }
                throw NoteFileError.notFound(url.lastPathComponent)
            }
            if NoteFingerprint(data: current) != expected { throw NoteFileError.conflict }
        }
        let (bytes, used) = encode(text, encoding: encoding, bom: bom)
        let unchanged = current == bytes
        if !unchanged {
            try bytes.write(to: url, options: .atomic)
        }
        return SavedNote(fingerprint: NoteFingerprint(data: bytes), encoding: used, data: bytes, didWrite: !unchanged)
    }

    // MARK: - Nomi

    /// Nome file da un titolo: niente separatori di percorso, niente punto iniziale (file nascosti).
    static func fileStem(fromTitle title: String) -> String {
        var stem = title
            .replacingOccurrences(of: "/", with: "-")
            .replacingOccurrences(of: ":", with: "-")
            .components(separatedBy: .newlines).joined(separator: " ")
            .trimmingCharacters(in: .whitespaces)
        while stem.hasPrefix(".") { stem.removeFirst() }
        stem = stem.trimmingCharacters(in: .whitespaces)
        if stem.count > 120 { stem = String(stem.prefix(120)).trimmingCharacters(in: .whitespaces) }
        return stem
    }

    /// «nota.md» → «nota»: chi rinomina può scrivere anche l'estensione.
    static func removingMarkdownExtension(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let ext = (trimmed as NSString).pathExtension.lowercased()
        return KnowledgeScanner.markdownExtensions.contains(ext) ? (trimmed as NSString).deletingPathExtension : trimmed
    }

    /// Primo URL libero: «Nome.md», poi «Nome 2.md», «Nome 3.md»…
    static func uniqueURL(in directory: URL, stem: String, pathExtension: String = defaultExtension) -> URL {
        let fileManager = FileManager.default
        func candidate(_ index: Int) -> URL {
            let name = index == 1 ? stem : "\(stem) \(index)"
            let url = directory.appendingPathComponent(name)
            return pathExtension.isEmpty ? url : url.appendingPathExtension(pathExtension)
        }
        var index = 1
        while fileManager.fileExists(atPath: candidate(index).path) { index += 1 }
        return candidate(index)
    }

    // MARK: - Creazione, rinomina, copia

    /// Crea una nuova nota UTF-8 con il titolo come H1. Non sovrascrive mai un file esistente.
    static func createNote(title: String, in directory: URL) throws -> URL {
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let stem = fileStem(fromTitle: cleanTitle).isEmpty ? untitled : fileStem(fromTitle: cleanTitle)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let url = uniqueURL(in: directory, stem: stem)
        let heading = cleanTitle.isEmpty ? stem : cleanTitle
        try Data("# \(heading)\n\n".utf8).write(to: url, options: .withoutOverwriting)
        return url
    }

    /// Cambia il nome del file mantenendo estensione e cartella.
    static func rename(_ url: URL, to newTitle: String) throws -> URL {
        let stem = fileStem(fromTitle: removingMarkdownExtension(newTitle))
        guard !stem.isEmpty else { throw NoteFileError.invalidName }
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: url.path) else { throw NoteFileError.notFound(url.lastPathComponent) }
        let ext = url.pathExtension.isEmpty ? defaultExtension : url.pathExtension
        let destination = url.deletingLastPathComponent().appendingPathComponent(stem).appendingPathExtension(ext)
        if destination.lastPathComponent == url.lastPathComponent { return url }

        let caseOnly = destination.lastPathComponent.lowercased() == url.lastPathComponent.lowercased()
        if caseOnly {
            // Su APFS case-insensitive «nota.md» e «Nota.md» sono lo stesso file: passa da un nome temporaneo.
            let temporary = url.deletingLastPathComponent().appendingPathComponent(".cortex-rename-\(UUID().uuidString)")
            try fileManager.moveItem(at: url, to: temporary)
            try fileManager.moveItem(at: temporary, to: destination)
            return destination
        }
        guard !fileManager.fileExists(atPath: destination.path) else {
            throw NoteFileError.alreadyExists(destination.lastPathComponent)
        }
        try fileManager.moveItem(at: url, to: destination)
        return destination
    }

    /// Salva il testo accanto all'originale come «Nome (copia).md» (o «Nome (copia) 2.md»).
    /// Stessi byte che avrebbe l'originale (codifica e BOM compresi).
    static func saveCopy(_ text: String, of url: URL, encoding: String.Encoding, bom: Bool = false) throws -> URL {
        let stem = url.deletingPathExtension().lastPathComponent + " (copia)"
        let ext = url.pathExtension.isEmpty ? defaultExtension : url.pathExtension
        let destination = uniqueURL(in: url.deletingLastPathComponent(), stem: stem, pathExtension: ext)
        try encode(text, encoding: encoding, bom: bom).data.write(to: destination, options: .withoutOverwriting)
        return destination
    }

    /// Crea una sottocartella con nome univoco («Nuova cartella», «Nuova cartella 2»…).
    static func createFolder(named name: String, in directory: URL) throws -> URL {
        let stem = fileStem(fromTitle: name)
        guard !stem.isEmpty else { throw NoteFileError.invalidName }
        let url = uniqueURL(in: directory, stem: stem, pathExtension: "")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: false)
        return url
    }
}
