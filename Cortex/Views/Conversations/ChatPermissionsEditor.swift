import SwiftUI

/// Avviso rosso di Bash completo: stessa grafica di Impostazioni › Agenti.
struct BashFullWarning: View {
    @Environment(\.designTokens) private var tokens

    static let text = "Attenzione: Bash completo salta le conferme dei comandi. Claude potrà modificare file ed eseguire qualunque comando senza chiedere, anche fuori dallo spazio di lavoro."

    var body: some View {
        Label(Self.text, systemImage: "exclamationmark.octagon.fill")
            .foregroundStyle(tokens.colors.danger.style())
            .font(.callout.weight(.semibold))
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityLabel("Avviso di sicurezza: Bash completo salta le conferme dei comandi")
    }
}

/// Testi delle conferme, condivisi fra editor e riquadro dei rifiuti.
enum ChatPermissionTexts {
    static let projectServersDescription = "Carica .mcp.json, plugin, hook e permessi del progetto: eseguono codice del progetto."
    static let projectServersConfirmTitle = "Caricare le impostazioni del progetto?"
    static let projectServersConfirmMessage = "Claude Code caricherà .mcp.json, i plugin, gli hook e i permessi del progetto. Gli hook e i server MCP del progetto possono eseguire comandi sul Mac a ogni turno, con i tuoi permessi. Attivalo solo per progetti di cui ti fidi."
    static let bashFullConfirmTitle = "Attivare Bash completo?"
    static let mcpAllNote = "Pre-approva i server visti da Claude in questa chat e nelle altre del progetto, più quelli di .mcp.json. Non esiste un jolly: il primo uso di un server mai visto viene negato e lo puoi consentire dal riquadro sotto la risposta."
    static let rulesNote = "Nessuna regola = Bash disponibile ma ogni comando che modifica qualcosa viene negato e lo puoi consentire dal riquadro sotto la risposta. Claude Code approva da sé i comandi di sola lettura (ls, cat…)."
}

/// Editor dei permessi extra: Bash, server MCP del progetto, strumenti MCP, regole.
/// Bash completo e le impostazioni del progetto si attivano solo dopo una conferma.
struct ChatPermissionsEditor: View {
    @Binding var permissions: ChatPermissions

    @Environment(\.designTokens) private var tokens
    @State private var confirmingFullBash = false
    @State private var confirmingProjectServers = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker("Bash", selection: bashBinding) {
                ForEach(ChatBashAccess.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            .help("Spento: nessun Bash. Solo regole: solo i comandi elencati senza chiedere, gli altri vengono negati. Completo: qualunque comando. Con Bash la chat prende il blocco di scrittura della cartella.")
            switch permissions.bash {
            case .off:
                EmptyView()
            case .rules:
                RuleListEditor(rules: $permissions.bashRules, placeholder: "Bash(./bin/script.sh:*)", kind: .bash)
                if permissions.bashRules.isEmpty {
                    caption(ChatPermissionTexts.rulesNote)
                }
            case .full:
                BashFullWarning()
            }

            Divider()

            Toggle(isOn: projectServersBinding) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Server MCP del progetto")
                    caption(ChatPermissionTexts.projectServersDescription)
                }
            }
            .accessibilityHint(ChatPermissionTexts.projectServersDescription)

            Divider()

