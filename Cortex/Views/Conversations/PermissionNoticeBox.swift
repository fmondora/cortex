import SwiftUI

/// Menu «Permessi» dell'intestazione: bozza dei permessi della chat, applicata in un colpo solo
/// (cambiarli ferma il turno in corso, come modalità e spazio di lavoro).
struct ChatPermissionsPopover: View {
    let conversation: Conversation
    @Binding var isPresented: Bool

    @Environment(ConversationStore.self) private var store
    @State private var draft = ChatPermissions.safe
    @State private var loaded = false

    var body: some View {
        let defaults = store.permissionDefaults.permissions(for: conversation.projectID)
        VStack(alignment: .leading, spacing: 12) {
            Text("Permessi di questa chat")
                .font(.headline)
            ChatPermissionsEditor(permissions: $draft)
            if store.isActive(conversation.id), draft != conversation.permissions {
                Label("Applicare ferma il turno in corso.", systemImage: "stop.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            HStack {
                Button("Usa i predefiniti del progetto") { draft = defaults }
                    .disabled(draft == defaults)
                    .help("Copia i permessi predefiniti del progetto (Impostazioni › Chat) in questa bozza")
                Spacer()
                Button("Annulla") { isPresented = false }
                    .keyboardShortcut(.cancelAction)
                Button("Applica") {
                    if store.setPermissions(draft, for: conversation.id).isEmpty { isPresented = false }
                }
                .keyboardShortcut(.defaultAction)
                .disabled(draft == conversation.permissions || !draft.issues.isEmpty)
                .help(draft.issues.isEmpty ? "Applica i permessi a questa chat" : "Correggi prima le regole")
            }
        }
        .padding(16)
        .frame(width: 460)
        .onAppear {
            guard !loaded else { return }
            loaded = true
            draft = conversation.permissions
        }
    }
}

/// Riquadro inline sotto la risposta: cosa Claude non ha potuto usare e come consentirlo.
struct PermissionNoticeBox: View {
    let messageID: UUID
    let notice: PermissionNotice
    let conversation: Conversation
    let project: Project

    @Environment(ConversationStore.self) private var store
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens

    /// Regole modificate dall'utente prima di confermare, per rifiuto.
    @State private var editedRules: [String: String] = [:]
    @State private var pendingProject: [ConversationStore.PermissionGrant]?
    @State private var confirmingProjectServers: [ConversationStore.PermissionGrant]?
    @State private var confirmingMainWrite = false

    private struct Row: Identifiable {
        let denial: ChatPermissionDenial
        let suggestion: ChatPermissionSuggestion
        let granted: Bool
        var id: String { denial.id }
    }

    private var rows: [Row] {
        let suggestions = store.suggestions(for: notice, in: conversation, project: project)
        return zip(notice.denials, suggestions).map { denial, suggestion in
            Row(denial: denial, suggestion: suggestion, granted: Self.isGranted(denial, added: notice.added))
        }
    }

    /// Il rifiuto è coperto da qualcosa già aggiunto da questo riquadro.
    static func isGranted(_ denial: ChatPermissionDenial, added: [String]) -> Bool {
        added.contains { item in
            if item == ConversationStore.PermissionGrant.projectServers.label { return denial.kind == .unavailable && denial.toolName.hasPrefix("mcp__") }
            if item == ConversationStore.PermissionGrant.editMode.label { return denial.isFileEdit }
            if ChatPermissionRule.isBash(item) { return denial.toolName == "Bash" && ChatPermissionRule.bashRule(item, covers: denial.detail) }
            if ChatPermissionRule.isMCP(item) { return ChatPermissionRule.mcpRule(item, covers: denial.toolName) }
            return false
        }
    }

    /// Nessun messaggio dell'utente dopo il riquadro: «Rimanda» ha senso.
    private var isLatest: Bool {
        guard let index = conversation.messages.firstIndex(where: { $0.id == messageID }) else { return false }
        return !conversation.messages[(index + 1)...].contains { $0.role == .user }
    }

    var body: some View {
        if notice.state == .dismissed {
            Label("Permessi negati: \(notice.denials.map(\.title).joined(separator: ", ")) (ignorato)", systemImage: "hand.raised")
                .font(.caption)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .center)
        } else {
            box
        }
    }

