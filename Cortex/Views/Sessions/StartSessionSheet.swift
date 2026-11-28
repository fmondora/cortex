import SwiftUI

/// Foglio «Avvia sessione»: titolo del task, agente (o solo worktree) e prompt.
struct StartSessionSheet: View {
    let project: Project
    var onStarted: (WorktreeSession) -> Void

    @Environment(AgentStore.self) private var agents
    @Environment(SessionStore.self) private var sessionStore
    @Environment(\.designTokens) private var tokens
    @Environment(\.dismiss) private var dismiss

    /// Ultimo agente scelto (`""` = solo worktree).
    @AppStorage("cortex.lastAgent") private var lastAgent = ""
    @State private var title = ""
    @State private var choice: AgentProvider.Kind?
    @State private var prompt = ""
    @State private var error: String?
    @State private var isStarting = false
    @State private var restoredChoice = false

    private var trimmedTitle: String { title.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var trimmedPrompt: String { prompt.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var canStart: Bool {
        guard !trimmedTitle.isEmpty, !isStarting else { return false }
        guard let choice else { return true }
        return agents.detection(for: choice)?.isAvailable == true && !trimmedPrompt.isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Avvia sessione")
                .font(.title3.weight(.semibold))
            TextField("Titolo del task", text: $title)
                .textFieldStyle(.roundedBorder)
                .accessibilityLabel("Titolo del task")

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Agente").font(.headline)
                    if agents.isDetecting {
                        ProgressView().controlSize(.small)
                        Text("Rilevamento degli agenti…").foregroundStyle(.secondary).font(.caption)
                    }
                }
                agentRow(nil)
                ForEach(agents.providers) { provider in
                    agentRow(provider.kind)
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Agente")

            VStack(alignment: .leading, spacing: 6) {
                Text("Prompt del task").font(.headline)
                TextEditor(text: $prompt)
                    .font(.body)
                    .frame(minHeight: 110)
                    .scrollContentBackground(.hidden)
                    .padding(6)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Color(nsColor: .textBackgroundColor)))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(.separator))
                    .overlay(alignment: .topLeading) {
                        if prompt.isEmpty {
                            Text(choice == nil ? "Nessun agente: il prompt non serve." : "Cosa deve fare l'agente nel worktree?")
                                .foregroundStyle(.tertiary)
                                .padding(.horizontal, 11)
                                .padding(.vertical, 6)
                                .allowsHitTesting(false)
                        }
                    }
                    .disabled(choice == nil)
                    .opacity(choice == nil ? 0.5 : 1)
                    .accessibilityLabel("Prompt del task")
            }

            Text(footnote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let choice, !agents.provider(choice).dangerousArguments.isEmpty {
                Label("I comandi di \(agents.provider(choice).name) contengono flag che saltano le conferme: \(agents.provider(choice).dangerousArguments.joined(separator: " ")).", systemImage: "exclamationmark.octagon.fill")
                    .font(.caption)
                    .foregroundStyle(tokens.colors.danger.style())
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(tokens.colors.danger.style())
                    .fixedSize(horizontal: false, vertical: true)
            }

            HStack {
                if isStarting { ProgressView().controlSize(.small) }
                Spacer()
                Button("Annulla", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(choice == nil ? "Crea worktree" : "Avvia") { start() }
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canStart)
            }
        }
        .padding(20)
        .frame(width: 520)
        .task {
            agents.detectIfNeeded()
            await agents.waitForDetection()
            restoreChoice()
        }
    }

    private var footnote: String {
        let base = "Cortex crea il branch cortex/<titolo> dal branch corrente e un worktree in ../.cortex-worktrees/\(project.name)/."
        guard let choice else { return base + " Nessun agente viene avviato." }
        let provider = agents.provider(choice)
        let command = ([provider.executable] + provider.arguments).map(AgentCommand.quoted).joined(separator: " ")
        return base + " Poi lancia nel worktree, senza shell: \(command)"
    }

    @ViewBuilder
    private func agentRow(_ kind: AgentProvider.Kind?) -> some View {
        let detection = kind.flatMap { agents.detection(for: $0) }
        let available = kind == nil || detection?.isAvailable == true
        let selected = choice == kind
        let name = kind.map { agents.provider($0).name } ?? "Solo worktree (nessun agente)"
        let detail: String = {
            guard let kind else { return "come prima: branch e worktree, il lavoro lo fai tu" }
            if let detection { return detection.summary }
            return agents.isDetecting || !agents.hasDetected ? "rilevamento…" : agents.provider(kind).executable
        }()
        Button {
            choice = kind
        } label: {
            HStack(spacing: 8) {
                Image(systemName: selected ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(selected ? Color.accentColor : .secondary)
                Text(name)
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!available)
        .opacity(available ? 1 : 0.55)
        .help(available ? name : "\(name): \(detail)")
        .accessibilityLabel(available ? "\(name), \(detail)" : "\(name), non disponibile: \(detail)")
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }

    private func restoreChoice() {
        guard !restoredChoice else { return }
        restoredChoice = true
        if let kind = AgentProvider.Kind(rawValue: lastAgent), agents.detection(for: kind)?.isAvailable == true {
            choice = kind
        }
    }

    private func start() {
        let request = choice.map { SessionStore.AgentRequest(provider: $0, prompt: prompt) }
        let title = trimmedTitle
        isStarting = true
        error = nil
        Task {
            defer { isStarting = false }
            do {
                let session = try await sessionStore.start(title: title, in: project, agent: request)
                lastAgent = choice?.rawValue ?? ""
                onStarted(session)
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
