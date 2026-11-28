import SwiftUI

struct ConversationListView: View {
    let project: Project

    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    private var conversations: [Conversation] {
        activityStore.activity(for: project.id).conversations
            .sorted { ($0.updatedAt ?? .distantPast) > ($1.updatedAt ?? .distantPast) }
    }

    var body: some View {
        content
            .toolbar {
                ToolbarItem {
                    Button {} label: {
                        Label("Nuova conversazione", systemImage: "square.and.pencil")
                    }
                    .disabled(true)
                    .help("In arrivo")
                }
            }
    }

    @ViewBuilder
    private var content: some View {
        @Bindable var navigation = navigation

        if conversations.isEmpty {
            ContentUnavailableView {
                Label("Nessuna conversazione", systemImage: "bubble.left.and.bubble.right")
            } description: {
                Text("Le conversazioni con gli agenti di \(project.name) verranno raccolte qui.")
            } actions: {
                Button("Nuova conversazione") {}
                    .disabled(true)
                    .help("In arrivo")
            }
        } else {
            List(selection: $navigation.detail) {
                Section {
                    ForEach(conversations) { conversation in
                        ConversationRow(conversation: conversation)
                            .tag(DetailItem.conversation(conversation.id))
                    }
                } footer: {
                    StubNotice()
                }
            }
        }
    }
}

private struct ConversationRow: View {
    let conversation: Conversation

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack {
                Text(conversation.title).lineLimit(1)
                Spacer(minLength: 4)
                if let date = conversation.updatedAt {
                    Text(DateText.relative(date))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            if let last = conversation.lastMessage {
                Text("\(last.role.label): \(last.text)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
        }
        .padding(.vertical, 2)
    }
}
