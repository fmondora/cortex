import SwiftUI

struct CortexCommands: Commands {
    let projectStore: ProjectStore
    let knowledgeStore: KnowledgeStore
    let navigation: NavigationModel

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("Aggiungi progetto…") {
                ProjectActions.addProjects(store: projectStore, navigation: navigation)
            }
            .keyboardShortcut("o", modifiers: .command)
        }

        CommandMenu("Progetto") {
            ForEach(ProjectSection.allCases) { section in
                Button(section.title) { navigation.section = section }
                    .keyboardShortcut(KeyEquivalent(section.shortcutDigit), modifiers: .command)
            }
            .disabled(navigation.selectedProjectID == nil)

            Divider()

            Button("Filtra note") { navigation.requestNoteFilterFocus() }
                .keyboardShortcut("f", modifiers: .command)
                .disabled(navigation.selectedProjectID == nil)

            Button("Ricarica Knowledge") {
                guard let project = projectStore.project(id: navigation.selectedProjectID) else { return }
                Task { await knowledgeStore.refresh(project) }
            }
            .keyboardShortcut("r", modifiers: .command)
            .disabled(navigation.selectedProjectID == nil)
        }
    }
}

/// Azioni sui progetti condivise fra menu, toolbar e menu contestuali.
@MainActor
enum ProjectActions {
    static func addProjects(store: ProjectStore, navigation: NavigationModel) {
        let added = FolderPicker.chooseFolders().map { store.addProject(at: $0) }
        if let last = added.last {
            navigation.selectedProjectID = last.id
        }
    }

    static func remove(
        _ project: Project,
        store: ProjectStore,
        knowledge: KnowledgeStore,
        navigation: NavigationModel
    ) {
        if navigation.selectedProjectID == project.id {
            navigation.selectedProjectID = nil
        }
        store.removeProject(id: project.id)
        knowledge.forget(projectID: project.id)
    }

    static func revealInFinder(_ project: Project) {
        NSWorkspace.shared.activateFileViewerSelecting([project.rootURL])
    }
}
