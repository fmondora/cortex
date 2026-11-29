import AppKit
import SwiftUI

/// Sezioni «Agente» e «Log» del dettaglio di una sessione con agente.
struct AgentRunSection: View {
    let session: WorktreeSession
    let run: WorktreeSession.AgentRun

    @Environment(SessionStore.self) private var sessionStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(\.designTokens) private var tokens

    private var isRunning: Bool { sessionStore.isAgentRunning(session.id) }

    var body: some View {
        Section("Agente") {
            LabeledContent("Strumento", value: run.providerName)
            LabeledContent("Prompt") {
                Text(run.prompt)
                    .textSelection(.enabled)
                    .lineLimit(8)
                    .multilineTextAlignment(.leading)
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
        if isRunning { return "in esecuzione" }
        if let code = run.exitCode { return code == 0 ? "terminato correttamente (exit code 0)" : "exit code \(code)" }
        if let signal = run.signal { return signal == SIGKILL ? "fermato (SIGKILL)" : "fermato (segnale \(signal))" }
        return run.startedAt == nil ? nil : "interrotto"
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
                help: "Rilancia l'agente con lo stesso prompt nello stesso worktree",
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
