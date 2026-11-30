import SwiftUI

struct ProjectSidebar: View {
    @Environment(ProjectStore.self) private var projectStore
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(SessionStore.self) private var sessionStore
    @Environment(ConversationStore.self) private var conversationStore
    @Environment(TerminalStore.self) private var terminalStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(ThemeStore.self) private var themeStore

    var body: some View {
        @Bindable var navigation = navigation

        Group {
            if projectStore.projects.isEmpty {
                ContentUnavailableView {
                    Label("Nessun progetto", systemImage: "folder.badge.plus")
                } description: {
                    Text("Aggiungi una cartella: Cortex ne leggerà le note Markdown.")
                } actions: {
                    Button("Aggiungi progetto…", action: addProject)
                }
            } else {
                List(selection: $navigation.selectedProjectID) {
                    Section {
                        ForEach(projectStore.projects) { project in
                            let unresolved = activityStore.unresolvedAttentionCount(for: project.id)
                            ProjectRow(
                                project: project,
                                status: activityStore.status(for: project.id) + sessionStore.status(for: project.id) + conversationStore.status(for: project.id) + terminalStore.status(for: project.id),
                                unresolvedAttentions: unresolved
                            )
                                .tag(project.id)
                                // Ogni riga usa il tema del proprio progetto.
                                .environment(\.designTokens, themeStore.tokens(for: project))
                                .contextMenu { contextMenu(for: project) }
                        }
                    } header: {
                        SectionHeader("Progetti")
                    }
                }
                .onDeleteCommand {
                    if let project = projectStore.project(id: navigation.selectedProjectID) {
                        remove(project)
                    }
                }
            }
        }
        .navigationTitle("Cortex")
        .toolbar {
            ToolbarItem {
                Button(action: addProject) {
                    Label("Aggiungi progetto", systemImage: "plus")
                }
                .help("Aggiungi progetto (⌘O)")
            }
        }
    }

    @ViewBuilder
    private func contextMenu(for project: Project) -> some View {
        Button("Mostra nel Finder") { ProjectActions.revealInFinder(project) }
            .disabled(!project.folderExists)
        Picker("Tema del progetto", selection: Binding(
            get: { project.themeID ?? "" },
            set: { projectStore.setTheme($0.isEmpty ? nil : $0, for: project.id) }
        )) {
            Text("Usa tema app").tag("")
            Divider()
            ForEach(themeStore.all) { theme in
                Text(theme.name).tag(theme.id)
            }
        }
        Divider()
        Button("Rimuovi dalla lista", role: .destructive) { remove(project) }
    }

    private func addProject() {
        ProjectActions.addProjects(store: projectStore, navigation: navigation)
    }

    private func remove(_ project: Project) {
        ProjectActions.remove(project, store: projectStore, knowledge: knowledgeStore, navigation: navigation)
    }
}

struct ProjectRow: View {
    let project: Project
    let status: ProjectStatus
    let unresolvedAttentions: Int

    @Environment(\.designTokens) private var tokens

    var body: some View {
        let folderExists = project.folderExists
        HStack(alignment: .top, spacing: 6) {
            label(folderExists: folderExists)
            Spacer(minLength: 0)
            if unresolvedAttentions > 0 {
                // Contatore disegnato a mano al posto di `.badge`: il badge nativo esponeva a
                // VoiceOver un secondo valore («3») oltre alla label completa della riga.
                CountBadge(count: unresolvedAttentions)
                    .padding(.top, 1)
            }
        }
        .padding(.vertical, 2)
        .help(project.rootPath)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Self.accessibilityLabel(
            name: project.name,
            path: project.abbreviatedPath,
            status: status,
            unresolvedAttentions: unresolvedAttentions,
            folderExists: folderExists
        ))
    }

    private func label(folderExists: Bool) -> some View {
        Label {
            VStack(alignment: .leading, spacing: 1) {
                Text(project.name)
                    .lineLimit(2)
                Text(project.abbreviatedPath)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                ProjectStatusLine(status: status)
                    .padding(.top, 1)
            }
        } icon: {
            if folderExists {
                Image(systemName: "folder")
            } else {
                Image(systemName: "exclamationmark.triangle")
                    .foregroundStyle(tokens.colors.warning.style())
                    .help("La cartella non esiste più")
            }
        }
    }

    /// Etichetta VoiceOver dell'intera riga:
    /// «cortex-fixture, /tmp/cortex-fixture, 1 ti aspetta · 2 in corso, 3 attenzioni da risolvere».
    static func accessibilityLabel(
        name: String,
        path: String,
        status: ProjectStatus,
        unresolvedAttentions: Int,
        folderExists: Bool
    ) -> String {
        let attentions = switch unresolvedAttentions {
        case ...0: "nessuna attenzione"
        case 1: "1 attenzione da risolvere"
        default: "\(unresolvedAttentions) attenzioni da risolvere"
        }
        var parts = [name, path, status.text, attentions]
        if !folderExists { parts.append("la cartella non esiste più") }
        return parts.joined(separator: ", ")
    }
}

/// Riga di stato sotto il percorso: pallini piccoli e testo secondario, o «Tutto tranquillo».
/// Mai troncata: se non ci sta usa la forma breve («3 attese · 1 in corso»), poi va su due
/// righe. La label VoiceOver della riga resta quella completa (`ProjectRow.accessibilityLabel`).
struct ProjectStatusLine: View {
    let status: ProjectStatus

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Group {
            if status.isQuiet {
                Text(ProjectStatus.quietText)
                    .foregroundStyle(tokens.colors.ink3.style())
            } else {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 4) {
                        waiting(status.waitingText)
                        separator
                        running
                    }
                    HStack(spacing: 4) {
                        waiting(status.shortWaitingText)
                        separator
                        running
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        waiting(status.shortWaitingText)
                        running
                    }
                }
            }
        }
        .font(tokens.typography.font(.caption))
        .foregroundStyle(tokens.colors.ink2.style())
        .lineLimit(1)
        .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder
    private func waiting(_ text: String?) -> some View {
        if let text {
            HStack(spacing: 4) {
                StatusDot(color: tokens.colors.warning)
                Text(text).fixedSize()
            }
        }
    }

    @ViewBuilder
    private var running: some View {
        if let text = status.runningText {
            HStack(spacing: 4) {
                StatusDot(color: tokens.colors.success)
                Text(text).fixedSize()
            }
        }
    }

    @ViewBuilder
    private var separator: some View {
        if status.waitingText != nil, status.runningText != nil {
            Text("·").foregroundStyle(tokens.colors.ink3.style())
        }
    }
}
