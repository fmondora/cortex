import SwiftUI

struct ProjectSidebar: View {
    @Environment(ProjectStore.self) private var projectStore
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    var body: some View {
        @Bindable var navigation = navigation

        Group {
            if projectStore.projects.isEmpty {
                ContentUnavailableView {
                    Label("Nessun progetto", systemImage: "folder.badge.plus")
                } description: {
                    Text("Aggiungi una cartella: Cortex ne leggerà le note Markdown.")
                } actions: {
                    Button("Aggiungi progetto…", action: addProject)
                }
            } else {
                List(selection: $navigation.selectedProjectID) {
                    Section("Progetti") {
                        ForEach(projectStore.projects) { project in
                            ProjectRow(project: project)
                                .tag(project.id)
                                .badge(activityStore.unresolvedAttentionCount(for: project.id))
                                .contextMenu { contextMenu(for: project) }
                        }
                    }
                }
                .onDeleteCommand {
                    if let project = projectStore.project(id: navigation.selectedProjectID) {
                        remove(project)
                    }
                }
            }
        }
        .navigationTitle("Cortex")
        .toolbar {
            ToolbarItem {
                Button(action: addProject) {
                    Label("Aggiungi progetto", systemImage: "plus")
                }
                .help("Aggiungi progetto (⌘O)")
            }
        }
    }

    @ViewBuilder
    private func contextMenu(for project: Project) -> some View {
        Button("Mostra nel Finder") { ProjectActions.revealInFinder(project) }
            .disabled(!project.folderExists)
        Divider()
        Button("Rimuovi dalla lista", role: .destructive) { remove(project) }
    }

    private func addProject() {
        ProjectActions.addProjects(store: projectStore, navigation: navigation)
    }

    private func remove(_ project: Project) {
        ProjectActions.remove(project, store: projectStore, knowledge: knowledgeStore, navigation: navigation)
    }
}

private struct ProjectRow: View {
    let project: Project

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 1) {
                Text(project.name)
                    .lineLimit(1)
                Text(project.abbreviatedPath)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
        } icon: {
            if project.folderExists {
                Image(systemName: "folder")
            } else {
                Image(systemName: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .help("La cartella non esiste più")
            }
        }
        .help(project.rootPath)
    }
}
