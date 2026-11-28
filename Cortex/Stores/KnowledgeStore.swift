import Foundation
import Observation

/// Note Markdown per progetto, lette dal disco con `KnowledgeScanner`.
@Observable
@MainActor
final class KnowledgeStore {
    enum LoadState: Equatable {
        case idle
        case loading
        case loaded
        case failed(String)
    }

    private(set) var notesByProject: [UUID: [KnowledgeNote]] = [:]
    private(set) var stateByProject: [UUID: LoadState] = [:]
    /// Progetti la cui scansione si è fermata al tetto `noteLimit`.
    private(set) var truncatedProjects: Set<UUID> = []
    /// Cartelle create dall'utente in questa sessione: compaiono nell'albero anche se vuote.
    private(set) var createdFolders: [UUID: Set<String>] = [:]

    @ObservationIgnored private let scanner: KnowledgeScanner
    /// Note create/salvate (valore) o rimosse (`nil`) mentre una scansione è in corso:
    /// vanno riapplicate sopra il risultato, che non le conosce.
    @ObservationIgnored private var changesDuringScan: [UUID: [String: KnowledgeNote?]] = [:]

    init(scanner: KnowledgeScanner = KnowledgeScanner()) {
        self.scanner = scanner
    }

    func notes(for projectID: UUID) -> [KnowledgeNote] {
        notesByProject[projectID] ?? []
    }

    func state(for projectID: UUID) -> LoadState {
        stateByProject[projectID] ?? .idle
    }

    /// Numero massimo di note lette per progetto.
    var noteLimit: Int { scanner.maxNotes }

    func isTruncated(_ projectID: UUID) -> Bool {
        truncatedProjects.contains(projectID)
    }

    func note(id: String, in projectID: UUID) -> KnowledgeNote? {
        notes(for: projectID).first { $0.id == id }
    }

    /// Risolve un wikilink come Obsidian: per nome file (senza estensione), poi per percorso, poi per titolo.
    func resolve(wikilink target: String, in projectID: UUID) -> KnowledgeNote? {
        var wanted = target.lowercased()
        if KnowledgeScanner.markdownExtensions.contains((wanted as NSString).pathExtension) {
            wanted = (wanted as NSString).deletingPathExtension
        }
        let notes = notes(for: projectID)
        return notes.first { $0.fileStem.lowercased() == wanted }
            ?? notes.first { ($0.relativePath as NSString).deletingPathExtension.lowercased() == wanted }
            ?? notes.first { $0.title.lowercased() == wanted }
    }

    /// Note relative a un percorso di file, per i link Markdown classici (`[x](altra.md)`).
    func note(atRelativePath path: String, in projectID: UUID) -> KnowledgeNote? {
        let wanted = (path as NSString).standardizingPath
        return notes(for: projectID).first { $0.relativePath == wanted }
    }

    /// Rilegge le note dal disco. Le note già caricate restano visibili durante la scansione.
    func refresh(_ project: Project) async {
        guard state(for: project.id) != .loading else { return }
        stateByProject[project.id] = .loading
        changesDuringScan[project.id] = [:]
        let scanner = scanner
        let root = project.rootURL
        let previous = notes(for: project.id)
        let result = await Task.detached(priority: .userInitiated) {
            Result { try scanner.scan(root: root, previous: previous) }
        }.value
        // Il progetto può essere stato rimosso durante la scansione (`forget`): non resuscitarlo.
        guard stateByProject[project.id] == .loading else { return }
        switch result {
        case .success(let scan):
            notesByProject[project.id] = scan.notes
            for (path, note) in changesDuringScan[project.id] ?? [:] {
                if let note { upsert(note, in: project.id) } else { removeNote(id: path, in: project.id) }
            }
            if scan.isTruncated {
                truncatedProjects.insert(project.id)
            } else {
                truncatedProjects.remove(project.id)
            }
            stateByProject[project.id] = .loaded
        case .failure(let error):
            notesByProject[project.id] = []
            truncatedProjects.remove(project.id)
            stateByProject[project.id] = .failed(error.localizedDescription)
        }
        changesDuringScan[project.id] = nil
    }

    // MARK: - Aggiornamenti puntuali (editor)

    /// Rilegge i metadati di un solo file e li inserisce o sostituisce, senza riscandire.
    @discardableResult
    func reloadMetadata(relativePath: String, in project: Project) -> KnowledgeNote? {
        let url = project.rootURL.appendingPathComponent(relativePath)
        guard let note = scanner.metadata(at: url, relativePath: relativePath) else { return nil }
        upsert(note, in: project.id)
        return note
    }

    func upsert(_ note: KnowledgeNote, in projectID: UUID) {
        if stateByProject[projectID] == .loading { changesDuringScan[projectID]?[note.id] = .some(note) }
        var notes = notesByProject[projectID] ?? []
        if let index = notes.firstIndex(where: { $0.id == note.id }) {
            notes[index] = note
        } else {
            let index = notes.firstIndex {
                $0.relativePath.localizedStandardCompare(note.relativePath) == .orderedDescending
            } ?? notes.endIndex
            notes.insert(note, at: index)
        }
        notesByProject[projectID] = notes
        if stateByProject[projectID] == nil || stateByProject[projectID] == .idle {
            stateByProject[projectID] = .loaded
        }
    }

    func addCreatedFolder(_ path: String, in projectID: UUID) {
        createdFolders[projectID, default: []].insert(path)
    }

    func tree(for projectID: UUID) -> [KnowledgeTreeNode] {
        KnowledgeTree.build(notes(for: projectID), extraFolders: createdFolders[projectID] ?? [])
    }

    func removeNote(id: String, in projectID: UUID) {
        if stateByProject[projectID] == .loading { changesDuringScan[projectID]?[id] = .some(nil) }
        notesByProject[projectID]?.removeAll { $0.id == id }
    }

    func forget(projectID: UUID) {
        notesByProject[projectID] = nil
        stateByProject[projectID] = nil
        truncatedProjects.remove(projectID)
        createdFolders[projectID] = nil
        changesDuringScan[projectID] = nil
    }
}
