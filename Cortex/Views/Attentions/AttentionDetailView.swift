import SwiftUI

struct AttentionDetailView: View {
    let attention: Attention
    let project: Project

    @Environment(ActivityStore.self) private var activityStore

    var body: some View {
        Form {
            Section {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: attention.severity.systemImage)
                        .font(.largeTitle)
                        .foregroundStyle(attention.severity.color)
                    VStack(alignment: .leading, spacing: 6) {
                        Text(attention.title)
                            .font(.title2.weight(.semibold))
                        HStack(spacing: 6) {
                            StatusPill(text: attention.severity.label, color: attention.severity.color)
                            if attention.isResolved {
                                StatusPill(text: "Risolta", color: .green, systemImage: "checkmark")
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
                LabeledContent("Segnalata", value: attention.createdAt.formatted(date: .abbreviated, time: .shortened))
            } footer: {
                StubNotice()
            }
            Section {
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
