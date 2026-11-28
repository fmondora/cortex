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
    case mcpServer(UUID)
    case session(UUID)
    case conversation(UUID)
    case attention(UUID)
}

/// Stato di navigazione condiviso fra le tre colonne.
@Observable
@MainActor
final class NavigationModel {
    var selectedProjectID: UUID? {
        didSet {
            // Il filtro appartiene al progetto: cambiando progetto riparte vuoto.
            if selectedProjectID != oldValue { noteFilter = "" }
        }
    }
    var section: ProjectSection = .knowledge
    var detail: DetailItem?
    /// Testo del campo «Filtra note» nella colonna centrale.
    var noteFilter = ""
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
