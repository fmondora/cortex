import SwiftUI

/// Chat con Claude Code: intestazione (spazio di lavoro, modalità, blocco di scrittura,
/// modello), messaggi in streaming e campo di scrittura.
struct ConversationDetailView: View {
    let conversationID: UUID
    let project: Project

    @Environment(ConversationStore.self) private var store
    @Environment(AgentStore.self) private var agents
    @Environment(NavigationModel.self) private var navigation

    @State private var draft = ""
    @State private var followTail = true
    @State private var confirmingMainWrite = false
    @FocusState private var composerFocused: Bool

    @State private var openAttempted = false

    private var conversation: Conversation? { store.loadedConversation(id: conversationID) }
    private var isActive: Bool { store.isActive(conversationID) }

    var body: some View {
        content
            // La storia si legge dal disco qui, non durante il disegno.
            .task(id: conversationID) {
                store.open(conversationID)
                store.refreshWorkspaceState(conversationID)
                openAttempted = true
            }
    }

    @ViewBuilder
    private var content: some View {
        if let conversation {
            VStack(spacing: 0) {
                ChatHeader(conversation: conversation, project: project, confirmingMainWrite: $confirmingMainWrite)
                Divider()
                messages(conversation)
                Divider()
                if conversation.workspaceLost {
                    WorkspaceLostBanner(conversation: conversation, project: project)
                    Divider()
                }
                if store.isStalled(conversationID) {
                    StalledBanner(conversationID: conversationID)
                    Divider()
                }
                composer(conversation)
            }
            .navigationTitle(conversation.title)
            .onAppear { composerFocused = true }
            .confirmationDialog(
                "Attivare la scrittura sulla cartella principale?",
                isPresented: $confirmingMainWrite,
                titleVisibility: .visible
            ) {
                Button("Attiva la scrittura", role: .destructive) {
                    store.setMode(.edit, for: conversationID, confirmingMainFolderWrite: true)
                }
                Button("Annulla", role: .cancel) {}
            } message: {
                Text("Claude modifica direttamente i file del progetto in \(project.abbreviatedPath), senza worktree né revisione. Per lavorare in sicurezza scegli il worktree di una Sessione come spazio di lavoro.")
            }
        } else if openAttempted {
            ContentUnavailableView("Chat non disponibile", systemImage: "exclamationmark.bubble", description: Text("Il file di questa chat non si è potuto leggere: è stato messo da parte e l'avviso è nella lista."))
        } else {
            ProgressView()
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    // MARK: - Messaggi

    private struct ScrollState: Equatable {
        var offset: CGFloat
        var atBottom: Bool
    }

    private func messages(_ conversation: Conversation) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if conversation.messages.isEmpty {
                        emptyState(conversation)
                    }
                    let boxes = ConversationStore.noticeBoxIDs(in: conversation.messages)
                    ForEach(conversation.messages) { message in
                        if let notice = message.permissionNotice, !boxes.contains(message.id) {
                            // Superato da un riquadro più recente dello stesso turno: una riga.
                            Label("Permessi negati: \(notice.denials.map(\.title).joined(separator: ", "))\(notice.added.isEmpty ? "" : " · aggiunto: " + notice.added.joined(separator: ", ")) (nuovo tentativo sotto)", systemImage: "hand.raised")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .center)
                        } else if let notice = message.permissionNotice {
                            PermissionNoticeBox(messageID: message.id, notice: notice, conversation: conversation, project: project)
                        } else {
                            ChatMessageRow(
                                message: message,
                                isLastFailure: message.failure != nil && message.id == conversation.messages.last?.id && !isActive,
                                retry: { Task { await store.retry(conversationID, project: project) } },
                                newSession: { Task { await store.startNewSession(conversationID, project: project) } },
                                restartWithSummary: { Task { await store.restartWithSummary(conversationID, project: project) } }
                            )
                        }
                    }
                    if isActive {
                        ChatActivityIndicator(conversation: conversation)
                    }
                    Color.clear.frame(height: 1).id("fine")
                }
                .padding(20)
            }
            .defaultScrollAnchor(.bottom)
            // Il testo arriva da un modello: apri solo link http/https/mailto.
            .environment(\.openURL, OpenURLAction { url in
                MarkdownInline.isSafeExternalLink(url) ? .systemAction : .discarded
            })
            .onScrollGeometryChange(for: ScrollState.self) { geometry in
                ScrollState(
                    offset: geometry.contentOffset.y,
                    atBottom: geometry.contentOffset.y + geometry.containerSize.height >= geometry.contentSize.height - 32
                )
            } action: { old, new in
                // Solo uno scorrimento dell'utente (non la crescita del testo) cambia il «segui in fondo».
                if old.offset != new.offset { followTail = new.atBottom }
            }
            .onChange(of: Self.contentSignature(conversation, active: isActive)) {
                if followTail { proxy.scrollTo("fine", anchor: .bottom) }
            }
            .overlay(alignment: .bottomTrailing) {
                if !followTail {
                    Button {
                        followTail = true
                        proxy.scrollTo("fine", anchor: .bottom)
                    } label: {
                        Label("Vai in fondo", systemImage: "arrow.down.to.line")
                    }
                    .controlSize(.small)
                    .padding(10)
                    .help("Torna in fondo e segui la risposta")
                }
            }
        }
    }

    /// Cambia quando arriva testo o un messaggio: fa scorrere in fondo chi ci sta già.
    static func contentSignature(_ conversation: Conversation, active: Bool) -> [Int] {
        [conversation.messages.count, conversation.messages.last?.text.count ?? 0, active ? 1 : 0]
    }

    private func emptyState(_ conversation: Conversation) -> some View {
        ContentUnavailableView {
            Label("Chiedi qualcosa su \(project.name)", systemImage: "bubble.left.and.text.bubble.right")
        } description: {
            Text("Claude Code lavora in \(ConversationStore.workspaceDescription(conversation.workspace)) in modalità «\(conversation.mode.label)». Le modifiche al codice si fanno di preferenza nel worktree di una Sessione.")
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 40)
    }

    // MARK: - Campo di scrittura

    private func composer(_ conversation: Conversation) -> some View {
        let reason = store.sendUnavailableReason(conversationID, project: project)
        let canSend = reason == nil && !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return HStack(alignment: .bottom, spacing: 8) {
            TextField("Scrivi a Claude…", text: $draft, axis: .vertical)
                .lineLimit(1...8)
                .textFieldStyle(.roundedBorder)
                .focused($composerFocused)
                .onSubmit { if canSend { send() } }
                .accessibilityLabel("Messaggio per Claude")
                .help("↩ o ⌘↩ invia, ⌥↩ va a capo")
            if isActive {
                Button(role: .destructive) {
                    store.stop(conversationID)
                } label: {
                    Label("Ferma", systemImage: "stop.fill")
                }
                .keyboardShortcut(.cancelAction)
                .help("Ferma Claude: SIGTERM a tutti i suoi processi, SIGKILL dopo 1,5 secondi. La risposta parziale resta, marcata «interrotto».")
                .accessibilityLabel("Ferma la risposta di Claude")
            } else {
                Button(action: send) {
                    Label("Invia", systemImage: "paperplane.fill")
                }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(!canSend)
                .help(reason ?? "Invia il messaggio a Claude (↩ o ⌘↩; ⌥↩ per andare a capo)")
                .accessibilityLabel("Invia il messaggio a Claude")
            }
        }
        .padding(12)
    }

    private func send() {
        let text = draft
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, !isActive else { return }
        draft = ""
        followTail = true
        Task {
            do {
                try await store.send(text, in: conversationID, project: project)
            } catch {
                // Il testo torna nel campo se il messaggio non è stato aggiunto.
                if draft.isEmpty { draft = text }
                // Worktree sparito: lo dice già l'avviso sopra il campo.
                if error as? ConversationStore.SendError != .workspaceMissing {
                    navigation.actionError = error.localizedDescription
                }
            }
        }
    }
}

