import Foundation
import Testing
@testable import Cortex

struct ClaudeStreamParserTests {
    private func events(_ lines: [String]) -> [ChatEvent] {
        lines.flatMap(ClaudeStreamParser.parse)
    }

    @Test func fixtureProducesTheDomainEventsInOrder() {
        let events = events(ClaudeStreamFixture.lines)
        #expect(events == [
            .sessionStarted(id: ClaudeStreamFixture.sessionID, model: "claude-opus-5-5", permissionMode: "default"),
            .toolStarted(id: "toolu_01Sv", name: "Bash"),
            .toolInput(id: "toolu_01Sv", name: "Bash", summary: "ls -la"),
            .toolResult(id: "toolu_01Sv", isError: false, preview: "total 8\ndrwxr-xr-x  4 utente  wheel  128 .\n-rw-r--r--  1 utente  wheel    3 a.txt"),
            .textDelta("Nella cartella c'è"),
            .textDelta(" un solo file, `a.txt`."),
            .assistantText("Nella cartella c'è un solo file, `a.txt`."),
            .result(ChatTurnResult(
                sessionID: ClaudeStreamFixture.sessionID, subtype: "success", isError: false,
                text: "Nella cartella c'è un solo file, `a.txt`.", errors: [], numTurns: 2, durationMS: 6108,
                costUSD: 0.21488, terminalReason: "completed", permissionDenials: 0
            )),
        ])
    }

    @Test func emptyNonJSONAndUnknownLinesAreIgnored() {
        #expect(ClaudeStreamParser.parse("").isEmpty)
        #expect(ClaudeStreamParser.parse("   ").isEmpty)
        #expect(ClaudeStreamParser.parse("No conversation found with session ID: x").isEmpty)
        #expect(ClaudeStreamParser.parse("{non json").isEmpty)
        #expect(ClaudeStreamParser.parse("[1,2]").isEmpty)
        #expect(ClaudeStreamParser.parse(#"{"type":"evento_futuro","x":1}"#).isEmpty)
        #expect(ClaudeStreamParser.parse(#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hmm"}}}"#).isEmpty)
        #expect(ClaudeStreamParser.parse(#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"segreto"}]}}"#).isEmpty)
        // Messaggi di un sotto-agente: non sono la risposta della chat.
        #expect(ClaudeStreamParser.parse(#"{"type":"assistant","parent_tool_use_id":"toolu_x","message":{"content":[{"type":"text","text":"interno"}]}}"#).isEmpty)
    }

    @Test func rateLimitIsAnEventOnlyWhenNotAllowed() {
        #expect(ClaudeStreamParser.parse(#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796024400}}"#).isEmpty)
        #expect(ClaudeStreamParser.parse(#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1796024400}}"#)
            == [.rateLimited(ChatRateLimit(status: "rejected", resetsAt: Date(timeIntervalSince1970: 1796024400)))])
    }

    @Test func resultWithErrorCarriesErrorsAndDenials() {
        let line = #"{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"session_id":"abc","total_cost_usd":0,"permission_denials":[{"tool_name":"Write"}],"errors":["No conversation found with session ID: abc"]}"#
        guard case .result(let result) = ClaudeStreamParser.parse(line).first else {
            Issue.record("nessun result")
            return
        }
        #expect(result.isError)
        #expect(result.subtype == "error_during_execution")
        #expect(result.errors == ["No conversation found with session ID: abc"])
        #expect(result.permissionDenials == 1)
    }

    @Test func toolResultWithBlocksAndErrorsAndLongContentIsTruncated() {
        let blocks = #"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"riga A"},{"type":"text","text":"riga B"}]}]}}"#
        #expect(ClaudeStreamParser.parse(blocks) == [.toolResult(id: "t1", isError: true, preview: "riga A\nriga B")])
        let long = (1...40).map { "riga \($0)" }.joined(separator: "\n")
        let preview = ToolSummary.preview(of: long)
        #expect(preview.split(separator: "\n").count == ToolSummary.previewLines + 1)
        #expect(preview.hasSuffix("\n…"))
        #expect(ToolSummary.preview(of: String(repeating: "x", count: 10_000)).count <= ToolSummary.previewCharacters + 2)
    }

    @Test func toolSummariesAreCompact() {
        #expect(ToolSummary.summary(name: "Read", input: ["file_path": "Package.swift"]) == "Package.swift")
        #expect(ToolSummary.summary(name: "Read", input: ["file_path": NSHomeDirectory() + "/p/a.swift"]) == "~/p/a.swift")
        #expect(ToolSummary.summary(name: "Bash", input: ["command": "git status\n&& ls"]) == "git status ⏎ && ls")
        #expect(ToolSummary.summary(name: "Bash", input: ["command": String(repeating: "a", count: 200)]).count == ToolSummary.summaryLength)
        #expect(ToolSummary.summary(name: "Grep", input: ["pattern": "TODO"]) == "TODO")
        #expect(ToolSummary.summary(name: "Grep", input: ["pattern": "TODO", "path": "/tmp/x"]) == "TODO in /tmp/x")
        #expect(ToolSummary.summary(name: "Glob", input: ["pattern": "**/*.swift"]) == "**/*.swift")
        #expect(ToolSummary.summary(name: "Sconosciuto", input: ["b": "due", "a": "uno"]) == "uno")
    }
}

