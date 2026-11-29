import Foundation
import Testing
@testable import Cortex

/// Agente FINTO: uno script sh scritto dal test in una cartella temporanea. Il comportamento
/// dipende dal prompt (terzo argomento: `--worktree <percorso> <prompt>`).
@MainActor
func makeFakeAgent(in repo: TemporaryRepository) async throws -> AgentStore {
    let bin = repo.temp.url.appendingPathComponent("finto-bin", isDirectory: true)
    let script = try writeScript("agente-finto", in: bin, #"""
    printf '%s' "$#" > argomenti.txt
    printf '%s' "$3" > prompt.txt
    echo "inizio in $2"
    echo "avviso su stderr" >&2
    case "$3" in
      *fallisci*)
        echo "riga 1"
        echo "qualcosa è andato storto" >&2
        exit 1 ;;
      *ignora*)
        trap '' TERM
        /bin/sleep 60 &
        echo $! > nipote.pid
        echo pronto > pronto.txt
        wait
        wait ;;
      *alterna*)
        i=1
        while [ $i -le 200 ]; do
          echo "out $i"
          echo "err $i" >&2
          i=$((i + 1))
        done ;;
      *ambiente*)
        echo "variabile: $CORTEX_PROVA"
        [ -n "$OPENAI_API_KEY" ] && echo "chiave presente"
        [ "$OPENAI_API_KEY" = "segreto-finto-123" ] && echo "chiave giusta"
        exit 3 ;;
      *dormi*)
        /bin/sleep 60 &
        echo $! > nipote.pid
        echo pronto > pronto.txt
        wait ;;
      *)
        echo "creato dall'agente" > creato.txt
        echo "fatto" ;;
    esac
    """#)
    let agents = AgentStore(directory: repo.temp.url.appendingPathComponent("support", isDirectory: true), searchPath: "/usr/bin:/bin")
    var custom = agents.provider(.custom)
    custom.name = "Agente finto"
    custom.executable = script.path
    custom.arguments = ["--worktree", "{worktree}", "{prompt}"]
    agents.update(custom)
    agents.detectIfNeeded()
    await agents.waitForDetection()
    #expect(agents.detection(for: .custom)?.isAvailable == true)
    return agents
}

/// Attende che compaia un file (lo script è pronto a ricevere segnali).
func waitForFile(_ url: URL) async throws {
    let deadline = ContinuousClock.now + .seconds(10)
    while !FileManager.default.fileExists(atPath: url.path), ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(20))
    }
    try #require(FileManager.default.fileExists(atPath: url.path), "file mai comparso: \(url.lastPathComponent)")
}

func isAlive(_ pid: pid_t) -> Bool { kill(pid, 0) == 0 }

@MainActor
@Suite(.serialized)
struct AgentSessionTests {
    static let prompt = "Crea il file: \"citazione\" con l'apostrofo\nseconda riga; $HOME `tick`"

    @Test func exitZeroWaitsForTheUserWithTheFileInTheDiffAndAFullLog() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Con agente", in: repo.project, agent: .init(provider: .custom, prompt: Self.prompt))
        await store.waitForAgent(session.id)

        let done = try #require(store.session(id: session.id))
        #expect(done.status == .waiting)
        #expect(!store.isAgentRunning(session.id))
        #expect(done.agent?.exitCode == 0)
        #expect(done.agent?.providerName == "Agente finto")
        #expect(done.agent?.prompt == Self.prompt)
        // Il prompt arriva come un solo argomento, byte per byte, senza shell di mezzo.
        let worktree = session.worktreeURL
        #expect(try String(contentsOf: worktree.appendingPathComponent("argomenti.txt"), encoding: .utf8) == "3")
        #expect(try String(contentsOf: worktree.appendingPathComponent("prompt.txt"), encoding: .utf8) == Self.prompt)
        // File creato nel cwd = worktree, e diff aggiornato.
        #expect(FileManager.default.fileExists(atPath: worktree.appendingPathComponent("creato.txt").path))
        #expect(store.diffs[session.id]?.files.map(\.path).contains("creato.txt") == true)

        let log = try String(contentsOf: try #require(done.agent?.logURL), encoding: .utf8)
        #expect(done.agent?.logPath == repo.temp.url.appendingPathComponent("support/logs/\(session.id.uuidString).log").path)
        #expect(log.hasPrefix("── Cortex · avvio "))
        #expect(log.contains("── Cortex · $ \(agents.detection(for: .custom)?.path ?? "?") --worktree \(worktree.path) 'Crea il file"))
        #expect(log.contains("── Cortex · cartella \(worktree.path)"))
        #expect(log.contains("inizio in \(worktree.path)"))
        #expect(log.contains("avviso su stderr"))
        #expect(log.contains("fatto"))
        #expect(log.contains("── Cortex · fine: exit code 0 · durata "))
        #expect(log.hasSuffix(" s\n"))

        // Persistito.
        let reloaded = repo.makeStore(agents: agents)
        #expect(reloaded.session(id: session.id)?.agent == done.agent)
        #expect(reloaded.session(id: session.id)?.status == .waiting)
    }

    @Test func exitOneIsAnErrorWithTheLastLinesAndRetryRunsTheSamePromptAgain() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Fallisce", in: repo.project, agent: .init(provider: .custom, prompt: "fallisci subito"))
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .failed)
        #expect(store.session(id: session.id)?.agent?.exitCode == 1)
        // Le ultime righe ci sono già insieme allo stato «errore», nell'ordine in cui lo script
        // le ha scritte (stdout e stderr alternati), senza le righe di Cortex.
        let lines = try #require(store.failureLines[session.id])
        #expect(lines == ["inizio in \(session.worktreeURL.path)", "avviso su stderr", "riga 1", "qualcosa è andato storto"])

        try await store.retryAgent(session.id)
        #expect(store.session(id: session.id)?.status == .running)
        #expect(store.failureLines[session.id] == nil)
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .failed)
        let log = try String(contentsOf: try #require(store.session(id: session.id)?.agent?.logURL), encoding: .utf8)
        #expect(log.components(separatedBy: "── Cortex · avvio ").count == 3)
        #expect(log.components(separatedBy: "fine: exit code 1").count == 3)
        #expect(try String(contentsOf: session.worktreeURL.appendingPathComponent("prompt.txt"), encoding: .utf8) == "fallisci subito")
    }

    /// stdout e stderr finiscono nel log nell'ordine in cui l'agente li ha scritti, anche
    /// alternandoli riga per riga, e mai mescolati a metà riga.
    @Test func stdoutAndStderrKeepTheOrderInWhichTheAgentWroteThem() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Alterna", in: repo.project, agent: .init(provider: .custom, prompt: "alterna i flussi"))
        await store.waitForAgent(session.id)
        #expect(store.session(id: session.id)?.status == .waiting)

        let log = try String(contentsOf: try #require(store.session(id: session.id)?.agent?.logURL), encoding: .utf8)
        let output = AgentLog.lastOutputLines(in: log, count: .max)
        let expected = ["inizio in \(session.worktreeURL.path)", "avviso su stderr"]
            + (1...200).flatMap { ["out \($0)", "err \($0)"] }
        #expect(output == expected)
    }

    @Test func stopSendsSigtermToTheWholeGroupAndApproveIsBlockedMeanwhile() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Lunga", in: repo.project, agent: .init(provider: .custom, prompt: "dormi a lungo"))
        try await waitForFile(session.worktreeURL.appendingPathComponent("pronto.txt"))
        let grandchild = try #require(pid_t(try String(contentsOf: session.worktreeURL.appendingPathComponent("nipote.pid"), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)))
        #expect(isAlive(grandchild))

        // Mentre l'agente gira: niente unione, niente scarto, niente cambio di stato a mano.
        #expect(try await store.approve(session.id) == nil)
        try await store.discard(session.id)
        store.setStatus(.waiting, for: session.id)
        #expect(store.session(id: session.id)?.status == .running)
        #expect(FileManager.default.fileExists(atPath: session.worktreePath))

        let start = ContinuousClock.now
        store.stopAgent(session.id)
        await store.waitForAgent(session.id)
        #expect(ContinuousClock.now - start < .seconds(4))
        #expect(store.session(id: session.id)?.status == .interrupted)
        #expect(store.session(id: session.id)?.agent?.exitCode == nil)
        #expect(store.session(id: session.id)?.agent?.signal == SIGTERM)
        // Anche il nipote, nello stesso gruppo, è stato fermato.
        try await Task.sleep(for: .milliseconds(100))
        #expect(!isAlive(grandchild))
        let log = try String(contentsOf: try #require(store.session(id: session.id)?.agent?.logURL), encoding: .utf8)
        #expect(log.contains("fine: interrotta dall'utente (SIGTERM)"))

        // Ora si può scartare (e il log se ne va con la sessione).
        try await store.discard(session.id)
        #expect(store.session(id: session.id) == nil)
        #expect(!FileManager.default.fileExists(atPath: repo.temp.url.appendingPathComponent("support/logs/\(session.id.uuidString).log").path))
    }

    @Test func anAgentIgnoringSigtermIsKilledAfterTheTimeout() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents, killTimeout: .milliseconds(400))
        let session = try await store.start(title: "Testarda", in: repo.project, agent: .init(provider: .custom, prompt: "ignora i segnali"))
        try await waitForFile(session.worktreeURL.appendingPathComponent("pronto.txt"))
        let grandchild = try #require(pid_t(try String(contentsOf: session.worktreeURL.appendingPathComponent("nipote.pid"), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)))

        let start = ContinuousClock.now
        store.stopAgent(session.id)
        await store.waitForAgent(session.id)
        let elapsed = ContinuousClock.now - start
        #expect(elapsed >= .milliseconds(350) && elapsed < .seconds(4))
        #expect(store.session(id: session.id)?.status == .interrupted)
        #expect(store.session(id: session.id)?.agent?.signal == SIGKILL)
        try await Task.sleep(for: .milliseconds(100))
        #expect(!isAlive(grandchild))
        let log = try String(contentsOf: try #require(store.session(id: session.id)?.agent?.logURL), encoding: .utf8)
        #expect(log.contains("fine: interrotta dall'utente (SIGKILL dopo il timeout)"))
    }

    @Test func stopAllAgentsOnQuit() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        let store = repo.makeStore(agents: agents)
        let first = try await store.start(title: "Uno", in: repo.project, agent: .init(provider: .custom, prompt: "dormi"))
        let second = try await store.start(title: "Due", in: repo.project, agent: .init(provider: .custom, prompt: "dormi"))
        try await waitForFile(first.worktreeURL.appendingPathComponent("pronto.txt"))
        try await waitForFile(second.worktreeURL.appendingPathComponent("pronto.txt"))
        #expect(store.hasActiveAgents)
        #expect(store.status(for: repo.project.id) == ProjectStatus(waiting: 0, running: 2))
        await store.stopAllAgents()
        #expect(!store.hasActiveAgents)
        #expect(store.session(id: first.id)?.status == .interrupted)
        #expect(store.session(id: second.id)?.status == .interrupted)
        // «Interrotta» richiede l'utente: conta fra i «ti aspetta».
        #expect(store.status(for: repo.project.id) == ProjectStatus(waiting: 2, running: 0))
    }

    @Test func unavailableAgentCreatesNothing() async throws {
        let repo = try await TemporaryRepository()
        let agents = AgentStore(directory: repo.temp.url.appendingPathComponent("support"), searchPath: repo.temp.url.appendingPathComponent("vuota").path)
        agents.detectIfNeeded()
        await agents.waitForDetection()
        let store = repo.makeStore(agents: agents)
        await #expect(throws: AgentStore.LaunchError.self) {
            try await store.start(title: "Niente", in: repo.project, agent: .init(provider: .claude, prompt: "ciao"))
        }
        await #expect(throws: SessionStore.AgentError.emptyPrompt) {
            try await store.start(title: "Niente", in: repo.project, agent: .init(provider: .claude, prompt: "  \n"))
        }
        #expect(store.sessions.isEmpty)
        #expect(!FileManager.default.fileExists(atPath: repo.temp.url.appendingPathComponent(".cortex-worktrees").path))
        // Senza agente resta il comportamento del round 6.
        let plain = try await store.start(title: "Solo worktree", in: repo.project)
        #expect(plain.agent == nil && plain.status == .running)
        #expect(!store.isAgentRunning(plain.id))
    }
}

@MainActor
struct SessionFileMigrationTests {
    @Test func runningAgentSessionsBecomeInterruptedOnRestart() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let withAgent = UUID()
        let manual = UUID()
        let json = """
        {"version": 2, "sessions": [
          {"id": "\(withAgent)", "projectID": "\(UUID())", "title": "Agente", "slug": "agente", "branch": "cortex/agente",
           "baseBranch": "main", "repositoryPath": "/tmp/r", "worktreePath": "/tmp/w1", "createdAt": "2026-11-28T10:00:00Z",
           "status": "running", "agent": {"provider": "claude", "providerName": "Claude Code", "prompt": "fai",
           "logPath": "/tmp/l.log", "startedAt": "2026-11-28T10:00:01Z"}},
          {"id": "\(manual)", "projectID": "\(UUID())", "title": "A mano", "slug": "a-mano", "branch": "cortex/a-mano",
           "baseBranch": "main", "repositoryPath": "/tmp/r", "worktreePath": "/tmp/w2", "createdAt": "2026-11-28T10:00:00Z",
           "status": "running"}
        ]}
        """
        try Data(json.utf8).write(to: support.appendingPathComponent("sessions.json"))
        let store = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(store.session(id: withAgent)?.status == .interrupted)
        #expect(store.session(id: withAgent)?.agent?.provider == .claude)
        // Una sessione senza agente «in corso» resta com'era (è un'etichetta dell'utente).
        #expect(store.session(id: manual)?.status == .running)
        // Ed è stato riscritto.
        let reloaded = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(reloaded.session(id: withAgent)?.status == .interrupted)
    }

    @Test func versionOneFileIsMigrated() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let file = support.appendingPathComponent("sessions.json")
        let id = UUID()
        // sessions.json come lo scriveva il round 6.
        let v1 = """
        {
          "sessions" : [
            {
              "baseBranch" : "main",
              "branch" : "cortex/sistema-il-login",
              "completedAt" : "2026-11-27T18:00:00Z",
              "createdAt" : "2026-11-27T17:00:00Z",
              "id" : "\(id)",
              "mergeCommit" : "abc123",
              "projectID" : "\(UUID())",
              "repositoryPath" : "/tmp/repo",
              "slug" : "sistema-il-login",
              "status" : "completed",
              "title" : "Sistema il login",
              "worktreePath" : "/tmp/.cortex-worktrees/repo/sistema-il-login"
            }
          ],
          "version" : 1
        }
        """
        try Data(v1.utf8).write(to: file)
        let store = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(store.lastError == nil)
        let session = try #require(store.session(id: id))
        #expect(session.status == .completed && session.mergeCommit == "abc123" && session.agent == nil)
        #expect(session.title == "Sistema il login")

        let json = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
        #expect(json["version"] as? Int == 2)
        #expect(SessionStore.fileVersion == 2)
        let reloaded = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(reloaded.sessions == store.sessions)
    }

    @Test func lastOutputLinesSkipCortexLinesAndOlderRuns() {
        let log = """
        ── Cortex · avvio 2026-11-28 10:00:00
        ── Cortex · $ agente 'x'
        ── Cortex · cartella /w

        vecchia
        ── Cortex · fine: exit code 1 · durata 0,1 s
        ── Cortex · avvio 2026-11-28 10:01:00
        ── Cortex · $ agente 'x'
        ── Cortex · cartella /w

        uno
        due

        tre

        ── Cortex · fine: exit code 1 · durata 0,2 s

        """
        #expect(AgentLog.lastOutputLines(in: log, count: 12) == ["uno", "due", "", "tre"])
        #expect(AgentLog.lastOutputLines(in: log, count: 2) == ["", "tre"])
        #expect(AgentLog.durationText(3.25) == "3,2 s" || AgentLog.durationText(3.25) == "3,3 s")
        #expect(AgentLog.durationText(125) == "2 min 5 s")
    }
}