// MARK: - Intestazione

/// Spazio di lavoro, modalità, detentore del blocco di scrittura, modello.
private struct ChatHeader: View {
    let conversation: Conversation
    let project: Project
    @Binding var confirmingMainWrite: Bool

    @Environment(ConversationStore.self) private var store
    @Environment(AgentStore.self) private var agents
    @Environment(SessionStore.self) private var sessions
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens
    @State private var showingPermissions = false

    @ViewBuilder
    private var controls: some View {
        workspaceMenu
        modeMenu
        permissionsButton
        lockLabel
    }

    private var details: some View {
        HStack(spacing: 6) {
            PermissionBadges(permissions: conversation.permissions)
            Text(modelText)
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .help("Modello e permission mode usati da Claude Code")
            chatMenu
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) { controls; Spacer(minLength: 4); details }
                VStack(alignment: .leading, spacing: 6) { HStack(spacing: 10) { controls }; details }
            }
            pathLine
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .font(.callout)
    }

    /// Il percorso effettivo del turno: la cartella passata al processo di Claude.
    private var pathLine: some View {
        let path = store.workingPath(of: conversation, project: project)
        return HStack(spacing: 4) {
            Image(systemName: conversation.workspace.isMain ? "folder" : "arrow.triangle.branch")
            Text(store.displayedPath(of: conversation, project: project))
                .font(.system(.caption, design: .monospaced))
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
            if conversation.workspaceLost {
                Text("· non esiste più")
                    .foregroundStyle(tokens.colors.danger.style())
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .help("Cartella in cui gira Claude in questo turno: \(path)")
        .accessibilityLabel("Cartella di lavoro: \(path)\(conversation.workspaceLost ? ", non esiste più" : "")")
    }

    /// Menu della chat: duplica, archivia, predefiniti del progetto, diagnostica.
    private var chatMenu: some View {
        Menu {
            Button("Duplica come nuova chat", systemImage: "plus.square.on.square") {
                if let copy = store.duplicate(conversation.id) { navigation.detail = .conversation(copy.id) }
            }
            Button(conversation.archived ? "Ripristina dall'archivio" : "Archivia", systemImage: "archivebox") {
                if conversation.archived { store.unarchive(conversation.id) } else { store.archive(conversation.id) }
            }
            Button("Usa i predefiniti del progetto", systemImage: "arrow.uturn.backward") {
                if let issue = store.applyProjectDefaults(to: conversation.id).first { navigation.actionError = issue }
            }
            .disabled(store.permissionDefaults.permissions(for: conversation.projectID) == conversation.permissions)
            .help("I predefiniti del progetto valgono solo per le chat nuove: questo li copia in questa chat")
            Divider()
            Button("Copia diagnostica", systemImage: "stethoscope") {
                guard let text = store.diagnostics(for: conversation.id, project: project) else { return }
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(text, forType: .string)
            }
            .help("Versioni, argomenti dell'ultimo turno, esito, ultime righe di stderr, spazio di lavoro e blocco di scrittura. Nessun token né variabile d'ambiente.")
        } label: {
            Label("Altro", systemImage: "ellipsis.circle")
                .labelStyle(.iconOnly)
        }
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Altre azioni della chat")
        .accessibilityLabel("Altre azioni della chat")
    }

    private var permissionsButton: some View {
        Button {
            showingPermissions = true
        } label: {
            Label("Permessi", systemImage: conversation.permissions.hasExtras ? "key.fill" : "key")
        }
        .fixedSize()
        .help("Permessi di questa chat: Bash, server MCP del progetto, strumenti MCP pre-approvati. Cambiarli ferma il turno in corso.")
        .accessibilityLabel("Permessi della chat\(conversation.permissions.hasExtras ? ": " + conversation.permissions.summary : ": nessun permesso extra")")
        .popover(isPresented: $showingPermissions, arrowEdge: .bottom) {
            ChatPermissionsPopover(conversation: conversation, isPresented: $showingPermissions)
        }
    }

    private var modelText: String {
        let model = conversation.model ?? (agents.chatSettings.model.isEmpty ? "modello predefinito" : agents.chatSettings.model)
        return "\(model) · --permission-mode \(conversation.mode.permissionMode)"
    }

    private var workspaceMenu: some View {
        Menu {
            ForEach(store.availableWorkspaces(for: project), id: \.self) { workspace in
                Button {
                    store.setWorkspace(workspace, for: conversation.id)
                } label: {
                    if workspace == conversation.workspace {
                        Label(title(workspace), systemImage: "checkmark")
                    } else {
                        Text(title(workspace))
                    }
                }
            }
        } label: {
            Label(conversation.workspace.label, systemImage: conversation.workspace.isMain ? "folder" : "arrow.triangle.branch")
        }
        .fixedSize()
        .help("Spazio di lavoro: la cartella in cui gira Claude (\(store.displayedPath(of: conversation, project: project))). Si può cambiare in qualunque momento: la conversazione continua.")
        .accessibilityLabel("Spazio di lavoro: \(conversation.workspace.label)")
    }

    private func title(_ workspace: ChatWorkspace) -> String {
        guard let id = workspace.sessionID else { return "Cartella principale" }
        let branch = sessions.session(id: id)?.branch ?? ""
        return "\(workspace.title ?? "Sessione") — \(branch)"
    }

    private var modeMenu: some View {
        Menu {
            ForEach(ChatMode.allCases) { mode in
                Button {
                    choose(mode)
                } label: {
                    if mode == conversation.mode {
                        Label(mode.label, systemImage: "checkmark")
                    } else {
                        Text(mode.writes && conversation.workspace.isMain ? "\(mode.label) (cartella principale)…" : mode.label)
                    }
                }
            }
        } label: {
            Label(conversation.mode.label, systemImage: conversation.mode.systemImage)
        }
        .fixedSize()
        .help(modeHelp)
        .accessibilityLabel("Modalità: \(conversation.mode.label)")
    }

    private var modeHelp: String {
        switch conversation.mode {
        case .readOnly: "Sola lettura: Claude legge i file (Read, Glob, Grep) e non può modificarli."
        case .plan: "Proponi: Claude prepara un piano senza modificare nulla."
        case .edit: conversation.workspace.isMain
            ? "Modifica: Claude modifica direttamente i file del progetto."
            : "Modifica: Claude modifica i file del worktree (Edit, Write), una chat alla volta."
        }
    }

    private func choose(_ mode: ChatMode) {
        if mode.writes && conversation.workspace.isMain {
            confirmingMainWrite = true
        } else {
            store.setMode(mode, for: conversation.id)
        }
    }

    @ViewBuilder
    private var lockLabel: some View {
        let holder = store.writeHolder(for: conversation, project: project)
        switch holder {
        case .chat(let id, _) where id == conversation.id:
            badge("Scrittura: questa chat", systemImage: "lock.fill", color: tokens.colors.warning)
        case .chat(let id, let title):
            Button {
                navigation.detail = .conversation(id)
            } label: {
                Label("Scrittura: chat «\(title)»", systemImage: "lock")
            }
            .buttonStyle(.link)
            .fixedSize()
            .help("La scrittura in questa cartella è dell'altra chat «\(title)» (clic per aprirla). Se invii in Modifica o con Bash, questo turno parte in sola lettura e lo dice; quando il blocco si libera, il turno successivo torna a scrivere da solo.")
            .accessibilityLabel("Scrittura occupata dalla chat \(title). Apri la chat")
        case .some(let holder):
            Menu {
                if case .chat(let id, let title) = holder {
                    Button("Vai alla chat «\(title)»") { navigation.detail = .conversation(id) }
                }
                if case .agentSession(let id, let title) = holder {
                    Button("Vai alla sessione «\(title)»") {
                        navigation.section = .sessions
                        navigation.detail = .session(id)
                    }
                }
                if case .terminal(let id, let title) = holder {
                    Button("Vai al terminale «\(title)»") { navigation.detail = .terminal(id) }
                }
                if conversation.mode.writes {
                    Button("Passa alla sola lettura") { store.setMode(.readOnly, for: conversation.id) }
                }
                if conversation.permissions.writes {
                    Button("Spegni Bash") {
                        var permissions = conversation.permissions
                        permissions.bash = .off
                        store.setPermissions(permissions, for: conversation.id)
                    }
                }
            } label: {
                Label(Self.lockText(holder), systemImage: "lock")
            }
            .fixedSize()
            .help("La scrittura in questa cartella è occupata \(holder.byDescription). Se invii in modalità Modifica o con Bash, il turno parte in sola lettura, senza Bash. Dal menu: vai a chi scrive o passa alla sola lettura.")
            .accessibilityLabel("Scrittura occupata \(holder.byDescription)")
        case .none:
            Label("Libero", systemImage: "lock.open")
                .foregroundStyle(.secondary)
                .help("Nessuna chat, sessione o terminale con un agente sta modificando questa cartella")
                .accessibilityLabel("Scrittura: libero")
        }
    }

    /// «In uso dalla sessione «…»», «In uso dal terminale «…»», «Scrittura: …».
    static func lockText(_ holder: WorkspaceEditLock.Holder) -> String {
        switch holder {
        case .agentSession(_, let title): "Scrittura: Sessione «\(title)»"
        case .terminal(_, let title): "Scrittura: terminale «\(title)»"
        case .chat(_, let title): "Scrittura: chat «\(title)»"
        }
    }

    private func badge(_ text: String, systemImage: String, color: ColorToken) -> some View {
        Label(text, systemImage: systemImage)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Capsule().fill(color.style(opacity: 0.2)))
            .help("Questa chat ha il permesso di scrittura per il turno in corso")
            .accessibilityLabel(text)
    }
}

