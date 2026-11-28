import AppKit
import SwiftUI

/// Sessioni del progetto: un branch `cortex/<slug>` e un worktree per task. Nessun agente viene
/// ancora lanciato: si crea lo spazio di lavoro, si segue il diff, si unisce o si scarta.
struct SessionListView: View {
    let project: Project

    @Environment(SessionStore.self) private var sessionStore
    @Environment(NavigationModel.self) private var navigation

    @State private var isAskingTitle = false
    @State private var newTitle = ""

    private var sessions: [WorktreeSession] { sessionStore.sessions(for: project.id) }
    private var repositoryState: SessionStore.RepositoryState { sessionStore.repositoryState(for: project.id) }
    private var canStart: Bool { repositoryState == .repository && !sessionStore.starting.contains(project.id) }

    static let notRepositoryText = "Il progetto non è un repository git"
    /// Prima ciò che aspetta l'utente, poi ciò che gira, infine lo storico.
    static let sectionOrder: [WorktreeSession.Status] = [.waiting, .failed, .interrupted, .running, .completed]

    var body: some View {
        content
            .toolbar {
                ToolbarItem {
                    startButton
                }
            }
            .alert("Avvia sessione", isPresented: $isAskingTitle) {
                TextField("Titolo del task", text: $newTitle)
                Button("Avvia") { start() }
                    .disabled(newTitle.trimmingCharacters(in: .whitespaces).isEmpty)
                Button("Annulla", role: .cancel) {}
            } message: {
                Text("Cortex crea il branch cortex/<titolo> dal branch corrente e un worktree in ../.cortex-worktrees/\(project.name)/. Nessun agente viene avviato.")
            }
            // Stato e diff: alla comparsa, all'attivazione dell'app e sugli eventi dei worktree.
            .task(id: project.id) {
                await sessionStore.refresh(project)
                sessionStore.watch(project)
            }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
                Task { await sessionStore.refresh(project) }
            }
            .onDisappear { sessionStore.watch(nil) }
    }

    private var startButton: some View {
        Button {
            newTitle = ""
            isAskingTitle = true
        } label: {
            Label("Avvia sessione", systemImage: "play.fill")
        }
        .disabled(!canStart)
        .help(repositoryState == .notRepository ? Self.notRepositoryText : "Crea un branch e un worktree per un nuovo task")
        .accessibilityLabel("Avvia sessione")
        .accessibilityHint(repositoryState == .notRepository ? Self.notRepositoryText : "Chiede il titolo del task e crea branch e worktree")
    }

    @ViewBuilder
    private var content: some View {
        @Bindable var navigation = navigation

        if sessions.isEmpty {
            ContentUnavailableView {
                Label("Nessuna sessione", systemImage: "arrow.triangle.branch")
            } description: {
                if repositoryState == .notRepository {
                    Text("\(Self.notRepositoryText): le sessioni lavorano su branch e worktree git.")
                } else {
                    Text("Ogni sessione è un task con il suo branch e il suo worktree, accanto al repository di \(project.name).")
                }
            } actions: {
                startButton
            }
        } else {
            List(selection: $navigation.detail) {
                if repositoryState == .notRepository {
                    Text(Self.notRepositoryText)
                        .themedForeground(\.ink2)
                }
                ForEach(Self.sectionOrder, id: \.self) { status in
                    let group = sessions.filter { $0.status == status }
                        .sorted { ($0.completedAt ?? $0.createdAt) > ($1.completedAt ?? $1.createdAt) }
                    if !group.isEmpty {
                        Section {
                            ForEach(group) { session in
                                WorktreeSessionRow(session: session)
                                    .tag(DetailItem.session(session.id))
                                    .contextMenu { rowMenu(session) }
                            }
                        } header: {
                            SectionHeader(status.label)
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func rowMenu(_ session: WorktreeSession) -> some View {
        if sessionStore.isAgentRunning(session.id) {
            Button("Ferma l'agente") { sessionStore.stopAgent(session.id) }
        } else {
            switch session.status {
            case .running, .failed, .interrupted:
                Button("Segna «ti aspetta»") { sessionStore.setStatus(.waiting, for: session.id) }
            case .waiting:
                // Una sessione con agente è «in corso» solo mentre l'agente gira.
                if session.agent == nil {
                    Button("Rimetti «in corso»") { sessionStore.setStatus(.running, for: session.id) }
                }
            case .completed:
                EmptyView()
            }
        }
        if session.status != .completed {
            Button("Mostra il worktree nel Finder") {
                NSWorkspace.shared.activateFileViewerSelecting([session.worktreeURL])
            }
        }
    }

    private func start() {
        let title = newTitle
        Task {
            do {
                let session = try await sessionStore.start(title: title, in: project)
                navigation.detail = .session(session.id)
            } catch {
                navigation.actionError = error.localizedDescription
            }
        }
    }
}

struct WorktreeSessionRow: View {
    let session: WorktreeSession

    @Environment(SessionStore.self) private var sessionStore
    @Environment(\.designTokens) private var tokens

    var body: some View {
        let diff = sessionStore.diffs[session.id]
        let missing = sessionStore.missingWorktrees.contains(session.id)
        HStack(alignment: .top, spacing: 8) {
            StatusDot(color: session.status.colorToken(tokens), size: 7)
                .padding(.top, 5)
            VStack(alignment: .leading, spacing: 2) {
                Text(session.title)
                    .lineLimit(2)
                Text(session.branch)
                    .themedFont(.caption)
                    .themedForeground(\.ink2)
                    .lineLimit(1)
                    .truncationMode(.middle)
                if session.status == .completed {
                    Text("Unita in \(session.baseBranch)")
                        .themedFont(.caption)
                        .themedForeground(\.ink3)
                } else if missing {
                    Label("Worktree non trovato", systemImage: "exclamationmark.triangle")
                        .themedFont(.caption)
                        .foregroundStyle(tokens.colors.danger.style())
                } else if let diff {
                    Text(diff.text)
                        .themedFont(.caption)
                        .themedForeground(\.ink2)
                        .monospacedDigit()
                }
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Self.accessibilityLabel(session: session, diff: diff, missing: missing))
    }

    static func accessibilityLabel(session: WorktreeSession, diff: DiffSummary?, missing: Bool) -> String {
        var parts = [session.title, session.status.accessibilityLabel, "branch \(session.branch)"]
        if session.status != .completed {
            if missing { parts.append("worktree non trovato") } else if let diff { parts.append(diff.accessibilityText) }
        }
        return parts.joined(separator: ", ")
    }
}
