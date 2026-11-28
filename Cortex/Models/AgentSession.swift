import Foundation

/// Sessione/agente Claude Code legata a un progetto. Solo stub.
struct AgentSession: Identifiable, Hashable, Sendable {
    enum Status: String, Hashable, Sendable, CaseIterable {
        case active
        case paused
        case finished

        var label: String {
            switch self {
            case .active: "Attiva"
            case .paused: "In pausa"
            case .finished: "Finita"
            }
        }
    }

    let id: UUID
    let projectID: UUID
    var title: String
    var status: Status
    var startedAt: Date
    /// Ultima attività nota; per le sessioni finite è la fine.
    var lastActivityAt: Date
    /// Breve descrizione di cosa sta facendo l'agente.
    var summary: String

    init(
        id: UUID = UUID(),
        projectID: UUID,
        title: String,
        status: Status,
        startedAt: Date,
        lastActivityAt: Date? = nil,
        summary: String = ""
    ) {
        self.id = id
        self.projectID = projectID
        self.title = title
        self.status = status
        self.startedAt = startedAt
        self.lastActivityAt = lastActivityAt ?? startedAt
        self.summary = summary
    }
}
