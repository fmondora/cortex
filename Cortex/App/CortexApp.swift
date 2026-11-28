import SwiftUI

@main
struct CortexApp: App {
    @State private var projectStore = CortexApp.isRunningTests
        // Durante i test l'app fa solo da host: non leggere né toccare il projects.json reale.
        ? ProjectStore(fileURL: FileManager.default.temporaryDirectory.appendingPathComponent("cortex-test-host.json"), autoload: false)
        : ProjectStore()
    @State private var knowledgeStore = KnowledgeStore()
    @State private var activityStore = ActivityStore()
    @State private var navigation = NavigationModel()
    @State private var editor = NoteEditorModel()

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
                .environment(navigation)
                .environment(editor)
                .frame(minWidth: 980, minHeight: 600)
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
    }
}
