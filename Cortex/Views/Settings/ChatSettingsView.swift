import SwiftUI

/// Impostazioni › Chat: modalità delle nuove chat (solo opzioni sicure), modello, argomenti
/// extra, marcatore «◇», permessi predefiniti per progetto.
struct ChatSettingsView: View {
    @Environment(AgentStore.self) private var agents
    @Environment(\.designTokens) private var tokens

    @State private var mode: ChatMode = .readOnly
    @State private var model = ""
    @State private var extraText = ""
    @State private var hideEndMarker = false
    @State private var inactivityTimeout = ChatSettings.defaultInactivityTimeout
    @State private var loaded = false

    private var draft: ChatSettings {
        ChatSettings(defaultMode: mode, model: model.trimmingCharacters(in: .whitespaces), extraArguments: AgentProvider.parseArguments(extraText), hideEndMarker: hideEndMarker, inactivityTimeout: inactivityTimeout)
    }

    var body: some View {
        Form {
            Section {
                Picker("Modalità delle nuove chat", selection: $mode) {
                    ForEach(ChatMode.allCases) { mode in
                        Text("\(mode.label) — --permission-mode \(mode.permissionMode)").tag(mode)
                    }
                }
                if mode == .edit {
                    Label("Modifica usa acceptEdits: Claude modifica i file dello spazio di lavoro senza chiedere. Vale per le chat nuove sui worktree; sulla cartella principale la scrittura si attiva solo dalla chat, con una conferma, perché modifica direttamente i file del progetto.", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(tokens.colors.warning.style())
                        .font(.caption)
                        .fixedSize(horizontal: false, vertical: true)
                }
                TextField("Modello", text: $model, prompt: Text("vuoto = predefinito di Claude Code"))
                    .font(.system(.body, design: .monospaced))
                    .help("Passato come --model (es. sonnet, opus)")
                VStack(alignment: .leading, spacing: 4) {
                    Text("Argomenti extra (uno per riga)")
                    TextEditor(text: $extraText)
                        .font(.system(.body, design: .monospaced))
                        .frame(minHeight: 54, maxHeight: 110)
                        .scrollContentBackground(.hidden)
                        .padding(4)
                        .background(RoundedRectangle(cornerRadius: 5).fill(Color(nsColor: .textBackgroundColor)))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(.separator))
                        .accessibilityLabel("Argomenti extra per Claude Code, uno per riga")
                }
                Stepper(value: $inactivityTimeout, in: ChatSettings.inactivityRange, step: 30) {
                    LabeledContent("Avviso di inattività", value: "dopo \(ChatSettings.durationText(seconds: inactivityTimeout)) senza eventi")
                }
                .help("Se Claude Code non scrive nulla per questo tempo, il turno mostra «Nessuna risposta» con «Ferma» e «Continua ad aspettare». Non ferma nulla da solo.")
                Toggle("Nascondi il marcatore «◇» di fine risposta", isOn: $hideEndMarker)
                    .help("Claude chiude le risposte con «◇» perché lo chiede ~/.claude/CLAUDE.md: di default compare discreto accanto all'orario, mai nel testo")
                ForEach(draft.issues, id: \.self) { issue in
                    Label(issue, systemImage: "exclamationmark.octagon.fill")
                        .foregroundStyle(tokens.colors.danger.style())
                        .font(.caption)
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Button("Ripristina predefiniti") { load(ChatSettings()) }
                        .disabled(draft == ChatSettings())
                    Spacer()
                    Button("Annulla modifiche") { load(agents.chatSettings) }
                        .disabled(draft == agents.chatSettings)
                    Button("Salva") { agents.updateChatSettings(draft) }
                        .disabled(draft == agents.chatSettings || !draft.issues.isEmpty)
                        .help(draft.issues.isEmpty ? "Salva le impostazioni della chat" : "Correggi prima gli argomenti")
                }
            } footer: {
                Text("La chat usa l'eseguibile e le variabili d'ambiente di Claude Code da Impostazioni › Agenti. Sola lettura: modalità default con i soli Read, Glob e Grep. Proponi: modalità plan, senza strumenti di modifica. Modifica: acceptEdits con Edit e Write, una chat alla volta per cartella. Mai bypassPermissions: i flag che saltano i permessi e quelli gestiti da Cortex (sessione, modalità, strumenti) sono rifiutati.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ProjectPermissionDefaultsSection()
        }
        .formStyle(.grouped)
        .frame(width: 600)
        .fixedSize(horizontal: false, vertical: true)
        .onAppear { if !loaded { load(agents.chatSettings) } }
    }

    private func load(_ settings: ChatSettings) {
        loaded = true
        mode = settings.defaultMode
        model = settings.model
        extraText = AgentProvider.argumentsText(settings.extraArguments)
        hideEndMarker = settings.hideEndMarker
        inactivityTimeout = settings.inactivityTimeout
    }
}

/// «Permessi predefiniti del progetto»: copiati in ogni chat nuova del progetto scelto.
private struct ProjectPermissionDefaultsSection: View {
    @Environment(ProjectStore.self) private var projects
    @Environment(ConversationStore.self) private var conversations
    @Environment(\.designTokens) private var tokens

    @State private var projectID: UUID?
    @State private var draft = ChatPermissions.safe

    private var saved: ChatPermissions {
        projectID.map { conversations.permissionDefaults.permissions(for: $0) } ?? .safe
    }

    var body: some View {
        Section {
            if projects.projects.isEmpty {
                Text("Nessun progetto: aggiungine uno dalla barra laterale.")
                    .foregroundStyle(.secondary)
            } else {
                Picker("Progetto", selection: $projectID) {
                    ForEach(projects.projects) { project in
                        Text(project.name).tag(Optional(project.id))
                    }
                }
                ChatPermissionsEditor(permissions: $draft)
                if let warning = conversations.permissionDefaults.warning {
                    Label(warning, systemImage: "exclamationmark.triangle")
                        .font(.caption)
                        .foregroundStyle(tokens.colors.warning.style())
                        .fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Button("Ripristina sicuri") { draft = .safe }
                        .disabled(draft == .safe)
                    Spacer()
                    Button("Annulla modifiche") { draft = saved }
                        .disabled(draft == saved)
                    Button("Salva") {
                        if let projectID { conversations.permissionDefaults.set(draft, for: projectID) }
                    }
                    .disabled(projectID == nil || draft == saved || !draft.issues.isEmpty)
                    .help(draft.issues.isEmpty ? "Salva i predefiniti del progetto" : "Correggi prima le regole: \(draft.issues.joined(separator: " "))")
                }
            }
        } header: {
            Text("Permessi predefiniti del progetto")
        } footer: {
            Text("Una chat nuova copia i permessi del suo progetto al momento della creazione, poi è indipendente (si cambiano dal pulsante «Permessi» della chat). Con Bash la chat prende il blocco di scrittura della cartella come la modalità Modifica. Mai Bash(*) come regola né flag che saltano i permessi.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .onAppear {
            if projectID == nil { projectID = projects.projects.first?.id }
            draft = saved
        }
        .onChange(of: projectID) { draft = saved }
    }
}