extension WorkspaceEditLock.Holder {
    var isAgentSession: Bool {
        if case .agentSession = self { return true }
        return false
    }
}

// MARK: - Messaggi

private struct ChatActivityIndicator: View {
    let conversation: Conversation

    var body: some View {
        HStack(spacing: 6) {
            ProgressView().controlSize(.small)
            Text(text)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }

    private var text: String {
        if let last = conversation.messages.last, last.status == .streaming, let tool = last.tool {
            return "Claude usa \(tool.name)…"
        }
        return "Claude sta scrivendo…"
    }
}

private struct ChatMessageRow: View {
    let message: Conversation.Message
    let isLastFailure: Bool
    let retry: () -> Void
    let newSession: () -> Void
    let restartWithSummary: () -> Void

    @Environment(\.designTokens) private var tokens
    @Environment(AgentStore.self) private var agents

    var body: some View {
        switch message.role {
        case .user:
            VStack(alignment: .trailing, spacing: 4) {
                Text(message.text)
                    .textSelection(.enabled)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(tokens.colors.accent.style(opacity: 0.16), in: RoundedRectangle(cornerRadius: tokens.radii.md))
                caption
            }
            .frame(maxWidth: 640, alignment: .trailing)
            .frame(maxWidth: .infinity, alignment: .trailing)

        case .assistant:
            // Il «◇» finale (scritto da Claude) non sta nel corpo: va nel piede, a turno concluso.
            // Anche durante lo streaming la riga isolata resta fuori dal corpo: niente salti.
            let split = ChatEndMarker.split(message.text)
            VStack(alignment: .leading, spacing: 6) {
                // Durante lo streaming gli aggiornamenti arrivano al più ~30 volte al secondo.
                ForEach(Array(MarkdownBlockParser.parse(split.body).enumerated()), id: \.offset) { _, block in
                    MarkdownBlockView(block: block)
                }
                caption(endMarker: split.hasMarker && message.status != .streaming && !agents.chatSettings.hideEndMarker)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(tokens.colors.surfaceMuted.style(), in: RoundedRectangle(cornerRadius: tokens.radii.md))
            .frame(maxWidth: 720, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)

        case .tool:
            ToolRow(message: message)

        case .system:
            if let failure = message.failure {
                FailureBox(failure: failure, showActions: isLastFailure, retry: retry, newSession: newSession, restartWithSummary: restartWithSummary)
            } else {
                Label(message.text, systemImage: message.status == .interrupted ? "stop.circle" : "info.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .center)
            }
        }
    }

    private var caption: some View { caption(endMarker: false) }

    private func caption(endMarker: Bool) -> some View {
        let status: String? = switch message.status {
        case .streaming: "in scrittura"
        case .interrupted: "interrotto"
        case .error: "errore"
        case .complete: nil
        }
        return HStack(spacing: 4) {
            Text([message.role.label, DateText.time(message.date), status].compactMap { $0 }.joined(separator: " · "))
            if endMarker {
                Text(ChatEndMarker.glyph)
                    .foregroundStyle(.tertiary)
                    .help("Marcatore di fine risposta inserito da Claude (da ~/.claude/CLAUDE.md)")
                    .accessibilityLabel("Marcatore di fine risposta")
            }
        }
        .font(.caption2)
        .foregroundStyle(message.status == .interrupted ? AnyShapeStyle(tokens.colors.warning.style()) : AnyShapeStyle(.secondary))
    }
}

/// Strumento: una riga compatta, risultato espandibile in monospazio.
private struct ToolRow: View {
    let message: Conversation.Message

    @Environment(\.designTokens) private var tokens

    private var tool: Conversation.Message.Tool? { message.tool }

    var body: some View {
        if let preview = tool?.resultPreview, !preview.isEmpty {
            DisclosureGroup {
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(preview)
                        .font(.system(.caption, design: .monospaced))
                        .textSelection(.enabled)
                        .padding(8)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(tokens.colors.surfaceMuted.style(), in: RoundedRectangle(cornerRadius: tokens.radii.sm))
            } label: {
                line
            }
            .frame(maxWidth: 720, alignment: .leading)
        } else {
            line.frame(maxWidth: 720, alignment: .leading)
        }
    }

    private var line: some View {
        HStack(spacing: 6) {
            Image(systemName: icon).foregroundStyle(.secondary)
            Text(tool?.summary.isEmpty == false ? "\(tool?.name ?? "") · \(tool?.summary ?? "")" : tool?.name ?? "Strumento")
                .font(.system(.caption, design: .monospaced))
                .lineLimit(1)
                .truncationMode(.middle)
            statusView
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Strumento \(tool?.name ?? ""), \(tool?.summary ?? ""), \(statusText)")
    }

    @ViewBuilder
    private var statusView: some View {
        if let denial = tool?.denial {
            Label(denial == .denied ? "negato" : "non disponibile", systemImage: "hand.raised.fill")
                .labelStyle(.titleAndIcon)
                .font(.caption2)
                .foregroundStyle(tokens.colors.warning.style())
                .help(denial == .denied ? "Claude Code ha negato lo strumento: manca il permesso" : "Lo strumento non esiste in questa sessione")
        } else {
            plainStatusView
        }
    }

    @ViewBuilder
    private var plainStatusView: some View {
        switch message.status {
        case .streaming: ProgressView().controlSize(.mini)
        case .complete: Image(systemName: "checkmark").foregroundStyle(tokens.colors.success.style()).font(.caption2)
        case .error: Image(systemName: "xmark").foregroundStyle(tokens.colors.danger.style()).font(.caption2)
        case .interrupted: Text("interrotto").font(.caption2).foregroundStyle(.secondary)
        }
    }

    private var statusText: String {
        if let denial = tool?.denial { return denial == .denied ? "negato" : "non disponibile" }
        return switch message.status {
        case .streaming: "in corso"
        case .complete: "ok"
        case .error: "errore"
        case .interrupted: "interrotto"
        }
    }

    private var icon: String {
        switch tool?.name {
        case "Read": "doc.text"
        case "Glob": "folder"
        case "Grep": "magnifyingglass"
        case "Bash": "terminal"
        case "Edit", "Write", "MultiEdit", "NotebookEdit": "pencil"
        case "WebFetch", "WebSearch": "globe"
        default: "wrench.and.screwdriver"
        }
    }
}

/// Errore del turno: ultime righe utili, suggerimento e l'azione che ha senso per il tipo
/// (Riprova, Nuova sessione, Riparti con un riassunto, Impostazioni › Agenti o › Chat).
private struct FailureBox: View {
    let failure: Conversation.Message.Failure
    let showActions: Bool
    let retry: () -> Void
    let newSession: () -> Void
    let restartWithSummary: () -> Void

    @Environment(\.designTokens) private var tokens

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("Claude non ha completato la risposta", systemImage: "xmark.octagon.fill")
                .foregroundStyle(tokens.colors.danger.style())
                .font(.callout.weight(.semibold))
            Text(failure.lines.joined(separator: "\n"))
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(RoundedRectangle(cornerRadius: tokens.radii.sm).fill(tokens.colors.danger.style(opacity: 0.12)))
            if let hint = failure.hint {
                Label(hint, systemImage: "lightbulb")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Suggerimento: \(hint)")
            }
            if showActions {
                HStack {
                    if failure.kind == .sessionNotFound {
                        Button(action: restartWithSummary) { Label("Riparti con un riassunto", systemImage: "text.badge.plus") }
                            .help("Nuova sessione di Claude: davanti all'ultimo messaggio Cortex mette un riassunto degli ultimi scambi (costruito qui, senza modello)")
                        Button(action: newSession) { Label("Nuova sessione", systemImage: "plus.bubble") }
                            .help("Riparte con una nuova sessione di Claude (senza contesto) e rilancia l'ultimo messaggio; la cronologia resta visibile")
                    } else if failure.kind != .workspaceMissing {
                        Button(action: retry) { Label("Riprova", systemImage: "arrow.clockwise") }
                            .help("Rilancia l'ultimo messaggio, senza ripeterlo nella cronologia")
                    }
                    switch failure.kind {
                    case .claudeNotFound, .launch, .notAuthenticated:
                        OpenSettingsButton(tab: .agents, title: "Impostazioni › Agenti")
                            .help("Eseguibile e variabili d'ambiente di Claude Code")
                    case .stderrOnly:
                        OpenSettingsButton(tab: .chat, title: "Impostazioni › Chat")
                            .help("Modello e argomenti extra della chat")
                    default:
                        EmptyView()
                    }
                }
                .controlSize(.small)
            }
        }
        .frame(maxWidth: 720, alignment: .leading)
        .accessibilityElement(children: .contain)
    }
}

// MARK: - Avvisi sopra il campo

/// Il worktree non c'è più: l'invio è bloccato finché l'utente non sceglie dove lavorare.
/// La chat non cambia cartella da sola.
private struct WorkspaceLostBanner: View {
    let conversation: Conversation
    let project: Project

