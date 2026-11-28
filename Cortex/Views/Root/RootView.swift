import SwiftUI

struct RootView: View {
    @Environment(ProjectStore.self) private var projectStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(SessionStore.self) private var sessionStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(ThemeStore.self) private var themeStore
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NoteEditorModel.self) private var editor
    /// Watcher FSEvents del solo progetto selezionato.
    @State private var fileMonitor = ProjectFileMonitor()

    private var selectedProject: Project? {
        projectStore.project(id: navigation.selectedProjectID)
    }

    private var tokens: DesignTokens {
        themeStore.tokens(for: projectStore.project(id: navigation.selectedProjectID))
    }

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
                // Con la finestra al minimo (980) e le colonne alla larghezza ideale restano 360 pt:
                // abbastanza per le barre d'azione su due righe senza troncare.
                .navigationSplitViewColumnWidth(min: 360, ideal: 660)
        }
        // Tema del progetto selezionato (o dell'app); le righe della sidebar usano il proprio.
        .environment(\.designTokens, tokens)
        .tint(tokens.colors.accent.color)
        .onChange(of: projectStore.projects.map(\.id), initial: true) {
            activityStore.sync(with: projectStore.projects)
            if navigation.selectedProjectID == nil {
                navigation.selectedProjectID = projectStore.projects.first?.id
            }
        }
        .onChange(of: navigation.selectedProjectID) { navigation.detail = nil }
        // Avviato alla selezione, fermato al cambio progetto o alla rimozione.
        .onChange(of: selectedProject.map { "\($0.id)|\($0.rootPath)" }, initial: true) {
            fileMonitor.watch(selectedProject, knowledge: knowledgeStore, editor: editor)
        }
        // Riprova dopo una scansione riuscita (⌘R, riselezione): la cartella può essere tornata.
        .onChange(of: selectedProject.map { knowledgeStore.state(for: $0.id) }) {
            fileMonitor.watch(selectedProject, knowledge: knowledgeStore, editor: editor)
        }
        .onDisappear { fileMonitor.stop() }
        // La nota aperta rinominata o spostata (anche fuori da Cortex): la selezione la segue.
        .onAppear {
            editor.onNoteMoved = { [navigation] from, to in
                if navigation.detail == .note(from) { navigation.detail = .note(to) }
            }
        }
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
        .alert(
            "Sessioni",
            isPresented: Binding(
                get: { sessionStore.lastError != nil },
                set: { if !$0 { sessionStore.lastError = nil } }
            ),
            actions: { Button("OK", role: .cancel) {} },
            message: { Text(sessionStore.lastError ?? "") }
        )
    }
}
