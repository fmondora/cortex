import SwiftUI

struct RootView: View {
    @Environment(ProjectStore.self) private var projectStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    var body: some View {
        NavigationSplitView {
            ProjectSidebar()
                .navigationSplitViewColumnWidth(min: 200, ideal: 240, max: 320)
        } content: {
            Group {
                if let project = projectStore.project(id: navigation.selectedProjectID) {
                    ProjectContentColumn(project: project)
                } else {
                    ContentUnavailableView(
                        "Nessun progetto selezionato",
                        systemImage: "sidebar.left",
                        description: Text("Scegli un progetto nella barra laterale o aggiungine uno con ⌘O.")
                    )
                }
            }
            .navigationSplitViewColumnWidth(min: 340, ideal: 380, max: 520)
        } detail: {
            DetailColumn()
        }
        .onChange(of: projectStore.projects.map(\.id), initial: true) {
            activityStore.sync(with: projectStore.projects)
            if navigation.selectedProjectID == nil {
                navigation.selectedProjectID = projectStore.projects.first?.id
            }
        }
        .onChange(of: navigation.selectedProjectID) { navigation.detail = nil }
        .onChange(of: navigation.section) { navigation.detail = nil }
        .alert(
            "Errore",
            isPresented: Binding(
                get: { projectStore.lastError != nil },
                set: { if !$0 { projectStore.lastError = nil } }
            ),
            actions: { Button("OK", role: .cancel) {} },
            message: { Text(projectStore.lastError ?? "") }
        )
    }
}
