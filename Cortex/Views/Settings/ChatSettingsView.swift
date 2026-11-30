import SwiftUI

/// Impostazioni › Chat: modalità delle nuove chat (solo opzioni sicure), modello, argomenti extra.
struct ChatSettingsView: View {
    @Environment(AgentStore.self) private var agents
    @Environment(\.designTokens) private var tokens

    @State private var mode: ChatMode = .readOnly
    @State private var model = ""
    @State private var extraText = ""
    @State private var loaded = false

    private var draft: ChatSettings {
        ChatSettings(defaultMode: mode, model: model.trimmingCharacters(in: .whitespaces), extraArguments: AgentProvider.parseArguments(extraText))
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
    }
}
