import AppKit
import Foundation
import Testing
@testable import Cortex

@MainActor
struct AgentActionTests {
    static func agentSession(_ status: WorktreeSession.Status) -> WorktreeSession {
        var session = ActionBarLayoutTests.session(status)
        session.agent = .init(provider: .claude, providerName: "Claude Code", prompt: "fai", logPath: "/tmp/inesistente.log")
        return session
    }

    @Test func approveAndDiscardAreDisabledWhileTheAgentRuns() {
        let running = WorktreeSessionDetailView.actions(for: Self.agentSession(.running), isMissing: false, isAgentRunning: true) { _ in }
        #expect(running.map(\.id) == ["reveal", "discard", "approve"])
        #expect(running.first { $0.id == "approve" }?.isEnabled == false)
        #expect(running.first { $0.id == "discard" }?.isEnabled == false)
        #expect(running.first { $0.id == "approve" }?.help.contains("agente") == true)

        // Finito con successo: niente «Rimetti in corso» per una sessione con agente.
        let waiting = WorktreeSessionDetailView.actions(for: Self.agentSession(.waiting), isMissing: false) { _ in }
        #expect(waiting.map(\.id) == ["reveal", "discard", "approve"])
        #expect(waiting.allSatisfy { $0.isEnabled })
        // In errore o interrotta si può comunque segnare «ti aspetta».
        for status in [WorktreeSession.Status.failed, .interrupted] {
            let actions = WorktreeSessionDetailView.actions(for: Self.agentSession(status), isMissing: false) { _ in }
            #expect(actions.map(\.id) == ["markWaiting", "reveal", "discard", "approve"])
        }
    }

    @Test func everyAgentActionHasHelpAndAccessibilityLabel() {
        for running in [true, false] {
            let actions = AgentRunSection.actions(for: Self.agentSession(running ? .running : .failed), isRunning: running) { _ in }
            #expect(actions.map(\.id) == (running ? ["stop", "openLog"] : ["retry", "openLog"]))
            for action in actions {
                #expect(!action.help.isEmpty && !action.accessibilityLabel.isEmpty, "\(action.id)")
                #expect(NSImage(systemSymbolName: action.systemImage, accessibilityDescription: nil) != nil)
            }
        }
        var run = Self.agentSession(.failed).agent!
        #expect(AgentRunSection.outcomeText(run, isRunning: true) == "in esecuzione")
        #expect(AgentRunSection.outcomeText(run, isRunning: false) == nil)
        run.startedAt = Date()
        run.exitCode = 2
        #expect(AgentRunSection.outcomeText(run, isRunning: false) == "exit code 2")
        run.exitCode = nil
        run.signal = SIGKILL
        #expect(AgentRunSection.outcomeText(run, isRunning: false) == "fermato (SIGKILL)")
    }

    @Test func statusesHaveLabelsAndSections() {
        for status in WorktreeSession.Status.allCases {
            #expect(!status.label.isEmpty && !status.accessibilityLabel.isEmpty)
            #expect(SessionListView.sectionOrder.contains(status))
        }
        #expect(WorktreeSession.Status.failed.needsUser && WorktreeSession.Status.interrupted.needsUser)
        #expect(!WorktreeSession.Status.running.needsUser)
    }
}

struct SettingsTextTests {
    @Test func argumentsAreOnePerLine() {
        let arguments = ["-p", "{prompt}", "--allowedTools", "Bash Edit Write Read Glob Grep"]
        let text = AgentProvider.argumentsText(arguments)
        #expect(text == "-p\n{prompt}\n--allowedTools\nBash Edit Write Read Glob Grep")
        #expect(AgentProvider.parseArguments(text) == arguments)
        #expect(AgentProvider.parseArguments("\n-a\r\n\n  \nvalore con spazi \n") == ["-a", "valore con spazi "])
    }

