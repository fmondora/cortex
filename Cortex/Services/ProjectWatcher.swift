import CoreServices
import Foundation

/// Un evento grezzo di FSEvents: percorso assoluto (già risolto dal kernel) e flag.
struct FileSystemEvent: Sendable, Equatable {
    var path: String
    var flags: FSEventStreamEventFlags

    init(path: String, flags: FSEventStreamEventFlags) {
        self.path = path
        self.flags = flags
    }

    init(path: String, _ flags: Int...) {
        self.init(path: path, flags: FSEventStreamEventFlags(flags.reduce(0, |)))
    }

    func has(_ flag: Int) -> Bool { flags & FSEventStreamEventFlags(flag) != 0 }
}

/// Cosa rileggere dopo un gruppo di eventi: funzione pura, testabile senza filesystem.
///
/// Gli eventi di FSEvents sono coalescenti e i loro flag non sono affidabili per dire *cosa*
/// è successo (un salvataggio atomico può arrivare come «creato + rinominato + modificato»):
/// qui si decide solo *quali percorsi* guardare; chi applica le modifiche controlla il disco.
struct ProjectChanges: Equatable, Sendable {
    /// File Markdown (percorsi relativi) da rileggere o rimuovere.
    var files: Set<String> = []
    /// Cartelle create, cancellate o rinominate: si riscandisce solo il loro sottoalbero.
    var folders: Set<String> = []
    /// Eventi persi o root cambiata: serve una scansione completa (con cache).
    var needsRescan = false
    /// File Markdown comparsi (creati o arrivati con una rinomina): dove può essere finita una
    /// nota spostata. Non filtrati dalle cartelle: servono come candidati, non per rileggere.
    var arrived: Set<String> = []
    /// File Markdown con il flag di rinomina (sia il nome vecchio sia quello nuovo).
    var renamed: Set<String> = []
    /// Cartelle create, cancellate o rinominate, anche annidate fra loro.
    var movedFolders: Set<String> = []

    var isEmpty: Bool { files.isEmpty && folders.isEmpty && !needsRescan }

    /// Il cambiamento può riguardare questo percorso: il file stesso o una cartella che lo contiene.
    func affects(_ relativePath: String) -> Bool {
        needsRescan || files.contains(relativePath) || folders.contains { relativePath.hasPrefix($0 + "/") }
    }

    private static let rescanFlags = [
        kFSEventStreamEventFlagUserDropped, kFSEventStreamEventFlagKernelDropped,
        kFSEventStreamEventFlagRootChanged, kFSEventStreamEventFlagEventIdsWrapped,
    ]
    private static let structuralFlags = [
        kFSEventStreamEventFlagItemCreated, kFSEventStreamEventFlagItemRemoved, kFSEventStreamEventFlagItemRenamed,
    ]

    /// - Parameters:
    ///   - roots: percorsi possibili della root (es. `/private/var/…` e `/var/…`): FSEvents
    ///     riporta il percorso reale, l'utente può aver scelto quello con un link simbolico.
    ///   - excluded: nomi di cartella ignorati a qualunque profondità (.git, node_modules…).
    static func collect(_ events: [FileSystemEvent], roots: [String], excluded: Set<String>) -> ProjectChanges {
        var changes = ProjectChanges()
        for event in events {
            if event.has(kFSEventStreamEventFlagHistoryDone) { continue }
            if rescanFlags.contains(where: event.has) {
                changes.needsRescan = true
                continue
            }
            guard let relative = relativePath(of: event.path, roots: roots) else { continue }
            if relative.isEmpty {
                if event.has(kFSEventStreamEventFlagMustScanSubDirs) { changes.needsRescan = true }
                continue
            }
            let components = relative.split(separator: "/")
            if components.contains(where: { excluded.contains(String($0)) }) { continue }

            if event.has(kFSEventStreamEventFlagMustScanSubDirs) {
                changes.folders.insert(relative)
            } else if event.has(kFSEventStreamEventFlagItemIsDir) {
                // Cartella solo «modificata» (un file dentro è cambiato): arriva già l'evento del file.
                if structuralFlags.contains(where: event.has) {
                    changes.folders.insert(relative)
                    changes.movedFolders.insert(relative)
                }
            } else if KnowledgeScanner.markdownExtensions.contains((relative as NSString).pathExtension.lowercased()) {
                // File temporanei dei salvataggi atomici (.tmp, ~, .swp, .sb-…) non sono .md: esclusi qui.
                changes.files.insert(relative)
                if event.has(kFSEventStreamEventFlagItemRenamed) { changes.renamed.insert(relative) }
                if event.has(kFSEventStreamEventFlagItemRenamed) || event.has(kFSEventStreamEventFlagItemCreated) {
                    changes.arrived.insert(relative)
                }
            }
        }
        // Ciò che sta dentro una cartella da riscandire è già coperto.
        let folders = changes.folders
        changes.folders = folders.filter { folder in !folders.contains { folder.hasPrefix($0 + "/") } }
        changes.files = changes.files.filter { file in !changes.folders.contains { file.hasPrefix($0 + "/") } }
        return changes
    }

    /// Percorsi in cui può essere finita la nota `path` se è stata spostata in questo gruppo di
    /// eventi: i file comparsi e, per ogni cartella comparsa, il percorso che la nota avrebbe
    /// se una sua cartella antenata fosse stata rinominata così (FSEvents riporta solo la
    /// cartella, non i file dentro). Chi li usa verifica l'identità del file su disco.
    func moveCandidates(for path: String) -> [String] {
        var candidates = arrived
        let components = path.split(separator: "/").map(String.init)
        for folder in movedFolders {
            // Antenati di `path`: «a», «a/b»… La nota «a/b/n.md» con «a» → «x» diventa «x/b/n.md».
            for depth in 1..<max(components.count, 1) {
                let suffix = components[depth...].joined(separator: "/")
                candidates.insert(folder + "/" + suffix)
            }
        }
        candidates.remove(path)
        return candidates.sorted()
    }

