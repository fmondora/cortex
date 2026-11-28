import Foundation

/// Tiene la Knowledge e la nota aperta allineate al disco per il solo progetto selezionato:
/// un `FSEventStream` sulla root, avviato alla selezione e fermato al cambio di progetto.
@MainActor
final class ProjectFileMonitor {
    private let makeWatcher: DirectoryWatcherFactory
    private var watcher: DirectoryWatcher?
    private(set) var project: Project?
    private var roots: [String] = []
    private weak var knowledge: KnowledgeStore?
    private weak var editor: NoteEditorModel?
    /// Le modifiche si applicano in ordine: un gruppo aspetta la fine del precedente.
    private var applying: Task<Void, Never>?

    init(makeWatcher: @escaping DirectoryWatcherFactory = FSEventsWatcher.factory) {
        self.makeWatcher = makeWatcher
    }

    var isWatching: Bool { watcher?.isRunning == true }

    /// Osserva `project` (o nulla con `nil`). Stesso progetto, stessa cartella, flusso attivo:
    /// non riparte. Se il flusso non era partito (cartella assente) ci riprova.
    func watch(_ project: Project?, knowledge: KnowledgeStore, editor: NoteEditorModel) {
        self.knowledge = knowledge
        self.editor = editor
        if project?.id == self.project?.id, project?.rootPath == self.project?.rootPath, isWatching || project == nil {
            return
        }
        stop()
        guard let project else { return }
        self.project = project
        roots = ProjectChanges.candidateRoots(for: project.rootURL)
        let watcher = makeWatcher(project.rootURL) { [weak self] events in self?.handle(events) }
        watcher.start()
        self.watcher = watcher
    }

    func stop() {
        watcher?.stop()
        watcher = nil
        project = nil
        applying?.cancel()
        applying = nil
    }

    /// Per i test: aspetta che le modifiche in corso siano applicate.
    func waitUntilIdle() async {
        await applying?.value
    }

    func handle(_ events: [FileSystemEvent]) {
        guard let project else { return }
        let changes = ProjectChanges.collect(events, roots: roots, excluded: KnowledgeScanner.defaultExcludedDirectories)
        guard !changes.isEmpty else { return }

        // La nota aperta per prima: è quella che l'utente sta guardando.
        if let document = editor?.document, document.projectID == project.id {
            let affected = document.watchedRelativePaths.contains(where: changes.affects)
            // Già segnata come sparita: il nome nuovo può arrivare in un gruppo successivo.
            var moved = false
            if affected || document.isMissingOnDisk {
                moved = document.followMove(candidates: changes.moveCandidates(for: document.relativePath), renamed: changes.renamed)
            }
            if affected || moved { document.diskDidChange() }
        }

        guard let knowledge else { return }
        let previous = applying
        applying = Task { [weak knowledge] in
            await previous?.value
            guard !Task.isCancelled else { return }
            await knowledge?.apply(changes, in: project)
        }
    }
}
