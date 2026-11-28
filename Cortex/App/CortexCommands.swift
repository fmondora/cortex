import SwiftUI

struct CortexCommands: Commands {
    let projectStore: ProjectStore
    let knowledgeStore: KnowledgeStore
    let navigation: NavigationModel
    let editor: NoteEditorModel

    private var hasProject: Bool { navigation.selectedProjectID != nil }

    private var selectedNoteID: String? {
        if case .note(let id) = navigation.detail { return id }
        return nil
    }

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("Nuova nota…") {
                navigation.section = .knowledge
                navigation.prompt = .newNote(folder: navigation.targetFolder)
            }
            .keyboardShortcut("n", modifiers: .command)
            .disabled(!hasProject)

            Button("Nuova cartella…") {
                navigation.section = .knowledge
                navigation.prompt = .newFolder(parent: navigation.targetFolder)
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(!hasProject)

            Divider()

            Button("Aggiungi progetto…") {
                ProjectActions.addProjects(store: projectStore, navigation: navigation)
            }
            .keyboardShortcut("o", modifiers: .command)
        }

        CommandGroup(replacing: .saveItem) {
            Button("Salva") { editor.saveNow() }
                .keyboardShortcut("s", modifiers: .command)
                .disabled(editor.document == nil)

            Button("Rinomina nota…") {
                if let id = selectedNoteID { navigation.prompt = .renameNote(id: id) }
            }
            .disabled(selectedNoteID == nil)
        }

        CommandMenu("Progetto") {
            ForEach(ProjectSection.allCases) { section in
                Button(section.title) { navigation.section = section }
                    .keyboardShortcut(KeyEquivalent(section.shortcutDigit), modifiers: .command)
            }
            .disabled(navigation.selectedProjectID == nil)

            Divider()

            Button(editor.mode == .edit ? "Passa a Lettura" : "Modifica nota") { editor.toggleMode() }
                .keyboardShortcut("e", modifiers: .command)
                .disabled(selectedNoteID == nil)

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
