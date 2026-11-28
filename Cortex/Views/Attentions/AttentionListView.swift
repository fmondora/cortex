import SwiftUI

struct AttentionListView: View {
    let project: Project

    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    private var attentions: [Attention] { activityStore.activity(for: project.id).attentions }

    var body: some View {
        @Bindable var navigation = navigation
        let open = attentions.filter { !$0.isResolved }.sortedByUrgency()
        let resolved = attentions.filter(\.isResolved).sortedByUrgency()

        if attentions.isEmpty {
            ContentUnavailableView(
                "Tutto tranquillo",
                systemImage: "checkmark.seal",
                description: Text("Nessuna segnalazione per \(project.name). Quando un agente avrà bisogno di te, lo vedrai qui.")
            )
        } else {
            List(selection: $navigation.detail) {
                Section {
                    if open.isEmpty {
                        InlineEmptyState(
                            title: "Nessuna attenzione aperta",
                            message: "Hai risolto tutto.",
                            systemImage: "checkmark.circle"
                        )
                    }
                    ForEach(open) { attention in
                        row(attention)
                    }
                } header: {
                    SectionHeader("Da risolvere")
                }
                if !resolved.isEmpty {
                    Section {
                        ForEach(resolved) { attention in
                            row(attention)
                        }
                    } header: {
                        SectionHeader("Risolte")
                    }
                }
                Section {} footer: { StubNotice() }
            }
        }
    }

    private func row(_ attention: Attention) -> some View {
        AttentionRow(attention: attention)
            .tag(DetailItem.attention(attention.id))
            .contextMenu {
                Button(attention.isResolved ? "Segna come da risolvere" : "Segna come risolta") {
                    activityStore.setResolved(!attention.isResolved, attentionID: attention.id, in: project.id)
                }
            }
    }
}

private struct AttentionRow: View {
    let attention: Attention

    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: attention.severity.systemImage)
                .foregroundStyle((attention.isResolved ? tokens.colors.ink2 : attention.severity.colorToken(tokens)).style())
            VStack(alignment: .leading, spacing: 2) {
                Text(attention.title)
                    .lineLimit(2)
                    .strikethrough(attention.isResolved, color: .secondary)
                RelativeDateText(date: attention.createdAt)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .opacity(attention.isResolved ? 0.7 : 1)
        .padding(.vertical, 2)
    }
}
