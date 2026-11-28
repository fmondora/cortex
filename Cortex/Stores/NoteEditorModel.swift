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
            // Passando a Lettura il testo dell'editor diventa quello renderizzato e va su disco
            // (solo se diverso): così in Lettura la nota coincide col file e si aggiorna da sola.
            if mode == .read, oldValue != .read {
                document?.syncFromEditor()
                document?.save()
            }
        }
    }
    private(set) var document: NoteDocument?
    /// Metadati della nota aperta al momento dell'apertura: se il file sparisce dalla lista
    /// (cancellato fuori da Cortex) il dettaglio resta visibile con il testo in editor.
    private(set) var openedNote: KnowledgeNote?
    /// Avviso da mostrare quando chiudendo una nota non salvabile si è scritta una copia di recupero.
    var closeNotice: String?

    @ObservationIgnored nonisolated(unsafe) private var terminationObserver: NSObjectProtocol?
    /// Inserisce nella lista la copia di recupero scritta alla chiusura.
    @ObservationIgnored private var onRecovered: ((URL) -> Void)?

    init() {
        terminationObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            // In uscita: se il salvataggio non riesce, `close` scrive una copia di recupero.
            MainActor.assumeIsolated { _ = self?.document?.close() }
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
            projectID: project.id,
            projectRoot: project.rootURL
        )
        document.onSaved = { [weak knowledge] document in
            knowledge?.reloadMetadata(relativePath: document.relativePath, in: project)
        }
        document.load()
        self.document = document
        openedNote = knowledge.note(id: relativePath, in: project.id)
        let folder = (relativePath as NSString).deletingLastPathComponent
        onRecovered = { [weak knowledge] copy in
            knowledge?.reloadMetadata(relativePath: KnowledgeActions.join(folder, copy.lastPathComponent), in: project)
        }
    }

    /// Chiude la nota aperta (o solo quella indicata), salvando le modifiche.
    func close(relativePath: String? = nil) {
        guard let document else { return }
        if let relativePath, document.relativePath != relativePath { return }
        let name = (document.relativePath as NSString).lastPathComponent
        switch document.close() {
        case .saved:
            break
        case .recreated:
            onRecovered?(document.url)
            closeNotice = "«\(name)» era stata cancellata su disco: è stata ricreata con le tue modifiche."
        case .recovered(let copy):
            onRecovered?(copy)
            closeNotice = "«\(name)» non è stata salvata (conflitto o disco non scrivibile): le tue modifiche sono in «\(copy.lastPathComponent)»."
        case .lost:
            closeNotice = "«\(name)» non è stata salvata e non è stato possibile scrivere una copia di recupero."
        }
        self.document = nil
        openedNote = nil
    }

    /// La nota aperta, anche se il suo file non è più nella lista.
    func openNote(id: String, in projectID: UUID) -> KnowledgeNote? {
        isOpen(id, in: projectID) ? openedNote ?? KnowledgeScanner.makeNote(relativePath: id, content: document?.text ?? "", modifiedAt: .distantPast) : nil
    }

    func saveNow() {
        document?.save()
    }
}
