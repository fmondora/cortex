import Foundation
import Observation
import Testing
@testable import Cortex

@MainActor
struct ActivityStoreTests {
    /// Primo byte 0 → variante «molto attiva» di `StubData`, con attenzioni aperte.
    let project = Project(
        id: UUID(uuidString: "00000000-0000-4000-8000-000000000001")!,
        name: "cortex-fixture",
        rootPath: "/tmp/cortex-fixture"
    )

    private final class Flag: @unchecked Sendable { var raised = false }

    @Test func resolvingAnAttentionUpdatesTheBadgeCount() throws {
        let store = ActivityStore()
        store.sync(with: [project])
        let before = store.unresolvedAttentionCount(for: project.id)
        let open = try #require(store.activity(for: project.id).attentions.first { !$0.isResolved })
        #expect(before > 0)

        // Il badge della sidebar legge `unresolvedAttentionCount`: deve essere invalidato.
        let changed = Flag()
        withObservationTracking {
            _ = store.unresolvedAttentionCount(for: project.id)
        } onChange: {
            changed.raised = true
        }

        store.setResolved(true, attentionID: open.id, in: project.id)
        #expect(changed.raised)
        #expect(store.unresolvedAttentionCount(for: project.id) == before - 1)

        store.setResolved(false, attentionID: open.id, in: project.id)
        #expect(store.unresolvedAttentionCount(for: project.id) == before)
    }
}
