import SwiftUI

struct ConversationListView: View {
    let project: Project

    @Environment(ConversationStore.self) private var conversationStore
    @Environment(TerminalStore.self) private var terminalStore
    @Environment(NavigationModel.self) private var navigation

    @State private var renaming: ChatSummary?
    @State private var renameText = ""
    @State private var deleting: ChatSummary?
    @State private var showArchived = false
    @State private var renamingTerminal: TerminalRecord?
    @State private var closingTerminal: TerminalRecord?

    private var conversations: [ChatSummary] {
        conversationStore.conversations(for: project.id)
    }

    private var archived: [ChatSummary] {
        conversationStore.archivedConversations(for: project.id)
    }

    private var terminals: [TerminalRecord] {
        terminalStore.terminals(for: project.id)
    }

    /// Perché non si può creare una conversazione (`nil` = si può).
    private var createUnavailableReason: String? {
        project.folderExists ? nil : "La cartella del progetto non esiste più: ricollegala per usare la chat o il terminale."
    }

    var body: some View {
        content
            .toolbar {
                ToolbarItem {
                    NewConversationMenu(project: project, disabledReason: createUnavailableReason)
                }
            }
            .task(id: project.id) {
                conversationStore.ensureLoaded(project.id)
                terminalStore.ensureLoaded(project.id)
            }
            .alert("Rinomina terminale", isPresented: Binding(get: { renamingTerminal != nil }, set: { if !$0 { renamingTerminal = nil } }), presenting: renamingTerminal) { terminal in
                TextField("Titolo", text: $renameText)
                Button("Rinomina") { terminalStore.rename(terminal.id, to: renameText) }
                    .keyboardShortcut(.defaultAction)
                Button("Annulla", role: .cancel) {}
            }
            .confirmationDialog(
                TerminalStore.closeConfirmation(isRunning: true) ?? "",
                isPresented: Binding(get: { closingTerminal != nil }, set: { if !$0 { closingTerminal = nil } }),
                titleVisibility: .visible,
                presenting: closingTerminal
            ) { terminal in
                Button("Chiudi", role: .destructive) { closeTerminal(terminal) }
                Button("Annulla", role: .cancel) {}
            } message: { terminal in
                Text("«\(terminal.title)»: il processo riceve SIGHUP, poi SIGTERM e SIGKILL se non esce.")
            }
            .alert("Rinomina conversazione", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } }), presenting: renaming) { conversation in
                TextField("Titolo", text: $renameText)
                Button("Rinomina") { conversationStore.rename(conversation.id, to: renameText) }
                    .keyboardShortcut(.defaultAction)
                Button("Annulla", role: .cancel) {}
            }
            .confirmationDialog(
                "Eliminare «\(deleting?.title ?? "")»?",
                isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                titleVisibility: .visible,
                presenting: deleting
            ) { conversation in
                Button("Elimina", role: .destructive) { delete(conversation) }
                Button("Annulla", role: .cancel) {}
            } message: { conversation in
                Text(conversationStore.deletionMessage(for: conversation.id))
            }
    }

    @ViewBuilder
    private var content: some View {
        @Bindable var navigation = navigation

        if conversations.isEmpty && archived.isEmpty && terminals.isEmpty {
            ContentUnavailableView {
                Label("Nessuna conversazione", systemImage: "bubble.left.and.bubble.right")
            } description: {
                Text(createUnavailableReason ?? "Apri un terminale nella cartella di \(project.name) (Shell, Claude Code, Codex…) oppure una chat con Claude Code in sola lettura.")
            } actions: {
                NewConversationMenu(project: project, disabledReason: createUnavailableReason, compact: false)
            }
            .overlay(alignment: .bottom) { warning }
        } else {
            List(selection: $navigation.detail) {
                if !terminals.isEmpty {
                    Section {
                        ForEach(terminals) { terminal in
                            TerminalRow(terminal: terminal)
                                .tag(DetailItem.terminal(terminal.id))
                                .contextMenu {
                                    Button("Rinomina…") {
                                        renameText = terminal.title
                                        renamingTerminal = terminal
                                    }
                                    Divider()
                                    Button("Chiudi…", role: .destructive) { requestClose(terminal) }
                                }
                        }
                    } header: {
                        SectionHeader("Terminali")
                    }
                }
                Section {
                    ForEach(conversations) { conversation in
                        ConversationRow(conversation: conversation)
                            .tag(DetailItem.conversation(conversation.id))
                            .contextMenu { menu(for: conversation) }
                    }
                } header: {
                    if !conversations.isEmpty { SectionHeader("Chat") }
                } footer: {
                    warning
                }
                if !archived.isEmpty {
                    Section(isExpanded: $showArchived) {
                        ForEach(archived) { conversation in
                            ConversationRow(conversation: conversation)
                                .tag(DetailItem.conversation(conversation.id))
                                .contextMenu { menu(for: conversation) }
                        }
                    } header: {
                        SectionHeader("Archiviate (\(archived.count))")
                            .help("Chat archiviate: restano qui finché non le ripristini o le elimini")
                    }
                }
            }
            .onDeleteCommand {
                if case .conversation(let id) = navigation.detail, let conversation = conversationStore.summary(id: id) {
                    deleting = conversation
                }
                if case .terminal(let id) = navigation.detail, let terminal = terminalStore.terminal(id: id) {
                    requestClose(terminal)
                }
            }
        }
    }

    @ViewBuilder
    private func menu(for conversation: ChatSummary) -> some View {
        Button("Rinomina…") {
            renameText = conversation.title
            renaming = conversation
        }
        if conversation.archived {
            Button("Ripristina") { conversationStore.unarchive(conversation.id) }
        } else {
            Button("Archivia") { conversationStore.archive(conversation.id) }
                .help(conversationStore.isActive(conversation.id) ? "Ferma il turno in corso e sposta la chat fra le archiviate" : "Sposta la chat fra le archiviate")
        }
        Button("Duplica come nuova chat") {
            if let copy = conversationStore.duplicate(conversation.id) { navigation.detail = .conversation(copy.id) }
        }
        .help("Copia la storia visibile in una chat nuova: nuova sessione di Claude, il primo messaggio riceve un riassunto degli ultimi scambi")
        Divider()
        Button("Elimina…", role: .destructive) { deleting = conversation }
    }

    @ViewBuilder
    private var warning: some View {
        ForEach([conversationStore.warnings[project.id], terminalStore.warnings[project.id]].compactMap { $0 }, id: \.self) { warning in
            Label(warning, systemImage: "exclamationmark.triangle")
                .font(.caption)
                .themedForeground(\.warning)
                .fixedSize(horizontal: false, vertical: true)
                .padding(8)
        }
    }

    private func requestClose(_ terminal: TerminalRecord) {
        if TerminalStore.closeConfirmation(isRunning: terminalStore.isRunning(terminal.id)) != nil {
            closingTerminal = terminal
        } else {
            closeTerminal(terminal)
        }
    }

    private func closeTerminal(_ terminal: TerminalRecord) {
        if navigation.detail == .terminal(terminal.id) { navigation.detail = nil }
        terminalStore.close(terminal.id)
    }

    private func delete(_ conversation: ChatSummary) {
        if navigation.detail == .conversation(conversation.id) { navigation.detail = nil }
        conversationStore.delete(conversation.id)
    }
}

