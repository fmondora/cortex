import AppKit
import SwiftUI
import Testing
@testable import Cortex

@MainActor
struct ActionBarLayoutTests {
    private func action(_ id: String, role: BarAction.Role = .normal, group: BarAction.Group = .manage) -> BarAction {
        BarAction(id: id, title: id, shortTitle: id, systemImage: "folder", help: id, accessibilityLabel: id, role: role, group: group, action: {})
    }

    @Test func picksTheRichestVariantThatFits() {
        let widths: [ActionBarVariant: CGFloat] = [.row: 480, .twoRows: 290, .compact: 330, .iconOnly: 190]
        #expect(ActionBarLayout.variant(available: 900, idealWidths: widths) == .row)
        #expect(ActionBarLayout.variant(available: 480, idealWidths: widths) == .row)
        #expect(ActionBarLayout.variant(available: 479, idealWidths: widths) == .twoRows)
        #expect(ActionBarLayout.variant(available: 290, idealWidths: widths) == .twoRows)
        // Due righe più larghe della forma compatta: sotto le due righe si passa a compatta solo se sta.
        #expect(ActionBarLayout.variant(available: 289, idealWidths: widths) == .iconOnly)
        let narrowRows: [ActionBarVariant: CGFloat] = [.row: 480, .twoRows: 400, .compact: 330, .iconOnly: 190]
        #expect(ActionBarLayout.variant(available: 350, idealWidths: narrowRows) == .compact)
        #expect(ActionBarLayout.variant(available: 200, idealWidths: narrowRows) == .iconOnly)
        // Anche se nulla sta, la più compatta.
        #expect(ActionBarLayout.variant(available: 50, idealWidths: narrowRows) == .iconOnly)
        // Forme non misurate: saltate.
        #expect(ActionBarLayout.variant(available: 900, idealWidths: [.compact: 300]) == .compact)
        #expect(ActionBarLayout.variant(available: 900, idealWidths: [:]) == .iconOnly)
    }

    @Test func twoRowsSplitManageAndDecide() {
        let actions = [action("stato"), action("finder"), action("scarta", role: .destructive, group: .decide), action("unisci", role: .primary, group: .decide)]
        #expect(ActionBarLayout.rows(for: .row, actions: actions).map { $0.map(\.id) } == [["stato", "finder", "scarta", "unisci"]])
        #expect(ActionBarLayout.rows(for: .compact, actions: actions).count == 1)
        #expect(ActionBarLayout.rows(for: .twoRows, actions: actions).map { $0.map(\.id) } == [["stato", "finder"], ["scarta", "unisci"]])
        #expect(ActionBarLayout.rows(for: .twoRows, actions: [action("solo")]).map { $0.map(\.id) } == [["solo"]])
    }

    @Test func primaryKeepsItsLabelInEveryVariant() {
        let primary = action("unisci", role: .primary, group: .decide)
        let other = action("finder")
        #expect(ActionBarLayout.labelForm(of: primary, in: .row) == .full)
        #expect(ActionBarLayout.labelForm(of: primary, in: .twoRows) == .full)
        #expect(ActionBarLayout.labelForm(of: primary, in: .compact) == .iconAndShort)
        #expect(ActionBarLayout.labelForm(of: primary, in: .iconOnly) == .iconAndShort)
        #expect(ActionBarLayout.labelForm(of: other, in: .compact) == .iconAndShort)
        #expect(ActionBarLayout.labelForm(of: other, in: .iconOnly) == .icon)
    }

    static func session(_ status: WorktreeSession.Status) -> WorktreeSession {
        WorktreeSession(
            id: UUID(), projectID: UUID(), title: "Sistema il login", slug: "sistema-il-login",
            branch: "cortex/sistema-il-login", baseBranch: "main", repositoryPath: "/tmp/repo",
            worktreePath: "/tmp/.cortex-worktrees/repo/sistema-il-login", createdAt: Date(), status: status
        )
    }

