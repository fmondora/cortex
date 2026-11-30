import Foundation
import Testing
@testable import Cortex

/// Permessi e rifiuti nei turni, con il Claude finto (mai il vero `claude`) e cartelle temporanee.
@MainActor
@Suite(.serialized)
struct ChatPermissionStoreTests {
    private func sessionID(_ fixture: ChatFixture, _ id: UUID) -> String? {
        fixture.store.conversation(id: id)?.claudeSessionID
    }

    private func notice(_ fixture: ChatFixture, _ id: UUID) throws -> (id: UUID, notice: PermissionNotice) {
        let message = try #require(fixture.store.conversation(id: id)?.messages.last { $0.permissionNotice != nil })
        return (message.id, try #require(message.permissionNotice))
    }

    /// Il prompt (può andare a capo: il finto scrive un argomento per riga) e il resto.
    private func split(_ call: [String]) throws -> (prompt: String, rest: [String]) {
        let end = try #require(call.firstIndex(of: "--output-format"))
        #expect(call.first == "-p")
        return (call[1..<end].joined(separator: "\n"), Array(call[end...]))
    }

    @Test func denialsBecomeAnInlineNoticeAndToolRowsAreDenied() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "nega-tutto", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let current = try #require(store.conversation(id: conversation.id))
        let tools = current.messages.compactMap(\.tool)
        #expect(tools.map(\.name) == ["Bash", "mcp__fx__ping"])
        #expect(tools.map(\.denial) == [.denied, .denied])
        #expect(current.knownMCPServers == ["mcp__fx", "mcp__plugin_p_s"])
        let (_, notice) = try notice(fixture, conversation.id)
        #expect(current.messages.last?.permissionNotice == notice)
        #expect(notice.state == .pending)
        #expect(notice.denials.map(\.title) == ["Bash (./bin/gws-sacred.sh gmail +triage)", "mcp__fx__ping"])
        #expect(current.messages.last?.text == "Permessi negati: Claude non ha potuto usare Bash (./bin/gws-sacred.sh gmail +triage), mcp__fx__ping.")
        #expect(store.suggestions(for: notice, in: current, project: fixture.project) == [
            .rule("Bash(./bin/gws-sacred.sh:*)", alternative: nil, note: nil),
            .rule("mcp__fx__ping", alternative: "mcp__fx", note: nil),
        ])
        // Persistito: il riquadro sopravvive a un riavvio.
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversation(id: conversation.id)?.messages.last?.permissionNotice == notice)
    }

    @Test func allowAllThenResendRelaunchesWithTheRulesWithoutDuplicatingTheMessage() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "nega-tutto", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let (noticeID, _) = try notice(fixture, conversation.id)
        let sid = try #require(sessionID(fixture, conversation.id))

        #expect(store.grant([.rule("Bash(*)")], notice: noticeID, in: conversation.id) != [])
        #expect(store.conversation(id: conversation.id)?.permissions == .safe)

        #expect(store.grant([.rule("Bash(./bin/gws-sacred.sh:*)"), .rule("mcp__fx__ping")], notice: noticeID, in: conversation.id).isEmpty)
        let permissions = try #require(store.conversation(id: conversation.id)?.permissions)
        #expect(permissions == ChatPermissions(bash: .rules, bashRules: ["Bash(./bin/gws-sacred.sh:*)"], mcp: .allowlist, mcpRules: ["mcp__fx__ping"]))
        #expect(try notice(fixture, conversation.id).notice.state == .allowed)
        #expect(try notice(fixture, conversation.id).notice.added == ["Bash(./bin/gws-sacred.sh:*)", "mcp__fx__ping"])
        // Nel progetto no.
        #expect(store.permissionDefaults.permissions(for: fixture.project.id) == .safe)

        let callsBefore = try fixture.calls().count
        await store.resendAfterGrant(notice: noticeID, in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let calls = try fixture.calls()
        #expect(calls.count == callsBefore + 1)
        let (prompt, rest) = try split(try #require(calls.last))
        #expect(prompt == "[Nota di Cortex: permessi aggiunti in questa chat: Bash(./bin/gws-sacred.sh:*), mcp__fx__ping. Riprova la richiesta.]\n\nnega-tutto")
        #expect(rest == [
            "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--resume", sid, "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep,Bash",
            "--allowedTools", "Read Glob Grep Bash(./bin/gws-sacred.sh:*) mcp__fx__ping",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit",
        ])
        let messages = try #require(store.conversation(id: conversation.id)?.messages)
        #expect(messages.count { $0.role == .user } == 1)
        #expect(messages.contains { $0.role == .system && $0.text == "Permesso aggiunto: Bash(./bin/gws-sacred.sh:*), mcp__fx__ping. Rimando l'ultimo messaggio." })
        #expect(messages.first { $0.id == noticeID }?.permissionNotice?.state == .resent)
        // Il blocco preso per Bash è stato rilasciato a fine turno.
        #expect(!store.editLock.isHeld(by: conversation.id))
    }

    @Test func allowInTheProjectWritesTheDefaultsAndNewChatsCopyThem() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "nega-tutto", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let (noticeID, _) = try notice(fixture, conversation.id)
        #expect(store.grant([.rule("mcp__fx")], notice: noticeID, in: conversation.id, inProject: true).isEmpty)
        let expected = ChatPermissions(mcp: .allowlist, mcpRules: ["mcp__fx"])
        #expect(store.conversation(id: conversation.id)?.permissions == expected)
        #expect(store.permissionDefaults.permissions(for: fixture.project.id) == expected)
        let file = fixture.support.appendingPathComponent("chat-permissions.json")
        #expect(try String(contentsOf: file, encoding: .utf8).contains("mcp__fx"))

        // Una chat nuova copia i predefiniti, poi è indipendente.
        let copy = store.create(in: fixture.project)
        #expect(copy.permissions == expected)
        #expect(store.setPermissions(.safe, for: copy.id).isEmpty)
        #expect(store.permissionDefaults.permissions(for: fixture.project.id) == expected)
        #expect(fixture.makeStore().permissionDefaults.permissions(for: fixture.project.id) == expected)
        // Un altro progetto resta sicuro.
        let other = Project(folder: try fixture.temp.makeDirectory("altro"))
        #expect(store.create(in: other).permissions == .safe)
    }

    @Test func noDenialsMeansNoNotice() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "ciao", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let messages = try #require(store.conversation(id: conversation.id)?.messages)
        #expect(!messages.contains { $0.permissionNotice != nil })
        #expect(!messages.contains { $0.text.contains("Permessi negati") })
        #expect(messages.compactMap(\.tool).allSatisfy { $0.denial == nil })
    }

    @Test func writeDenialOffersEditMode() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "scrivi senza permesso", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let (noticeID, notice) = try notice(fixture, conversation.id)
        let current = try #require(store.conversation(id: conversation.id))
        #expect(store.suggestions(for: notice, in: current, project: fixture.project) == [.switchToEdit])
        #expect(store.grant([.editMode], notice: noticeID, in: conversation.id).isEmpty)
        #expect(store.conversation(id: conversation.id)?.mode == .edit)
        #expect(try self.notice(fixture, conversation.id).notice.added == ["Modifica"])
    }

    @Test func bashTakesTheWriteLockAndIsDowngradedWhenBusy() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let first = store.create(in: fixture.project)
        store.rename(first.id, to: "Prima")
        #expect(store.setPermissions(ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"]), for: first.id).isEmpty)
        let second = store.create(in: fixture.project)
        #expect(store.setPermissions(ChatPermissions(bash: .full), for: second.id).isEmpty)

        try await start(store, "blocca", in: first.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, first.id))
        #expect(store.editLock.isHeld(by: first.id))

        try await start(store, "ciao", in: second.id, project: fixture.project)
        try await waitForTurn(store, second.id)
        let downgraded = try #require(try fixture.calls().last)
        #expect(downgraded[downgraded.firstIndex(of: "--tools")! + 1] == "Read,Glob,Grep")
        #expect(downgraded[downgraded.firstIndex(of: "--allowedTools")! + 1] == "Read Glob Grep")
        #expect(downgraded[downgraded.firstIndex(of: "--disallowedTools")! + 1] == "Edit Write MultiEdit NotebookEdit Bash")
        #expect(store.conversation(id: second.id)?.messages.contains { $0.text.contains("occupata dalla chat «Prima»: questo turno parte in sola lettura, senza Bash.") } == true)
        #expect(store.conversation(id: second.id)?.permissions.bash == .full)

        store.stop(first.id)
        try await waitForTurn(store, first.id)
        #expect(!store.editLock.isHeld(by: first.id))
        try await start(store, "blocca", in: second.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, second.id))
        #expect(store.editLock.isHeld(by: second.id))
        let granted = try #require(try fixture.calls().last)
        #expect(granted[granted.firstIndex(of: "--allowedTools")! + 1] == "Read Glob Grep Bash")
        // Cambiare i permessi durante il turno lo ferma e rilascia il blocco.
        #expect(store.setPermissions(.safe, for: second.id).isEmpty)
        try await waitForTurn(store, second.id)
        #expect(!store.editLock.isHeld(by: second.id))
        #expect(store.conversation(id: second.id)?.messages.contains { $0.text == "Interrotto." } == true)
    }

    @Test func mcpAndProjectSettingsDoNotTakeTheLockAndWorkspaceChangeTurnsBashOff() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try "{\"mcpServers\":{\"fx\":{\"command\":\"python3\"}}}".write(to: fixture.project.rootURL.appendingPathComponent(".mcp.json"), atomically: true, encoding: .utf8)
        #expect(store.setPermissions(ChatPermissions(projectServers: true, mcp: .all), for: conversation.id).isEmpty)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, conversation.id))
        #expect(!store.editLock.isHeld(by: conversation.id))
        let call = try #require(try fixture.calls().last)
        #expect(call[call.firstIndex(of: "--setting-sources")! + 1] == "user,project,local")
        // «Tutti»: i server del .mcp.json dello spazio di lavoro.
        #expect(call[call.firstIndex(of: "--allowedTools")! + 1] == "Read Glob Grep mcp__fx")
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)

        #expect(store.setPermissions(ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"]), for: conversation.id).isEmpty)
        let other = try fixture.temp.makeDirectory("wt")
        store.setWorkspace(ChatWorkspace(sessionID: UUID(), path: other.path, title: "Altro"), for: conversation.id)
        let moved = try #require(store.conversation(id: conversation.id))
        #expect(moved.permissions.bash == .off)
        #expect(moved.permissions.bashRules == ["Bash(git status:*)"])
        #expect(moved.messages.last?.text.contains("Bash è stato spento") == true)
    }

    @Test func endMarkerIsSavedVerbatimAndOnlySplitForDisplay() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "marcatore", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let text = try #require(store.conversation(id: conversation.id)?.messages.last { $0.role == .assistant }?.text)
        #expect(text == "Fatto.\n\n◇")
        #expect(ChatEndMarker.split(text) == ("Fatto.", true))
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversation(id: conversation.id)?.messages.last { $0.role == .assistant }?.text == "Fatto.\n\n◇")
        #expect(try String(contentsOf: try #require(store.chatFileURL(conversation.id)), encoding: .utf8).contains("Fatto.\\n\\n◇"))
    }
}