    /// Percorso relativo alla root, `""` per la root stessa, `nil` se fuori.
    static func relativePath(of path: String, roots: [String]) -> String? {
        var path = path
        while path.count > 1, path.hasSuffix("/") { path.removeLast() }
        for root in roots {
            if path == root { return "" }
            if path.hasPrefix(root + "/") { return String(path.dropFirst(root.count + 1)) }
        }
        // APFS di solito non distingue maiuscole: la root scelta può differire dal percorso reale.
        let lowered = path.lowercased()
        for root in roots {
            let lowerRoot = root.lowercased()
            if lowered == lowerRoot { return "" }
            if lowered.hasPrefix(lowerRoot + "/") { return String(path.dropFirst(root.count + 1)) }
        }
        return nil
    }

    /// Percorsi con cui FSEvents può riportare la root (reale e come scelta dall'utente).
    static func candidateRoots(for root: URL) -> [String] {
        let standardized = root.standardizedFileURL.path
        var roots: [String] = []
        if let real = realpath(standardized, nil) {
            roots.append(String(cString: real))
            free(real)
        }
        for candidate in [standardized, root.resolvingSymlinksInPath().path] where !roots.contains(candidate) {
            roots.append(candidate)
        }
        return roots.map { $0.count > 1 && $0.hasSuffix("/") ? String($0.dropLast()) : $0 }
    }
}

/// Osservatore di una cartella: astratto per poterlo sostituire nei test.
@MainActor
protocol DirectoryWatcher: AnyObject {
    /// `false` se il flusso non è partito (es. cartella assente, volume non montato).
    var isRunning: Bool { get }
    func start()
    func stop()
}

typealias DirectoryWatcherFactory = @MainActor (URL, @escaping @MainActor ([FileSystemEvent]) -> Void) -> DirectoryWatcher

/// `FSEventStream` sulla root del progetto: un solo flusso per l'intero albero, eventi per
/// file, coalescenti (`latency`), consegnati sul main thread. Nessun polling, nessun
/// descrittore per file: una nota cancellata e ricreata viene ritrovata per percorso.
@MainActor
final class FSEventsWatcher: DirectoryWatcher {
    private let path: String
    private let latency: CFTimeInterval
    private let onEvents: @MainActor ([FileSystemEvent]) -> Void
    // `nonisolated(unsafe)`: serve al deinit; viene toccato solo dal main thread.
    nonisolated(unsafe) private var stream: FSEventStreamRef?

    init(root: URL, latency: CFTimeInterval = 0.4, onEvents: @escaping @MainActor ([FileSystemEvent]) -> Void) {
        path = ProjectChanges.candidateRoots(for: root).first ?? root.path
        self.latency = latency
        self.onEvents = onEvents
    }

    static let factory: DirectoryWatcherFactory = { root, onEvents in
        FSEventsWatcher(root: root, onEvents: onEvents)
    }

    deinit {
        if let stream { Self.release(stream) }
    }

    var isRunning: Bool { stream != nil }

    /// Il flusso tiene questa scatola (non l'osservatore): una callback già in coda dopo
    /// `stop` trova un riferimento debole vuoto invece di memoria liberata.
    private final class CallbackBox: @unchecked Sendable {
        weak var watcher: FSEventsWatcher?
        init(_ watcher: FSEventsWatcher) { self.watcher = watcher }
    }

    func start() {
        stop()
        let box = Unmanaged.passRetained(CallbackBox(self))
        var context = FSEventStreamContext(
            version: 0,
            info: box.toOpaque(),
            retain: nil,
            release: { info in
                guard let info else { return }
                Unmanaged<CallbackBox>.fromOpaque(info).release()
            },
            copyDescription: nil
        )
        let callback: FSEventStreamCallback = { _, info, count, paths, flags, _ in
            guard let info else { return }
            let box = Unmanaged<CallbackBox>.fromOpaque(info).takeUnretainedValue()
            // Con `UseCFTypes` i percorsi arrivano come CFArray di CFString.
            let list = unsafeBitCast(paths, to: NSArray.self)
            var events: [FileSystemEvent] = []
            events.reserveCapacity(count)
            for index in 0..<count {
                guard let path = list[index] as? String else { continue }
                events.append(FileSystemEvent(path: path, flags: flags[index]))
            }
            // La coda del flusso è la main queue.
            MainActor.assumeIsolated { box.watcher?.onEvents(events) }
        }
        let flags = FSEventStreamCreateFlags(
            kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagWatchRoot
        )
        guard let stream = FSEventStreamCreate(
            kCFAllocatorDefault,
            callback,
            &context,
            [path] as CFArray,
            FSEventStreamEventId(kFSEventStreamEventIdSinceNow),
            latency,
            flags
        ) else {
            box.release()
            return
        }
        FSEventStreamSetDispatchQueue(stream, .main)
        guard FSEventStreamStart(stream) else {
            Self.release(stream)
            return
        }
        self.stream = stream
    }

    func stop() {
        guard let stream else { return }
        Self.release(stream)
        self.stream = nil
    }

    nonisolated private static func release(_ stream: FSEventStreamRef) {
        FSEventStreamStop(stream)
        FSEventStreamInvalidate(stream)
        FSEventStreamRelease(stream)
    }
}
