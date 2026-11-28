import SwiftUI

struct SessionListView: View {
    let project: Project

    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    private var sessions: [AgentSession] { activityStore.activity(for: project.id).sessions }

    var body: some View {
        content
            .toolbar {
                ToolbarItem {
                    Button {} label: {
                        Label("Avvia sessione", systemImage: "play.fill")
                    }
                    .disabled(true)
                    .help("In arrivo")
                }
            }
    }

    @ViewBuilder
    private var content: some View {
        @Bindable var navigation = navigation

        if sessions.isEmpty {
            ContentUnavailableView {
                Label("Nessuna sessione", systemImage: "terminal")
            } description: {
                Text("Le sessioni e gli agenti Claude Code avviati su \(project.name) compariranno qui.")
            } actions: {
                Button("Avvia sessione") {}
                    .disabled(true)
                    .help("In arrivo")
            }
        } else {
            List(selection: $navigation.detail) {
                ForEach(AgentSession.Status.allCases, id: \.self) { status in
                    let group = sessions.filter { $0.status == status }
                        .sorted { $0.lastActivityAt > $1.lastActivityAt }
                    if !group.isEmpty {
                        Section(status.label) {
                            ForEach(group) { session in
                                SessionRow(session: session)
                                    .tag(DetailItem.session(session.id))
                            }
                        }
                    }
                }
                Section {} footer: { StubNotice() }
            }
        }
    }
}

private struct SessionRow: View {
    let session: AgentSession

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: session.status.systemImage)
                .foregroundStyle(session.status.color)
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title).lineLimit(1)
                Text("Avviata \(DateText.relative(session.startedAt))")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 2)
    }
}
