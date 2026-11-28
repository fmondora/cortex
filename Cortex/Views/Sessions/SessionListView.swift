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
                        Section {
                            ForEach(group) { session in
                                SessionRow(session: session)
                                    .tag(DetailItem.session(session.id))
                            }
                        } header: {
                            SectionHeader(status.label)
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

    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            StatusDot(color: session.status.colorToken(tokens), size: 7)
                .padding(.top, 5)
                .help(session.status.label)
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title)
                    .lineLimit(2)
                // Il tempo trascorso si aggiorna da solo, una volta al minuto, solo per le righe visibili.
                TimelineView(.everyMinute) { context in
                    Text(session.statusLine(now: context.date))
                        .themedFont(.caption)
                        .themedForeground(\.ink2)
                        .lineLimit(1)
                }
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}
