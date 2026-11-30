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
    @State private var terminalStore: TerminalStore
    @State private var navigation = NavigationModel()
    @State private var editor = NoteEditorModel(
        defaults: CortexApp.isRunningTests ? UserDefaults(suiteName: "cortex-test-host") : CortexData.defaults()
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
        // Un solo blocco di scrittura per tutta l'app, condiviso da chat, Sessioni e terminali.
        let lock = WorkspaceEditLock(sessions: sessions)
        sessions.editLock = lock
        _agentStore = State(initialValue: agents)
        _sessionStore = State(initialValue: sessions)
        _conversationStore = State(initialValue: ConversationStore(directory: directory, agents: agents, sessions: sessions, editLock: lock))
        _terminalStore = State(initialValue: TerminalStore(directory: directory, agents: agents, sessions: sessions, editLock: lock))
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
                .environment(terminalStore)
                .environment(agentStore)
                .environment(navigation)
                .environment(editor)
                .environment(themeStore)
                .frame(minWidth: 980, minHeight: 600)
                // Con CORTEX_DATA_DIR anche @AppStorage usa la suite isolata.
                .defaultAppStorage(CortexApp.isRunningTests ? UserDefaults(suiteName: "cortex-test-host") ?? .standard : CortexData.defaults())
                .onAppear {
                    appDelegate.sessionStore = sessionStore
                    appDelegate.conversationStore = conversationStore
                    appDelegate.terminalStore = terminalStore
                    terminalStore.activity = activityStore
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
                .environment(terminalStore)
                .environment(\.designTokens, themeStore.appTheme)
                .defaultAppStorage(CortexApp.isRunningTests ? UserDefaults(suiteName: "cortex-test-host") ?? .standard : CortexData.defaults())
        }
    }
}

/// Uscita dall'app con agenti, chat o terminali al lavoro: conferma, poi li ferma (agenti:
/// SIGTERM, SIGKILL dopo 5 s; chat: dopo 1,5 s; terminali: SIGHUP, poi SIGTERM e SIGKILL): le sessioni
/// restano «interrotta», i messaggi parziali delle chat «interrotto», i terminali «terminato».
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var sessionStore: SessionStore?
    weak var conversationStore: ConversationStore?
    weak var terminalStore: TerminalStore?

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let agents = sessionStore?.activeAgents.count ?? 0
        let chats = conversationStore?.activeTurns.count ?? 0
        let terminals = terminalStore?.liveTerminalCount ?? 0
        guard agents + chats + terminals > 0 else {
            // I salvataggi differiti delle chat (testo parziale) si scrivono prima di uscire.
            conversationStore?.flushPendingSaves()
            return .terminateNow
        }
        let alert = NSAlert()
        alert.alertStyle = .warning
        var parts: [String] = []
        if agents > 0 { parts.append(agents == 1 ? "un agente è ancora al lavoro" : "\(agents) agenti sono ancora al lavoro") }
        if chats > 0 { parts.append(chats == 1 ? "una chat sta ancora rispondendo" : "\(chats) chat stanno ancora rispondendo") }
        if terminals > 0 { parts.append(terminals == 1 ? "un terminale è ancora aperto" : "\(terminals) terminali sono ancora aperti") }
        let text = parts.count > 1 ? parts.dropLast().joined(separator: ", ") + " e " + (parts.last ?? "") : parts.joined()
        alert.messageText = text.prefix(1).uppercased() + text.dropFirst()
        alert.informativeText = "Uscendo da Cortex i processi vengono fermati (agenti: SIGTERM, poi SIGKILL dopo 5 secondi; chat: dopo 1,5 secondi; terminali: SIGHUP, poi SIGTERM e SIGKILL): le sessioni risulteranno «interrotta», le risposte in corso «interrotto», i terminali «terminato» (lo scrollback non si salva). Quello che hanno già scritto resta."
        alert.addButton(withTitle: "Ferma ed esci")
        alert.addButton(withTitle: "Annulla")
        guard alert.runModal() == .alertFirstButtonReturn else { return .terminateCancel }
        let sessions = sessionStore
        let conversations = conversationStore
        let terminalStore = terminalStore
        Task {
            async let stoppedAgents: Void = sessions?.stopAllAgents() ?? ()
            async let stoppedChats: Void = conversations?.stopAll() ?? ()
            async let stoppedTerminals: Void = terminalStore?.terminateAll() ?? ()
            _ = await (stoppedAgents, stoppedChats, stoppedTerminals)
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}