struct LineBufferTests {
    @Test func linesSplitAcrossChunksAreJoined() {
        var buffer = LineBuffer()
        #expect(buffer.append(Data(#"{"type":"sys"#.utf8)).isEmpty)
        #expect(buffer.append(Data("tem\"}\n{\"a\"".utf8)) == [#"{"type":"system"}"#])
        #expect(buffer.append(Data(":1}\r\n\n".utf8)) == [#"{"a":1}"#, ""])
        #expect(buffer.finish() == nil)
        #expect(buffer.append(Data("ultima senza a capo".utf8)).isEmpty)
        #expect(buffer.finish() == "ultima senza a capo")
    }

    @Test func multibyteUTF8SplitBetweenChunksIsDecodedWhole() {
        let line = "Perché è così? 😀 — ok\n"
        let bytes = Array(line.utf8)
        // Ogni taglio possibile, anche a metà di «é», «è», «😀», «—».
        for cut in 1..<bytes.count {
            var buffer = LineBuffer()
            var lines = buffer.append(Data(bytes[..<cut]))
            lines += buffer.append(Data(bytes[cut...]))
            #expect(lines == ["Perché è così? 😀 — ok"], "taglio a \(cut)")
        }
    }

    @Test func veryLongLineArrivesInManySmallChunks() {
        let text = String(repeating: "àbc", count: 200_000)
        let line = #"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":""# + text + #""}}}"# + "\n"
        let data = Data(line.utf8)
        var buffer = LineBuffer()
        var lines: [String] = []
        var offset = 0
        while offset < data.count {
            let end = min(offset + 4093, data.count)
            lines += buffer.append(data.subdata(in: offset..<end))
            offset = end
        }
        #expect(lines.count == 1)
        #expect(ClaudeStreamParser.parse(lines[0]) == [.textDelta(text)])
    }

    @Test func fixtureInOddChunksParsesLikeWholeLines() {
        let data = ClaudeStreamFixture.data
        var buffer = LineBuffer()
        var events: [ChatEvent] = []
        var offset = 0
        var size = 1
        while offset < data.count {
            let end = min(offset + size, data.count)
            events += buffer.append(data.subdata(in: offset..<end)).flatMap(ClaudeStreamParser.parse)
            offset = end
            size = size % 97 + 7
        }
        #expect(events == ClaudeStreamFixture.lines.flatMap(ClaudeStreamParser.parse))
    }
}

struct ChatTranscriptTests {
    private func apply(_ events: [ChatEvent]) -> [Conversation.Message] {
        var messages: [Conversation.Message] = [.init(role: .user, text: "domanda", date: .now)]
        for event in events { ChatTranscript.apply(event, to: &messages, now: .now) }
        return messages
    }

    @Test func assistantBlockReconcilesDeltasWithoutDuplicating() {
        let messages = apply([.textDelta("Cia"), .textDelta("o, mon"), .assistantText("Ciao, mondo!")])
        #expect(messages.count == 2)
        #expect(messages[1].role == .assistant)
        #expect(messages[1].text == "Ciao, mondo!")
        #expect(messages[1].status == .complete)
    }

