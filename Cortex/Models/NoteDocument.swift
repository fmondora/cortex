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
    /// Il file è stato cancellato (o spostato) su disco mentre la nota era aperta. Il testo
    /// resta nell'editor; si riscrive solo se l'utente sceglie «Ricrea il file» (chiudendo,
    /// le modifiche vanno in una copia di recupero).
    private(set) var isMissingOnDisk = false

    /// Chiamato dopo ogni scrittura riuscita (per aggiornare i metadati nella lista).
    @ObservationIgnored var onSaved: (@MainActor (NoteDocument) -> Void)?
    /// Testo vivo dell'editor; `nil` se l'editor non c'è più o non ha ancora applicato l'ultima
    /// `revision` (in quel caso vale il testo del documento, non quello vecchio della vista).
    @ObservationIgnored var textProvider: (@MainActor () -> String?)?
    /// L'editor sostituisce subito il proprio testo quando il documento viene ricaricato,
    /// senza aspettare il prossimo aggiornamento di SwiftUI: un tasto in quel frame non va
    /// perso contro il testo nuovo (finirebbe nel vecchio, poi sovrascritto).
    @ObservationIgnored var onTextReplaced: (@MainActor () -> Void)?

    @ObservationIgnored private var encoding: String.Encoding = .utf8
    @ObservationIgnored private var hasBOM = false
    @ObservationIgnored private var fingerprint: NoteFingerprint?
    /// Ultimo contenuto letto da disco o scritto, come testo decodificato e come byte.
    /// È l'unico criterio per decidere se scrivere: lo stato `saveState` dice solo all'utente
    /// che c'è stata una modifica, non che il contenuto sia davvero diverso.
    @ObservationIgnored private var diskText = ""
    @ObservationIgnored private var diskData = Data()
    @ObservationIgnored private let autosave: Debouncer

    /// Percorsi relativi (alla root del progetto) i cui eventi riguardano questa nota: il
    /// percorso stesso e, per un link simbolico, la destinazione. Il watcher del progetto
    /// riaggancia la nota per percorso, non per descrittore: sopravvive a cancella+rinomina.
    @ObservationIgnored private(set) var watchedRelativePaths: Set<String> = []

    init(
        url: URL,
        relativePath: String,
        projectID: UUID,
        projectRoot: URL? = nil,
        autosave: Debouncer? = nil
    ) {
        self.url = url
        self.fileURL = url
        self.projectRoot = projectRoot
        self.relativePath = relativePath
        self.projectID = projectID
        // Autosalvataggio ~1 s dopo l'ultimo tasto; nei test si inietta un clock manuale.
        self.autosave = autosave ?? Debouncer(delay: .seconds(1))
        watchedRelativePaths = [relativePath]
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
        if fileURL != url, let root = projectRoot?.standardizedFileURL.resolvingSymlinksInPath() {
            watchedRelativePaths.insert(KnowledgeScanner.relativePath(of: fileURL, under: root))
        }
        do {
            let loaded = try NoteFileService.load(fileURL)
            apply(loaded)
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
        isLoaded = true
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
        isMissingOnDisk = false
        loadError = nil
        revision += 1
        onTextReplaced?()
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
        // File cancellato su disco: non lo si resuscita in silenzio (era forse voluto).
        guard !isMissingOnDisk else { return false }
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
            isMissingOnDisk = false
            if result.didWrite { onSaved?(self) }
            return true
        } catch NoteFileError.conflict {
            hasConflict = true
            return false
        } catch NoteFileError.notFound {
            // Cancellato prima che arrivasse l'evento del watcher: stesso trattamento.
            isMissingOnDisk = true
            return false
        } catch {
            saveState = .failed(error.localizedDescription)
            hasConflict = false
            return false
        }
    }

    // MARK: - Modifiche esterne

    /// Stato del file su disco rispetto all'ultimo contenuto letto o scritto da Cortex.
    enum DiskObservation: Equatable {
        case missing
        /// Stessi byte: evento causato da una nostra scrittura, da un `touch`, o file ricreato identico.
        case unchanged
        case changed
    }

    /// Cosa fare con la nota aperta dopo un evento del filesystem.
    enum DiskReaction: Equatable {
        case none
        /// Nessuna modifica locale (Lettura, o Modifica pulita): si ricarica in silenzio.
        case reload
        /// Modifiche locali non salvate: decide l'utente (Ricarica / Mantieni / Copia).
        case conflict
        /// File sparito: avviso discreto, il testo resta nell'editor.
        case markMissing
        /// Il file è tornato identico a prima (es. salvataggio atomico lento): via l'avviso.
        case restored
    }

    /// Decisione pura, testabile senza filesystem. La modalità (Lettura/Modifica) non conta:
    /// conta solo se ci sono modifiche locali non ancora su disco. Passando a Lettura si salva,
    /// quindi in Lettura le modifiche in sospeso esistono solo se il salvataggio non è riuscito.
    static func reaction(to observation: DiskObservation, hasUnsavedChanges: Bool, isMarkedMissing: Bool) -> DiskReaction {
        switch observation {
        case .missing: isMarkedMissing ? .none : .markMissing
        case .unchanged: isMarkedMissing ? .restored : .none
        case .changed: hasUnsavedChanges ? .conflict : .reload
        }
    }

    func observeDisk() -> DiskObservation {
        if let data = try? Data(contentsOf: fileURL) {
            return NoteFingerprint(data: data) == fingerprint ? .unchanged : .changed
        }
        // Esiste ma non è leggibile (permessi, lock): meglio non fare nulla che dichiararlo sparito.
        return FileManager.default.fileExists(atPath: fileURL.path) ? .unchanged : .missing
    }

    /// Il file potrebbe essere cambiato su disco (evento del watcher del progetto, o chiamata esplicita).
    func diskDidChange() {
        switch Self.reaction(to: observeDisk(), hasUnsavedChanges: hasUnsavedChanges, isMarkedMissing: isMissingOnDisk) {
        case .none:
            break
        case .markMissing:
            isMissingOnDisk = true
        case .restored:
            isMissingOnDisk = false
        case .reload:
            isMissingOnDisk = false
            reloadFromDisk()
        case .conflict:
            isMissingOnDisk = false
            autosave.cancel()
            hasConflict = true
        }
    }

    /// «Ricrea il file»: riscrive la nota cancellata con il testo attuale (anche la cartella).
    @discardableResult
    func recreateOnDisk() -> Bool {
        syncFromEditor()
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        return write(expected: nil)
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
            outcome = writeRecoveryCopy().map(CloseOutcome.recovered) ?? .lost
        }
        textProvider = nil
        return outcome
    }

    /// Copia di recupero «Nome (copia).md» accanto alla nota; se la sua cartella non esiste
    /// più (cancellata fuori da Cortex) nella root del progetto. Il file cancellato non viene
    /// ricreato: la cancellazione o lo spostamento potevano essere voluti.
    private func writeRecoveryCopy() -> URL? {
        if let copy = try? NoteFileService.saveCopy(text, of: url, encoding: encoding) { return copy }
        guard let projectRoot else { return nil }
        return try? NoteFileService.saveCopy(text, of: projectRoot.appendingPathComponent(url.lastPathComponent), encoding: encoding)
    }

    enum CloseOutcome: Equatable {
        case saved
        /// Modifiche salvate in una copia di recupero.
        case recovered(URL)
        /// Né la nota né una copia sono scrivibili.
        case lost
    }
}
