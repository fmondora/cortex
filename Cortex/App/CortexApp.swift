import SwiftUI

@main
struct CortexApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @State private var projectStore = CortexApp.isRunningTests
        // Durante i test l'app fa solo da host: non leggere né toccare il projects.json reale.
        ? ProjectStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("cortex-test-host.json"), autoload: false)
        : ProjectStore()
    @State private var knowledgeStore = KnowledgeStore()
    @State private var activityStore = ActivityStore()
    @State private var agentStore: AgentStore
    @State private var sessionStore: SessionStore
    @State private var navigation = NavigationModel()
    @State private var editor = NoteEditorModel(
        defaults: CortexApp.isRunningTests ? UserDefaults(suiteName: "cortex-test-host") : .standard
    )
    @State private var themeStore = CortexApp.isRunningTests
        // Come per i progetti: durante i test niente preferenze né temi reali.
        ? ThemeStore(
            directory: FileManager.default.temporaryDirectory.appendingPathComponent("cortex-test-host-themes"),
            defaults: UserDefaults(suiteName: "cortex-test-host") ?? .standard
        )
        : ThemeStore()

    init() {
        if Self.isRunningTests {
            // Durante i test niente sessions.json né agents.json reali, e nessun rilevamento.
            let directory = FileManager.default.temporaryDirectory.appendingPathComponent("cortex-test-host-sessions")
            let agents = AgentStore(directory: directory, autoload: false, searchPath: "")
            _agentStore = State(initialValue: agents)
            _sessionStore = State(initialValue: SessionStore(directory: directory, autoload: false, agents: agents))
        } else {
            let agents = AgentStore()
            _agentStore = State(initialValue: agents)
            _sessionStore = State(initialValue: SessionStore(agents: agents))
        }
    }

    static var isRunningTests: Bool {
        ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
            || NSClassFromString("XCTestCase") != nil
    }

    var body: some Scene {
        Window("Cortex", id: "main") {
            RootView()
                .environment(projectStore)
                .environment(knowledgeStore)
                .environment(activityStore)
                .environment(sessionStore)
                .environment(agentStore)
                .environment(navigation)
                .environment(editor)
                .environment(themeStore)
                .frame(minWidth: 980, minHeight: 600)
                .onAppear { appDelegate.sessionStore = sessionStore }
        }
        .defaultSize(width: 1280, height: 800)
        .commands {
            CortexCommands(
                projectStore: projectStore,
                knowledgeStore: knowledgeStore,
                navigation: navigation,
                editor: editor
            )
        }

        Settings {
            SettingsView()
                .environment(themeStore)
                .environment(agentStore)
                .environment(\.designTokens, themeStore.appTheme)
        }
    }
}

/// Uscita dall'app con agenti al lavoro: conferma, poi li ferma (SIGTERM, SIGKILL dopo 5 s)
/// e le sessioni restano «interrotta».
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var sessionStore: SessionStore?

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let store = sessionStore, store.hasActiveAgents else { return .terminateNow }
        let count = store.activeAgents.count
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = count == 1 ? "Un agente è ancora al lavoro" : "\(count) agenti sono ancora al lavoro"
        alert.informativeText = "Uscendo da Cortex gli agenti vengono fermati (SIGTERM, poi SIGKILL dopo 5 secondi) e le loro sessioni risulteranno «interrotta». Quello che hanno già scritto nel worktree resta."
        alert.addButton(withTitle: "Ferma ed esci")
        alert.addButton(withTitle: "Annulla")
        guard alert.runModal() == .alertFirstButtonReturn else { return .terminateCancel }
        Task {
            await store.stopAllAgents()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}