    @Test func environmentIsNameEqualsValue() {
        let parsed = AgentProvider.parseEnvironment("A=1\n B_2 = x=y \n\nsenza-uguale\n9X=no\n=vuoto\nVUOTA=")
        #expect(parsed.environment == ["A": "1", "B_2": " x=y", "VUOTA": ""])
        #expect(parsed.invalid == ["senza-uguale", "9X=no", "=vuoto"])
        #expect(AgentProvider.environmentText(["B": "2", "A": "1"]) == "A=1\nB=2")
    }
}

struct LogBufferTests {
    @Test func splitsLinesAcrossChunksAndKeepsUTF8Intact() {
        var buffer = LogBuffer(maxLines: 100)
        let text = Data("prima riga\nseconda è".utf8)
        // Spezza a metà della «è» (2 byte in UTF-8).
        let cut = text.count - 1
        buffer.append(text.prefix(cut))
        #expect(buffer.lines.map(\.text) == ["prima riga"])
        buffer.append(text.suffix(from: cut))
        #expect(buffer.pendingText == "seconda è")
        buffer.append(Data(" fine\r\nterza\n".utf8))
        #expect(buffer.lines.map(\.text) == ["prima riga", "seconda è fine", "terza"])
        #expect(buffer.pendingText.isEmpty)
        #expect(Set(buffer.lines.map(\.id)).count == 3)
    }

    @Test func keepsOnlyTheLastLines() {
        var buffer = LogBuffer(maxLines: 50)
        for index in 0..<1_000 {
            buffer.append(Data("riga \(index)\n".utf8))
        }
        #expect(buffer.visibleLines.count == 50)
        #expect(buffer.visibleLines.last?.text == "riga 999")
        #expect(buffer.visibleLines.first?.text == "riga 950")
        #expect(buffer.lines.count <= 55)

        var long = LogBuffer()
        long.append(Data((String(repeating: "x", count: 10_000) + "\n").utf8))
        #expect(long.lines.first?.text.count == LogBuffer.maxLineLength + 2)

        var middle = LogBuffer()
        middle.appendSkippingFirstPartialLine(Data("à metà\nintera\n".utf8))
        #expect(middle.lines.map(\.text) == ["intera"])
    }
}

@MainActor
@Suite(.serialized)
struct LogFollowerTests {
    @Test func followsAppendsWithoutPolling() async throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("sessione.log", "── Cortex · avvio\nprima\n")
        let follower = LogFollower(url: url, maxLines: 100)
        follower.start()
        #expect(!follower.isMissing)
        try await waitUntil { follower.buffer.lines.map(\.text) == ["── Cortex · avvio", "prima"] }

        let handle = try FileHandle(forWritingTo: url)
        try handle.seekToEnd()
        try handle.write(contentsOf: Data("seconda\nterza".utf8))
        try await waitUntil { follower.buffer.lines.last?.text == "seconda" && follower.buffer.pendingText == "terza" }
        try handle.write(contentsOf: Data("\n".utf8))
        try handle.close()
        try await waitUntil { follower.buffer.lines.last?.text == "terza" }
        follower.stop()

        let missing = LogFollower(url: temp.url.appendingPathComponent("nessuno.log"))
        missing.start()
        #expect(missing.isMissing)
    }

    @Test func readsOnlyTheTailOfABigFile() async throws {
        let temp = try TemporaryDirectory()
        let lines = (0..<20_000).map { "riga numero \($0)" }.joined(separator: "\n") + "\n"
        let url = try temp.write("grande.log", lines)
        let follower = LogFollower(url: url, maxLines: 5_000, initialBytes: 16 * 1024)
        follower.start()
        try await waitUntil { follower.buffer.lines.last?.text == "riga numero 19999" }
        // Solo la coda: ~16 KB, prima riga intera (quella spezzata è scartata).
        #expect(follower.buffer.lines.count < 1_200)
        #expect(follower.buffer.lines.first?.text.hasPrefix("riga numero ") == true)
        follower.stop()
    }

    private func waitUntil(_ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(5)
        while !condition(), ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(condition())
    }
}