    @Test func everySessionActionHasHelpAndAccessibilityLabel() {
        for status in [WorktreeSession.Status.running, .waiting] {
            for missing in [false, true] {
                let actions = WorktreeSessionDetailView.actions(for: Self.session(status), isMissing: missing) { _ in }
                #expect(actions.count == 4)
                #expect(actions.filter { $0.role == .primary }.map(\.id) == ["approve"])
                for action in actions {
                    #expect(!action.help.trimmingCharacters(in: .whitespaces).isEmpty, "help vuoto per \(action.id)")
                    #expect(!action.accessibilityLabel.trimmingCharacters(in: .whitespaces).isEmpty, "label VoiceOver vuota per \(action.id)")
                    #expect(!action.title.isEmpty && !action.shortTitle.isEmpty)
                    #expect(NSImage(systemSymbolName: action.systemImage, accessibilityDescription: nil) != nil, "simbolo mancante: \(action.systemImage)")
                }
                #expect(actions.first { $0.id == "reveal" }?.isEnabled == !missing)
            }
        }
    }
}

/// Layout vero di SwiftUI in una finestra fuori schermo: la barra dentro un Form raggruppato,
/// come nel dettaglio, a larghezze tipiche della colonna di dettaglio.
@MainActor
@Suite(.serialized)
struct ActionBarRenderingTests {
    final class Recorder {
        var variant: ActionBarVariant?
        var available: CGFloat = 0
        var widths: [ActionBarVariant: CGFloat] = [:]
    }

    /// Larghezza della colonna di dettaglio → forma scelta, larghezza utile e misure.
    func layout(detailWidth: CGFloat, status: WorktreeSession.Status = .running, snapshot: String? = nil) async throws -> Recorder {
        let recorder = Recorder()
        let actions = WorktreeSessionDetailView.actions(for: ActionBarLayoutTests.session(status), isMissing: false) { _ in }
        let root = Form {
            Section {
                AdaptiveActionBar(actions: actions) { variant, available, widths in
                    recorder.variant = variant
                    recorder.available = available
                    recorder.widths = widths
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: detailWidth, height: 220)
        let host = NSHostingView(rootView: root)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: detailWidth, height: 220), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        defer { window.contentView = nil; window.close() }
        let deadline = ContinuousClock.now + .seconds(5)
        while recorder.variant == nil, ContinuousClock.now < deadline {
            host.layoutSubtreeIfNeeded()
            try await Task.sleep(for: .milliseconds(20))
        }
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(50))
        if let snapshot, let directory = ProcessInfo.processInfo.environment["CORTEX_SNAPSHOTS"],
           let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
            host.cacheDisplay(in: host.bounds, to: rep)
            try rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: directory).appendingPathComponent("\(snapshot).png"))
        }
        return recorder
    }

    @Test func noLabelIsTruncatedAtTypicalDetailWidths() async throws {
        // 300: sotto il minimo reale; 360: finestra minima (980) con colonne alla larghezza ideale;
        // 438: finestra minima con colonne al minimo; 470: la finestra 1090×720 del round 6.
        var chosen: [CGFloat: ActionBarVariant] = [:]
        for width: CGFloat in [300, 360, 438, 470, 600, 900] {
            for status in [WorktreeSession.Status.running, .waiting] {
                let result = try await layout(detailWidth: width, status: status, snapshot: "bar-\(Int(width))-\(status.rawValue)")
                let variant = try #require(result.variant, "nessun layout a \(width)")
                let needed = try #require(result.widths[variant])
                print("ActionBar \(Int(width)) \(status.rawValue): \(variant) utile=\(result.available) misure=\(result.widths.sorted { $0.key < $1.key }.map { "\($0.key)=\(Int($0.value))" })")
                // La forma scelta sta tutta nello spazio disponibile: nessuna etichetta troncata.
                #expect(needed <= result.available + 0.5, "a \(width) la forma \(variant) è larga \(needed) su \(result.available)")
                // E nessuna forma più ricca sarebbe stata possibile.
                for richer in ActionBarVariant.allCases where richer < variant {
                    #expect((result.widths[richer] ?? 0) > result.available + 0.5)
                }
                if status == .running { chosen[width] = variant }
            }
        }
        #expect(chosen[900] == .row)
        // Alla larghezza del round 6 la riga intera non sta più: si va su due righe, senza troncare.
        #expect(chosen[470] != .row)
        #expect(chosen[300].map { $0 <= .iconOnly } == true)
    }
}

