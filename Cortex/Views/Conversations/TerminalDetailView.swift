import SwiftUI

/// Un terminale nella colonna di dettaglio: una barra sottile (titolo modificabile, programma,
/// spazio di lavoro, stato, Riavvia, Chiudi) e il terminale su tutto il resto. La vista del
/// terminale appartiene a `TerminalStore`: lasciare questa schermata non ferma il processo.
struct TerminalDetailView: View {
    let terminalID: UUID
    let project: Project

    @Environment(TerminalStore.self) private var store
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens
    @Environment(\.colorScheme) private var colorScheme

    @State private var titleDraft = ""
    @State private var focusRequest = 0
    @State private var conflict: PendingStart?
    @State private var pendingWorkspace: ChatWorkspace?
    @State private var confirmingClose = false
    @State private var confirmingRestart = false

    /// Avvio in attesa di conferma (spazio già in scrittura).
    private struct PendingStart: Identifiable {
        let id = UUID()
        let holder: WorkspaceEditLock.Holder
        let workspace: ChatWorkspace?
    }

    private var record: TerminalRecord? { store.terminal(id: terminalID) }
    private var palette: TerminalPalette { TerminalPalette.make(tokens: tokens, dark: colorScheme == .dark) }

    var body: some View {
        if let record {
            VStack(spacing: 0) {
                header(record)
                Divider()
                content(record)
            }
            .navigationTitle(record.title)
            .onAppear {
                titleDraft = record.title
                store.setVisibleTerminal(terminalID)
                focusRequest += 1
            }
            .onDisappear {
                if store.visibleTerminalID == terminalID { store.setVisibleTerminal(nil) }
            }
            .onChange(of: record.title) { titleDraft = record.title }
            .onChange(of: palette, initial: true) { store.setPalette(palette) }
            .task(id: terminalID) {
                // Un terminale appena creato parte da solo; uno ripristinato aspetta «Riapri».
                if store.consumeStartRequest(terminalID) { await launch(force: false) }
            }
            .confirmationDialog(
                conflict.map { TerminalStore.conflictMessage($0.holder) } ?? "",
                isPresented: Binding(get: { conflict != nil }, set: { if !$0 { conflict = nil } }),
                titleVisibility: .visible,
                presenting: conflict
            ) { pending in
                Button("Avvia comunque", role: .destructive) {
                    Task {
                        if let workspace = pending.workspace {
                            await restart(workspace: workspace, force: true)
                        } else {
                            await launch(force: true)
                        }
                    }
                }
                Button("Annulla", role: .cancel) {}
            } message: { _ in
                Text("Due programmi che modificano gli stessi file possono sovrascriversi a vicenda. Per lavorare in parallelo usa il worktree di una Sessione.")
            }
            .confirmationDialog(
                "Riavviare il terminale in «\(pendingWorkspace?.label ?? "")»?",
                isPresented: Binding(get: { pendingWorkspace != nil }, set: { if !$0 { pendingWorkspace = nil } }),
                titleVisibility: .visible,
                presenting: pendingWorkspace
            ) { workspace in
                Button("Riavvia qui", role: .destructive) { Task { await restart(workspace: workspace, force: false) } }
                Button("Annulla", role: .cancel) {}
            } message: { _ in
                Text("Il programma è in esecuzione e un processo vivo non cambia cartella: verrà chiuso (SIGHUP, poi SIGTERM e SIGKILL) e riavviato nel nuovo spazio di lavoro.")
            }
            .confirmationDialog(
                TerminalStore.closeConfirmation(isRunning: true) ?? "",
                isPresented: $confirmingClose,
                titleVisibility: .visible
            ) {
                Button("Chiudi", role: .destructive, action: close)
                Button("Annulla", role: .cancel) {}
            } message: {
                Text("Il processo riceve SIGHUP, poi SIGTERM e SIGKILL se non esce. Il terminale sparisce dall'elenco.")
            }
            .confirmationDialog("Il programma è ancora in esecuzione: riavviarlo?", isPresented: $confirmingRestart, titleVisibility: .visible) {
                Button("Riavvia", role: .destructive) { Task { await restart(workspace: nil, force: false) } }
                Button("Annulla", role: .cancel) {}
            }
        }
    }

    // MARK: - Barra

