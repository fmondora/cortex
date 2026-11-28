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
                            let unresolved = activityStore.unresolvedAttentionCount(for: project.id)
                            ProjectRow(project: project, unresolvedAttentions: unresolved)
                                .tag(project.id)
                                .badge(unresolved)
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

struct ProjectRow: View {
    let project: Project
    let unresolvedAttentions: Int

    var body: some View {
        let folderExists = project.folderExists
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
            if folderExists {
                Image(systemName: "folder")
            } else {
                Image(systemName: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .help("La cartella non esiste più")
            }
        }
        .help(project.rootPath)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Self.accessibilityLabel(
            name: project.name,
            path: project.abbreviatedPath,
            unresolvedAttentions: unresolvedAttentions,
            folderExists: folderExists
        ))
    }

    /// Etichetta VoiceOver dell'intera riga:
    /// «cortex-fixture, /tmp/cortex-fixture, 3 attenzioni da risolvere».
    static func accessibilityLabel(
        name: String,
        path: String,
        unresolvedAttentions: Int,
        folderExists: Bool
    ) -> String {
        let attentions = switch unresolvedAttentions {
        case ...0: "nessuna attenzione"
        case 1: "1 attenzione da risolvere"
        default: "\(unresolvedAttentions) attenzioni da risolvere"
        }
        var parts = [name, path, attentions]
        if !folderExists { parts.append("la cartella non esiste più") }
        return parts.joined(separator: ", ")
    }
}
