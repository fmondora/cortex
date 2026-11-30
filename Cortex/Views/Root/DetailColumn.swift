import SwiftUI

/// Colonna di dettaglio: mostra l'elemento selezionato nella colonna centrale.
struct DetailColumn: View {
    @Environment(ProjectStore.self) private var projectStore
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(SessionStore.self) private var sessionStore
    @Environment(ConversationStore.self) private var conversationStore
    @Environment(TerminalStore.self) private var terminalStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(NoteEditorModel.self) private var editor

    var body: some View {
        if let project = projectStore.project(id: navigation.selectedProjectID),
           let item = navigation.detail {
            content(for: item, in: project)
        } else {
            placeholder
        }
    }

    @ViewBuilder
    private func content(for item: DetailItem, in project: Project) -> some View {
        switch item {
        case .note(let id):
            // Una nota aperta cancellata su disco resta a schermo (con l'avviso) finché la si lascia.
            if let note = knowledgeStore.note(id: id, in: project.id) ?? editor.openNote(id: id, in: project.id) {
                NoteDetailView(note: note, project: project)
            } else {
                missing
            }
        case .folder(let path):
            FolderDetailView(path: path, project: project)
        case .mcpServer(let id):
            if let server = activityStore.mcpServer(id: id, in: project.id) {
                MCPServerDetailView(server: server)
            } else {
                missing
            }
        case .session(let id):
            if let session = sessionStore.session(id: id), session.projectID == project.id {
                // Una vista per sessione: la bozza del messaggio per l'agente non passa a un'altra.
                WorktreeSessionDetailView(session: session, project: project)
                    .id(session.id)
            } else {
                missing
            }
        case .conversation(let id):
            if let conversation = conversationStore.conversation(id: id), conversation.projectID == project.id {
                // Una vista per chat: la bozza del messaggio non passa a un'altra.
                ConversationDetailView(conversationID: conversation.id, project: project)
                    .id(conversation.id)
            } else {
                missing
            }
        case .terminal(let id):
            if let terminal = terminalStore.terminal(id: id), terminal.projectID == project.id {
                // La vista del terminale (NSView) è dello store: questa la riattacca soltanto.
                TerminalDetailView(terminalID: terminal.id, project: project)
                    .id(terminal.id)
            } else {
                missing
            }
        case .attention(let id):
            if let attention = activityStore.attention(id: id, in: project.id) {
                AttentionDetailView(attention: attention, project: project)
            } else {
                missing
            }
        }
    }

    private var placeholder: some View {
        ContentUnavailableView(
            "Nessun elemento selezionato",
            systemImage: navigation.section.systemImage,
            description: Text("Seleziona un elemento nella colonna centrale per vederne il dettaglio.")
        )
    }

    private var missing: some View {
        ContentUnavailableView(
            "Elemento non più disponibile",
            systemImage: "questionmark.folder",
            description: Text("Potrebbe essere stato spostato o rimosso. Prova a ricaricare (⌘R).")
        )
    }
}
