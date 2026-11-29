import Foundation
import Testing
@testable import Cortex

/// Messaggi di seguito: argomenti per continuare la conversazione dell'agente nel worktree.
struct AgentContinueArgumentsTests {
    @Test func defaultContinueArgumentsAreExactArrays() {
        let tools = "Bash Edit Write Read Glob Grep"
        #expect(AgentProvider.defaults(for: .claude).continueArguments
            == ["-p", "{prompt}", "--continue", "--permission-mode", "acceptEdits", "--allowedTools", tools])
        #expect(AgentProvider.defaults(for: .codex).continueArguments
            == ["exec", "resume", "--last", "-m", "gemma4:26b-a4b-it-q8_0", "-c", "model_provider=ollama", "-c", "sandbox_mode=workspace-write", "{prompt}"])
        #expect(AgentProvider.defaults(for: .qwen).continueArguments
            == ["--continue", "--auth-type", "openai", "-m", "gemma4:26b-a4b-it-q8_0", "--approval-mode", "auto-edit", "--output-format", "text", "{prompt}"])
        #expect(AgentProvider.defaults(for: .gemini).continueArguments
            == ["--resume", "latest", "-p", "{prompt}", "--approval-mode", "auto_edit"])
        #expect(AgentProvider.defaults(for: .grok).continueArguments
            == ["-p", "{prompt}", "--continue", "--permission-mode", "acceptEdits", "--cwd", "{worktree}", "--output-format", "plain", "--no-alt-screen"])
        #expect(AgentProvider.defaults(for: .custom).continueArguments.isEmpty)
        #expect(!AgentProvider.defaults(for: .custom).canContinue)
        for provider in AgentProvider.allDefaults where provider.kind != .custom {
            #expect(provider.canContinue)
            #expect(provider.configurationIssues.isEmpty, "\(provider.name): \(provider.configurationIssues)")
            #expect(AgentSafety.dangerousArguments(in: provider.continueArguments).isEmpty, "\(provider.name)")
        }
    }

    @Test func continuingUsesTheContinueArgumentsWithThePromptAsOneArgument() {
        let grok = AgentProvider.defaults(for: .grok)
        let prompt = "Aggiungi \"test\"\ne poi; $HOME"
        let resolved = grok.resolvedArguments(prompt: prompt, worktree: "/w t", continuing: true)
        #expect(resolved == ["-p", prompt, "--continue", "--permission-mode", "acceptEdits", "--cwd", "/w t", "--output-format", "plain", "--no-alt-screen"])
        #expect(grok.resolvedArguments(prompt: prompt, worktree: "/w t") == grok.resolvedArguments(prompt: prompt, worktree: "/w t", continuing: false))
        #expect(!grok.resolvedArguments(prompt: prompt, worktree: "/w t").contains("--continue"))

        let command = AgentProvider.defaults(for: .codex).command(
            prompt: "-x", worktree: URL(fileURLWithPath: "/w"), executablePath: "/bin/codex", searchPath: "/bin",
            continuing: true, baseEnvironment: [:]
        )
        #expect(command.arguments.prefix(3) == ["exec", "resume", "--last"])
        #expect(command.arguments.last == " -x")
        #expect(command.workingDirectory.path == "/w")
    }

    @Test func dangerousContinueArgumentsAreReportedAndPromptIsRequired() {
        var claude = AgentProvider.defaults(for: .claude)
        claude.continueArguments += ["--dangerously-skip-permissions"]
        #expect(claude.dangerousArguments == ["--dangerously-skip-permissions"])
        // Lo stesso flag in entrambi gli elenchi si segnala una volta.
        claude.arguments += ["--dangerously-skip-permissions"]
        #expect(claude.dangerousArguments == ["--dangerously-skip-permissions"])

        var qwen = AgentProvider.defaults(for: .qwen)
        qwen.continueArguments = ["--continue"]
        #expect(qwen.configurationIssues.contains { $0.contains("per continuare") })
        qwen.continueArguments = []
        #expect(qwen.configurationIssues.isEmpty)
    }
}

