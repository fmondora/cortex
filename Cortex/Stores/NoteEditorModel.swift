import AppKit
import Observation

/// Nota aperta e modalità dell'editor (Live / Sorgente / Lettura), condivise fra dettaglio,
/// toolbar e menu.
@Observable
@MainActor
final class NoteEditorModel {
    enum Mode: String, CaseIterable, Identifiable {
        /// Modifica formattata stile Obsidian (predefinita).
        case live
        /// Modifica del testo grezzo, monospaziato.
        case source
        /// Sola lettura, Markdown renderizzato.
        case read

        var id: String { rawValue }

        var title: String {
            switch self {
            case .live: "Live"
            case .source: "Sorgente"
            case .read: "Lettura"
            }
        }

        /// Descrizione per VoiceOver e tooltip.
        var accessibilityTitle: String {
            switch self {
            case .live: "Modifica formattata (live preview)"
            case .source: "Modifica del sorgente Markdown"
            case .read: "Sola lettura"
            }
        }

        var isEditing: Bool { self != .read }

        /// ⌘E: Live → Sorgente → Lettura → Live.
        var next: Mode {
            switch self {
            case .live: .source
            case .source: .read
            case .read: .live
            }
        }
    }

    static let modeDefaultsKey = "editorMode"

    var mode: Mode = .live {
        didSet {
            guard mode != oldValue else { return }
            defaults?.set(mode.rawValue, forKey: Self.modeDefaultsKey)
            // Passando a Lettura il testo dell'editor diventa quello renderizzato e va su disco
            // (solo se diverso): così in Lettura la nota coincide col file e si aggiorna da sola.
            // Fra Live e Sorgente l'editor resta lo stesso: cambiano solo gli attributi.
            if mode == .read {
                document?.syncFromEditor()
                document?.save()
            }
        }
    }
    /// Dove ricordare la modalità scelta; `nil` = non ricordarla (test).
    @ObservationIgnored private let defaults: UserDefaults?
    private(set) var document: NoteDocument?
    /// Metadati della nota aperta al momento dell'apertura: se il file sparisce dalla lista
    /// (cancellato fuori da Cortex) il dettaglio resta visibile con il testo in editor.
    private(set) var openedNote: KnowledgeNote?
    /// Avviso da mostrare quando chiudendo una nota non salvabile si è scritta una copia di recupero.
    var closeNotice: String?

    @ObservationIgnored nonisolated(unsafe) private var terminationObserver: NSObjectProtocol?
    /// La nota aperta ha cambiato percorso (da, a): chi gestisce la selezione la segue.
    @ObservationIgnored var onNoteMoved: (@MainActor (String, String) -> Void)?
    /// Inserisce nella lista la copia di recupero scritta alla chiusura.
    @ObservationIgnored private var onRecovered: ((URL) -> Void)?

    init(defaults: UserDefaults? = nil) {
        self.defaults = defaults
        if let raw = defaults?.string(forKey: Self.modeDefaultsKey), let saved = Mode(rawValue: raw) {
            mode = saved
        }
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
        mode = mode.next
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
        // Nuovo percorso (copia, rinomina esterna): la lista e i metadati seguono la nota.
        document.onMoved = { [weak self, weak knowledge] document, old in
            let note = knowledge?.reloadMetadata(relativePath: document.relativePath, in: project)
            self?.openedNote = note ?? KnowledgeScanner.makeNote(relativePath: document.relativePath, content: document.currentText, modifiedAt: .now)
            self?.onNoteMoved?(old, document.relativePath)
        }
        document.load()
        self.document = document
        openedNote = knowledge.note(id: relativePath, in: project.id)
        // La copia può stare accanto alla nota o, se la cartella non c'è più, nella root.
        let root = project.rootURL.standardizedFileURL.resolvingSymlinksInPath()
        onRecovered = { [weak knowledge] copy in
            knowledge?.reloadMetadata(relativePath: KnowledgeScanner.relativePath(of: copy, under: root), in: project)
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
        case .recovered(let copy):
            onRecovered?(copy)
            closeNotice = "«\(name)» non è stata salvata (file cancellato, conflitto o disco non scrivibile): le tue modifiche sono in «\(copy.lastPathComponent)»."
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
