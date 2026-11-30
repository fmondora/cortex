import Foundation
import Observation

/// Le sezioni di un progetto, mostrate nella colonna centrale.
enum ProjectSection: String, CaseIterable, Identifiable, Hashable, Sendable {
    case knowledge
    case sessions
    case conversations
    case attentions

    var id: String { rawValue }

    var title: String {
        switch self {
        case .knowledge: "Knowledge"
        case .sessions: "Sessioni/Agenti"
        case .conversations: "Conversazioni"
        case .attentions: "Attenzioni"
        }
    }

    var systemImage: String {
        switch self {
        case .knowledge: "books.vertical"
        case .sessions: "terminal"
        case .conversations: "bubble.left.and.bubble.right"
        case .attentions: "exclamationmark.bubble"
        }
    }

    /// Cifra della scorciatoia ⌘1…⌘4.
    var shortcutDigit: Character {
        Character(String((Self.allCases.firstIndex(of: self) ?? 0) + 1))
    }
}

/// Elemento mostrato nella colonna di dettaglio.
enum DetailItem: Hashable, Sendable {
    case note(String)
    case folder(String)
    case mcpServer(UUID)
    case session(UUID)
    case conversation(UUID)
    case terminal(UUID)
    case attention(UUID)
}

/// Stato di navigazione condiviso fra le tre colonne.
@Observable
@MainActor
final class NavigationModel {
    var selectedProjectID: UUID? {
        didSet {
            // Filtro ed espansione delle cartelle appartengono al progetto: cambiando progetto ripartono.
            if selectedProjectID != oldValue {
                noteFilter = ""
                expandedFolders = []
            }
        }
    }
    var section: ProjectSection = .knowledge
    var detail: DetailItem? {
        didSet {
            // Una nota selezionata (anche da un wikilink) deve essere visibile nell'albero.
            if case .note(let id) = detail { reveal(id) }
        }
    }
    /// Testo del campo «Filtra note» nella colonna centrale.
    var noteFilter = "" {
        didSet {
            // Svuotando il filtro si torna all'espansione di prima.
            if !isFilteringNotes { collapsedWhileFiltering = [] }
        }
    }

    // MARK: - Espansione delle cartelle

    /// Cartelle aperte dall'utente (stato «normale», senza filtro).
    private(set) var expandedFolders: Set<String> = []
    /// Durante il filtro tutte le cartelle con risultati sono aperte, tranne quelle chiuse a mano.
    private(set) var collapsedWhileFiltering: Set<String> = []

    var isFilteringNotes: Bool { !noteFilter.trimmingCharacters(in: .whitespaces).isEmpty }

    func isExpanded(_ folder: String) -> Bool {
        isFilteringNotes ? !collapsedWhileFiltering.contains(folder) : expandedFolders.contains(folder)
    }

    func setExpanded(_ folder: String, _ expanded: Bool) {
        if isFilteringNotes {
            if expanded { collapsedWhileFiltering.remove(folder) } else { collapsedWhileFiltering.insert(folder) }
        } else {
            if expanded { expandedFolders.insert(folder) } else { expandedFolders.remove(folder) }
        }
    }

    /// Apre le cartelle che contengono il percorso (nota o cartella), senza aprire il percorso stesso.
    func reveal(_ path: String) {
        expandedFolders.formUnion(KnowledgeTree.ancestors(of: path))
    }
    /// Richiesta di focus sul campo «Filtra note» (⌘F), consumata dalla lista Knowledge
    /// quando è a schermo: può arrivare mentre si è in un'altra sezione.
    var pendingNoteFilterFocus = false

    /// Richiesta di nome in corso (nuova nota, rinomina).
    var prompt: KnowledgePrompt?
    /// Errore di un'azione sui file, da mostrare all'utente.
    var actionError: String?

    /// Cartella (relativa) in cui creare nuove note: quella della nota selezionata, o la root.
    var targetFolder: String {
        switch detail {
        case .note(let id): (id as NSString).deletingLastPathComponent
        case .folder(let path): path
        default: ""
        }
    }

    /// ⌘F: passa a Knowledge e chiede il focus sul filtro.
    func requestNoteFilterFocus() {
        section = .knowledge
        pendingNoteFilterFocus = true
    }

    /// Vero una sola volta per richiesta.
    func consumeNoteFilterFocus() -> Bool {
        guard pendingNoteFilterFocus else { return false }
        pendingNoteFilterFocus = false
        return true
    }
}