    @Test func withoutDeltasTheAssistantBlockIsUsed() {
        let messages = apply([.assistantText("Solo blocco")])
        #expect(messages.map(\.text) == ["domanda", "Solo blocco"])
    }

    @Test func textToolTextMakesSeparateMessagesInOrder() {
        var messages = apply([
            .textDelta("Guardo"), .assistantText("Guardo il file."),
            .toolStarted(id: "t1", name: "Read"), .toolInput(id: "t1", name: "Read", summary: "Package.swift"),
            .toolResult(id: "t1", isError: false, preview: "// swift-tools-version"),
            .textDelta("Fatto"), .textDelta("."), .assistantText("Fatto."),
        ])
        #expect(messages.map(\.role) == [.user, .assistant, .tool, .assistant])
        #expect(messages[2].tool == .init(id: "t1", name: "Read", summary: "Package.swift", isError: false, resultPreview: "// swift-tools-version"))
        #expect(messages[2].status == .complete)
        #expect(messages[3].text == "Fatto.")
        ChatTranscript.finishTurn(&messages, interrupted: false)
        #expect(messages.allSatisfy { $0.status == .complete })
    }

    @Test func interruptedTurnKeepsThePartialMarkedInterrupted() {
        var messages = apply([.textDelta("A metà"), .toolStarted(id: "t2", name: "Bash")])
        // Uno strumento iniziato completa il testo che lo precede.
        #expect(messages[1].status == .complete)
        messages = apply([.textDelta("A metà")])
        ChatTranscript.finishTurn(&messages, interrupted: true)
        #expect(messages[1].text == "A metà")
        #expect(messages[1].status == .interrupted)
        var tool = apply([.toolStarted(id: "t3", name: "Bash")])
        ChatTranscript.finishTurn(&tool, interrupted: false)
        #expect(tool[1].status == .interrupted)
    }

    @Test func toolErrorIsMarked() {
        let messages = apply([.toolInput(id: "t4", name: "Read", summary: "x"), .toolResult(id: "t4", isError: true, preview: "File does not exist.")])
        #expect(messages[1].status == .error)
        #expect(messages[1].tool?.isError == true)
    }
}

struct ChatFailureTests {
    private func end(exit: Int32? = 0, result: ChatTurnResult? = nil, lines: [String] = [], rateLimit: ChatRateLimit? = nil, stopped: Bool = false) -> ChatRunEnd {
        ChatRunEnd(process: .init(exitCode: exit, signal: exit == nil ? SIGKILL : nil, stopped: stopped, killed: false, duration: 1), result: result, plainLines: lines, rateLimit: rateLimit)
    }

    private func result(error: Bool, text: String? = nil, errors: [String] = []) -> ChatTurnResult {
        ChatTurnResult(sessionID: "s", subtype: error ? "error_during_execution" : "success", isError: error, text: text, errors: errors, numTurns: 1, durationMS: 1, costUSD: nil, terminalReason: nil, permissionDenials: 0)
    }

    @Test func successAndStopAreNotFailures() {
        #expect(end(result: result(error: false)).failure == nil)
        #expect(end(exit: nil, stopped: true).failure == nil)
    }

    @Test func nonZeroExitWithAPlainLineGoesInTheError() {
        let failure = end(exit: 1, lines: ["Errore: qualcosa è andato storto"]).failure
        #expect(failure?.lines == ["Errore: qualcosa è andato storto"])
        #expect(failure?.kind == .generic)
        #expect(end(exit: 2).failure?.lines == ["Claude Code è uscito con exit code 2."])
        #expect(end(exit: nil).failure?.lines == ["Claude Code è stato terminato dal segnale 9."])
        // Exit 0 ma nessun result: turno non concluso.
        #expect(end().failure?.lines == ["Claude Code è uscito senza concludere il turno."])
    }

