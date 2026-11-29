import AppKit
import SwiftUI

/// Dettaglio di una sessione worktree: stato, agente e log, branch, diff per file, azioni con conferma.
struct WorktreeSessionDetailView: View {
    let session: WorktreeSession
    let project: Project

    @Environment(SessionStore.self) private var sessionStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens

    @State private var confirmingApprove = false
    @State private var confirmingDiscard = false

    private var diff: DiffSummary? { sessionStore.diffs[session.id] }
    private var isBusy: Bool { sessionStore.busy.contains(session.id) }
    private var isMissing: Bool { sessionStore.missingWorktrees.contains(session.id) }
    private var isAgentRunning: Bool { sessionStore.isAgentRunning(session.id) }

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text(session.title)
                        .font(.title2.weight(.semibold))
                    StatusPill(text: session.status.label, color: session.status.colorToken(tokens), systemImage: session.status.systemImage)
                        .accessibilityLabel(session.status.accessibilityLabel)
                }
                .padding(.vertical, 4)
            }
            if let agent = session.agent {
                AgentRunSection(session: session, run: agent)
            }
            Section("Git") {
                LabeledContent("Branch", value: session.branch)
                LabeledContent("Base", value: session.baseBranch)
                LabeledContent("Worktree") {
                    Text((session.worktreePath as NSString).abbreviatingWithTildeInPath)
                        .textSelection(.enabled)
                        .lineLimit(2)
                        .truncationMode(.middle)
                }
                LabeledContent("Creata", value: DateText.dateTime(session.createdAt))
                if let completedAt = session.completedAt {
                    LabeledContent("Unita", value: DateText.dateTime(completedAt))
                }
                if let commit = session.mergeCommit {
                    LabeledContent("Commit di merge", value: String(commit.prefix(10)))
                }
                if isMissing, session.status != .completed {
                    Label("Il worktree non risulta più in «git worktree list»: è stato rimosso o spostato fuori da Cortex.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(tokens.colors.danger.style())
                }
            }
            if session.status != .completed {
                diffSection
                actionsSection
            }
        }
        .formStyle(.grouped)
        .navigationTitle(session.title)
        .alert("Unire «\(session.title)» in \(session.baseBranch)?", isPresented: $confirmingApprove) {
            Button("Approva e unisci") { approve() }
            Button("Annulla", role: .cancel) {}
        } message: {
            Text("Cortex fa un merge --no-ff di \(session.branch) in \(session.baseBranch) nel repository principale. Se riesce, il worktree e il branch vengono rimossi. Se ci sono conflitti il merge viene annullato e non cambia nulla.")
        }
        .alert("Scartare «\(session.title)»?", isPresented: $confirmingDiscard) {
            Button("Scarta", role: .destructive) { discard() }
            Button("Annulla", role: .cancel) {}
        } message: {
            Text(discardMessage)
        }
    }

    private var discardMessage: String {
        var text = "Il worktree e il branch \(session.branch) vengono eliminati."
        if let diff, !diff.isEmpty {
            text += " Attenzione: contiene modifiche (\(diff.text)), anche non committate, che andranno perse."
        }
        return text + " L'operazione non si può annullare."
    }

    private var diffSection: some View {
        Section {
            if let diff {
                if diff.isEmpty {
                    Text("Nessuna modifica rispetto a \(session.baseBranch).")
                        .themedForeground(\.ink2)
                } else {
                    ForEach(diff.files, id: \.path) { file in
                        HStack {
                            Text(file.path)
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer()
                            Text(file.added.map { "+\($0)" } ?? "bin")
                                .foregroundStyle(tokens.colors.success.style())
                            Text(file.removed.map { "−\($0)" } ?? "")
                                .foregroundStyle(tokens.colors.danger.style())
                        }
                        .monospacedDigit()
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(file.added == nil
                            ? "\(file.path), file binario"
                            : "\(file.path), \(file.added ?? 0) righe aggiunte, \(file.removed ?? 0) rimosse")
                    }
                }
            } else {
                ProgressView().controlSize(.small)
            }
        } header: {
            Text(diff.map { "Modifiche · \($0.text)" } ?? "Modifiche")
                .accessibilityLabel(diff?.accessibilityText ?? "Modifiche")
        } footer: {
            Text("Rispetto al punto in cui la sessione si è staccata da \(session.baseBranch), comprese le modifiche non committate nel worktree.")
        }
    }

    private var actionsSection: some View {
        Section {
            // Con un agente c'è il campo per il messaggio di seguito: il suo Invio non deve aprire
            // «Approva e unisci».
            AdaptiveActionBar(
                actions: Self.actions(for: session, isMissing: isMissing, isAgentRunning: isAgentRunning) { perform($0) },
                bindsDefaultAction: session.agent == nil
            )
            .disabled(isBusy)
            if isBusy {
                ProgressView().controlSize(.small)
                    .accessibilityLabel("Operazione git in corso")
            }
        }
    }

    /// Azioni della barra del dettaglio.
    enum ActionID: String, CaseIterable {
        case markWaiting, markRunning, reveal, discard, approve
    }

    /// Pulsanti per lo stato della sessione, ognuno con etichetta completa e breve, icona,
    /// tooltip e testo VoiceOver.
    static func actions(
        for session: WorktreeSession,
        isMissing: Bool,
        isAgentRunning: Bool = false,
        perform: @escaping @MainActor (ActionID) -> Void
    ) -> [BarAction] {
        var actions: [BarAction] = []
        let agentNote = "Disponibile quando l'agente ha finito (o dopo «Ferma»)"
        if isAgentRunning {
            // Lo stato lo decide l'agente.
        } else if session.status != .waiting {
            actions.append(BarAction(
                id: ActionID.markWaiting.rawValue,
                title: "Segna «ti aspetta»",
                shortTitle: "Pronta",
                systemImage: "hand.raised",
                help: "Segna la sessione come «ti aspetta»: pronta per la review",
                accessibilityLabel: "Segna «ti aspetta»",
                accessibilityHint: "La sessione è pronta per la review",
                action: { perform(.markWaiting) }
            ))
        } else if session.agent == nil {
            // Con un agente «in corso» vuol dire che il processo gira: non si imposta a mano.
            actions.append(BarAction(
                id: ActionID.markRunning.rawValue,
                title: "Rimetti «in corso»",
                shortTitle: "In corso",
                systemImage: "arrow.uturn.backward",
                help: "Rimetti la sessione «in corso»",
                accessibilityLabel: "Rimetti «in corso»",
                action: { perform(.markRunning) }
            ))
        }
        actions.append(BarAction(
            id: ActionID.reveal.rawValue,
            title: "Mostra nel Finder",
            shortTitle: "Finder",
            systemImage: "folder",
            help: isMissing ? "Il worktree non esiste più" : "Mostra il worktree nel Finder",
            accessibilityLabel: "Mostra il worktree nel Finder",
            isEnabled: !isMissing,
            action: { perform(.reveal) }
        ))
        actions.append(BarAction(
            id: ActionID.discard.rawValue,
            title: "Scarta…",
            shortTitle: "Scarta",
            systemImage: "trash",
            help: isAgentRunning ? agentNote : "Scarta la sessione: elimina worktree e branch \(session.branch) dopo una conferma",
            accessibilityLabel: "Scarta la sessione",
            accessibilityHint: isAgentRunning ? agentNote : "Elimina worktree e branch dopo una conferma",
            role: .destructive,
            group: .decide,
            isEnabled: !isAgentRunning,
            action: { perform(.discard) }
        ))
        actions.append(BarAction(
            id: ActionID.approve.rawValue,
            title: "Approva e unisci…",
            shortTitle: "Unisci",
            systemImage: "arrow.triangle.merge",
            help: isAgentRunning ? agentNote : "Approva e unisci \(session.branch) nel branch \(session.baseBranch) (merge --no-ff, dopo una conferma)",
            accessibilityLabel: "Approva e unisci nel branch \(session.baseBranch)",
            accessibilityHint: isAgentRunning ? agentNote : "Chiede conferma, poi fa un merge senza fast-forward",
            role: .primary,
            group: .decide,
            isEnabled: !isAgentRunning,
            action: { perform(.approve) }
        ))
        return actions
    }

    private func perform(_ id: ActionID) {
        switch id {
        case .markWaiting: sessionStore.setStatus(.waiting, for: session.id)
        case .markRunning: sessionStore.setStatus(.running, for: session.id)
        case .reveal: NSWorkspace.shared.activateFileViewerSelecting([session.worktreeURL])
        case .discard: confirmingDiscard = true
        case .approve: confirmingApprove = true
        }
    }

    private func approve() {
        Task {
            do {
                if let warning = try await sessionStore.approve(session.id) {
                    navigation.actionError = "Unione riuscita, ma la pulizia non è completa:\n\(warning)"
                }
            } catch {
                navigation.actionError = error.localizedDescription
            }
        }
    }

    private func discard() {
        Task {
            do {
                try await sessionStore.discard(session.id)
                navigation.detail = nil
            } catch {
                navigation.actionError = error.localizedDescription
            }
        }
    }
}
