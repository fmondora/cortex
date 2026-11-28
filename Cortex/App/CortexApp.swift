import SwiftUI

@main
struct CortexApp: App {
    @State private var projectStore = ProjectStore()
    @State private var knowledgeStore = KnowledgeStore()
    @State private var activityStore = ActivityStore()
    @State private var navigation = NavigationModel()

    var body: some Scene {
        Window("Cortex", id: "main") {
            RootView()
                .environment(projectStore)
                .environment(knowledgeStore)
                .environment(activityStore)
                .environment(navigation)
                .frame(minWidth: 980, minHeight: 600)
        }
        .defaultSize(width: 1280, height: 800)
        .commands {
            CortexCommands(
                projectStore: projectStore,
                knowledgeStore: knowledgeStore,
                navigation: navigation
            )
        }
    }
}
