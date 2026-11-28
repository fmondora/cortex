import SwiftUI

struct SessionDetailView: View {
    let session: AgentSession

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text(session.title)
                        .font(.title2.weight(.semibold))
                    StatusPill(
                        text: session.status.label,
                        color: session.status.color,
                        systemImage: session.status.systemImage
                    )
                }
                .padding(.vertical, 4)
            }
            Section("Tempi") {
                LabeledContent("Avvio", value: DateText.dateTime(session.startedAt))
                LabeledContent(session.status == .finished ? "Fine" : "Ultima attività") {
                    Text(DateText.relative(session.lastActivityAt))
                }
                LabeledContent("Durata", value: durationText)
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

    private var durationText: String {
        let end = session.status == .finished ? session.lastActivityAt : Date.now
        return DateText.duration(end.timeIntervalSince(session.startedAt))
    }
}
