import Foundation
import Observation

/// Il testo vivo di una nota aperta in un editor. Il documento non ne tiene una copia a ogni
/// tasto: lo legge da qui quando serve, e chiede di sostituirlo solo quando è sicuro.
@MainActor
protocol NoteTextBuffer: AnyObject {
    /// Testo nell'editor; `nil` se l'editor non c'è più (vale allora il testo del documento).
    var bufferText: String? { get }
    /// Sostituisce il testo dell'editor (ricarica da disco), conservando se possibile
    /// selezione e scorrimento. Chiamato in modo sincrono: nessun tasto cade nel mezzo.
    func replaceBuffer(with text: String)
}

/// Identità di un file sul volume (dispositivo + inode): sopravvive a rinomine e spostamenti,
/// cambia quando un salvataggio atomico sostituisce il file.
struct FileIdentity: Hashable, Sendable {
    let device: UInt64
    let inode: UInt64

    /// Identità del file (seguendo i link), `nil` se non esiste.
    static func of(_ url: URL) -> FileIdentity? {
        var info = stat()
        guard stat(url.path, &info) == 0 else { return nil }
        return FileIdentity(device: UInt64(bitPattern: Int64(info.st_dev)), inode: UInt64(info.st_ino))
    }
}

/// Dove è finita una nota aperta dopo un gruppo di eventi: decisione pura, testabile.
enum NoteRelocation {
    struct Candidate: Equatable {
        var relativePath: String
        /// `nil` se il candidato non esiste (o non con queste maiuscole).
        var identity: FileIdentity?
        /// Calcolata solo se serve (fallback per contenuto), altrimenti `nil`.
        var fingerprint: NoteFingerprint?
        /// Arrivato con una rinomina in questo stesso gruppo di eventi.
        var renamedInBatch = false
    }

