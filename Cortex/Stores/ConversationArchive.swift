import Foundation

/// Le chat su disco, un file per chat:
///
///     conversations/<projectID>/<chatID>.json   {version, conversation}   (scrittura atomica)
///     conversations/<projectID>/index.json      {version, projectID, chats: [ChatSummary]}
///
/// La lista legge solo l'indice; la storia di una chat si legge quando la si apre o quando serve
/// per un turno. Un file di chat illeggibile si mette da parte (`<id>.corrotto-<stamp>.json`) e
/// le altre chat restano utilizzabili; un indice mancante o illeggibile si ricostruisce dai file
/// delle chat. Il file unico dei round precedenti (`conversations/<projectID>.json`) si migra una
/// volta, all'apertura del progetto, con un backup `<projectID>.pre-v11-<stamp>.bak.json`; la
/// migrazione è idempotente (un file di chat già scritto non si riscrive, il file unico si
/// cancella solo alla fine), quindi se si interrompe riprende senza duplicare.
///
/// Solo I/O sincrono e piccolo, senza stato: lo chiama `ConversationStore` sul main actor.
struct ConversationArchive: Sendable {
    /// `…/conversations`.
    let root: URL

    static let chatVersion = 1
    static let indexVersion = 1
    /// Versione del file unico dei round precedenti.
    static let legacyVersion = 1
    static let indexName = "index.json"

    struct ChatFile: Codable {
        var version: Int
        var conversation: Conversation
    }

    struct IndexFile: Codable {
        var version: Int
        var projectID: UUID
        var chats: [ChatSummary]
    }

    struct LegacyFile: Codable {
        var version: Int
        var projectID: UUID
        var conversations: [Conversation]
    }

    // MARK: - Percorsi

    func projectDirectory(_ projectID: UUID) -> URL {
        root.appendingPathComponent(projectID.uuidString, isDirectory: true)
    }

    func chatURL(projectID: UUID, chatID: UUID) -> URL {
        projectDirectory(projectID).appendingPathComponent("\(chatID.uuidString).json")
    }

    func indexURL(_ projectID: UUID) -> URL {
        projectDirectory(projectID).appendingPathComponent(Self.indexName)
    }

    /// Il file unico dei round precedenti.
    func legacyURL(_ projectID: UUID) -> URL {
        root.appendingPathComponent("\(projectID.uuidString).json")
    }

    // MARK: - Codifica

    static func encoder() -> JSONEncoder {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        encoder.dateEncodingStrategy = .iso8601
        return encoder
    }

