import AppKit
import SwiftUI

/// Sezioni «Agente» e «Log» del dettaglio di una sessione con agente: i turni della
/// conversazione (task e messaggi di seguito) e il campo per scrivere il prossimo.
struct AgentRunSection: View {
    let session: WorktreeSession
    let run: WorktreeSession.AgentRun

    @Environment(SessionStore.self) private var sessionStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens

    @State private var followUp = ""
    @State private var sending = false

    private var isRunning: Bool { sessionStore.isAgentRunning(session.id) }

    var body: some View {
        Section("Agente") {
            LabeledContent("Strumento", value: run.providerName)
            if run.turns.count == 1 {
                LabeledContent("Prompt") {
                    Text(run.prompt)
                        .textSelection(.enabled)
                        .lineLimit(8)
                        .multilineTextAlignment(.leading)
                }
            } else {
                ForEach(Array(run.turns.enumerated()), id: \.offset) { index, turn in
                    turnRow(turn, index: index, isLast: index == run.turns.count - 1)
                }
            }
            if let startedAt = run.startedAt {
                LabeledContent("Avviato", value: DateText.dateTime(startedAt))
            }
            if let outcome = Self.outcomeText(run, isRunning: isRunning) {
                LabeledContent("Esito", value: outcome)
            }
            if session.status == .failed {
                failureBox
            }
            if session.status != .completed {
                AdaptiveActionBar(actions: Self.actions(for: session, isRunning: isRunning) { perform($0) })
                followUpComposer
            }
        }
        Section {
            AgentLogView(url: run.logURL, runID: run.startedAt)
        } header: {
            Text("Log")
        } footer: {
            Text((run.logPath as NSString).abbreviatingWithTildeInPath)
                .textSelection(.enabled)
                .lineLimit(1)
                .truncationMode(.middle)
        }
    }