    @Test func knownErrorsGetTheirHints() {
        let missing = end(result: result(error: true, errors: ["No conversation found with session ID: x"]), lines: ["No conversation found with session ID: x"]).failure
        #expect(missing?.kind == .sessionNotFound)
        #expect(missing?.lines == ["No conversation found with session ID: x"])
        #expect(missing?.hint == AgentFailureHint.claudeSessionMissing)

        let login = end(exit: 1, result: result(error: true, text: "Invalid API key · Please run /login")).failure
        #expect(login?.kind == .notAuthenticated)
        #expect(login?.hint == AgentFailureHint.claudeLogin)
        #expect(end(exit: 1, lines: ["API Error: 401 unauthorized"]).failure?.kind == .notAuthenticated)

        let resets = Date(timeIntervalSince1970: 1796024400)
        let limited = end(exit: 1, result: result(error: true, text: "Claude AI usage limit reached"), rateLimit: .init(status: "rejected", resetsAt: resets)).failure
        #expect(limited?.kind == .rateLimited)
        #expect(limited?.hint == "Limite di utilizzo di Claude raggiunto: si ripristina alle \(DateText.time(resets)).")
        #expect(AgentFailureHint.claudeHint(for: .claudeNotFound) == "Installa Claude Code o impostane il percorso in Impostazioni › Agenti.")
    }
}

struct ChatInvocationTests {
    @Test func firstMessageUsesSessionIDThenResume() throws {
        let first = try ChatInvocation.arguments(prompt: "-ciao", sessionID: "abc", resume: false, mode: .readOnly, settings: ChatSettings())
        #expect(first == [
            "-p", " -ciao", "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--session-id", "abc", "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep", "--allowedTools", "Read Glob Grep",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit Bash",
        ])
        let next = try ChatInvocation.arguments(prompt: "e poi?", sessionID: "abc", resume: true, mode: .plan, settings: ChatSettings(model: "sonnet", extraArguments: ["--max-turns", "5"]))
        #expect(next.contains("--resume") && !next.contains("--session-id"))
        #expect(next.suffix(4) == ["--model", "sonnet", "--max-turns", "5"])
        #expect(next[next.firstIndex(of: "--permission-mode")! + 1] == "plan")
        let edit = try ChatInvocation.arguments(prompt: "x", sessionID: "abc", resume: true, mode: .edit, settings: ChatSettings())
        #expect(edit[edit.firstIndex(of: "--permission-mode")! + 1] == "acceptEdits")
        #expect(edit[edit.firstIndex(of: "--allowedTools")! + 1] == "Read Glob Grep Edit Write")
        #expect(edit[edit.firstIndex(of: "--tools")! + 1] == "Read,Glob,Grep,Edit,Write")
        #expect(!edit[edit.firstIndex(of: "--tools")! + 1].contains("Bash"))
        #expect(!ChatSettings(extraArguments: ["--setting-sources", "project"]).issues.isEmpty)
        for mode in ChatMode.allCases {
            let arguments = try ChatInvocation.arguments(prompt: "x", sessionID: "s", resume: false, mode: mode, settings: ChatSettings())
            #expect(AgentSafety.dangerousArguments(in: arguments).isEmpty)
            #expect(!arguments.contains("bypassPermissions"))
        }
    }

    @Test func dangerousAndReservedExtrasAreRejected() {
        #expect(!ChatSettings(extraArguments: ["--dangerously-skip-permissions"]).issues.isEmpty)
        #expect(!ChatSettings(extraArguments: ["--permission-mode", "bypassPermissions"]).issues.isEmpty)
        #expect(!ChatSettings(extraArguments: ["--permission-mode=acceptEdits"]).issues.isEmpty)
        #expect(!ChatSettings(extraArguments: ["--allowedTools", "Bash"]).issues.isEmpty)
        #expect(!ChatSettings(extraArguments: ["--resume", "x"]).issues.isEmpty)
        #expect(!ChatSettings(model: "sonnet --yolo").issues.isEmpty)
        #expect(ChatSettings(model: "opus", extraArguments: ["--max-turns", "5"]).issues.isEmpty)
        #expect(throws: ChatInvocation.InvalidSettings.self) {
            try ChatInvocation.arguments(prompt: "x", sessionID: "s", resume: false, mode: .readOnly, settings: ChatSettings(extraArguments: ["--dangerously-skip-permissions"]))
        }
    }

    @Test func titleComesFromTheFirstMessage() {
        #expect(Conversation.title(from: "  \n Come funziona il login?\nseconda riga") == "Come funziona il login?")
        let long = Conversation.title(from: String(repeating: "parola ", count: 20))
        #expect(long.count <= Conversation.titleLength && long.hasSuffix("…"))
        #expect(Conversation.title(from: "   ") == Conversation.defaultTitle)
    }
}
