import Foundation
import SwiftUI
import Testing
@testable import Cortex

struct ProjectStatusTests {
    let projectID = UUID()
    let now = Date(timeIntervalSinceReferenceDate: 800_000_000)

    private func attention(_ severity: Attention.Severity, resolved: Bool = false) -> Attention {
        Attention(projectID: projectID, title: "x", detail: "", severity: severity, createdAt: now, isResolved: resolved)
    }

    private func session(_ status: AgentSession.Status) -> AgentSession {
        AgentSession(projectID: projectID, title: "s", status: status, startedAt: now)
    }

    @Test func countsWaitingAndRunning() {
        let activity = ProjectActivity(
            sessions: [session(.active), session(.active), session(.paused), session(.finished)],
            attentions: [attention(.critical), attention(.warning, resolved: true), attention(.info)]
        )
        let status = ProjectStatus(activity: activity)
        // Critica aperta + sessione in pausa; l'avviso risolto e l'info non contano.
        #expect(status.waiting == 2)
        #expect(status.running == 2)
        #expect(status.text == "2 ti aspettano · 2 in corso")
    }

    @Test func textVariants() {
        #expect(ProjectStatus(waiting: 1, running: 2).text == "1 ti aspetta · 2 in corso")
        #expect(ProjectStatus(waiting: 0, running: 1).text == "1 in corso")
        #expect(ProjectStatus(waiting: 3, running: 0).text == "3 ti aspettano")
        #expect(ProjectStatus(waiting: 0, running: 0).text == "Tutto tranquillo")
        #expect(ProjectStatus(activity: ProjectActivity()).isQuiet)
    }

    @Test @MainActor func shortFormForNarrowSidebarKeepsFullVoiceOverLabel() {
        let status = ProjectStatus(waiting: 3, running: 1)
        #expect(status.shortWaitingText == "3 attese")
        #expect(ProjectStatus(waiting: 1, running: 0).shortWaitingText == "1 attesa")
        #expect(ProjectStatus(waiting: 0, running: 2).shortWaitingText == nil)
        let label = ProjectRow.accessibilityLabel(
            name: "cortex", path: "~/cortex", status: status, unresolvedAttentions: 0, folderExists: true
        )
        #expect(label.contains("3 ti aspettano · 1 in corso"))
    }

    /// I testi della riga non si comprimono mai (`fixedSize`): se la riga non ci sta, la
    /// larghezza richiesta supererebbe quella offerta. Qui non la supera mai, e quando lo
    /// spazio manca la riga diventa più alta (due righe) invece di troncarsi.
    @Test @MainActor func statusLineNeverOverflowsANarrowSidebar() {
        let host = NSHostingController(rootView: ProjectStatusLine(status: ProjectStatus(waiting: 3, running: 1)))
        let wide = host.sizeThatFits(in: CGSize(width: 400, height: 1000))
        for width in [200.0, 160.0, 120.0, 90.0] {
            let size = host.sizeThatFits(in: CGSize(width: width, height: 1000))
            #expect(size.width <= width, "larghezza \(width): \(size)")
        }
        let narrow = host.sizeThatFits(in: CGSize(width: 90, height: 1000))
        #expect(narrow.height > wide.height * 1.5)
    }

    @Test func compactDurationIsItalian() {
        #expect(DateText.compactDuration(-5) == "<1m")
        #expect(DateText.compactDuration(59) == "<1m")
        #expect(DateText.compactDuration(12 * 60 + 30) == "12m")
        #expect(DateText.compactDuration(3600) == "1h")
        #expect(DateText.compactDuration(65 * 60) == "1h 5m")
        #expect(DateText.compactDuration(23 * 3600 + 59 * 60) == "23h 59m")
        #expect(DateText.compactDuration(2 * 86400 + 5 * 3600) == "2g")
    }

    @Test func sessionStatusLine() {
        var running = AgentSession(
            projectID: projectID,
            title: "Fix date",
            status: .active,
            startedAt: now.addingTimeInterval(-12 * 60),
            currentActivity: "Sistema le date",
            model: "Opus"
        )
        #expect(running.statusLine(now: now) == "Sistema le date · Opus · 12m")

        // Le sessioni finite mostrano la durata, non il tempo da allora.
        running.status = .finished
        running.lastActivityAt = now.addingTimeInterval(-2 * 60)
        #expect(running.statusLine(now: now.addingTimeInterval(86400)) == "Sistema le date · Opus · 10m")

        let bare = AgentSession(projectID: projectID, title: "x", status: .paused, startedAt: now.addingTimeInterval(-3600))
        #expect(bare.statusLine(now: now) == "1h")
    }

    @Test func stubSessionsHaveActivityAndModel() {
        let project = Project(name: "p", rootPath: "/tmp/p")
        for session in StubData.sessions(for: project, now: now) {
            #expect(!session.currentActivity.isEmpty)
            #expect(["Opus", "Sonnet", "Haiku"].contains(session.model))
        }
    }
}