@MainActor
@Suite(.serialized)
struct AgentContinueFileTests {
    @Test func aFileWithoutContinueArgumentsGetsTheDefaultsOnlyWithDefaultArguments() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let url = support.appendingPathComponent("agents.json")
        // Claude e Grok come li scriveva il round 7d (default mai modificati), Claude con un
        // argomento personalizzato, più un Personalizzato.
        let claude = #"{"kind":"claude","name":"Claude Code","executable":"claude","arguments":["-p","{prompt}","--model","sonnet"],"environment":{}}"#
        let grok = #"{"kind":"grok","name":"Grok Build","executable":"grok","arguments":["-p","{prompt}","--permission-mode","acceptEdits","--cwd","{worktree}","--output-format","plain","--no-alt-screen"],"environment":{}}"#
        let custom = #"{"kind":"custom","name":"Mio","executable":"/bin/echo","arguments":["{prompt}"],"environment":{}}"#
        let providers: String = [claude, grok, custom].joined(separator: ",")
        let text: String = #"{"version":1,"providers":["# + providers + "]}"
        try Data(text.utf8).write(to: url)

        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(store.lastError == nil)
        #expect(store.provider(.grok) == .defaults(for: .grok))
        #expect(store.provider(.grok).isDefault)
        #expect(store.provider(.claude).arguments == ["-p", "{prompt}", "--model", "sonnet"])
        // Argomenti personalizzati: i default per continuare potrebbero allargare i permessi
        // (acceptEdits, Bash): restano vuoti finché l'utente non li imposta.
        #expect(store.provider(.claude).continueArguments.isEmpty)
        #expect(!store.provider(.claude).canContinue)
        #expect(store.provider(.custom).continueArguments.isEmpty)
    }

    @Test func editedContinueArgumentsArePersistedAndReset() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        var custom = store.provider(.custom)
        custom.continueArguments = ["--riprendi", "{prompt}"]
        store.update(custom)
        #expect(AgentStore(directory: support, searchPath: "/usr/bin").provider(.custom).continueArguments == ["--riprendi", "{prompt}"])
        store.resetToDefault(.custom)
        #expect(AgentStore(directory: support, searchPath: "/usr/bin").provider(.custom).continueArguments.isEmpty)
    }
}

@MainActor
@Suite(.serialized)
struct AgentFollowUpSessionTests {
    /// L'agente finto con argomenti per continuare: `--seguito <worktree> <prompt>`.
    private func makeContinuableAgent(in repo: TemporaryRepository) async throws -> AgentStore {
        let agents = try await makeFakeAgent(in: repo)
        var custom = agents.provider(.custom)
        custom.continueArguments = ["--seguito", "{worktree}", "{prompt}"]
        agents.update(custom)
        return agents
    }

