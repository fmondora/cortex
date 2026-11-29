import SwiftUI

/// Impostazioni › Agenti: rilevamento (PATH, versioni) e comandi di ogni provider.
struct AgentSettingsView: View {
    @Environment(AgentStore.self) private var agents

    var body: some View {
        Form {
            Section {
                HStack(alignment: .firstTextBaseline) {
                    Text(pathText)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if agents.isDetecting { ProgressView().controlSize(.small) }
                    Button("Rileva di nuovo") { Task { await agents.redetect() } }
                        .disabled(agents.isDetecting)
                        .help("Rilegge il PATH dalla login shell e cerca di nuovo gli agenti")
                }
                if let error = agents.lastError {
                    Label(error, systemImage: "exclamationmark.triangle").foregroundStyle(.orange).font(.caption)
                }
            } footer: {
                Text("Ogni argomento su una riga, così com'è (gli spazi restano dentro l'argomento): nessuna shell interpreta il comando. Segnaposto: {prompt} e {worktree}. Gli argomenti per continuare servono ai messaggi di seguito nella sessione: riprendono l'ultima conversazione dell'agente nel worktree (vuoti = niente messaggi di seguito). L'agente parte nel worktree della sessione con stdin chiuso, con l'ambiente di Cortex più le variabili del provider (che hanno la precedenza). Codex e Qwen usano un modello locale di Ollama: per cambiarlo modifica l'argomento dopo -m.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(agents.providers) { provider in
                ProviderEditor(provider: provider)
                    .id(provider)
            }
        }
        .formStyle(.grouped)
        .frame(width: 600, height: 620)
        .task { agents.detectIfNeeded() }
    }

    private var pathText: String {
        switch agents.pathSource {
        case .loginShell(let shell): "PATH letto dalla login shell (\(shell)): \(agents.searchPath ?? "")"
        case .fallback: "La login shell non ha risposto: PATH di riserva \(agents.searchPath ?? "")"
        case nil: "Rilevamento non ancora eseguito."
        }
    }
}

/// Un provider: stato del rilevamento e comando modificabile (si applica con «Salva»).
private struct ProviderEditor: View {
    let provider: AgentProvider

    @Environment(AgentStore.self) private var agents
    @Environment(\.designTokens) private var tokens
    @State private var name = ""
    @State private var executable = ""
    @State private var argumentsText = ""
    @State private var continueText = ""
    @State private var environmentRows: [AgentEnvironment.Row] = []
    /// Righe sensibili di cui l'utente ha chiesto di vedere il valore.
    @State private var revealed: Set<UUID> = []
    @State private var loaded = false

    private var draft: AgentProvider {
        var draft = provider
        draft.name = name.trimmingCharacters(in: .whitespaces).isEmpty ? provider.name : name.trimmingCharacters(in: .whitespaces)
        draft.executable = executable.trimmingCharacters(in: .whitespaces)
        draft.arguments = AgentProvider.parseArguments(argumentsText)
        draft.continueArguments = AgentProvider.parseArguments(continueText)
        draft.environment = environmentValidation.environment
        return draft
    }

    private var environmentValidation: (environment: [String: String], issues: [String]) {
        AgentEnvironment.validate(environmentRows)
    }

    /// Anche una riga vuota aggiunta e non ancora riempita è una modifica da poter annullare.
    private var hasChanges: Bool {
        draft != provider
            || environmentRows.map { [$0.name, $0.value] } != AgentEnvironment.rows(provider.environment).map { [$0.name, $0.value] }
    }

