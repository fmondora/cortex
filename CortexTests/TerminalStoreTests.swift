import AppKit
import Foundation
import Testing
@testable import Cortex

/// Attende una condizione con una scadenza (nessuna attesa fissa: si esce appena è vera).
@MainActor
func waitUntil(_ timeout: Duration = .seconds(10), _ condition: () -> Bool) async -> Bool {
    let deadline = ContinuousClock.now + timeout
    while !condition() {
        if ContinuousClock.now > deadline { return false }
        try? await Task.sleep(for: .milliseconds(20))
    }
    return true
}

/// Terminali con processi veri in un pty (SwiftTerm), solo script finti in cartelle temporanee:
/// mai i veri claude/codex/qwen/grok.
@MainActor
final class TerminalFixture {
    let temp: TemporaryDirectory
    let support: URL
    let project: Project
    let agents: AgentStore
    let activity = ActivityStore()
    let store: TerminalStore
    let claudeScript: URL

    /// Claude finto: risponde a `--version`, stampa gli argomenti, poi resta vivo (`cat`).
    static let fakeClaude = #"""
    if [ "$1" = "--version" ]; then echo "9.9.9 (Claude finto)"; exit 0; fi
    printf 'ARGS:%s\n' "$*"
    exec /bin/cat
    """#

    init(clock: ManualClock? = nil) async throws {
        temp = try TemporaryDirectory()
        support = temp.url.appendingPathComponent("support", isDirectory: true)
        claudeScript = try writeScript("claude-finto", in: temp.url.appendingPathComponent("bin", isDirectory: true), Self.fakeClaude)
        agents = AgentStore(directory: support, searchPath: "/usr/bin:/bin")
        var claude = agents.provider(.claude)
        claude.executable = claudeScript.path
        claude.environment = [:]
        agents.update(claude)
        await agents.redetect()
        project = try Project(folder: temp.makeDirectory("progetto"))
        store = Self.makeStore(support: support, agents: agents, home: temp.url, clock: clock)
        store.activity = activity
        var settings = store.settings
        settings.shellPath = "/bin/sh"
        store.updateSettings(settings)
    }

    static func makeStore(support: URL, agents: AgentStore, home: URL, clock: ManualClock? = nil) -> TerminalStore {
        TerminalStore(
            directory: support,
            agents: agents,
            makeSilenceTimer: { clock.map { Debouncer(delay: TerminalActivity.defaultSilence, clock: $0) } ?? Debouncer(delay: TerminalActivity.defaultSilence) },
            terminationInterval: .milliseconds(300),
            // HOME temporanea: le shell non leggono i file di avvio dell'utente.
            baseEnvironment: ["HOME": home.path, "PATH": "/usr/bin:/bin", "SHELL": "/bin/sh", "LANG": "en_US.UTF-8"],
            isAppActive: { true }
        )
    }

    /// Shell finta (`settings.shellPath`): la Shell la lancia con `-l`.
    func useFakeShell(_ body: String) throws {
        let script = try writeScript("shell-finta-\(UUID().uuidString.prefix(6))", in: temp.url.appendingPathComponent("bin", isDirectory: true), body)
        var settings = store.settings
        settings.shellPath = script.path
        store.updateSettings(settings)
    }

    func startShell(_ body: String) async throws -> UUID {
        try useFakeShell(body)
        let record = store.create(program: .shell, in: project, autoStart: false)
        #expect(await store.start(record.id, project: project) == .started)
        return record.id
    }

    func startClaude() async throws -> UUID {
        let record = store.create(program: .claude, in: project, autoStart: false)
        #expect(await store.start(record.id, project: project) == .started)
        return record.id
    }

    func buffer(_ id: UUID) -> String { store.host(for: id)?.bufferText() ?? "" }
}

@MainActor
@Suite(.serialized, .timeLimit(.minutes(2)))
struct TerminalStoreTests {
    /// Test di fumo di SwiftTerm senza finestra: pty vero, buffer, uscita notificata.
    @Test func smokeTestPrintsIntoTheBufferAndReportsTheExit() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("printf 'ciao\\n'; exit 3")
        await fixture.store.waitForExit(id)
        #expect(fixture.store.status(of: id) == .exited(code: 3))
        #expect(fixture.buffer(id).contains("ciao"))
        #expect(fixture.buffer(id).contains("Processo terminato (codice 3)"))
        #expect(!fixture.store.isRunning(id))
    }

    @Test func theSameViewIsReusedAndTheProcessSurvivesViewChanges() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("exec /bin/cat")
        let first = try #require(fixture.store.host(for: id))
        let pid = first.processID
        #expect(pid > 0)
        fixture.store.setVisibleTerminal(id)
        // La vista sparisce (cambio di sezione, progetto, conversazione).
        fixture.store.setVisibleTerminal(nil)
        let second = try #require(fixture.store.host(for: id))
        #expect(first === second)
        #expect(first.view === second.view)
        #expect(fixture.store.isRunning(id))
        #expect(kill(pid, 0) == 0)
        await fixture.store.closeAndWait(id)
    }

    @Test func closingEscalatesToSIGKILLForAProcessIgnoringHUPAndTERM() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("trap '' HUP TERM; echo pronto; while :; do sleep 1; done")
        // Solo dopo che lo script ha installato il trap.
        #expect(await waitUntil { fixture.buffer(id).contains("pronto") })
        let pid = try #require(fixture.store.host(for: id)).processID
        let started = ContinuousClock.now
        await fixture.store.closeAndWait(id)
        // HUP e TERM ignorati: è servito il SIGKILL, dopo due intervalli.
        #expect(ContinuousClock.now - started >= .milliseconds(550))
        #expect(fixture.store.terminal(id: id) == nil)
        #expect(fixture.store.host(for: id) == nil)
        #expect(await waitUntil { !ProcessGroup.isAlive(pid) }, "nessun orfano del gruppo")
    }

    @Test func appExitTerminatesEveryTerminalWithoutOrphans() async throws {
        let fixture = try await TerminalFixture()
        let stubborn = try await fixture.startShell("trap '' HUP TERM; echo pronto; while :; do sleep 1; done")
        #expect(await waitUntil { fixture.buffer(stubborn).contains("pronto") })
        let polite = try await fixture.startShell("exec /bin/cat")
        let pids = [stubborn, polite].compactMap { fixture.store.host(for: $0)?.processID }
        #expect(fixture.store.liveTerminalCount == 2)
        await fixture.store.terminateAll()
        #expect(fixture.store.liveTerminalCount == 0)
        #expect(await waitUntil { pids.allSatisfy { !ProcessGroup.isAlive($0) } })
        // Dopo l'uscita i record restano (compaiono «terminati» al riavvio).
        #expect(fixture.store.terminals(for: fixture.project.id).count == 2)
    }

    @Test func agentTerminalHoldsTheWriteLockUntilItsProcessDies() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startClaude()
        let title = try #require(fixture.store.terminal(id: id)).title
        let path = fixture.project.rootPath
        let lock = fixture.store.editLock
        #expect(lock.holder(for: path) == .terminal(id: id, title: title))
        // Una chat in modalità Modifica non lo prende.
        #expect(lock.acquire(path: path, chatID: UUID(), title: "Chat") == .terminal(id: id, title: title))
        // Né lo prende un altro terminale agente senza conferma.
        let other = fixture.store.create(program: .claude, in: fixture.project, autoStart: false)
        #expect(await fixture.store.start(other.id, project: fixture.project) == .needsConfirmation(.terminal(id: id, title: title)))
        // SIGKILL al processo finto: il blocco si libera da solo.
        let pid = try #require(fixture.store.host(for: id)).processID
        kill(pid, SIGKILL)
        await fixture.store.waitForExit(id)
        #expect(fixture.store.status(of: id) == .exited(code: nil))
        #expect(lock.holder(for: path) == nil)
        #expect(lock.acquire(path: path, chatID: UUID(), title: "Chat") == nil)
    }

    @Test func plainShellNeverTakesTheLock() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("exec /bin/cat")
        #expect(fixture.store.editLock.holder(for: fixture.project.rootPath) == nil)
        await fixture.store.closeAndWait(id)
    }

    @Test func startingAnAgentWhereAChatWritesAsksForConfirmation() async throws {
        let fixture = try await TerminalFixture()
        let chat = UUID()
        #expect(fixture.store.editLock.acquire(path: fixture.project.rootPath, chatID: chat, title: "Refactor") == nil)
        let record = fixture.store.create(program: .claude, in: fixture.project, autoStart: false)
        let outcome = await fixture.store.start(record.id, project: fixture.project)
        #expect(outcome == .needsConfirmation(.chat(id: chat, title: "Refactor")))
        #expect(!fixture.store.isRunning(record.id))
        #expect(await fixture.store.start(record.id, project: fixture.project, force: true) == .started)
        await fixture.store.closeAndWait(record.id)
        // Chiuso il terminale, la chat torna detentrice.
        #expect(fixture.store.editLock.holder(for: fixture.project.rootPath) == .chat(id: chat, title: "Refactor"))
    }

    @Test func claudeStartsWithTheSessionIDGeneratedByCortex() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startClaude()
        let sessionID = try #require(fixture.store.terminal(id: id)?.claudeSessionID)
        #expect(await waitUntil { fixture.buffer(id).contains("ARGS:--session-id \(sessionID)") }, "\(fixture.buffer(id))")
        await fixture.store.closeAndWait(id)
    }

    /// Dopo il riavvio dell'app: «terminato», poi «Riapri» con --resume (sessione usata),
    /// --session-id (mai usata) o --continue (id ignoto).
    @Test func reopenAfterRestartResumesTheClaudeSession() async throws {
        let fixture = try await TerminalFixture()
        let used = try await fixture.startClaude()
        fixture.store.userInput(used, submitted: true)
        let unused = fixture.store.create(program: .claude, in: fixture.project, autoStart: false)
        let unknown = fixture.store.create(program: .claude, in: fixture.project, autoStart: false)
        #expect(fixture.store.terminal(id: used)?.claudeSessionUsed == true)
        await fixture.store.terminateAll()

        // File scritto a mano senza id di sessione per il terzo.
        let url = fixture.store.fileURL(for: fixture.project.id)
        var text = try String(contentsOf: url, encoding: .utf8)
        let unknownID = try #require(fixture.store.terminal(id: unknown.id)?.claudeSessionID)
        text = text.replacingOccurrences(of: "\"claudeSessionID\" : \"\(unknownID)\",", with: "")
        try text.write(to: url, atomically: true, encoding: .utf8)

        let restarted = TerminalFixture.makeStore(support: fixture.support, agents: fixture.agents, home: fixture.temp.url)
        var settings = restarted.settings
        settings.shellPath = "/bin/sh"
        restarted.updateSettings(settings)
        restarted.ensureLoaded(fixture.project.id)
        #expect(restarted.terminals(for: fixture.project.id).count == 3)
        for record in restarted.terminals(for: fixture.project.id) {
            #expect(restarted.status(of: record.id) == .notStarted)
            #expect(restarted.status(of: record.id).label == "terminato")
        }
        let usedID = try #require(restarted.terminal(id: used)?.claudeSessionID)
        let unusedID = try #require(restarted.terminal(id: unused.id)?.claudeSessionID)
        #expect(restarted.terminal(id: unknown.id)?.claudeSessionID == nil)
        for (id, expected) in [(used, "ARGS:--resume \(usedID)"), (unused.id, "ARGS:--session-id \(unusedID)"), (unknown.id, "ARGS:--continue")] {
            #expect(await restarted.start(id, project: fixture.project, force: true) == .started)
            #expect(await waitUntil { restarted.host(for: id)?.bufferText().contains(expected) == true }, "\(expected): \(restarted.host(for: id)?.bufferText() ?? "")")
        }
        await restarted.terminateAll()
    }

    @Test func restartCreatesAFreshViewAndWorkspaceChangesNeedARestart() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("exec /bin/cat")
        let before = try #require(fixture.store.host(for: id))
        let generation = try #require(fixture.store.runtime(id)).generation
        #expect(!fixture.store.setWorkspace(ChatWorkspace(sessionID: UUID(), path: "/tmp", title: "S"), for: id))
        #expect(await fixture.store.restart(id, project: fixture.project) == .started)
        let after = try #require(fixture.store.host(for: id))
        #expect(before !== after)
        #expect(try #require(fixture.store.runtime(id)).generation > generation)
        #expect(fixture.store.isRunning(id))
        await fixture.store.closeAndWait(id)
        #expect(fixture.store.silenceTimerCount == 0)
    }

    @Test func missingWorktreeFallsBackToTheMainFolder() async throws {
        let fixture = try await TerminalFixture()
        try fixture.useFakeShell("printf '%s\\n' \"$PWD\"; exit 0")
        let record = fixture.store.create(program: .shell, in: fixture.project, workspace: ChatWorkspace(sessionID: UUID(), path: "/tmp/non-esiste-\(UUID().uuidString)", title: "Sparita"), autoStart: false)
        #expect(await fixture.store.start(record.id, project: fixture.project) == .started)
        await fixture.store.waitForExit(record.id)
        #expect(fixture.store.terminal(id: record.id)?.workspace == .main)
        #expect(fixture.buffer(record.id).contains("non esiste più"), "\(fixture.buffer(record.id))")
        #expect(fixture.buffer(record.id).replacingOccurrences(of: "\n", with: "").contains("progetto"))
    }

    /// Shift+Invio manda ESC+CR: con `cat -v` nel pty compare «^[».
    @Test func shiftReturnSequenceIsEscapeCarriageReturn() async throws {
        let fixture = try await TerminalFixture()
        let id = try await fixture.startShell("exec /bin/cat -v")
        let host = try #require(fixture.store.host(for: id) as? SwiftTermHost)
        #expect(CortexTerminalView.shiftReturnSequence == [0x1B, 0x0D])
        host.terminalView.send(CortexTerminalView.shiftReturnSequence)
        host.send(text: "fine\r")
        #expect(await waitUntil { host.bufferText().contains("^[") && host.bufferText().contains("fine") }, "\(host.bufferText())")
        await fixture.store.closeAndWait(id)
    }

    // MARK: - Attenzioni

    @Test func bellOrSilenceRaiseOneAttentionThatTypingOrReturningResolves() async throws {
        let clock = ManualClock()
        let fixture = try await TerminalFixture(clock: clock)
        let id = try await fixture.startClaude()
        let store = fixture.store
        func attentions() -> [Attention] { fixture.activity.activity(for: fixture.project.id).attentions.filter { $0.terminalID == id } }

        store.handle(.bell, for: id)
        #expect(attentions().count == 1)
        #expect(attentions().first?.isResolved == false)
        #expect(store.status(of: id) == .waiting)
        store.handle(.bell, for: id)
        #expect(attentions().count == 1, "niente duplicati")
        store.userInput(id, submitted: false)
        #expect(attentions().first?.isResolved == true)

        // Silenzio dopo l'output: il timer one-shot scade e riapre la stessa attenzione.
        store.handle(.output, for: id)
        #expect(store.hasSilenceTimer(id))
        #expect(store.status(of: id) == .running)
        clock.advance(by: .seconds(8))
        #expect(await waitUntil { attentions().first?.isResolved == false })
        #expect(attentions().count == 1)
        #expect(fixture.activity.unresolvedAttentionCount(for: fixture.project.id) >= 1)

        // Tornare sulla conversazione la risolve.
        store.setVisibleTerminal(id)
        #expect(attentions().first?.isResolved == true)

        // Chiuso il terminale: niente timer né attenzioni rimaste.
        store.setVisibleTerminal(nil)
        store.handle(.output, for: id)
        await store.closeAndWait(id)
        #expect(store.silenceTimerCount == 0)
        #expect(attentions().isEmpty)
    }

    @Test func shellAndFocusedTerminalsRaiseNoAttention() async throws {
        let fixture = try await TerminalFixture()
        let shell = try await fixture.startShell("exec /bin/cat")
        fixture.store.handle(.bell, for: shell)
        #expect(fixture.activity.terminalAttention(for: shell) == nil)
        await fixture.store.closeAndWait(shell)
    }

    // MARK: - Persistenza

    @Test func persistenceRoundTripAndCorruptOrFutureFilesAreSetAside() async throws {
        let fixture = try await TerminalFixture()
        let record = fixture.store.create(program: .codex, in: fixture.project, autoStart: false)
        fixture.store.rename(record.id, to: "Il mio Codex")
        let reloaded = TerminalFixture.makeStore(support: fixture.support, agents: fixture.agents, home: fixture.temp.url)
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.terminals(for: fixture.project.id).map(\.title) == ["Il mio Codex"])
        let data = try Data(contentsOf: fixture.store.fileURL(for: fixture.project.id))
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        let stored = try decoder.decode(TerminalStore.StoredFile.self, from: data)
        #expect(stored.version == TerminalStore.fileVersion)
        #expect(stored.projectID == fixture.project.id)

        // Corrotto: si riparte vuoti, l'originale resta in un .bak.
        let url = fixture.store.fileURL(for: fixture.project.id)
        try Data("{ non è json".utf8).write(to: url)
        let corrupt = TerminalFixture.makeStore(support: fixture.support, agents: fixture.agents, home: fixture.temp.url)
        corrupt.ensureLoaded(fixture.project.id)
        #expect(corrupt.terminals(for: fixture.project.id).isEmpty)
        #expect(corrupt.warnings[fixture.project.id] != nil)
        let backups = try FileManager.default.contentsOfDirectory(atPath: url.deletingLastPathComponent().path).filter { $0.hasSuffix(".bak") }
        #expect(backups.count == 1)
        let backup = url.deletingLastPathComponent().appendingPathComponent(try #require(backups.first))
        #expect(try String(contentsOf: backup, encoding: .utf8) == "{ non è json")

        // Versione futura: messo da parte, mai sovrascritto.
        try Data(#"{"version": 99, "projectID": "\#(fixture.project.id.uuidString)", "terminals": []}"#.utf8).write(to: url)
        let future = TerminalFixture.makeStore(support: fixture.support, agents: fixture.agents, home: fixture.temp.url)
        future.ensureLoaded(fixture.project.id)
        #expect(future.terminals(for: fixture.project.id).isEmpty)
        #expect(future.warnings[fixture.project.id]?.contains("più recente") == true)
        #expect(!FileManager.default.fileExists(atPath: url.path))
    }

    @Test func settingsArePersistedAndAppliedToOpenTerminals() async throws {
        let fixture = try await TerminalFixture()
        var settings = fixture.store.settings
        settings.fontSize = 17
        settings.optionAsMeta = true
        settings.defaultProgram = .claude
        fixture.store.updateSettings(settings)
        let reloaded = TerminalFixture.makeStore(support: fixture.support, agents: fixture.agents, home: fixture.temp.url)
        #expect(reloaded.settings.fontSize == 17)
        #expect(reloaded.settings.optionAsMeta)
        #expect(reloaded.settings.defaultProgram == .claude)
        let id = try await fixture.startShell("exec /bin/cat")
        let host = try #require(fixture.store.host(for: id) as? SwiftTermHost)
        #expect(host.terminalView.optionAsMetaKey)
        #expect(host.terminalView.font.pointSize == 17)
        await fixture.store.closeAndWait(id)
    }
}
