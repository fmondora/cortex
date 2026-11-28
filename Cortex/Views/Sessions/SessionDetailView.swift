import SwiftUI

struct SessionDetailView: View {
    let session: AgentSession

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text(session.title)
                        .font(.title2.weight(.semibold))
                    StatusPill(
                        text: session.status.label,
                        color: session.status.colorToken(tokens),
                        systemImage: session.status.systemImage
                    )
                }
                .padding(.vertical, 4)
            }
            Section("Tempi") {
                LabeledContent("Avvio", value: DateText.dateTime(session.startedAt))
                LabeledContent(session.status == .finished ? "Fine" : "Ultima attività") {
                    RelativeDateText(date: session.lastActivityAt)
                }
                LabeledContent("Durata") {
                    TimelineView(.everyMinute) { context in
                        Text(DateText.duration(session.elapsed(now: context.date)))
                    }
                }
            }
            Section {
                Text(session.summary.isEmpty ? "Nessun riepilogo." : session.summary)
                    .fixedSize(horizontal: false, vertical: true)
            } header: {
                Text("Cosa sta facendo")
            } footer: {
                StubNotice()
            }
        }
        .formStyle(.grouped)
        .navigationTitle(session.title)
    }
}