    private var box: some View {
        let rows = rows
        let pendingRules = rows.filter { !$0.granted }.compactMap { row in row.suggestion.rule.map { (row, rule(for: row, default: $0)) } }
        return VStack(alignment: .leading, spacing: 8) {
            Label(rows.count == 1 ? "Claude non ha potuto usare:" : "Claude non ha potuto usare (\(rows.count)):", systemImage: "hand.raised.fill")
                .font(.callout.weight(.semibold))
                .foregroundStyle(tokens.colors.warning.style())
            ForEach(rows) { row in
                rowView(row)
            }
            if pendingRules.count > 1, notice.state != .resent {
                let grants = pendingRules.map { ConversationStore.PermissionGrant.rule($0.1) }
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Button("Consenti tutti (\(grants.count))") { grant(grants) }
                            .disabled(grants.contains { ChatPermissionRule.issue($0.label) != nil })
                        Button("Consenti tutti nel progetto…") { pendingProject = grants }
                            .disabled(grants.contains { ChatPermissionRule.issue($0.label) != nil })
                    }
                    Text("Aggiunge: \(grants.map(\.label).joined(separator: ", "))")
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }
            footer
        }
        .controlSize(.small)
        .padding(10)
        .background(RoundedRectangle(cornerRadius: tokens.radii.md).fill(tokens.colors.warning.style(opacity: 0.10)))
        .frame(maxWidth: 720, alignment: .leading)
        .accessibilityElement(children: .contain)
        .confirmationDialog("Aggiungere ai predefiniti del progetto?", isPresented: presenting($pendingProject), titleVisibility: .visible, presenting: pendingProject) { grants in
            Button("Consenti nel progetto") { grant(grants, inProject: true) }
            Button("Annulla", role: .cancel) {}
        } message: { grants in
            Text("Le nuove chat di \(project.name) partiranno con: \(grants.map(\.label).joined(separator: ", ")). Vale anche per questa chat. Si modifica in Impostazioni › Chat.")
        }
        .confirmationDialog(ChatPermissionTexts.projectServersConfirmTitle, isPresented: presenting($confirmingProjectServers), titleVisibility: .visible, presenting: confirmingProjectServers) { grants in
            Button("Carica le impostazioni del progetto", role: .destructive) { grant(grants) }
            Button("Annulla", role: .cancel) {}
        } message: { _ in
            Text(ChatPermissionTexts.projectServersConfirmMessage)
        }
        .confirmationDialog("Attivare la scrittura sulla cartella principale?", isPresented: $confirmingMainWrite, titleVisibility: .visible) {
            Button("Attiva la scrittura", role: .destructive) { grant([.editMode]) }
            Button("Annulla", role: .cancel) {}
        } message: {
            Text("Claude modifica direttamente i file del progetto in \(project.abbreviatedPath), senza worktree né revisione. Per lavorare in sicurezza scegli il worktree di una Sessione come spazio di lavoro.")
        }
    }

    @ViewBuilder
    private func rowView(_ row: Row) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(row.denial.title)
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
                .lineLimit(2)
                .truncationMode(.middle)
            if row.granted {
                Label("Consentito", systemImage: "checkmark.circle.fill")
                    .font(.caption)
                    .foregroundStyle(tokens.colors.success.style())
            } else if notice.state != .resent {
                actions(row)
            }
        }
    }

    @ViewBuilder
    private func actions(_ row: Row) -> some View {
        switch row.suggestion {
        case .rule(let proposed, let alternative, let note):
            let rule = rule(for: row, default: proposed)
            let issue = ChatPermissionRule.issue(rule)
            let tool = row.denial.toolName == "Bash" ? "Bash" : row.denial.toolName
            if row.denial.toolName == "Bash" {
                TextField("Regola", text: ruleBinding(row, default: proposed))
                    .font(.system(.caption, design: .monospaced))
                    .textFieldStyle(.roundedBorder)
                    .accessibilityLabel("Regola da aggiungere, modificabile")
            } else {
                Text("Regola: \(rule)")
                    .font(.system(.caption, design: .monospaced))
                    .foregroundStyle(.secondary)
            }
            if let issue {
                Label(issue, systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(tokens.colors.danger.style())
            }
            HStack {
                Button("Consenti \(tool) in questa chat") { grant([.rule(rule)]) }
                    .disabled(issue != nil)
                    .help("Aggiunge \(rule) ai permessi di questa chat")
                if let alternative {
                    Button("Consenti tutto il server") { grant([.rule(alternative)]) }
                        .help("Aggiunge \(alternative): tutti gli strumenti del server")
                }
                Button("Consenti nel progetto…") { pendingProject = [.rule(rule)] }
                    .disabled(issue != nil)
                    .help("Aggiunge \(rule) anche ai predefiniti del progetto, con conferma")
            }
            if let note { caption(note) }

        case .enableProjectServers(let server):
            caption("\(server) arriva dalle impostazioni del progetto, che in questa chat non sono caricate.")
            HStack {
                Button("Abilita server MCP del progetto in questa chat…") { confirmingProjectServers = [.projectServers] }
            }

        case .switchToEdit:
            caption(conversation.workspace.isMain
                ? "In questa modalità Claude non modifica i file. Sulla cartella principale la scrittura richiede una conferma."
                : "In questa modalità Claude non modifica i file del worktree.")
            Button(conversation.workspace.isMain ? "Passa a Modifica…" : "Passa a Modifica") {
                if conversation.workspace.isMain { confirmingMainWrite = true } else { grant([.editMode]) }
            }

        case .alreadyAllowed(let text):
            caption(text)
            // Il server è diventato noto in questo turno: lo si fissa come regola e si rimanda.
            if let server = ChatPermissionRule.mcpServer(ofTool: row.denial.toolName), isLatest {
                Button {
                    grant([.rule(server)])
                    Task { await store.resendAfterGrant(notice: messageID, in: conversation.id, project: project) }
                } label: {
                    Label("Rimanda l'ultimo messaggio", systemImage: "arrow.clockwise")
                }
                .disabled(store.isActive(conversation.id))
                .help("Aggiunge \(server) alle regole della chat e rilancia l'ultimo messaggio")
            }

        case .explain(let text):
            caption(text)
        }
    }

    @ViewBuilder
    private var footer: some View {
        switch notice.state {
        case .pending:
            Button("Ignora") { store.dismissNotice(messageID, in: conversation.id) }
                .help("Chiudi il riquadro senza consentire nulla")
        case .allowed:
            caption("Aggiunto: \(notice.added.joined(separator: ", ")).")
            HStack {
                if isLatest {
                    Button {
                        Task { await store.resendAfterGrant(notice: messageID, in: conversation.id, project: project) }
                    } label: {
                        Label("Rimanda l'ultimo messaggio", systemImage: "arrow.clockwise")
                    }
                    .disabled(store.isActive(conversation.id))
                    .help("Rilancia l'ultimo messaggio nella stessa conversazione, senza ripeterlo nella cronologia")
                }
                Button("Ignora") { store.dismissNotice(messageID, in: conversation.id) }
            }
        case .resent:
            caption("Aggiunto: \(notice.added.joined(separator: ", ")). Messaggio rimandato.")
        case .dismissed:
            EmptyView()
        }
    }

    private func rule(for row: Row, default proposed: String) -> String {
        (editedRules[row.id] ?? proposed).trimmingCharacters(in: .whitespaces)
    }

    private func ruleBinding(_ row: Row, default proposed: String) -> Binding<String> {
        Binding { editedRules[row.id] ?? proposed } set: { editedRules[row.id] = $0 }
    }

    private func grant(_ grants: [ConversationStore.PermissionGrant], inProject: Bool = false) {
        let issues = store.grant(grants, notice: messageID, in: conversation.id, inProject: inProject)
        if let first = issues.first { navigation.actionError = first }
    }

    private func caption(_ text: String) -> some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func presenting<T>(_ value: Binding<T?>) -> Binding<Bool> {
        Binding { value.wrappedValue != nil } set: { if !$0 { value.wrappedValue = nil } }
    }
}