/// «Nuova conversazione»: un menu con «Nuovo terminale» (predefinito, col programma da
/// Impostazioni › Terminale; sotto-scelta del programma) e «Nuova chat (stream-json)».
struct NewConversationMenu: View {
    let project: Project
    let disabledReason: String?
    var compact = true

    @Environment(ConversationStore.self) private var conversationStore
    @Environment(TerminalStore.self) private var terminalStore
    @Environment(NavigationModel.self) private var navigation

    var body: some View {
        let program = terminalStore.settings.defaultProgram
        Menu {
            Menu("Nuovo terminale") {
                ForEach(TerminalProgram.allCases) { candidate in
                    Button {
                        newTerminal(candidate)
                    } label: {
                        Label(candidate == program ? "\(candidate.label) (predefinito)" : candidate.label, systemImage: candidate.systemImage)
                    }
                }
            }
            Button("Nuova chat (stream-json)", systemImage: "bubble.left.and.text.bubble.right", action: newChat)
        } label: {
            if compact {
                Label("Nuova conversazione", systemImage: "square.and.pencil")
            } else {
                Text("Nuova conversazione")
            }
        } primaryAction: {
            newTerminal(program)
        }
        .fixedSize()
        .disabled(disabledReason != nil)
        .help(disabledReason ?? "Clic: nuovo terminale (\(program.label)) nella cartella del progetto. Freccia: scegli il programma o una chat con Claude Code.")
    }

    private func newTerminal(_ program: TerminalProgram) {
        let terminal = terminalStore.create(program: program, in: project)
        navigation.detail = .terminal(terminal.id)
    }

    private func newChat() {
        let conversation = conversationStore.create(in: project)
        navigation.detail = .conversation(conversation.id)
    }
}