    @Test func aFollowUpContinuesInTheSameWorktreeAndLog() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeContinuableAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Dialogo", in: repo.project, agent: .init(provider: .custom, prompt: "crea il file"))
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .waiting)
        #expect(store.followUpUnavailableReason(session.id) == nil)

        let followUp = "ora aggiungi \"altro\"\nsu due righe"
        #expect(try await store.continueAgent(session.id, prompt: followUp))
        #expect(store.session(id: session.id)?.status == .running)
        // Mentre gira non si accodano altri seguiti.
        #expect(try await store.continueAgent(session.id, prompt: "un altro") == false)
        #expect(store.followUpUnavailableReason(session.id) != nil)
        await store.waitForAgent(session.id)

        let done = try #require(store.session(id: session.id)?.agent)
        #expect(store.session(id: session.id)?.status == .waiting)
        #expect(done.prompt == "crea il file")
        #expect(done.turns.map(\.prompt) == ["crea il file", followUp])
        #expect(done.turns.map(\.isFollowUp) == [false, true])
        #expect(done.turns.allSatisfy { $0.exitCode == 0 && $0.startedAt != nil && $0.endedAt != nil })
        #expect(done.followUpCount == 1)
        // Il seguito arriva come un solo argomento, nello stesso worktree.
        #expect(try String(contentsOf: session.worktreeURL.appendingPathComponent("prompt.txt"), encoding: .utf8) == followUp)
        let log = try String(contentsOf: done.logURL, encoding: .utf8)
        #expect(log.components(separatedBy: "── Cortex · avvio ").count == 3)
        #expect(log.contains(" --worktree \(session.worktreeURL.path) 'crea il file'"))
        #expect(log.contains(" --seguito \(session.worktreeURL.path) 'ora aggiungi"))

        // Persistito con i turni.
        let reloaded = repo.makeStore(agents: agents)
        #expect(reloaded.session(id: session.id)?.agent == done)
        let json = try String(contentsOf: store.fileURL, encoding: .utf8)
        #expect(json.contains("\"turns\""))
        #expect(json.contains("\"isFollowUp\" : true"))
    }

    /// Se il processo del seguito non parte, il turno non resta e la sessione è com'era.
    @Test func aFollowUpThatCannotStartLeavesTheSessionAsItWas() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeContinuableAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Worktree sparito", in: repo.project, agent: .init(provider: .custom, prompt: "crea il file"))
        await store.waitForAgent(session.id)
        let before = try #require(store.session(id: session.id))
        // Il worktree sparisce fuori da Cortex: la cartella di lavoro del processo non c'è più.
        try FileManager.default.removeItem(at: session.worktreeURL)

        await #expect(throws: SessionStore.AgentError.self) {
            try await store.continueAgent(session.id, prompt: "ancora")
        }
        #expect(store.session(id: session.id) == before)
        #expect(!store.isAgentRunning(session.id))
        #expect(repo.makeStore(agents: agents).session(id: session.id)?.agent?.turns.count == 1)
    }

    /// Un merge concluso mentre l'agente usciva non torna «ti aspetta» o «errore».
    @Test func aCompletedSessionStaysCompletedWhenTheAgentExits() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeContinuableAgent(in: repo)
        let store = repo.makeStore(agents: agents, killTimeout: .milliseconds(300))
        let session = try await store.start(title: "Unita", in: repo.project, agent: .init(provider: .custom, prompt: "dormi a lungo"))
        try await waitForFile(session.worktreeURL.appendingPathComponent("pronto.txt"))
        store.markCompletedForTesting(session.id)
        store.stopAgent(session.id)
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .completed)
        #expect(store.session(id: session.id)?.agent?.signal != nil)
    }

    @Test func aFailedFollowUpIsRetriedAsAFollowUp() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeContinuableAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Seguito che fallisce", in: repo.project, agent: .init(provider: .custom, prompt: "crea il file"))
        await store.waitForAgent(session.id)

        try await store.continueAgent(session.id, prompt: "fallisci adesso")
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .failed)
        #expect(store.failureLines[session.id]?.last == "qualcosa è andato storto")
        #expect(store.session(id: session.id)?.agent?.turns.map(\.exitCode) == [0, 1])

        try await store.retryAgent(session.id)
        await store.waitForAgent(session.id)
        let run = try #require(store.session(id: session.id)?.agent)
        // «Riprova» rilancia l'ultimo turno senza aggiungerne, con gli argomenti per continuare.
        #expect(run.turns.count == 2)
        #expect(run.lastTurn.isFollowUp && run.lastTurn.prompt == "fallisci adesso")
        let log = try String(contentsOf: run.logURL, encoding: .utf8)
        #expect(log.components(separatedBy: " --seguito ").count == 3)
    }

    @Test func followUpsNeedContinueArgumentsAndText() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Senza seguito", in: repo.project, agent: .init(provider: .custom, prompt: "crea il file"))
        await store.waitForAgent(session.id)

        // Il Personalizzato di default non sa continuare: nessun turno aggiunto, niente lanciato.
        #expect(store.followUpUnavailableReason(session.id)?.contains("Impostazioni › Agenti") == true)
        await #expect(throws: AgentStore.LaunchError.cannotContinue(name: "Agente finto")) {
            try await store.continueAgent(session.id, prompt: "ancora")
        }
        #expect(store.session(id: session.id)?.agent?.turns.count == 1)
        #expect(store.session(id: session.id)?.status == .waiting)

        await #expect(throws: SessionStore.AgentError.emptyFollowUp) {
            try await store.continueAgent(session.id, prompt: "  \n ")
        }

        let manual = try await store.start(title: "Solo worktree", in: repo.project)
        await #expect(throws: SessionStore.AgentError.noAgent) {
            try await store.continueAgent(manual.id, prompt: "ciao")
        }
    }
}

