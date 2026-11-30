import Foundation
import Observation

/// Server MCP e attenzioni per progetto: in gran parte ancora stub in memoria, generati da
/// `StubData`. Reali: le attenzioni «ti aspetta» dei terminali (una al massimo per terminale,
/// solo in memoria). Le sessioni sono in `SessionStore`, le conversazioni in `ConversationStore`.
@Observable
@MainActor
final class ActivityStore {
    private(set) var activities: [UUID: ProjectActivity] = [:]

    /// Allinea i dati all'elenco progetti: genera gli stub per i nuovi, scarta i rimossi.
    func sync(with projects: [Project]) {
        let ids = Set(projects.map(\.id))
        for project in projects where activities[project.id] == nil {
            activities[project.id] = StubData.activity(for: project)
        }
        for id in activities.keys where !ids.contains(id) {
            activities[id] = nil
        }
    }

    func activity(for projectID: UUID) -> ProjectActivity {
        activities[projectID] ?? ProjectActivity()
    }

    func unresolvedAttentionCount(for projectID: UUID) -> Int {
        activity(for: projectID).attentions.count(where: { !$0.isResolved })
    }

    func status(for projectID: UUID) -> ProjectStatus {
        ProjectStatus(activity: activity(for: projectID))
    }

    func mcpServer(id: UUID, in projectID: UUID) -> MCPServer? {
        activity(for: projectID).mcpServers.first { $0.id == id }
    }

    func session(id: UUID, in projectID: UUID) -> AgentSession? {
        activity(for: projectID).sessions.first { $0.id == id }
    }

    func attention(id: UUID, in projectID: UUID) -> Attention? {
        activity(for: projectID).attentions.first { $0.id == id }
    }

    // MARK: - Attenzioni dei terminali

    func terminalAttention(for terminalID: UUID) -> Attention? {
        for activity in activities.values {
            if let found = activity.attentions.first(where: { $0.terminalID == terminalID }) { return found }
        }
        return nil
    }

    /// Apre (o riapre) l'attenzione del terminale: mai due per lo stesso terminale.
    func raiseTerminalAttention(terminalID: UUID, projectID: UUID, title: String, detail: String, now: Date = .now) {
        if let index = activities[projectID]?.attentions.firstIndex(where: { $0.terminalID == terminalID }) {
            guard activities[projectID]?.attentions[index].isResolved == true else { return }
            activities[projectID]?.attentions[index].isResolved = false
            activities[projectID]?.attentions[index].title = title
            activities[projectID]?.attentions[index].detail = detail
            activities[projectID]?.attentions[index].createdAt = now
            return
        }
        activities[projectID, default: ProjectActivity()].attentions.append(Attention(
            projectID: projectID, title: title, detail: detail, severity: .warning, createdAt: now, terminalID: terminalID
        ))
    }

    /// Risolve l'attenzione aperta del terminale (nessun effetto se non c'è).
    func resolveTerminalAttention(terminalID: UUID) {
        for (projectID, activity) in activities {
            for index in activity.attentions.indices where activity.attentions[index].terminalID == terminalID && !activity.attentions[index].isResolved {
                activities[projectID]?.attentions[index].isResolved = true
            }
        }
    }

    /// Terminale chiuso: via la sua attenzione.
    func removeTerminalAttention(terminalID: UUID) {
        for (projectID, activity) in activities where activity.attentions.contains(where: { $0.terminalID == terminalID }) {
            activities[projectID]?.attentions.removeAll { $0.terminalID == terminalID }
        }
    }

    func setResolved(_ resolved: Bool, attentionID: UUID, in projectID: UUID) {
        guard let index = activities[projectID]?.attentions.firstIndex(where: { $0.id == attentionID }) else { return }
        activities[projectID]?.attentions[index].isResolved = resolved
    }
}
