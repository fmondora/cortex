import AppKit
import Observation

/// Nota aperta e modalità Lettura/Modifica, condivise fra dettaglio, toolbar e menu.
@Observable
@MainActor
final class NoteEditorModel {
    enum Mode: String, CaseIterable, Identifiable {
        case read
        case edit

        var id: String { rawValue }
        var title: String { self == .read ? "Lettura" : "Modifica" }
    }

    var mode: Mode = .read {
        didSet {
            // Passando a Lettura il testo dell'editor diventa quello renderizzato.
            if mode == .read { document?.syncFromEditor() }
        }
    }
    private(set) var document: NoteDocument?

    @ObservationIgnored nonisolated(unsafe) private var terminationObserver: NSObjectProtocol?

    init() {
        terminationObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.document?.flush() }
        }
    }

    deinit {
        if let terminationObserver { NotificationCenter.default.removeObserver(terminationObserver) }
    }

    func toggleMode() {
        mode = mode == .read ? .edit : .read
    }

    func isOpen(_ relativePath: String, in projectID: UUID) -> Bool {
        document?.projectID == projectID && document?.relativePath == relativePath
    }

    /// Apre la nota (salvando quella precedente). Il corpo si legge solo adesso.
    func open(_ relativePath: String, in project: Project, knowledge: KnowledgeStore) {
        guard !isOpen(relativePath, in: project.id) else { return }
        close()
        let document = NoteDocument(
            url: project.rootURL.appendingPathComponent(relativePath),
            relativePath: relativePath,
            projectID: project.id
        )
        document.onSaved = { [weak knowledge] document in
            knowledge?.reloadMetadata(relativePath: document.relativePath, in: project)
        }
        document.load()
        self.document = document
    }

    /// Chiude la nota aperta (o solo quella indicata), salvando le modifiche.
    func close(relativePath: String? = nil) {
        guard let document else { return }
        if let relativePath, document.relativePath != relativePath { return }
        document.close()
        self.document = nil
    }

    func saveNow() {
        document?.save()
    }
}