@MainActor
struct AgentTurnsFileTests {
    @Test func anAgentWithoutTurnsBecomesTheFirstTurnAndTheFileStaysReadableByOlderBuilds() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let file = support.appendingPathComponent("sessions.json")
        let id = UUID()
        let json = """
        {"version": 2, "sessions": [
          {"id": "\(id)", "projectID": "\(UUID())", "title": "Agente", "slug": "agente", "branch": "cortex/agente",
           "baseBranch": "main", "repositoryPath": "/tmp/r", "worktreePath": "/tmp/w1", "createdAt": "2026-11-28T10:00:00Z",
           "status": "failed", "agent": {"provider": "grok", "providerName": "Grok Build", "prompt": "fai",
           "logPath": "/tmp/l.log", "startedAt": "2026-11-28T10:00:01Z", "endedAt": "2026-11-28T10:00:09Z", "exitCode": 2}}
        ]}
        """
        try Data(json.utf8).write(to: file)
        let store = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(store.lastError == nil)
        let run = try #require(store.session(id: id)?.agent)
        #expect(run.turns.count == 1)
        #expect(run.lastTurn.prompt == "fai" && !run.lastTurn.isFollowUp)
        #expect(run.exitCode == 2)
        #expect(run.startedAt == ISO8601DateFormatter().date(from: "2026-11-28T10:00:01Z"))
        #expect(run.endedAt == ISO8601DateFormatter().date(from: "2026-11-28T10:00:09Z"))

        // Scritto con i turni e con l'esito dell'ultimo al primo livello (come prima dei turni):
        // una build precedente legge ancora il file.
        var withFollowUp = run
        withFollowUp.appendFollowUp("seguito")
        withFollowUp.exitCode = 0
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        let agent = try #require(try JSONSerialization.jsonObject(with: encoder.encode(withFollowUp)) as? [String: Any])
        #expect(agent["exitCode"] as? Int == 0)
        #expect((agent["turns"] as? [[String: Any]])?.map { $0["exitCode"] as? Int } == [2, 0])
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        #expect(try decoder.decode(WorktreeSession.AgentRun.self, from: encoder.encode(withFollowUp)) == withFollowUp)
        #expect(SessionStore.fileVersion == 2)
    }

    @Test func turnTitlesAndOutcomes() {
        var run = WorktreeSession.AgentRun(provider: .claude, providerName: "Claude Code", prompt: "task", logPath: "/tmp/x.log")
        run.exitCode = 0
        run.appendFollowUp("seguito")
        #expect(AgentRunSection.turnTitle(run.turns[0], index: 0) == "Task")
        #expect(AgentRunSection.turnTitle(run.turns[1], index: 1) == "Seguito 1")
        #expect(AgentRunSection.outcomeText(run.turns[0], isRunning: false) == "terminato correttamente (exit code 0)")
        #expect(AgentRunSection.outcomeText(run, isRunning: false) == nil)
        run.signal = SIGTERM
        #expect(AgentRunSection.outcomeText(run, isRunning: false) == "fermato (segnale 15)")
        #expect(run.turns[0].signal == nil)
    }
}
