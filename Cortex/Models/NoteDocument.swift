import Foundation
import Observation

/// La nota aperta: contenuto caricato su richiesta, autosalvataggio con debounce,
/// rilevamento dei conflitti con le modifiche fatte fuori da Cortex.
///
/// È l'unico posto in cui vive il corpo completo di una nota: una sola alla volta.
@Observable
@MainActor
final class NoteDocument {
    enum SaveState: Equatable {
        case saved
        case modified
        case failed(String)
    }

    let projectID: UUID
    private(set) var url: URL
    private(set) var relativePath: String

    /// Testo noto al documento. Mentre l'editor è aperto il testo «vivo» sta nell'editor
    /// (`textProvider`) e si copia qui solo quando serve (salvataggio, passaggio a Lettura):
    /// niente copie di tutta la nota a ogni tasto.
    private(set) var text = "" {
        didSet { textVersion += 1 }
    }
    /// Cresce a ogni cambio di `text` (anche dall'editor): chiave per ri-parsare la Lettura.
    private(set) var textVersion = 0
    /// Cresce quando il testo viene sostituito da fuori dall'editor (caricamento, ricarica):
    /// l'editor lo usa per sapere quando rimpiazzare il proprio contenuto.
    private(set) var revision = 0
    private(set) var isLoaded = false
    private(set) var loadError: String?
    private(set) var saveState: SaveState = .saved
    /// Il file è cambiato su disco mentre c'erano modifiche locali: serve una decisione.
    private(set) var hasConflict = false

    var isDirty: Bool { saveState != .saved }

    /// Chiamato dopo ogni scrittura riuscita (per aggiornare i metadati nella lista).
    @ObservationIgnored var onSaved: (@MainActor (NoteDocument) -> Void)?
    @ObservationIgnored var textProvider: (@MainActor () -> String)?

    @ObservationIgnored private var encoding: String.Encoding = .utf8
    @ObservationIgnored private var fingerprint: NoteFingerprint?
    @ObservationIgnored private let autosave: Debouncer
    @ObservationIgnored private var watcher: FileWatcher?
    @ObservationIgnored private let watchesDisk: Bool

    init(
        url: URL,
        relativePath: String,
        projectID: UUID,
        autosave: Debouncer? = nil,
        watchesDisk: Bool = true
    ) {
        self.url = url
        self.relativePath = relativePath
        self.projectID = projectID
        // Autosalvataggio ~1 s dopo l'ultimo tasto; nei test si inietta un clock manuale.
        self.autosave = autosave ?? Debouncer(delay: .seconds(1))
        self.watchesDisk = watchesDisk
    }

    // MARK: - Caricamento

    func load() {
        do {
            let loaded = try NoteFileService.load(url)
            apply(loaded)
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
        isLoaded = true
        startWatching()
    }

    private func apply(_ loaded: LoadedNote) {
        text = loaded.text
        encoding = loaded.encoding
        fingerprint = loaded.fingerprint
        saveState = .saved
        hasConflict = false
        revision += 1
    }

    /// Testo attuale, compreso quello non ancora copiato dall'editor.
    var currentText: String {
        textProvider?() ?? text
    }

    /// Copia nel documento il testo dell'editor (es. prima di passare a Lettura).
    func syncFromEditor() {
        guard let textProvider else { return }
        let live = textProvider()
        if live != text { text = live }
    }

    // MARK: - Modifica e salvataggio

    /// L'editor segnala una modifica; il testo lo legge da `textProvider` quando serve.
    func markEdited() {
        saveState = .modified
        scheduleAutosave()
    }

    /// Sostituisce il testo (usato dai test e da chi non ha un editor attaccato).
    func edit(_ newText: String) {
        text = newText
        markEdited()
    }

    private func scheduleAutosave() {
        autosave.schedule { [weak self] in self?.save() }
    }

    /// Per i test.
    func waitForAutosave() async {
        await autosave.waitUntilIdle()
    }

    /// Salva se ci sono modifiche. Con un conflitto aperto non scrive (serve una scelta).
    @discardableResult
    func save() -> Bool {
        autosave.cancel()
        guard isDirty else { return true }
        guard !hasConflict else { return false }
        return write(expected: fingerprint)
    }

    /// Salvataggio immediato (cambio nota, chiusura, uscita dall'app).
    func flush() {
        save()
    }

    private func write(expected: NoteFingerprint?) -> Bool {
        syncFromEditor()
        do {
            let result = try NoteFileService.save(text, to: url, encoding: encoding, expected: expected)
            fingerprint = result.fingerprint
            encoding = result.encoding
            saveState = .saved
            hasConflict = false
            // Il salvataggio atomico sostituisce il file: il watcher va riagganciato.
            startWatching()
            onSaved?(self)
            return true
        } catch NoteFileError.conflict {
            hasConflict = true
            return false
        } catch {
            saveState = .failed(error.localizedDescription)
            hasConflict = false
            return false
        }
    }

    // MARK: - Modifiche esterne

    /// Il file è cambiato su disco (watcher, o chiamata esplicita).
    func diskDidChange() {
        let current = NoteFileService.fingerprint(of: url)
        // Evento causato dal nostro salvataggio, o file sparito (si ricrea al prossimo salvataggio).
        guard let current, current != fingerprint else { return }
        if isDirty {
            autosave.cancel()
            hasConflict = true
        } else {
            reloadFromDisk()
        }
    }

    /// «Ricarica da disco»: scarta le modifiche locali (l'editor si riallinea grazie a `revision`).
    func reloadFromDisk() {
        autosave.cancel()
        do {
            apply(try NoteFileService.load(url))
            onSaved?(self)
        } catch {
            loadError = error.localizedDescription
        }
    }

    /// «Mantieni la mia versione (sovrascrivi)».
    @discardableResult
    func overwriteWithMine() -> Bool {
        write(expected: nil)
    }

    /// «Salva come copia»: il testo locale va in «Nome (copia).md», la nota torna come su disco.
    func saveAsCopy() throws -> URL {
        syncFromEditor()
        let copy = try NoteFileService.saveCopy(text, of: url, encoding: encoding)
        reloadFromDisk()
        return copy
    }

    // MARK: - Ciclo di vita

    func close() {
        flush()
        watcher?.stop()
        watcher = nil
        textProvider = nil
    }

    private func startWatching() {
        guard watchesDisk else { return }
        if watcher == nil {
            watcher = FileWatcher(url: url) { [weak self] in self?.diskDidChange() }
        }
        watcher?.start()
    }
}
