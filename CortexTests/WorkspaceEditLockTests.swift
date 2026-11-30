import Foundation
import Testing
@testable import Cortex

/// Blocco di scrittura per spazio di lavoro: logica pura.
@MainActor
struct WorkspaceEditLockTests {
    @Test func acquireReleaseAndIdempotentReacquire() throws {
        let temp = try TemporaryDirectory()
        let lock = WorkspaceEditLock()
        let a = UUID()
        #expect(lock.holder(for: temp.url.path) == nil)
        #expect(lock.acquire(path: temp.url.path, chatID: a, title: "A") == nil)
        #expect(lock.acquire(path: temp.url.path, chatID: a, title: "A") == nil)
        #expect(lock.isHeld(by: a))
        #expect(lock.holder(for: temp.url.path) == .chat(id: a, title: "A"))
        lock.release(chatID: a)
        #expect(!lock.isHeld(by: a))
        #expect(lock.holder(for: temp.url.path) == nil)
        lock.release(chatID: a)
    }

    @Test func contentionOnTheSameFolderAndNoInterferenceAcrossFolders() throws {
        let temp = try TemporaryDirectory()
        let one = try temp.makeDirectory("uno")
        let two = try temp.makeDirectory("due")
        let lock = WorkspaceEditLock()
        let (a, b, c) = (UUID(), UUID(), UUID())
        #expect(lock.acquire(path: one.path, chatID: a, title: "A") == nil)
        #expect(lock.acquire(path: one.path, chatID: b, title: "B") == .chat(id: a, title: "A"))
        #expect(lock.acquire(path: two.path, chatID: c, title: "C") == nil)
        #expect(!lock.isHeld(by: b))
        lock.release(chatID: a)
        // Al rilascio il blocco va a chi lo chiede per primo.
        #expect(lock.acquire(path: one.path, chatID: b, title: "B") == nil)
        #expect(lock.acquire(path: one.path, chatID: a, title: "A") == .chat(id: b, title: "B"))
        #expect(lock.holder(for: two.path) == .chat(id: c, title: "C"))
    }

    @Test func equivalentPathsShareTheKey() throws {
        let temp = try TemporaryDirectory()
        let real = try temp.makeDirectory("reale")
        let link = temp.url.appendingPathComponent("collegamento")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: real)
        #expect(WorkspaceEditLock.key(for: link.path) == WorkspaceEditLock.key(for: real.path))
        #expect(WorkspaceEditLock.key(for: real.path + "/") == WorkspaceEditLock.key(for: real.path))
        #expect(WorkspaceEditLock.key(for: real.path + "/./x/..") == WorkspaceEditLock.key(for: real.path))
        let tmp = "/tmp/cortex-lock-\(UUID().uuidString)"
        try FileManager.default.createDirectory(atPath: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(atPath: tmp) }
        #expect(WorkspaceEditLock.key(for: tmp) == WorkspaceEditLock.key(for: "/private" + tmp))
        let lock = WorkspaceEditLock()
        let a = UUID()
        #expect(lock.acquire(path: link.path, chatID: a, title: "A") == nil)
        #expect(lock.acquire(path: real.path, chatID: UUID(), title: "B") == .chat(id: a, title: "A"))
    }

    @Test func aChatHoldsOneFolderAtATime() throws {
        let temp = try TemporaryDirectory()
        let lock = WorkspaceEditLock()
        let a = UUID()
        #expect(lock.acquire(path: try temp.makeDirectory("uno").path, chatID: a, title: "A") == nil)
        #expect(lock.acquire(path: try temp.makeDirectory("due").path, chatID: a, title: "A") == nil)
        #expect(lock.chatHolders.count == 1)
    }
}

/// Il blocco nei turni: preso solo con la scrittura, rilasciato sempre all'uscita del processo.
@MainActor
@Suite(.serialized)
struct WorkspaceEditLockTurnTests {
    private func editChat(_ fixture: ChatFixture, title: String? = nil) -> Conversation {
        let conversation = fixture.store.create(in: fixture.project)
        #expect(!fixture.store.setMode(.edit, for: conversation.id), "sulla cartella principale serve la conferma")
        #expect(fixture.store.conversation(id: conversation.id)?.mode == .readOnly)
        #expect(fixture.store.setMode(.edit, for: conversation.id, confirmingMainFolderWrite: true))
        if let title { fixture.store.rename(conversation.id, to: title) }
        return fixture.store.conversation(id: conversation.id) ?? conversation
    }

    private func sessionID(_ fixture: ChatFixture, _ id: UUID) -> String? {
        fixture.store.conversation(id: id)?.claudeSessionID
    }

