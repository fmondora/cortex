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
    /// Attività corrente in poche parole, per la riga di stato («Sistema le date»).
    var currentActivity: String
    /// Famiglia di modello in uso («Opus», «Sonnet», «Haiku»).
    var model: String

    init(
        id: UUID = UUID(),
        projectID: UUID,
        title: String,
        status: Status,
        startedAt: Date,
        lastActivityAt: Date? = nil,
        summary: String = "",
        currentActivity: String = "",
        model: String = ""
    ) {
        self.id = id
        self.projectID = projectID
        self.title = title
        self.status = status
        self.startedAt = startedAt
        self.lastActivityAt = lastActivityAt ?? startedAt
        self.summary = summary
        self.currentActivity = currentActivity
        self.model = model
    }

    /// Tempo trascorso: dall'avvio a ora, o fino alla fine per le sessioni finite.
    func elapsed(now: Date = .now) -> TimeInterval {
        let end = status == .finished ? lastActivityAt : now
        return max(0, end.timeIntervalSince(startedAt))
    }

    /// Riga di stato compatta: «Sistema le date · Opus · 12m».
    func statusLine(now: Date = .now) -> String {
        [currentActivity, model, DateText.compactDuration(elapsed(now: now))]
            .filter { !$0.isEmpty }
            .joined(separator: " · ")
    }
}
