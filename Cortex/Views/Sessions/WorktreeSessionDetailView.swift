import AppKit
import SwiftUI

/// Dettaglio di una sessione worktree: stato, branch, diff per file, azioni con conferma.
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
            HStack {
                if session.status == .running {
                    Button("Segna «ti aspetta»") { sessionStore.setStatus(.waiting, for: session.id) }
                        .accessibilityHint("La sessione è pronta per la review")
                } else {
                    Button("Rimetti «in corso»") { sessionStore.setStatus(.running, for: session.id) }
                }
                Spacer()
                Button("Mostra nel Finder") { NSWorkspace.shared.activateFileViewerSelecting([session.worktreeURL]) }
                    .disabled(isMissing)
                Button("Scarta…", role: .destructive) { confirmingDiscard = true }
                    .accessibilityLabel("Scarta la sessione")
                    .accessibilityHint("Elimina worktree e branch dopo una conferma")
                Button("Approva e unisci…") { confirmingApprove = true }
                    .keyboardShortcut(.defaultAction)
                    .accessibilityLabel("Approva e unisci nel branch \(session.baseBranch)")
                    .accessibilityHint("Chiede conferma, poi fa un merge senza fast-forward")
            }
            .disabled(isBusy)
            if isBusy {
                ProgressView().controlSize(.small)
                    .accessibilityLabel("Operazione git in corso")
            }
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