    @Test func readOnlyNeverTakesTheLock() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, conversation.id))
        #expect(!store.editLock.isHeld(by: conversation.id))
        #expect(store.editLock.holder(for: fixture.project.rootPath) == nil)
        // E non è bloccata da chi scrive.
        let writer = UUID()
        #expect(store.editLock.acquire(path: fixture.project.rootPath, chatID: writer, title: "Altra") == nil)
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        store.editLock.release(chatID: writer)
    }

    @Test func editTurnHoldsTheLockAndReleasesItOnStop() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = editChat(fixture)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, conversation.id))
        #expect(store.editLock.isHeld(by: conversation.id))
        let call = try #require(try fixture.calls().last)
        #expect(call[call.firstIndex(of: "--permission-mode")! + 1] == "acceptEdits")
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(!store.editLock.isHeld(by: conversation.id))
        #expect(store.editLock.holder(for: fixture.project.rootPath) == nil)
    }

    @Test func lockIsReleasedOnSuccessErrorCrashAndSIGKILL() async throws {
        let fixture = try await ChatFixture(killTimeout: .milliseconds(500))
        let store = fixture.store
        let conversation = editChat(fixture)
        for prompt in ["ciao", "fallisci", "schianta"] {
            try await start(store, prompt, in: conversation.id, project: fixture.project)
            try await waitForTurn(store, conversation.id)
            #expect(!store.editLock.isHeld(by: conversation.id), "blocco appeso dopo «\(prompt)»")
        }
        #expect(store.conversation(id: conversation.id)?.messages.last?.failure?.lines.contains("Claude Code è stato terminato dal segnale 9.") == true)
        try await start(store, "blocca ignora-term", in: conversation.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, conversation.id))
        #expect(store.editLock.isHeld(by: conversation.id))
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(!store.editLock.isHeld(by: conversation.id))
    }

    @Test func lockIsReleasedOnModeWorkspaceChangeDeletionAndQuit() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let other = try fixture.temp.makeDirectory("wt")

        let byMode = editChat(fixture)
        try await start(store, "blocca", in: byMode.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, byMode.id))
        store.setMode(.readOnly, for: byMode.id)
        try await waitForTurn(store, byMode.id)
        #expect(!store.editLock.isHeld(by: byMode.id))

        let byWorkspace = editChat(fixture)
        try await start(store, "blocca", in: byWorkspace.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, byWorkspace.id))
        store.setWorkspace(ChatWorkspace(sessionID: UUID(), path: other.path, title: "Altro"), for: byWorkspace.id)
        try await waitForTurn(store, byWorkspace.id)
        #expect(!store.editLock.isHeld(by: byWorkspace.id))
        // La scrittura non passa da uno spazio all'altro.
        #expect(store.conversation(id: byWorkspace.id)?.mode == .readOnly)

        let byDeletion = editChat(fixture)
        try await start(store, "blocca", in: byDeletion.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, byDeletion.id))
        store.delete(byDeletion.id)
        #expect(!store.editLock.isHeld(by: byDeletion.id))
        try await waitForTurn(store, byDeletion.id)

        let byQuit = editChat(fixture)
        try await start(store, "blocca", in: byQuit.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, byQuit.id))
        await store.stopAll()
        #expect(store.editLock.chatHolders.isEmpty)
        #expect(!store.hasActiveTurns)
    }

    @Test func secondChatIsDowngradedThenGetsTheLockAfterRelease() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let first = editChat(fixture, title: "Prima")
        let second = editChat(fixture, title: "Seconda")
        try await start(store, "blocca", in: first.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, first.id))

        try await start(store, "ciao", in: second.id, project: fixture.project)
        try await waitForTurn(store, second.id)
        let downgraded = try #require(try fixture.calls().last)
        #expect(downgraded[downgraded.firstIndex(of: "--permission-mode")! + 1] == "default")
        #expect(store.conversation(id: second.id)?.messages.contains { $0.text.contains("occupata dalla chat «Prima»") } == true)
        #expect(store.conversation(id: second.id)?.mode == .edit)
        #expect(store.editLock.isHeld(by: first.id))

        store.stop(first.id)
        try await waitForTurn(store, first.id)
        try await start(store, "blocca", in: second.id, project: fixture.project)
        try await fixture.ready(sessionID(fixture, second.id))
        #expect(store.editLock.isHeld(by: second.id))
        let granted = try #require(try fixture.calls().last)
        #expect(granted[granted.firstIndex(of: "--permission-mode")! + 1] == "acceptEdits")
        store.stop(second.id)
        try await waitForTurn(store, second.id)
    }
}

