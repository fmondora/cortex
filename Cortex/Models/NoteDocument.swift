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
    /// Percorso della nota nel progetto (può essere un link simbolico, es. CLAUDE.md → AGENTS.md).
    private(set) var url: URL
    private(set) var relativePath: String
    /// File reale su cui si legge, scrive e osserva. Per un link simbolico è la destinazione
    /// (così il salvataggio atomico non sostituisce il link con un file normale), ma solo se è
    /// un file Markdown dentro il progetto, come per lo scanner: un link ridiretto altrove non
    /// deve far scrivere fuori dal progetto. Fissato all'apertura.
    @ObservationIgnored private var fileURL: URL
    @ObservationIgnored private let projectRoot: URL?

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

    /// Chiamato dopo ogni scrittura riuscita (per aggiornare i metadati nella lista).
    @ObservationIgnored var onSaved: (@MainActor (NoteDocument) -> Void)?
    /// Testo vivo dell'editor; `nil` se l'editor non c'è più o non ha ancora applicato l'ultima
    /// `revision` (in quel caso vale il testo del documento, non quello vecchio della vista).
    @ObservationIgnored var textProvider: (@MainActor () -> String?)?

    @ObservationIgnored private var encoding: String.Encoding = .utf8
    @ObservationIgnored private var hasBOM = false
    @ObservationIgnored private var fingerprint: NoteFingerprint?
    /// Ultimo contenuto letto da disco o scritto, come testo decodificato e come byte.
    /// È l'unico criterio per decidere se scrivere: lo stato `saveState` dice solo all'utente
    /// che c'è stata una modifica, non che il contenuto sia davvero diverso.
    @ObservationIgnored private var diskText = ""
    @ObservationIgnored private var diskData = Data()
    @ObservationIgnored private let autosave: Debouncer
    @ObservationIgnored private var watcher: FileWatcher?
    @ObservationIgnored private let watchesDisk: Bool

    init(
        url: URL,
        relativePath: String,
        projectID: UUID,
        projectRoot: URL? = nil,
        autosave: Debouncer? = nil,
        watchesDisk: Bool = true
    ) {
        self.url = url
        self.fileURL = url
        self.projectRoot = projectRoot
        self.relativePath = relativePath
        self.projectID = projectID
        // Autosalvataggio ~1 s dopo l'ultimo tasto; nei test si inietta un clock manuale.
        self.autosave = autosave ?? Debouncer(delay: .seconds(1))
        self.watchesDisk = watchesDisk
    }

    // MARK: - Caricamento

    /// Destinazione del link se ammessa, altrimenti il percorso stesso.
    static func writableTarget(of url: URL, projectRoot: URL?) -> URL {
        let resolved = url.resolvingSymlinksInPath()
        guard resolved.path != url.standardizedFileURL.path else { return url }
        guard let root = projectRoot?.standardizedFileURL.resolvingSymlinksInPath(),
              resolved.path.hasPrefix(root.path + "/"),
              KnowledgeScanner.markdownExtensions.contains(resolved.pathExtension.lowercased())
        else { return url }
        return resolved
    }

    func load() {
        fileURL = Self.writableTarget(of: url, projectRoot: projectRoot)
        do {
            let loaded = try NoteFileService.load(fileURL)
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
        hasBOM = loaded.hasBOM
        fingerprint = loaded.fingerprint
        diskText = loaded.text
        diskData = loaded.data
        saveState = .saved
        hasConflict = false
        loadError = nil
        revision += 1
    }

    /// Testo attuale, compreso quello non ancora copiato dall'editor.
    var currentText: String {
        textProvider?() ?? text
    }

    /// Copia nel documento il testo dell'editor (es. prima di passare a Lettura).
    func syncFromEditor() {
        guard let live = textProvider?() else { return }
        if live != text { text = live }
    }

    // MARK: - Modifica e salvataggio

    /// `true` se `candidate` andrebbe scritto: diverso, byte per byte, dall'ultimo contenuto
    /// letto o scritto. Il testo identico a quello caricato non si ricodifica nemmeno: così un
    /// file mai toccato non subisce normalizzazioni (fine riga, BOM, codifica).
    func differsFromDisk(_ candidate: String) -> Bool {
        if candidate.utf8.elementsEqual(diskText.utf8) { return false }
        return NoteFileService.encode(candidate, encoding: encoding, bom: hasBOM).data != diskData
    }

    /// Modifiche locali non ancora su disco (confronto di contenuto, non di eventi).
    var hasUnsavedChanges: Bool {
        differsFromDisk(currentText)
    }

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

    /// Salva se il testo è diverso da quello su disco. Con un conflitto aperto non scrive
    /// (serve una scelta). Testo tornato identico (es. modifica e annulla): niente scrittura.
    @discardableResult
    func save() -> Bool {
        autosave.cancel()
        syncFromEditor()
        guard differsFromDisk(text) else {
            if hasConflict {
                // Niente di locale da difendere: vale la versione su disco.
                reloadFromDisk()
            } else if saveState != .saved {
                saveState = .saved
            }
            return true
        }
        guard !hasConflict else { return false }
        return write(expected: fingerprint)
    }

    /// Salvataggio immediato (cambio nota, chiusura, uscita dall'app).
    @discardableResult
    func flush() -> Bool {
        save()
    }

    private func write(expected: NoteFingerprint?) -> Bool {
        syncFromEditor()
        do {
            let result = try NoteFileService.save(text, to: fileURL, encoding: encoding, bom: hasBOM, expected: expected)
            fingerprint = result.fingerprint
            encoding = result.encoding
            diskText = text
            diskData = result.data
            saveState = .saved
            hasConflict = false
            if result.didWrite {
                // Il salvataggio atomico sostituisce il file: il watcher va riagganciato.
                startWatching()
                onSaved?(self)
            }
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
        let current = NoteFileService.fingerprint(of: fileURL)
        // Evento causato dal nostro salvataggio, o file sparito (si ricrea al prossimo salvataggio).
        guard let current, current != fingerprint else { return }
        if hasUnsavedChanges {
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
            apply(try NoteFileService.load(fileURL))
            onSaved?(self)
        } catch {
            // Niente avviso in loop: il conflitto si chiude e resta lo stato d'errore.
            hasConflict = false
            saveState = .failed(error.localizedDescription)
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
        do {
            // Accanto alla nota come la vede l'utente (anche se è un link simbolico).
            let copy = try NoteFileService.saveCopy(text, of: url, encoding: encoding)
            reloadFromDisk()
            return copy
        } catch {
            hasConflict = false
            saveState = .failed(error.localizedDescription)
            throw error
        }
    }

    // MARK: - Ciclo di vita

    /// Salva e chiude. Se il salvataggio non riesce (conflitto aperto, disco non scrivibile)
    /// il testo non va perso: si scrive una copia di recupero «Nome (copia).md» accanto alla
    /// nota e se ne restituisce l'URL. `nil` = niente da recuperare (o recupero impossibile).
    @discardableResult
    func close() -> CloseOutcome {
        syncFromEditor()
        var outcome = CloseOutcome.saved
        // `flush` non scrive se il testo è quello su disco: chiudere non tocca mai il file.
        if !flush() {
            if let copy = try? NoteFileService.saveCopy(text, of: url, encoding: encoding) {
                outcome = .recovered(copy)
            } else {
                outcome = .lost
            }
        }
        watcher?.stop()
        watcher = nil
        textProvider = nil
        return outcome
    }

    enum CloseOutcome: Equatable {
        case saved
        /// Modifiche salvate in una copia di recupero.
        case recovered(URL)
        /// Né la nota né una copia sono scrivibili.
        case lost
    }

    private func startWatching() {
        guard watchesDisk else { return }
        if watcher == nil {
            watcher = FileWatcher(url: fileURL) { [weak self] in self?.diskDidChange() }
        }
        watcher?.start()
    }
}