/// L'app intera (RootView con store su cartelle temporanee) in una finestra fuori schermo alla
/// larghezza minima: il dettaglio di una sessione deve mostrare la barra senza troncare.
@MainActor
@Suite(.serialized)
struct RootLayoutTests {
    @Test func sessionDetailFitsAtMinimumWindowWidth() async throws {
        let repo = try await TemporaryRepository()
        let sessionStore = repo.makeStore()
        let suite = "cortex-test-root-\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let projectStore = ProjectStore(fileURL: repo.temp.url.appendingPathComponent("projects.json"), autoload: false)
        let project = projectStore.addProject(at: repo.url)
        let session = try await sessionStore.start(title: "Sistema il login", in: project)
        let navigation = NavigationModel()
        navigation.selectedProjectID = project.id
        navigation.section = .sessions
        // Le chat (round 8) sono nell'ambiente come gli altri store.
        let conversations = ConversationStore(directory: repo.temp.url.appendingPathComponent("support"), sessions: sessionStore)
        // I terminali (round 10) anche: stesso blocco di scrittura, cartella temporanea.
        let terminals = TerminalStore(directory: repo.temp.url.appendingPathComponent("support"), sessions: sessionStore, editLock: conversations.editLock)

        for width: CGFloat in [980, 1090] {
            var last: (variant: ActionBarVariant, available: CGFloat, widths: [ActionBarVariant: CGFloat])?
            let root = RootView()
                .environment(projectStore)
                .environment(KnowledgeStore())
                .environment(ActivityStore())
                .environment(sessionStore)
                .environment(conversations)
                .environment(conversations.editLock)
                .environment(terminals)
                .environment(AgentStore(directory: repo.temp.url.appendingPathComponent("support"), autoload: false, searchPath: ""))
                .environment(navigation)
                .environment(NoteEditorModel(defaults: defaults))
                .environment(ThemeStore(directory: repo.temp.url.appendingPathComponent("themes"), defaults: defaults))
                .environment(\.actionBarLayoutObserver) { last = ($0, $1, $2) }
                .frame(minWidth: 980, minHeight: 600)
            let controller = NSHostingController(rootView: root)
            let window = NSWindow(contentViewController: controller)
            window.styleMask = [.titled, .resizable, .closable]
            window.setContentSize(NSSize(width: width, height: 720))
            window.orderFrontRegardless()
            let host = controller.view
            defer { window.orderOut(nil); window.contentViewController = nil; window.close() }
            let deadline = ContinuousClock.now + .seconds(5)
            while ContinuousClock.now < deadline {
                if navigation.detail == nil { navigation.detail = .session(session.id) }
                host.layoutSubtreeIfNeeded()
                try await Task.sleep(for: .milliseconds(30))
                if last != nil { break }
            }
            try await Task.sleep(for: .milliseconds(100))
            host.layoutSubtreeIfNeeded()
            if let directory = ProcessInfo.processInfo.environment["CORTEX_SNAPSHOTS"],
               let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
                host.cacheDisplay(in: host.bounds, to: rep)
                try rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: directory).appendingPathComponent("root-\(Int(width)).png"))
            }
            let result = try #require(last, "barra del dettaglio non mostrata a \(width)")
            print("RootLayout \(Int(width)): \(result.variant) utile=\(result.available)")
            #expect(result.widths[result.variant].map { $0 <= result.available + 0.5 } == true)
            // Alla finestra minima le etichette restano complete (riga intera o due righe).
            #expect(result.variant <= .twoRows, "a \(width) la barra è scesa a \(result.variant)")
        }
        try await sessionStore.discard(session.id)
    }
}
