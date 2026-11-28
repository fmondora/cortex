import Foundation
import Observation

/// Server MCP, sessioni, conversazioni e attenzioni per progetto.
/// Per ora tutto in memoria, generato da `StubData`.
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

    func conversation(id: UUID, in projectID: UUID) -> Conversation? {
        activity(for: projectID).conversations.first { $0.id == id }
    }

    func attention(id: UUID, in projectID: UUID) -> Attention? {
        activity(for: projectID).attentions.first { $0.id == id }
    }

    func setResolved(_ resolved: Bool, attentionID: UUID, in projectID: UUID) {
        guard let index = activities[projectID]?.attentions.firstIndex(where: { $0.id == attentionID }) else { return }
        activities[projectID]?.attentions[index].isResolved = resolved
    }
}
