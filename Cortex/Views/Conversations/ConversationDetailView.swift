import SwiftUI

struct ConversationDetailView: View {
    let conversation: Conversation

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    ForEach(conversation.messages.sorted { $0.date < $1.date }) { message in
                        MessageBubble(message: message)
                    }
                }
                .padding(20)
            }
            .defaultScrollAnchor(.bottom)
            // Il testo arriva da modelli e strumenti: apri solo link http/https/mailto.
            .environment(\.openURL, OpenURLAction { url in
                MarkdownInline.isSafeExternalLink(url) ? .systemAction : .discarded
            })

            Divider()

            HStack(spacing: 8) {
                TextField("Scrivi un messaggio…", text: .constant(""))
                    .textFieldStyle(.roundedBorder)
                    .disabled(true)
                Button("Invia") {}
                    .disabled(true)
            }
            .padding(12)
            .help("Invio messaggi non ancora disponibile")
        }
        .navigationTitle(conversation.title)
    }
}

private struct MessageBubble: View {
    let message: Conversation.Message

    var body: some View {
        switch message.role {
        case .system, .tool:
            HStack(spacing: 6) {
                Image(systemName: message.role == .tool ? "wrench.and.screwdriver" : "gearshape")
                Text(message.text)
                    .font(message.role == .tool ? .caption.monospaced() : .caption)
                    .textSelection(.enabled)
            }
            .foregroundStyle(.secondary)
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 8))
            .frame(maxWidth: .infinity, alignment: .center)

        case .user, .assistant:
            let isUser = message.role == .user
            VStack(alignment: isUser ? .trailing : .leading, spacing: 4) {
                Text(MarkdownInline.attributed(message.text))
                    .textSelection(.enabled)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(
                        isUser ? Color.accentColor.opacity(0.18) : Color.secondary.opacity(0.12),
                        in: RoundedRectangle(cornerRadius: 12)
                    )
                Text("\(message.role.label) · \(message.date.formatted(date: .omitted, time: .shortened))")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: 560, alignment: isUser ? .trailing : .leading)
            .frame(maxWidth: .infinity, alignment: isUser ? .trailing : .leading)
        }
    }
}