    /// - Parameters:
    ///   - recorded: identità registrata all'apertura e dopo ogni salvataggio o ricarica.
    ///   - fingerprint: impronta dell'ultimo contenuto letto o scritto.
    ///   - existsAtPath: il percorso attuale esiste ancora (con le stesse maiuscole). Se sì non
    ///     ci si sposta: un file ricreato allo stesso percorso è un salvataggio atomico, non una
    ///     rinomina, anche se l'identità è cambiata.
    ///   - renamedAtPath: il percorso attuale ha il flag di rinomina in questo gruppo.
    /// - Returns: il nuovo percorso relativo, o `nil` se la nota non si è spostata (o non si sa dove).
    static func newLocation(
        recorded: FileIdentity?,
        fingerprint: NoteFingerprint?,
        existsAtPath: Bool,
        renamedAtPath: Bool,
        candidates: [Candidate]
    ) -> String? {
        guard !existsAtPath else { return nil }
        // 1. Stesso file (inode): rinomina o spostamento, anche fra cartelle.
        if let recorded, let match = candidates.first(where: { $0.identity == recorded }) {
            return match.relativePath
        }
        // 2. Stesso contenuto, fra i file rinominati nello stesso gruppo in cui è sparita la
        //    nota (es. strumenti che copiano e cancellano). Solo se il candidato è unico.
        guard renamedAtPath, let fingerprint else { return nil }
        let matches = candidates.filter { $0.renamedInBatch && $0.identity != nil && $0.fingerprint == fingerprint }
        return matches.count == 1 ? matches[0].relativePath : nil
    }
}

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
    /// (`buffer`) e si copia qui solo quando serve (salvataggio, passaggio a Lettura):
    /// niente copie di tutta la nota a ogni tasto.
    private(set) var text = "" {
        didSet { textVersion += 1 }
    }
    /// Cresce a ogni cambio di `text` (anche dall'editor): chiave per ri-parsare la Lettura.
    private(set) var textVersion = 0
    /// Cresce quando il testo viene sostituito dal disco (caricamento, ricarica).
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
    /// Chiamato quando la nota cambia percorso (salvata come copia, rinominata fuori da Cortex),
    /// con il percorso relativo precedente.
    @ObservationIgnored var onMoved: (@MainActor (NoteDocument, String) -> Void)?
    /// L'editor che possiede il testo vivo. Uno solo: chi si aggancia sostituisce il
    /// precedente, e solo il proprietario attuale può sganciarsi (un editor vecchio smontato
    /// dopo quello nuovo non deve lasciare il documento cieco sul testo digitato).
    @ObservationIgnored private weak var buffer: NoteTextBuffer?

    @ObservationIgnored private var encoding: String.Encoding = .utf8
    @ObservationIgnored private var hasBOM = false
    @ObservationIgnored private var fingerprint: NoteFingerprint?
    /// Identità del file su disco, per seguire la nota se viene rinominata fuori da Cortex.
    /// Registrata a ogni lettura, scrittura o osservazione del file al suo percorso.
    @ObservationIgnored private(set) var fileIdentity: FileIdentity?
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
        resolveFileURL()
        do {
            let loaded = try NoteFileService.load(fileURL)
            apply(loaded)
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
        isLoaded = true
    }

    /// File reale da usare per `url` e percorsi da osservare (vedi `writableTarget`).
    private func resolveFileURL() {
        fileURL = Self.writableTarget(of: url, projectRoot: projectRoot)
        watchedRelativePaths = [relativePath]
        if fileURL != url, let root = projectRoot?.standardizedFileURL.resolvingSymlinksInPath() {
            watchedRelativePaths.insert(KnowledgeScanner.relativePath(of: fileURL, under: root))
        }
    }

    /// Unico punto in cui il contenuto del disco entra nel documento *e* nell'editor.
    /// Chi lo chiama ha già deciso che si può (nessuna modifica locale, o scelta dell'utente).
    private func apply(_ loaded: LoadedNote) {
        adoptDiskBase(loaded)
        text = loaded.text
        saveState = .saved
        hasConflict = false
        isMissingOnDisk = false
        loadError = nil
        revision += 1
        buffer?.replaceBuffer(with: loaded.text)
    }

    /// Il contenuto su disco diventa la base dei confronti, senza toccare il testo.
    private func adoptDiskBase(_ loaded: LoadedNote) {
        fileIdentity = FileIdentity.of(fileURL)
        encoding = loaded.encoding
        hasBOM = loaded.hasBOM
        fingerprint = loaded.fingerprint
        diskText = loaded.text
        diskData = loaded.data
    }

    /// Testo attuale, compreso quello non ancora copiato dall'editor.
    var currentText: String {
        buffer?.bufferText ?? text
    }

    /// Copia nel documento il testo dell'editor (es. prima di passare a Lettura).
    func syncFromEditor() {
        guard let live = buffer?.bufferText else { return }
        // Confronto per byte, non con `!=`: per Swift due stringhe canonicamente equivalenti
        // («é» NFC e «e + ◌́» NFD) sono uguali, e la modifica dell'utente non arriverebbe mai su disco.
        if !live.utf8.elementsEqual(text.utf8) { text = live }
    }

    // MARK: - Editor

    /// Aggancia l'editor che da ora possiede il testo vivo. Restituisce il testo da mostrare:
    /// quello vivo dell'editor precedente, se c'è ancora (SwiftUI può creare il nuovo prima di
    /// smontare il vecchio), così nessun tasto va perso nel passaggio.
    func attach(_ buffer: NoteTextBuffer) -> String {
        syncFromEditor()
        self.buffer = buffer
        return text
    }

    /// Sgancia l'editor, solo se è ancora lui il proprietario; il suo testo torna al documento.
    func detach(_ buffer: NoteTextBuffer) {
        guard self.buffer === buffer else { return }
        syncFromEditor()
        self.buffer = nil
    }

    func isAttached(_ buffer: NoteTextBuffer) -> Bool {
        self.buffer === buffer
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

    /// L'editor segnala una modifica; il testo lo legge dal `buffer` quando serve.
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

    /// Salva se il testo è diverso da quello su disco. Testo tornato identico (es. modifica e
    /// annulla): niente scrittura. Con un conflitto aperto non fa nulla, né sul disco né
    /// sull'editor: decide l'utente (Ricarica / Mantieni / Copia).
    @discardableResult
    func save() -> Bool {
        autosave.cancel()
        syncFromEditor()
        guard !hasConflict else { return false }
        guard differsFromDisk(text) else {
            if saveState != .saved { saveState = .saved }
            return true
        }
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
            // Il salvataggio atomico crea un file nuovo: nuova identità.
            fileIdentity = FileIdentity.of(fileURL)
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
        let observation = observeDisk()
        // Il file al nostro percorso (anche ricreato da un salvataggio atomico) è il nostro.
        if observation != .missing { fileIdentity = FileIdentity.of(fileURL) ?? fileIdentity }
        if hasConflict {
            // Conflitto aperto: il disco può cambiare ancora, ma editor e file restano come
            // sono finché l'utente non sceglie. Se il file torna com'era, il conflitto non c'è più.
            switch observation {
            case .missing: isMissingOnDisk = true
            case .changed: isMissingOnDisk = false
            case .unchanged:
                isMissingOnDisk = false
                hasConflict = false
                if hasUnsavedChanges { scheduleAutosave() }
            }
            return
        }
        switch Self.reaction(to: observation, hasUnsavedChanges: hasUnsavedChanges, isMarkedMissing: isMissingOnDisk) {
        case .none:
            break
        case .markMissing:
            isMissingOnDisk = true
        case .restored:
            isMissingOnDisk = false
        case .reload:
            isMissingOnDisk = false
            reloadIfClean()
        case .conflict:
            isMissingOnDisk = false
            enterConflict()
        }
    }

    private func enterConflict() {
        autosave.cancel()
        hasConflict = true
    }

    /// Ricarica silenziosa: il testo vivo si controlla *adesso*, nell'istante in cui si
    /// sostituirebbe, non prima. Se nel frattempo c'è una modifica locale è un conflitto.
    private func reloadIfClean() {
        let loaded: LoadedNote
        do {
            loaded = try NoteFileService.load(fileURL)
        } catch {
            saveState = .failed(error.localizedDescription)
            return
        }
        guard !hasUnsavedChanges else {
            enterConflict()
            return
        }
        autosave.cancel()
        apply(loaded)
        onSaved?(self)
    }

    /// «Ricrea il file»: riscrive la nota cancellata con il testo attuale (anche la cartella).
    @discardableResult
    func recreateOnDisk() -> Bool {
        syncFromEditor()
        try? FileManager.default.createDirectory(at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        return write(expected: nil)
    }

    /// «Ricarica da disco»: scelta dell'utente, scarta le modifiche locali e riallinea l'editor.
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

    /// «Mantieni la mia versione (sovrascrivi)»: l'editor resta com'è, il file riceve il testo locale.
    @discardableResult
    func overwriteWithMine() -> Bool {
        write(expected: nil)
    }

    /// «Salva come copia»: il testo locale va in «Nome (copia).md» e la nota aperta diventa la
    /// copia, con l'editor intatto (testo, selezione, undo). L'originale resta com'è su disco.
    func saveAsCopy() throws -> URL {
        syncFromEditor()
        do {
            // Accanto alla nota come la vede l'utente (anche se è un link simbolico).
            let copy = try NoteFileService.saveCopy(text, of: url, encoding: encoding, bom: hasBOM)
            let loaded = try NoteFileService.load(copy)
            let folder = (relativePath as NSString).deletingLastPathComponent
            relocate(to: copy, relativePath: folder.isEmpty ? copy.lastPathComponent : folder + "/" + copy.lastPathComponent)
            adoptDiskBase(loaded)
            hasConflict = false
            isMissingOnDisk = false
            saveState = differsFromDisk(text) ? .modified : .saved
            onSaved?(self)
            return copy
        } catch {
            saveState = .failed(error.localizedDescription)
            throw error
        }
    }

    /// Dopo un gruppo di eventi: se il file della nota non è più al suo percorso ma è comparso
    /// altrove (rinomina o spostamento fuori da Cortex), la nota lo segue. Testo, editor e
    /// stato «modificata» restano com'erano. Un link simbolico non si segue.
    /// - Returns: `true` se la nota ha cambiato percorso.
    @discardableResult
    func followMove(candidates paths: [String], renamed: Set<String>) -> Bool {
        guard fileURL == url, let root = projectRoot, !paths.isEmpty else { return false }
        let resolvedRoot = root.standardizedFileURL.resolvingSymlinksInPath()
        let existsAtPath = FileManager.default.fileExists(atPath: url.path)
            && KnowledgeScanner.existsWithExactCase(relativePath, under: resolvedRoot)
        guard !existsAtPath else { return false }
        let renamedAtPath = renamed.contains(relativePath)
        let candidates = paths.map { path -> NoteRelocation.Candidate in
            let candidateURL = root.appendingPathComponent(path)
            let exists = KnowledgeScanner.existsWithExactCase(path, under: resolvedRoot)
            let identity = exists ? FileIdentity.of(candidateURL) : nil
            let isRenamed = renamed.contains(path)
            // L'impronta (lettura del file) solo se l'identità non basta.
            let needsContent = isRenamed && renamedAtPath && identity != nil && identity != fileIdentity
            return NoteRelocation.Candidate(
                relativePath: path,
                identity: identity,
                fingerprint: needsContent ? NoteFileService.fingerprint(of: candidateURL) : nil,
                renamedInBatch: isRenamed
            )
        }
        guard let destination = NoteRelocation.newLocation(
            recorded: fileIdentity,
            fingerprint: fingerprint,
            existsAtPath: false,
            renamedAtPath: renamedAtPath,
            candidates: candidates
        ) else { return false }
        relocate(to: root.appendingPathComponent(destination), relativePath: destination)
        fileIdentity = FileIdentity.of(fileURL)
        return true
    }

    /// La nota ora sta in un altro file: stesso testo, stesso editor, nuovo percorso.
    func relocate(to newURL: URL, relativePath newRelativePath: String) {
        let old = relativePath
        url = newURL
        relativePath = newRelativePath
        resolveFileURL()
        onMoved?(self, old)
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
        // Con un conflitto aperto ma nessuna modifica locale da difendere non serve una copia.
        if !flush(), !(hasConflict && !differsFromDisk(text)) {
            outcome = writeRecoveryCopy().map(CloseOutcome.recovered) ?? .lost
        }
        buffer = nil
        return outcome
    }

    /// Copia di recupero «Nome (copia).md» accanto alla nota; se la sua cartella non esiste
    /// più (cancellata fuori da Cortex) nella root del progetto. Il file cancellato non viene
    /// ricreato: la cancellazione o lo spostamento potevano essere voluti.
    private func writeRecoveryCopy() -> URL? {
        if let copy = try? NoteFileService.saveCopy(text, of: url, encoding: encoding, bom: hasBOM) { return copy }
        guard let projectRoot else { return nil }
        return try? NoteFileService.saveCopy(text, of: projectRoot.appendingPathComponent(url.lastPathComponent), encoding: encoding, bom: hasBOM)
    }

    enum CloseOutcome: Equatable {
        case saved
        /// Modifiche salvate in una copia di recupero.
        case recovered(URL)
        /// Né la nota né una copia sono scrivibili.
        case lost
    }
}