    @Environment(ConversationStore.self) private var store
    @Environment(SessionStore.self) private var sessions
    @Environment(\.designTokens) private var tokens

    var body: some View {
        let others = store.availableWorkspaces(for: project).filter { !$0.isMain && $0.sessionID != conversation.workspace.sessionID }
        VStack(alignment: .leading, spacing: 6) {
            Label(store.workspaceIssue(of: conversation) ?? "Il worktree di questa chat non esiste più.", systemImage: "exclamationmark.triangle.fill")
                .foregroundStyle(tokens.colors.warning.style())
                .fixedSize(horizontal: false, vertical: true)
            Text("L'invio è bloccato: scegli dove deve lavorare Claude. La conversazione continua.")
                .font(.caption)
                .foregroundStyle(.secondary)
            HStack {
                Button("Passa alla cartella principale (sola lettura)") {
                    store.setWorkspace(.main, for: conversation.id)
                }
                .help("Claude lavora in \(project.abbreviatedPath), in sola lettura e senza Bash")
                Menu("Scegli un altro worktree") {
                    ForEach(others, id: \.self) { workspace in
                        Button("\(workspace.title ?? "Sessione") — \(workspace.sessionID.flatMap { sessions.session(id: $0)?.branch } ?? "")") {
                            store.setWorkspace(workspace, for: conversation.id)
                        }
                    }
                }
                .fixedSize()
                .disabled(others.isEmpty)
                .help(others.isEmpty ? "Nessun'altra Sessione aperta in questo progetto" : "Il worktree di un'altra Sessione aperta")
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(tokens.colors.warning.style(opacity: 0.08))
        .accessibilityElement(children: .contain)
    }
}

/// Nessun evento dallo stream da più del timeout: «Ferma» o «Continua ad aspettare». Cortex
/// non uccide nulla da solo.
private struct StalledBanner: View {
    let conversationID: UUID

    @Environment(ConversationStore.self) private var store
    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(spacing: 8) {
            Label(store.inactivityText, systemImage: "hourglass")
                .foregroundStyle(tokens.colors.warning.style())
            Spacer(minLength: 4)
            Button(role: .destructive) {
                store.stop(conversationID)
            } label: {
                Label("Ferma", systemImage: "stop.fill")
            }
            Button("Continua ad aspettare") { store.continueWaiting(conversationID) }
                .help("Nasconde l'avviso e riarma il timer di inattività")
        }
        .controlSize(.small)
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(tokens.colors.warning.style(opacity: 0.08))
        .accessibilityElement(children: .contain)
    }
}
