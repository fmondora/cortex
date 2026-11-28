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
                Text("Ogni argomento su una riga, così com'è (gli spazi restano dentro l'argomento): nessuna shell interpreta il comando. Segnaposto: {prompt} e {worktree}. L'agente parte nel worktree della sessione con stdin chiuso.")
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
        .frame(width: 600, height: 560)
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
    @State private var environmentText = ""
    @State private var loaded = false

    private var draft: AgentProvider {
        var draft = provider
        draft.name = name.trimmingCharacters(in: .whitespaces).isEmpty ? provider.name : name.trimmingCharacters(in: .whitespaces)
        draft.executable = executable.trimmingCharacters(in: .whitespaces)
        draft.arguments = AgentProvider.parseArguments(argumentsText)
        draft.environment = AgentProvider.parseEnvironment(environmentText).environment
        return draft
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
                Text("Ambiente (NOME=valore, una per riga)")
                editor($environmentText, label: "Variabili d'ambiente, NOME=valore, una per riga")
            }
            let dangerous = draft.dangerousArguments
            if !dangerous.isEmpty {
                Label("Attenzione: \(dangerous.joined(separator: " ")) salta le conferme o la sandbox. L'agente potrà modificare file ed eseguire comandi senza chiedere, anche fuori dal worktree.", systemImage: "exclamationmark.octagon.fill")
                    .foregroundStyle(tokens.colors.danger.style())
                    .font(.callout.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Avviso di sicurezza: \(dangerous.joined(separator: " ")) salta le conferme o la sandbox")
            }
            ForEach(draft.configurationIssues + invalidEnvironment, id: \.self) { issue in
                Label(issue, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.orange)
                    .font(.caption)
            }
            HStack {
                Button("Ripristina predefiniti") { agents.resetToDefault(provider.kind); load(.defaults(for: provider.kind)) }
                    .disabled(provider.isDefault && draft == provider)
                Spacer()
                Button("Annulla modifiche") { load(provider) }
                    .disabled(draft == provider)
                Button("Salva") { agents.update(draft) }
                    .disabled(draft == provider)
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

    private var invalidEnvironment: [String] {
        AgentProvider.parseEnvironment(environmentText).invalid.map { "Riga d'ambiente ignorata: «\($0)»" }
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
        environmentText = AgentProvider.environmentText(provider.environment)
    }
}