    private func header(_ record: TerminalRecord) -> some View {
        let status = store.status(of: terminalID)
        return HStack(spacing: 10) {
            Image(systemName: record.program.systemImage)
                .foregroundStyle(.secondary)
                .help(record.program.label)
            TextField("Titolo", text: $titleDraft)
                .textFieldStyle(.plain)
                .font(.callout.weight(.semibold))
                .frame(minWidth: 80, maxWidth: 240)
                .onSubmit { store.rename(terminalID, to: titleDraft) }
                .accessibilityLabel("Titolo del terminale")
                .help("Titolo del terminale (Invio per salvare)")
            Text(subtitle(record))
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 4)
            workspaceMenu(record)
            lockBadge(record)
            TerminalStatusBadge(status: status)
                .font(.caption)
                .foregroundStyle(.secondary)
            if status != .notStarted {
                Button {
                    if store.isRunning(terminalID) { confirmingRestart = true } else { Task { await restart(workspace: nil, force: false) } }
                } label: {
                    Label(status.isLive ? "Riavvia" : "Riapri", systemImage: "arrow.clockwise")
                }
                .help(status.isLive ? "Chiude il programma e lo riavvia nello stesso spazio di lavoro" : "Avvia un nuovo processo")
            }
            Button {
                if TerminalStore.closeConfirmation(isRunning: store.isRunning(terminalID)) != nil { confirmingClose = true } else { close() }
            } label: {
                Label("Chiudi", systemImage: "xmark")
            }
            .help("Chiude il terminale (con conferma se il programma è in esecuzione)")
        }
        .labelStyle(.iconOnly)
        .controlSize(.small)
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
    }

    private func subtitle(_ record: TerminalRecord) -> String {
        var parts = [record.program.label]
        if let title = store.runtime(terminalID)?.processTitle, !title.isEmpty, title != record.title { parts.append(title) }
        return parts.joined(separator: " · ")
    }

    private func workspaceMenu(_ record: TerminalRecord) -> some View {
        Menu {
            ForEach(store.availableWorkspaces(for: project), id: \.self) { workspace in
                Button {
                    choose(workspace, record: record)
                } label: {
                    if workspace == record.workspace {
                        Label(workspace.label, systemImage: "checkmark")
                    } else {
                        Text(workspace.label)
                    }
                }
            }
        } label: {
            Label(record.workspace.label, systemImage: record.workspace.isMain ? "folder" : "arrow.triangle.branch")
                .labelStyle(.titleAndIcon)
        }
        .menuStyle(.borderlessButton)
        .fixedSize()
        .help("Spazio di lavoro: \((store.workingPath(of: record, project: project) as NSString).abbreviatingWithTildeInPath). È fissato all'avvio: cambiarlo con il programma vivo lo riavvia.")
    }

    @ViewBuilder
    private func lockBadge(_ record: TerminalRecord) -> some View {
        if record.program.isAgent, store.isRunning(terminalID) {
            Label("Scrittura", systemImage: "lock.fill")
                .labelStyle(.titleAndIcon)
                .font(.caption2.weight(.semibold))
                .padding(.horizontal, 5)
                .padding(.vertical, 1)
                .background(Capsule().fill(tokens.colors.warning.style(opacity: 0.2)))
                .help("Un agente vivo in questo terminale tiene il blocco di scrittura della cartella: le chat in modalità Modifica qui partono in sola lettura.")
        }
    }

    // MARK: - Terminale

    @ViewBuilder
    private func content(_ record: TerminalRecord) -> some View {
        let status = store.status(of: terminalID)
        if let host = store.host(for: terminalID), let runtime = store.runtime(terminalID) {
            TerminalViewRepresentable(host: host, palette: palette, focusRequest: focusRequest)
                .id(runtime.generation)
                .padding(6)
                .background(palette.background.nsColor.swiftUIColor)
                .overlay(alignment: .bottom) {
                    if !status.isLive { endedBar(status) }
                }
        } else {
            ContentUnavailableView {
                Label(status == .notStarted ? "Terminale chiuso" : "Terminale non avviato", systemImage: "terminal")
            } description: {
                if case .failed(let message) = status {
                    Text(message)
                } else {
                    Text("Lo scrollback non viene salvato. «Riapri» avvia \(record.program.label) in \(record.workspace.isMain ? "cartella principale" : "«\(record.workspace.label)»")\(record.program == .claude ? (record.claudeSessionUsed ? ", riprendendo la sessione di Claude" : "") : "").")
                }
            } actions: {
                Button("Riapri") { Task { await launch(force: false) } }
                    .keyboardShortcut(.defaultAction)
            }
        }
    }

    private func endedBar(_ status: TerminalStore.Status) -> some View {
        HStack(spacing: 10) {
            Text(status == .notStarted ? "Processo terminato" : "Processo \(status.label)")
                .font(.callout)
            Button("Riapri") { Task { await launch(force: false) } }
                .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(.regularMaterial, in: Capsule())
        .padding(12)
    }

    // MARK: - Azioni

    private func choose(_ workspace: ChatWorkspace, record: TerminalRecord) {
        guard workspace != record.workspace else { return }
        if TerminalStore.workspaceChangeNeedsRestart(isRunning: store.isRunning(terminalID)) {
            pendingWorkspace = workspace
        } else {
            store.setWorkspace(workspace, for: terminalID)
        }
    }

    private func launch(force: Bool) async {
        handle(await store.start(terminalID, project: project, force: force), workspace: nil)
    }

    private func restart(workspace: ChatWorkspace?, force: Bool) async {
        handle(await store.restart(terminalID, project: project, workspace: workspace, force: force), workspace: workspace)
    }

    private func handle(_ outcome: TerminalStore.StartOutcome, workspace: ChatWorkspace?) {
        switch outcome {
        case .started:
            focusRequest += 1
        case .needsConfirmation(let holder):
            conflict = PendingStart(holder: holder, workspace: workspace)
        case .alreadyRunning, .failed:
            break
        }
    }

    private func close() {
        if navigation.detail == .terminal(terminalID) { navigation.detail = nil }
        store.close(terminalID)
    }
}

private extension NSColor {
    var swiftUIColor: Color { Color(nsColor: self) }
}