            Picker("Strumenti MCP", selection: $permissions.mcp) {
                ForEach(ChatMCPAccess.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            .help("Gli strumenti MCP (plugin, server) sono disponibili comunque: qui decidi quali Claude usa senza che vengano negati.")
            if permissions.mcp == .all { caption(ChatPermissionTexts.mcpAllNote) }
            if permissions.mcp != .none {
                RuleListEditor(rules: $permissions.mcpRules, placeholder: "mcp__server o mcp__server__strumento", kind: .mcp)
            }

            ForEach(permissions.issues, id: \.self) { issue in
                Label(issue, systemImage: "exclamationmark.octagon.fill")
                    .foregroundStyle(tokens.colors.danger.style())
                    .font(.caption)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .confirmationDialog(ChatPermissionTexts.bashFullConfirmTitle, isPresented: $confirmingFullBash, titleVisibility: .visible) {
            Button("Attiva Bash completo", role: .destructive) { permissions.bash = .full }
            Button("Annulla", role: .cancel) {}
        } message: {
            Text(BashFullWarning.text)
        }
        .confirmationDialog(ChatPermissionTexts.projectServersConfirmTitle, isPresented: $confirmingProjectServers, titleVisibility: .visible) {
            Button("Carica le impostazioni del progetto", role: .destructive) { permissions.projectServers = true }
            Button("Annulla", role: .cancel) {}
        } message: {
            Text(ChatPermissionTexts.projectServersConfirmMessage)
        }
    }

    private var bashBinding: Binding<ChatBashAccess> {
        Binding {
            permissions.bash
        } set: { value in
            if value == .full, permissions.bash != .full {
                confirmingFullBash = true
            } else {
                permissions.bash = value
            }
        }
    }

    private var projectServersBinding: Binding<Bool> {
        Binding {
            permissions.projectServers
        } set: { value in
            if value, !permissions.projectServers {
                confirmingProjectServers = true
            } else {
                permissions.projectServers = value
            }
        }
    }

    private func caption(_ text: String) -> some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// Elenco di regole: aggiungi (validata) e rimuovi.
private struct RuleListEditor: View {
    enum Kind { case bash, mcp }

    @Binding var rules: [String]
    let placeholder: String
    let kind: Kind

    @Environment(\.designTokens) private var tokens
    @State private var draft = ""

    private var trimmed: String { draft.trimmingCharacters(in: .whitespaces) }

    private var issue: String? {
        guard !trimmed.isEmpty else { return nil }
        if rules.contains(trimmed) { return "Regola già presente." }
        return switch kind {
        case .bash: ChatPermissionRule.issue(bash: trimmed)
        case .mcp: ChatPermissionRule.issue(mcp: trimmed)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(rules, id: \.self) { rule in
                HStack(spacing: 6) {
                    Text(rule)
                        .font(.system(.caption, design: .monospaced))
                        .textSelection(.enabled)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer(minLength: 4)
                    Button {
                        rules.removeAll { $0 == rule }
                    } label: {
                        Image(systemName: "minus.circle")
                    }
                    .buttonStyle(.borderless)
                    .help("Rimuovi la regola")
                    .accessibilityLabel("Rimuovi la regola \(rule)")
                }
            }
            HStack(spacing: 6) {
                TextField("Regola", text: $draft, prompt: Text(placeholder))
                    .font(.system(.caption, design: .monospaced))
                    .textFieldStyle(.roundedBorder)
                    .onSubmit(add)
                    .accessibilityLabel(kind == .bash ? "Nuova regola Bash" : "Nuova regola MCP")
                Button("Aggiungi", action: add)
                    .disabled(trimmed.isEmpty || issue != nil)
                    .help(issue ?? "Aggiungi la regola")
            }
            if let issue {
                Label(issue, systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(tokens.colors.warning.style())
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .controlSize(.small)
    }

    private func add() {
        guard !trimmed.isEmpty, issue == nil else { return }
        rules.append(trimmed)
        draft = ""
    }
}

/// Chip delle abilitazioni extra (intestazione della chat).
struct PermissionBadges: View {
    let permissions: ChatPermissions

    @Environment(\.designTokens) private var tokens

    var body: some View {
        ForEach(permissions.badges, id: \.self) { badge in
            Label(badge.text, systemImage: badge.systemImage)
                .font(.caption.weight(badge.isDanger ? .semibold : .regular))
                .lineLimit(1)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .foregroundStyle(badge.isDanger ? AnyShapeStyle(tokens.colors.danger.style()) : AnyShapeStyle(.primary))
                .background(Capsule().fill((badge.isDanger ? tokens.colors.danger : tokens.colors.info).style(opacity: 0.16)))
                .fixedSize()
                .help(badge.help)
                .accessibilityLabel(badge.text)
        }
    }
}
