import SwiftUI

/// Colonna centrale: selettore di sezione + elenco della sezione corrente.
struct ProjectContentColumn: View {
    let project: Project

    @Environment(NavigationModel.self) private var navigation
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NoteEditorModel.self) private var editor
    @Environment(ConversationStore.self) private var conversationStore
    @State private var promptText = ""

    var body: some View {
        @Bindable var navigation = navigation

        VStack(spacing: 0) {
            Picker("Sezione", selection: $navigation.section) {
                ForEach(ProjectSection.allCases) { section in
                    Label(section.title, systemImage: section.systemImage)
                        .labelStyle(.iconOnly)
                        .help("\(section.title) (⌘\(String(section.shortcutDigit)))")
                        .tag(section)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .padding(.horizontal, 12)
            .padding(.vertical, 8)

            Divider()

            switch navigation.section {
            case .knowledge: KnowledgeListView(project: project)
            case .sessions: SessionListView(project: project)
            case .conversations: ConversationListView(project: project)
            case .attentions: AttentionListView(project: project)
            }
        }
        .navigationTitle(project.name)
        .navigationSubtitle(navigation.section.title)
        // Le conversazioni del progetto si caricano quando lo si apre.
        .task(id: project.id) { conversationStore.ensureLoaded(project.id) }
        .alert(
            "Operazione non riuscita",
            isPresented: Binding(
                get: { navigation.actionError != nil },
                set: { if !$0 { navigation.actionError = nil } }
            ),
            actions: { Button("OK", role: .cancel) {} },
            message: { Text(navigation.actionError ?? "") }
        )
        .background {
            // Alert separato: due `.alert` sulla stessa vista non convivono bene.
            Color.clear
                .alert(
                    navigation.prompt?.title ?? "",
                    isPresented: Binding(
                        get: { navigation.prompt != nil },
                        set: { if !$0 { navigation.prompt = nil } }
                    ),
                    presenting: navigation.prompt
                ) { prompt in
                    TextField(prompt.placeholder, text: $promptText)
                    Button(prompt.actionTitle) {
                        KnowledgeActions.perform(
                            prompt,
                            text: promptText,
                            project: project,
                            knowledge: knowledgeStore,
                            navigation: navigation,
                            editor: editor
                        )
                    }
                    .keyboardShortcut(.defaultAction)
                    Button("Annulla", role: .cancel) {}
                } message: { prompt in
                    Text(prompt.message)
                }
        }
        .onChange(of: navigation.prompt) { promptText = navigation.prompt?.initialText ?? "" }
        .onChange(of: editor.closeNotice) {
            guard let notice = editor.closeNotice else { return }
            navigation.actionError = notice
            editor.closeNotice = nil
        }
    }
}