    /// Un turno della conversazione: «Task» o «Seguito n», prompt ed esito.
    private func turnRow(_ turn: WorktreeSession.AgentRun.Turn, index: Int, isLast: Bool) -> some View {
        let title = Self.turnTitle(turn, index: index)
        let outcome = Self.outcomeText(turn, isRunning: isLast && isRunning)
        return LabeledContent {
            VStack(alignment: .leading, spacing: 2) {
                Text(turn.prompt)
                    .textSelection(.enabled)
                    .lineLimit(isLast ? 8 : 3)
                    .multilineTextAlignment(.leading)
                if let outcome {
                    Text([turn.startedAt.map { DateText.dateTime($0) }, outcome].compactMap { $0 }.joined(separator: " · "))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
        } label: {
            Text(title)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(title): \(turn.prompt)\(outcome.map { ", \($0)" } ?? "")")
    }

    static func turnTitle(_ turn: WorktreeSession.AgentRun.Turn, index: Int) -> String {
        turn.isFollowUp ? "Seguito \(index)" : "Task"
    }

    /// Campo per il messaggio di seguito: riprende la conversazione dell'agente nel worktree.
    private var followUpComposer: some View {
        let reason = sessionStore.followUpUnavailableReason(session.id)
        let canSend = reason == nil && !sending && !followUp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .bottom, spacing: 6) {
                TextField("Scrivi all'agente per continuare…", text: $followUp, axis: .vertical)
                    .lineLimit(1...6)
                    .textFieldStyle(.roundedBorder)
                    .disabled(reason != nil || sending)
                    .onSubmit { if canSend { send() } }
                    .accessibilityLabel("Messaggio di seguito per l'agente")
                Button {
                    send()
                } label: {
                    Label("Invia", systemImage: "paperplane.fill")
                }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(!canSend)
                .help(reason ?? "Riprende la conversazione dell'agente nel worktree con questo messaggio (↩ o ⌘↩; ⌥↩ per andare a capo)")
                .accessibilityLabel("Invia il messaggio all'agente")
            }
            if let reason, !isRunning {
                Text(reason)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func send() {
        let text = followUp
        sending = true
        Task {
            defer { sending = false }
            do {
                // Il testo resta nel campo se il seguito non è partito.
                if try await sessionStore.continueAgent(session.id, prompt: text) { followUp = "" }
            } catch {
                navigation.actionError = error.localizedDescription
            }
        }
    }

    /// Ultime righe del log, ben visibili quando l'agente è uscito con errore.
    private var failureBox: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("L'agente è terminato con un errore. Ultime righe del log:", systemImage: "xmark.octagon.fill")
                .foregroundStyle(tokens.colors.danger.style())
                .font(.callout.weight(.semibold))
            let lines = sessionStore.failureLines[session.id] ?? []
            Text(lines.isEmpty ? "(nessuna uscita)" : lines.joined(separator: "\n"))
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(RoundedRectangle(cornerRadius: 6).fill(tokens.colors.danger.style(opacity: 0.12)))
            if let hint = AgentFailureHint.hint(for: lines) {
                Label(hint, systemImage: "lightbulb")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Suggerimento: \(hint)")
            }
        }
        .accessibilityElement(children: .combine)
        .task(id: session.id) {
            if sessionStore.failureLines[session.id] == nil { sessionStore.loadFailureLines(session.id) }
        }
    }

    static func outcomeText(_ run: WorktreeSession.AgentRun, isRunning: Bool) -> String? {
        outcomeText(run.lastTurn, isRunning: isRunning)
    }

    static func outcomeText(_ turn: WorktreeSession.AgentRun.Turn, isRunning: Bool) -> String? {
        if isRunning { return "in esecuzione" }
        if let code = turn.exitCode { return code == 0 ? "terminato correttamente (exit code 0)" : "exit code \(code)" }
        if let signal = turn.signal { return signal == SIGKILL ? "fermato (SIGKILL)" : "fermato (segnale \(signal))" }
        return turn.startedAt == nil ? nil : "interrotto"
    }

    enum ActionID: String, CaseIterable {
        case stop, retry, openLog
    }

    static func actions(for session: WorktreeSession, isRunning: Bool, perform: @escaping @MainActor (ActionID) -> Void) -> [BarAction] {
        var actions: [BarAction] = []
        if isRunning {
            actions.append(BarAction(
                id: ActionID.stop.rawValue,
                title: "Ferma l'agente",
                shortTitle: "Ferma",
                systemImage: "stop.fill",
                help: "Ferma l'agente: SIGTERM a tutti i suoi processi, SIGKILL dopo 5 secondi se non escono",
                accessibilityLabel: "Ferma l'agente",
                accessibilityHint: "La sessione diventa interrotta",
                action: { perform(.stop) }
            ))
        } else {
            actions.append(BarAction(
                id: ActionID.retry.rawValue,
                title: "Riprova",
                shortTitle: "Riprova",
                systemImage: "arrow.clockwise",
                help: session.agent?.lastTurn.isFollowUp == true
                    ? "Rimanda l'ultimo messaggio di seguito nella stessa conversazione: se il turno era stato fermato a metà, l'agente lo riceve una seconda volta"
                    : "Rilancia l'agente con lo stesso prompt nello stesso worktree",
                accessibilityLabel: "Riprova con lo stesso prompt",
                accessibilityHint: "Rilancia l'agente nel worktree della sessione",
                action: { perform(.retry) }
            ))
        }
        actions.append(BarAction(
            id: ActionID.openLog.rawValue,
            title: "Apri il log",
            shortTitle: "Log",
            systemImage: "doc.text.magnifyingglass",
            help: "Apre il file di log dell'agente con l'app predefinita",
            accessibilityLabel: "Apri il file di log dell'agente",
            isEnabled: FileManager.default.fileExists(atPath: session.agent?.logPath ?? ""),
            action: { perform(.openLog) }
        ))
        return actions
    }

    private func perform(_ id: ActionID) {
        switch id {
        case .stop:
            sessionStore.stopAgent(session.id)
        case .retry:
            Task {
                do {
                    try await sessionStore.retryAgent(session.id)
                } catch {
                    navigation.actionError = error.localizedDescription
                }
            }
        case .openLog:
            NSWorkspace.shared.open(run.logURL)
        }
    }
}

/// Log dell'agente: segue il file in append (nessun polling), al massimo 5.000 righe in
/// memoria. Scorre da solo in fondo, finché l'utente non scorre in su.
struct AgentLogView: View {
    let url: URL
    /// Cambia a ogni esecuzione: il lettore riparte.
    let runID: Date?

    @State private var follower: LogFollower?
    @State private var followTail = true

    var body: some View {
        Group {
            if let follower, !follower.isMissing {
                lines(follower)
            } else {
                Text(follower == nil ? "" : "Il log non esiste ancora.")
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, minHeight: 60, alignment: .center)
            }
        }
        .task(id: "\(url.path)|\(runID?.timeIntervalSince1970 ?? 0)") {
            follower?.stop()
            let follower = LogFollower(url: url)
            follower.start()
            self.follower = follower
            followTail = true
        }
        .onDisappear {
            follower?.stop()
            follower = nil
        }
    }

    private struct ScrollState: Equatable {
        var offset: CGFloat
        var atBottom: Bool
    }

    private func lines(_ follower: LogFollower) -> some View {
        let buffer = follower.buffer
        return ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(buffer.visibleLines) { line in
                        Text(line.text.isEmpty ? " " : line.text)
                            .foregroundStyle(line.text.hasPrefix(AgentLog.marker) ? .secondary : .primary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    if !buffer.pendingText.isEmpty {
                        Text(buffer.pendingText).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    Color.clear.frame(height: 1).id("fine")
                }
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
                .padding(6)
            }
            .frame(height: 260)
            .background(RoundedRectangle(cornerRadius: 6).fill(Color(nsColor: .textBackgroundColor)))
            .onScrollGeometryChange(for: ScrollState.self) { geometry in
                ScrollState(
                    offset: geometry.contentOffset.y,
                    atBottom: geometry.contentOffset.y + geometry.containerSize.height >= geometry.contentSize.height - 24
                )
            } action: { old, new in
                // Solo uno scorrimento (non la crescita del contenuto) cambia il «segui in fondo».
                if old.offset != new.offset { followTail = new.atBottom }
            }
            .onChange(of: buffer.lines.last?.id) {
                if followTail { proxy.scrollTo("fine", anchor: .bottom) }
            }
            .onAppear { proxy.scrollTo("fine", anchor: .bottom) }
            .overlay(alignment: .bottomTrailing) {
                if !followTail {
                    Button {
                        followTail = true
                        proxy.scrollTo("fine", anchor: .bottom)
                    } label: {
                        Label("Vai in fondo", systemImage: "arrow.down.to.line")
                    }
                    .controlSize(.small)
                    .padding(8)
                    .help("Torna in fondo e segui il log")
                }
            }
            .accessibilityLabel("Log dell'agente, \(buffer.visibleLines.count) righe")
        }
    }
}
