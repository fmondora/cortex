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
    @State private var conversationStore: ConversationStore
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
        let agents: AgentStore
        let sessions: SessionStore
        let directory: URL
        if Self.isRunningTests {
            // Durante i test niente sessions.json, agents.json né conversazioni reali, e nessun rilevamento.
            directory = FileManager.default.temporaryDirectory.appendingPathComponent("cortex-test-host-sessions")
            agents = AgentStore(directory: directory, autoload: false, searchPath: "")
            sessions = SessionStore(directory: directory, autoload: false, agents: agents)
        } else {
            directory = SessionStore.defaultDirectory
            agents = AgentStore()
            sessions = SessionStore(agents: agents)
        }
        // Un solo blocco di scrittura per tutta l'app, condiviso da chat e Sessioni.
        let lock = WorkspaceEditLock(sessions: sessions)
        sessions.editLock = lock
        _agentStore = State(initialValue: agents)
        _sessionStore = State(initialValue: sessions)
        _conversationStore = State(initialValue: ConversationStore(directory: directory, agents: agents, sessions: sessions, editLock: lock))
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
                .environment(conversationStore)
                .environment(conversationStore.editLock)
                .environment(agentStore)
                .environment(navigation)
                .environment(editor)
                .environment(themeStore)
                .frame(minWidth: 980, minHeight: 600)
                .onAppear {
                    appDelegate.sessionStore = sessionStore
                    appDelegate.conversationStore = conversationStore
                }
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
                .environment(projectStore)
                .environment(conversationStore)
                .environment(\.designTokens, themeStore.appTheme)
        }
    }
}

/// Uscita dall'app con agenti o chat al lavoro: conferma, poi li ferma (SIGTERM, SIGKILL dopo
/// 5 s): le sessioni restano «interrotta», i messaggi parziali delle chat «interrotto».
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var sessionStore: SessionStore?
    weak var conversationStore: ConversationStore?

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let agents = sessionStore?.activeAgents.count ?? 0
        let chats = conversationStore?.activeTurns.count ?? 0
        guard agents + chats > 0 else { return .terminateNow }
        let alert = NSAlert()
        alert.alertStyle = .warning
        var parts: [String] = []
        if agents > 0 { parts.append(agents == 1 ? "un agente è ancora al lavoro" : "\(agents) agenti sono ancora al lavoro") }
        if chats > 0 { parts.append(chats == 1 ? "una chat sta ancora rispondendo" : "\(chats) chat stanno ancora rispondendo") }
        let text = parts.joined(separator: " e ")
        alert.messageText = text.prefix(1).uppercased() + text.dropFirst()
        alert.informativeText = "Uscendo da Cortex i processi vengono fermati (SIGTERM, poi SIGKILL dopo 5 secondi): le sessioni risulteranno «interrotta» e le risposte in corso «interrotto». Quello che hanno già scritto resta."
        alert.addButton(withTitle: "Ferma ed esci")
        alert.addButton(withTitle: "Annulla")
        guard alert.runModal() == .alertFirstButtonReturn else { return .terminateCancel }
        let sessions = sessionStore
        let conversations = conversationStore
        Task {
            async let stoppedAgents: Void = sessions?.stopAllAgents() ?? ()
            async let stoppedChats: Void = conversations?.stopAll() ?? ()
            _ = await (stoppedAgents, stoppedChats)
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}