    static func decoder() -> JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return decoder
    }

    /// L'indice tiene le date al millisecondo (ordine per ultima attività anche fra chat toccate
    /// nello stesso secondo); legge anche quelle al secondo.
    static func indexEncoder() -> JSONEncoder {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        encoder.dateEncodingStrategy = .custom { date, encoder in
            var container = encoder.singleValueContainer()
            try container.encode(Self.fractionalFormatter().string(from: date))
        }
        return encoder
    }

    static func indexDecoder() -> JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .custom { decoder in
            let container = try decoder.singleValueContainer()
            let text = try container.decode(String.self)
            if let date = Self.fractionalFormatter().date(from: text) ?? ISO8601DateFormatter().date(from: text) { return date }
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "Data non ISO 8601: \(text)")
        }
        return decoder
    }

    private static func fractionalFormatter() -> ISO8601DateFormatter {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter
    }

    private struct VersionOnly: Decodable { var version: Int }

    /// Nome libero accanto a `url`: `<base>.<suffisso>-<stamp>.json` (con un contatore se serve).
    private static func sideURL(for url: URL, base: String, suffix: String, extension ext: String = "json") -> URL {
        let directory = url.deletingLastPathComponent()
        let stamp = Int(Date().timeIntervalSince1970)
        var candidate = directory.appendingPathComponent("\(base).\(suffix)-\(stamp).\(ext)")
        var counter = 1
        while FileManager.default.fileExists(atPath: candidate.path) {
            candidate = directory.appendingPathComponent("\(base).\(suffix)-\(stamp)-\(counter).\(ext)")
            counter += 1
        }
        return candidate
    }

    // MARK: - Chat

    enum LoadFailure: Error, Equatable {
        case missing
        /// Messo da parte con questo nome.
        case corrupt(String)
        case newer(version: Int, backup: String)
    }

    /// Legge una chat. Illeggibile = messa da parte, mai sovrascritta.
    func loadChat(projectID: UUID, chatID: UUID) -> Result<Conversation, LoadFailure> {
        let url = chatURL(projectID: projectID, chatID: chatID)
        guard FileManager.default.fileExists(atPath: url.path) else { return .failure(.missing) }
        do {
            let data = try Data(contentsOf: url)
            let decoder = Self.decoder()
            let version = try decoder.decode(VersionOnly.self, from: data).version
            guard version <= Self.chatVersion else {
                let backup = Self.sideURL(for: url, base: chatID.uuidString, suffix: "v\(version)", extension: "bak.json")
                try? FileManager.default.moveItem(at: url, to: backup)
                return .failure(.newer(version: version, backup: backup.lastPathComponent))
            }
            let conversation = try decoder.decode(ChatFile.self, from: data).conversation
            guard conversation.id == chatID, conversation.projectID == projectID else { throw CocoaError(.fileReadCorruptFile) }
            return .success(conversation)
        } catch {
            let backup = Self.sideURL(for: url, base: chatID.uuidString, suffix: "corrotto")
            try? FileManager.default.moveItem(at: url, to: backup)
            return .failure(.corrupt(backup.lastPathComponent))
        }
    }

    func writeChat(_ conversation: Conversation) throws {
        try FileManager.default.createDirectory(at: projectDirectory(conversation.projectID), withIntermediateDirectories: true)
        try Self.encoder().encode(ChatFile(version: Self.chatVersion, conversation: conversation))
            .write(to: chatURL(projectID: conversation.projectID, chatID: conversation.id), options: .atomic)
    }

    func deleteChat(projectID: UUID, chatID: UUID) {
        try? FileManager.default.removeItem(at: chatURL(projectID: projectID, chatID: chatID))
    }

    /// Id delle chat che hanno un file (`<uuid>.json` nella cartella del progetto).
    func chatIDsOnDisk(_ projectID: UUID) -> Set<UUID> {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: projectDirectory(projectID).path)) ?? []
        return Set(names.compactMap { name in
            guard name.hasSuffix(".json"), name != Self.indexName else { return nil }
            return UUID(uuidString: String(name.dropLast(5)))
        })
    }

    // MARK: - Indice

    struct IndexLoad {
        var chats: [ChatSummary]
        var warnings: [String]
        /// L'indice è stato ricostruito o corretto (e riscritto).
        var rebuilt: Bool
    }

    /// Legge l'indice e lo riconcilia con i file presenti (solo l'elenco della cartella: le
    /// chat si leggono soltanto se mancano nell'indice). Mancante o illeggibile = ricostruito.
    func loadIndex(_ projectID: UUID) -> IndexLoad {
        let url = indexURL(projectID)
        var warnings: [String] = []
        var entries: [ChatSummary] = []
        var dirty = false
        if FileManager.default.fileExists(atPath: url.path) {
            do {
                let data = try Data(contentsOf: url)
                let version = try Self.decoder().decode(VersionOnly.self, from: data).version
                if version > Self.indexVersion {
                    let backup = Self.sideURL(for: url, base: "index", suffix: "v\(version)", extension: "bak.json")
                    try? FileManager.default.moveItem(at: url, to: backup)
                    warnings.append("L'indice delle chat è di una versione più recente di Cortex: messo da parte in \(backup.lastPathComponent) e ricostruito dai file delle chat.")
                } else {
                    entries = try Self.indexDecoder().decode(IndexFile.self, from: data).chats
                }
            } catch {
                warnings.append("L'indice delle chat non era leggibile: ricostruito dai file delle chat.")
            }
            if entries.isEmpty { dirty = true }
        } else {
            dirty = true
        }

        let onDisk = chatIDsOnDisk(projectID)
        var seen = Set<UUID>()
        // Voci senza file: via. Doppioni: il primo vince.
        let kept = entries.filter { onDisk.contains($0.id) && seen.insert($0.id).inserted }
        if kept.count != entries.count { dirty = true }
        entries = kept
        // File senza voce: si leggono (e, se illeggibili, si mettono da parte).
        for id in onDisk.subtracting(seen).sorted(by: { $0.uuidString < $1.uuidString }) {
            dirty = true
            switch loadChat(projectID: projectID, chatID: id) {
            case .success(let conversation):
                entries.append(conversation.summary)
            case .failure(.corrupt(let backup)):
                warnings.append(Self.corruptWarning(backup))
            case .failure(.newer(_, let backup)):
                warnings.append(Self.newerWarning(backup))
            case .failure(.missing):
                break
            }
        }
        if dirty, !(entries.isEmpty && onDisk.isEmpty && !FileManager.default.fileExists(atPath: url.path)) {
            try? writeIndex(projectID, entries)
        }
        return IndexLoad(chats: entries, warnings: warnings, rebuilt: dirty)
    }

    func writeIndex(_ projectID: UUID, _ chats: [ChatSummary]) throws {
        try FileManager.default.createDirectory(at: projectDirectory(projectID), withIntermediateDirectories: true)
        let sorted = chats.sorted { ($0.createdAt, $0.id.uuidString) < ($1.createdAt, $1.id.uuidString) }
        try Self.indexEncoder().encode(IndexFile(version: Self.indexVersion, projectID: projectID, chats: sorted))
            .write(to: indexURL(projectID), options: .atomic)
    }

    static func corruptWarning(_ backup: String) -> String {
        "Una chat non era leggibile ed è stata messa da parte in \(backup): le altre si aprono normalmente."
    }

    static func newerWarning(_ backup: String) -> String {
        "Una chat è stata scritta da una versione più recente di Cortex ed è stata messa da parte in \(backup)."
    }

    // MARK: - Migrazione dal file unico

    struct Migration: Equatable {
        /// Chat scritte in questo passaggio (quelle già presenti non si riscrivono).
        var written: Int
        var backup: String?
        var warning: String?
    }

    /// Migra `conversations/<projectID>.json` nel layout per chat, se c'è. Ordine: backup (una
    /// volta sola), file delle chat che mancano, indice, poi cancellazione del file unico.
    @discardableResult
    func migrateIfNeeded(_ projectID: UUID) -> Migration? {
        let legacy = legacyURL(projectID)
        let fileManager = FileManager.default
        guard fileManager.fileExists(atPath: legacy.path) else { return nil }
        let base = projectID.uuidString
        let stored: LegacyFile
        do {
            let data = try Data(contentsOf: legacy)
            let version = try Self.decoder().decode(VersionOnly.self, from: data).version
            guard version <= Self.legacyVersion else {
                let backup = Self.sideURL(for: legacy, base: base, suffix: "v\(version)", extension: "bak.json")
                try? fileManager.moveItem(at: legacy, to: backup)
                return Migration(written: 0, backup: backup.lastPathComponent, warning: "Le conversazioni sono state scritte da una versione più recente di Cortex: il file è stato messo da parte in \(backup.lastPathComponent).")
            }
            stored = try Self.decoder().decode(LegacyFile.self, from: data)
        } catch {
            let backup = Self.sideURL(for: legacy, base: base, suffix: "corrotto")
            try? fileManager.moveItem(at: legacy, to: backup)
            return Migration(written: 0, backup: backup.lastPathComponent, warning: "Il file delle conversazioni non era leggibile ed è stato rinominato in \(backup.lastPathComponent).")
        }

        // Backup una volta sola: una migrazione ripresa non ne crea un secondo.
        let existing = ((try? fileManager.contentsOfDirectory(atPath: root.path)) ?? [])
            .first { $0.hasPrefix("\(base).pre-v11-") && $0.hasSuffix(".bak.json") }
        let backupName: String
        if let existing {
            backupName = existing
        } else {
            let backup = Self.sideURL(for: legacy, base: base, suffix: "pre-v11", extension: "bak.json")
            do {
                try fileManager.copyItem(at: legacy, to: backup)
            } catch {
                return Migration(written: 0, backup: nil, warning: "Migrazione delle chat rimandata: impossibile scrivere il backup (\(error.localizedDescription)).")
            }
            backupName = backup.lastPathComponent
        }

        var written = 0
        do {
            for conversation in stored.conversations where conversation.projectID == projectID {
                let url = chatURL(projectID: projectID, chatID: conversation.id)
                guard !fileManager.fileExists(atPath: url.path) else { continue }
                try writeChat(conversation)
                written += 1
            }
        } catch {
            return Migration(written: written, backup: backupName, warning: "Migrazione delle chat interrotta (\(error.localizedDescription)): riprenderà alla prossima apertura del progetto.")
        }
        // L'indice si ricostruisce/riconcilia dai file (le voci nuove si aggiungono).
        _ = loadIndex(projectID)
        try? fileManager.removeItem(at: legacy)
        return Migration(written: written, backup: backupName, warning: nil)
    }
}