/// Riga di un terminale: icona, titolo, programma, stato con puntino.
private struct TerminalRow: View {
    let terminal: TerminalRecord

    @Environment(TerminalStore.self) private var store
    @Environment(\.designTokens) private var tokens

    var body: some View {
        let status = store.status(of: terminal.id)
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: terminal.program.systemImage)
                .foregroundStyle(.secondary)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline) {
                    Text(terminal.title).lineLimit(2)
                    Spacer(minLength: 4)
                    if status == .running, store.runtime(terminal.id)?.activity == .active {
                        ProgressView()
                            .controlSize(.mini)
                            .accessibilityLabel("Attività in corso")
                            .help("Il programma sta producendo output")
                    } else {
                        RelativeDateText(date: terminal.lastActivity)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                HStack(spacing: 6) {
                    TerminalStatusBadge(status: status)
                    Text("·")
                    Text(terminal.program.label)
                    Label(terminal.workspace.label, systemImage: terminal.workspace.isMain ? "folder" : "arrow.triangle.branch")
                        .lineLimit(1)
                }
                .font(.caption2)
                .foregroundStyle(.secondary)
                .labelStyle(.titleAndIcon)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Terminale \(terminal.title), \(terminal.program.label), \(status.label)")
    }
}

/// Puntino e testo dello stato di un terminale.
struct TerminalStatusBadge: View {
    let status: TerminalStore.Status

    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(spacing: 4) {
            StatusDot(color: color)
            Text(status.label)
        }
    }

    private var color: ColorToken {
        switch status {
        case .running: tokens.colors.success
        case .waiting: tokens.colors.warning
        case .failed: tokens.colors.danger
        case .exited, .notStarted: tokens.colors.ink3
        }
    }
}

/// Riga di una chat (dall'indice: nessuna lettura della storia): titolo, «sta rispondendo»,
/// anteprima, spazio di lavoro (ramo se è un worktree), modalità, permessi extra, scrittura.
private struct ConversationRow: View {
    let conversation: ChatSummary

    @Environment(ConversationStore.self) private var conversationStore
    @Environment(\.designTokens) private var tokens

    var body: some View {
        let active = conversationStore.isActive(conversation.id)
        let writing = conversationStore.editLock.isHeld(by: conversation.id)
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline) {
                Text(conversation.title).lineLimit(2)
                Spacer(minLength: 4)
                if active {
                    HStack(spacing: 4) {
                        ProgressView().controlSize(.mini)
                        Text("sta rispondendo")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .help("Claude sta rispondendo")
                } else {
                    RelativeDateText(date: conversation.updatedAt)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            if let preview = conversation.preview {
                Text(preview)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
            HStack(spacing: 6) {
                Label(conversation.workspace.label, systemImage: conversation.workspace.isMain ? "folder" : "arrow.triangle.branch")
                    .lineLimit(1)
                Label(conversation.mode.shortLabel, systemImage: conversation.mode.systemImage)
                if conversation.permissions.hasExtras {
                    Image(systemName: conversation.permissions.bash == .full ? "exclamationmark.octagon.fill" : "key.fill")
                        .foregroundStyle(conversation.permissions.bash == .full ? AnyShapeStyle(tokens.colors.danger.style()) : AnyShapeStyle(.secondary))
                        .help("Permessi extra: \(conversation.permissions.summary)")
                        .accessibilityLabel("Permessi extra: \(conversation.permissions.summary)")
                }
                if !active, let state = stateText {
                    Text(state)
                        .foregroundStyle(conversation.lastTurn == .error ? AnyShapeStyle(tokens.colors.danger.style()) : AnyShapeStyle(tokens.colors.warning.style()))
                }
                if writing {
                    Text("Scrittura")
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Capsule().fill(tokens.colors.warning.style(opacity: 0.2)))
                        .help("Questa chat sta modificando i file del suo spazio di lavoro")
                }
            }
            .font(.caption2)
            .foregroundStyle(.secondary)
            .labelStyle(.titleAndIcon)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(conversation.title), \(conversation.workspace.label), \(conversation.mode.label)\(conversation.permissions.hasExtras ? ", permessi extra: " + conversation.permissions.summary : "")\(active ? ", sta rispondendo" : stateText.map { ", " + $0 } ?? "")\(writing ? ", scrittura attiva" : "")")
    }

    private var stateText: String? {
        switch conversation.lastTurn {
        case .interrupted: "interrotto"
        case .error: "errore"
        case .running: "interrotto"
        case .none, .complete: nil
        }
    }
}