    var body: some View {
        Section {
            if provider.kind == .custom {
                TextField("Nome", text: $name)
            }
            TextField("Eseguibile", text: $executable, prompt: Text("nome nel PATH o percorso assoluto"))
                .font(.system(.body, design: .monospaced))
            VStack(alignment: .leading, spacing: 4) {
                Text("Argomenti (uno per riga)")
                editor($argumentsText, label: "Argomenti, uno per riga")
            }
            VStack(alignment: .leading, spacing: 4) {
                Text("Argomenti per continuare (uno per riga)")
                editor($continueText, label: "Argomenti per continuare la conversazione, uno per riga")
            }
            environmentEditor
            let dangerous = draft.dangerousArguments
            if !dangerous.isEmpty {
                Label("Attenzione: \(dangerous.joined(separator: " ")) salta le conferme o la sandbox. L'agente potrà modificare file ed eseguire comandi senza chiedere, anche fuori dal worktree.", systemImage: "exclamationmark.octagon.fill")
                    .foregroundStyle(tokens.colors.danger.style())
                    .font(.callout.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Avviso di sicurezza: \(dangerous.joined(separator: " ")) salta le conferme o la sandbox")
            }
            ForEach(draft.configurationIssues + environmentValidation.issues, id: \.self) { issue in
                Label(issue, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .font(.caption)
            }
            HStack {
                Button("Ripristina predefiniti") { agents.resetToDefault(provider.kind); load(.defaults(for: provider.kind)) }
                    .disabled(provider.isDefault && !hasChanges)
                Spacer()
                Button("Annulla modifiche") { load(provider) }
                    .disabled(!hasChanges)
                Button("Salva") { agents.update(draft); load(draft) }
                    .disabled(draft == provider || !environmentValidation.issues.isEmpty)
                    .help(environmentValidation.issues.isEmpty ? "Salva il comando" : "Correggi prima le variabili d'ambiente")
            }
        } header: {
            HStack {
                Text(provider.name)
                Spacer()
                Text(detectionText)
                    .font(.caption)
                    .foregroundStyle(agents.detection(for: provider.kind)?.isAvailable == true ? .secondary : .tertiary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .help(agents.detection(for: provider.kind)?.path ?? detectionText)
            }
        }
        .onAppear { if !loaded { load(provider) } }
    }

    /// Variabili d'ambiente: nome e valore, aggiungi e rimuovi. I valori dei nomi sensibili
    /// (KEY, TOKEN, SECRET, PASSWORD) sono puntini finché non si chiede di mostrarli.
    private var environmentEditor: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text("Variabili d'ambiente")
                Spacer()
                Button {
                    environmentRows.append(.init(name: "", value: ""))
                } label: {
                    Label("Aggiungi variabile", systemImage: "plus")
                }
                .controlSize(.small)
                .help("Aggiunge una variabile d'ambiente per questo agente")
            }
            if environmentRows.isEmpty {
                Text("Nessuna: l'agente eredita l'ambiente di Cortex.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            ForEach($environmentRows) { $row in
                environmentRow($row)
            }
        }
    }

    private func environmentRow(_ row: Binding<AgentEnvironment.Row>) -> some View {
        let id = row.wrappedValue.id
        let name = row.wrappedValue.name.trimmingCharacters(in: .whitespaces)
        let sensitive = AgentEnvironment.isSensitive(name)
        let shown = !sensitive || revealed.contains(id)
        let label = name.isEmpty ? "variabile senza nome" : name
        return HStack(spacing: 6) {
            TextField("NOME", text: row.name)
                .frame(width: 190)
                .accessibilityLabel("Nome della variabile")
            Text("=").foregroundStyle(.secondary)
            Group {
                if shown {
                    TextField("valore", text: row.value)
                } else {
                    SecureField("valore", text: row.value)
                }
            }
            .accessibilityLabel("Valore di \(label)")
            if sensitive {
                Button {
                    if revealed.contains(id) { revealed.remove(id) } else { revealed.insert(id) }
                } label: {
                    Image(systemName: shown ? "eye.slash" : "eye")
                }
                .buttonStyle(.borderless)
                .help(shown ? "Nascondi il valore" : "Mostra il valore")
                .accessibilityLabel(shown ? "Nascondi il valore di \(label)" : "Mostra il valore di \(label)")
            }
            Button {
                environmentRows.removeAll { $0.id == id }
                revealed.remove(id)
            } label: {
                Image(systemName: "minus.circle")
            }
            .buttonStyle(.borderless)
            .help("Rimuove la variabile")
            .accessibilityLabel("Rimuovi \(label)")
        }
        .font(.system(.body, design: .monospaced))
        .textFieldStyle(.roundedBorder)
    }

    private var detectionText: String {
        guard let detection = agents.detection(for: provider.kind) else {
            return agents.isDetecting ? "rilevamento…" : "non rilevato"
        }
        return detection.isAvailable ? "trovato · \(detection.summary)" : detection.summary
    }

    private func editor(_ text: Binding<String>, label: String) -> some View {
        TextEditor(text: text)
            .font(.system(.body, design: .monospaced))
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(minHeight: 54, maxHeight: 110)
            .scrollContentBackground(.hidden)
            .padding(4)
            .background(RoundedRectangle(cornerRadius: 5).fill(Color(nsColor: .textBackgroundColor)))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(.separator))
            .accessibilityLabel(label)
    }

    private func load(_ provider: AgentProvider) {
        loaded = true
        name = provider.name
        executable = provider.executable
        argumentsText = AgentProvider.argumentsText(provider.arguments)
        continueText = AgentProvider.argumentsText(provider.continueArguments)
        environmentRows = AgentEnvironment.rows(provider.environment)
        revealed = []
    }
}
