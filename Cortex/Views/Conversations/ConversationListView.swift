import SwiftUI

struct ConversationListView: View {
    let project: Project

    @Environment(ConversationStore.self) private var conversationStore
    @Environment(NavigationModel.self) private var navigation

    @State private var renaming: Conversation?
    @State private var renameText = ""
    @State private var deleting: Conversation?

    private var conversations: [Conversation] {
        conversationStore.conversations(for: project.id)
    }

    /// Perché non si può creare una chat (`nil` = si può).
    private var createUnavailableReason: String? {
        project.folderExists ? nil : "La cartella del progetto non esiste più: ricollegala per usare la chat."
    }

    var body: some View {
        content
            .toolbar {
                ToolbarItem {
                    Button(action: create) {
                        Label("Nuova conversazione", systemImage: "square.and.pencil")
                    }
                    .disabled(createUnavailableReason != nil)
                    .help(createUnavailableReason ?? "Nuova chat con Claude Code su questo progetto")
                }
            }
            .task(id: project.id) { conversationStore.ensureLoaded(project.id) }
            .alert("Rinomina conversazione", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } }), presenting: renaming) { conversation in
                TextField("Titolo", text: $renameText)
                Button("Rinomina") { conversationStore.rename(conversation.id, to: renameText) }
                    .keyboardShortcut(.defaultAction)
                Button("Annulla", role: .cancel) {}
            }
            .confirmationDialog(
                "Eliminare «\(deleting?.title ?? "")»?",
                isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                titleVisibility: .visible,
                presenting: deleting
            ) { conversation in
                Button("Elimina", role: .destructive) { delete(conversation) }
                Button("Annulla", role: .cancel) {}
            } message: { conversation in
                Text(conversationStore.deletionMessage(for: conversation.id))
            }
    }

    @ViewBuilder
    private var content: some View {
        @Bindable var navigation = navigation

        if conversations.isEmpty {
            ContentUnavailableView {
                Label("Nessuna conversazione", systemImage: "bubble.left.and.bubble.right")
            } description: {
                Text(createUnavailableReason ?? "Chiedi a Claude Code di \(project.name): legge i file del progetto e risponde qui. Di default è in sola lettura.")
            } actions: {
                Button("Nuova conversazione", action: create)
                    .disabled(createUnavailableReason != nil)
                    .help(createUnavailableReason ?? "Nuova chat con Claude Code su questo progetto")
            }
            .overlay(alignment: .bottom) { warning }
        } else {
            List(selection: $navigation.detail) {
                Section {
                    ForEach(conversations) { conversation in
                        ConversationRow(conversation: conversation, project: project)
                            .tag(DetailItem.conversation(conversation.id))
                            .contextMenu {
                                Button("Rinomina…") {
                                    renameText = conversation.title
                                    renaming = conversation
                                }
                                Divider()
                                Button("Elimina…", role: .destructive) { deleting = conversation }
                            }
                    }
                } footer: {
                    warning
                }
            }
            .onDeleteCommand {
                if case .conversation(let id) = navigation.detail, let conversation = conversationStore.conversation(id: id) {
                    deleting = conversation
                }
            }
        }
    }

    @ViewBuilder
    private var warning: some View {
        if let warning = conversationStore.warnings[project.id] {
            Label(warning, systemImage: "exclamationmark.triangle")
                .font(.caption)
                .themedForeground(\.warning)
                .fixedSize(horizontal: false, vertical: true)
                .padding(8)
        }
    }

    private func create() {
        let conversation = conversationStore.create(in: project)
        navigation.detail = .conversation(conversation.id)
    }

    private func delete(_ conversation: Conversation) {
        if navigation.detail == .conversation(conversation.id) { navigation.detail = nil }
        conversationStore.delete(conversation.id)
    }
}

private struct ConversationRow: View {
    let conversation: Conversation
    let project: Project

    @Environment(ConversationStore.self) private var conversationStore
    @Environment(\.designTokens) private var tokens

    var body: some View {
        let active = conversationStore.isActive(conversation.id)
        let writing = conversationStore.editLock.isHeld(by: conversation.id)
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline) {
                Text(conversation.title).lineLimit(2)
                Spacer(minLength: 4)
                if active {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityLabel("In corso")
                        .help("Claude sta rispondendo")
                } else {
                    RelativeDateText(date: conversation.updatedAt)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            if let last = conversation.lastMessage {
                Text("\(last.role.label): \(last.previewText)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
            HStack(spacing: 6) {
                Label(conversation.workspace.label, systemImage: conversation.workspace.isMain ? "folder" : "arrow.triangle.branch")
                    .lineLimit(1)
                Label(conversation.mode.shortLabel, systemImage: conversation.mode.systemImage)
                if conversation.permissions.hasExtras {
                    Image(systemName: conversation.permissions.bash == .full ? "exclamationmark.octagon.fill" : "key.fill")
                        .foregroundStyle(conversation.permissions.bash == .full ? AnyShapeStyle(tokens.colors.danger.style()) : AnyShapeStyle(.secondary))
                        .help("Permessi extra: \(conversation.permissions.summary)")
                        .accessibilityLabel("Permessi extra: \(conversation.permissions.summary)")
                }
                if writing {
                    Text("Scrittura")
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Capsule().fill(tokens.colors.warning.style(opacity: 0.2)))
                        .help("Questa chat sta modificando i file del suo spazio di lavoro")
                }
            }
            .font(.caption2)
            .foregroundStyle(.secondary)
            .labelStyle(.titleAndIcon)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(conversation.title), \(conversation.workspace.label), \(conversation.mode.label)\(conversation.permissions.hasExtras ? ", permessi extra: " + conversation.permissions.summary : "")\(active ? ", in corso" : "")\(writing ? ", scrittura attiva" : "")")
    }
}