/// Spazio di lavoro su un worktree vero e interazione con le Sessioni agente.
@MainActor
@Suite(.serialized)
struct ChatWorkspaceTests {
    @Test func worktreeWorkspaceRunsThereAndFallsBackWhenItDisappears() async throws {
        let repo = try await TemporaryRepository()
        let sessions = repo.makeStore()
        let fixture = try await ChatFixture(sessions: sessions, project: repo.project)
        let session = try await sessions.start(title: "Sistema il login", in: repo.project)
        let store = fixture.store
        let conversation = store.create(in: repo.project)
        let workspaces = store.availableWorkspaces(for: repo.project)
        #expect(workspaces == [.main, .session(session)])

        try await start(store, "ciao", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        store.setWorkspace(.session(session), for: conversation.id)
        // Sul worktree la scrittura si attiva senza conferma (ma il default resta sola lettura).
        #expect(store.conversation(id: conversation.id)?.mode == .readOnly)
        #expect(store.setMode(.edit, for: conversation.id))
        try await start(store, "e nel worktree?", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: session.worktreePath))
        let call = try #require(try fixture.calls().last)
        // Stessa sessione di Claude (--resume funziona da un'altra cartella) e nota sulla cartella.
        #expect(call.contains("--resume"))
        // Il finto scrive un argomento per riga: il prompt su più righe va ricomposto.
        let prompt = call[1..<call.firstIndex(of: "--output-format")!].joined(separator: "\n")
        #expect(prompt.hasPrefix("[Nota di Cortex: la cartella di lavoro ora è \(session.worktreePath)"))
        #expect(prompt.hasSuffix("]\n\ne nel worktree?"))
        #expect(store.conversation(id: conversation.id)?.messages.last { $0.role == .user }?.text == "e nel worktree?")

        // Il worktree sparisce: la chat lo dice subito (osservazione delle Sessioni), NON cambia
        // cartella da sola e blocca l'invio finché l'utente non sceglie.
        try await sessions.discard(session.id)
        try await eventually { store.conversation(id: conversation.id)?.workspaceLost == true }
        let after = try #require(store.conversation(id: conversation.id))
        #expect(after.workspace == .session(session))
        #expect(after.messages.last?.text.contains("scartata o eliminata") == true)
        #expect(after.messages.last?.text.contains("L'invio è bloccato") == true)
        #expect(store.sendUnavailableReason(conversation.id, project: repo.project) != nil)
        await #expect(throws: ConversationStore.SendError.workspaceMissing) {
            try await store.send("ancora?", in: conversation.id, project: repo.project)
        }
        #expect(store.conversation(id: conversation.id)?.messages.last { $0.role == .user }?.text == "e nel worktree?")
        // Persistito.
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(repo.project.id)
        #expect(reloaded.conversation(id: conversation.id)?.workspaceLost == true)
        // «Passa alla cartella principale (sola lettura)».
        store.setWorkspace(.main, for: conversation.id)
        let main = try #require(store.conversation(id: conversation.id))
        #expect(main.workspace == .main && main.mode == .readOnly && !main.workspaceLost)
        #expect(store.sendUnavailableReason(conversation.id, project: repo.project) == nil)
    }

    @Test func runningAgentSessionHoldsTheLockAndAWritingChatBlocksFollowUps() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        var custom = agents.provider(.custom)
        custom.continueArguments = ["--seguito", "{worktree}", "{prompt}"]
        agents.update(custom)
        let sessions = repo.makeStore(agents: agents)
        let fixture = try await ChatFixture(sessions: sessions, agents: agents, project: repo.project)
        let store = fixture.store
        let session = try await sessions.start(title: "Agente al lavoro", in: repo.project, agent: .init(provider: .custom, prompt: "dormi"))
        try await waitForFile(session.worktreeURL.appendingPathComponent("pronto.txt"))

        let conversation = store.create(in: repo.project, workspace: .session(session))
        #expect(store.setMode(.edit, for: conversation.id))
        let current = try #require(store.conversation(id: conversation.id))
        #expect(store.writeHolder(for: current, project: repo.project) == .agentSession(id: session.id, title: "Agente al lavoro"))
        try await start(store, "ciao", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        let downgraded = try #require(try fixture.calls().last)
        #expect(downgraded[downgraded.firstIndex(of: "--permission-mode")! + 1] == "default")
        #expect(store.conversation(id: conversation.id)?.messages.contains { $0.text.contains("occupata dalla sessione «Agente al lavoro»") } == true)

        sessions.stopAgent(session.id)
        await sessions.waitForAgent(session.id)
        #expect(store.writeHolder(for: current, project: repo.project) == nil)

        // Ora la chat scrive nel worktree: un seguito dell'agente non parte.
        try await start(store, "blocca", in: conversation.id, project: repo.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        #expect(store.editLock.isHeld(by: conversation.id))
        #expect(sessions.followUpUnavailableReason(session.id)?.contains("sta modificando questo worktree") == true)
        await #expect(throws: SessionStore.AgentError.self) {
            try await sessions.continueAgent(session.id, prompt: "continua")
        }
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(sessions.followUpUnavailableReason(session.id) == nil)
        try await sessions.discard(session.id)
    }
}
