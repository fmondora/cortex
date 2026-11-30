import SwiftUI

struct AttentionDetailView: View {
    let attention: Attention
    let project: Project

    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens

    var body: some View {
        Form {
            Section {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: attention.severity.systemImage)
                        .font(.largeTitle)
                        .foregroundStyle(attention.severity.colorToken(tokens).style())
                    VStack(alignment: .leading, spacing: 6) {
                        Text(attention.title)
                            .font(.title2.weight(.semibold))
                        HStack(spacing: 6) {
                            StatusPill(text: attention.severity.label, color: attention.severity.colorToken(tokens))
                            if attention.isResolved {
                                StatusPill(text: "Risolta", color: tokens.colors.success, systemImage: "checkmark")
                            }
                        }
                    }
                }
                .padding(.vertical, 4)
            }
            Section("Dettaglio") {
                Text(attention.detail)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            Section {
                LabeledContent("Progetto", value: project.name)
                LabeledContent("Segnalata", value: DateText.dateTime(attention.createdAt))
            } footer: {
                if attention.terminalID == nil { StubNotice() }
            }
            Section {
                if let terminalID = attention.terminalID {
                    Button("Vai al terminale") {
                        navigation.section = .conversations
                        navigation.detail = .terminal(terminalID)
                    }
                }
                Button(attention.isResolved ? "Segna come da risolvere" : "Segna come risolta") {
                    activityStore.setResolved(!attention.isResolved, attentionID: attention.id, in: project.id)
                }
                .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .formStyle(.grouped)
        .navigationTitle(attention.title)
    }
}
