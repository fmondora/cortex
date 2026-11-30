import Foundation
import Testing
@testable import Cortex

/// Claude Code FINTO: uno script sh che emette JSONL come `claude -p --output-format stream-json`.
/// Mai il vero `claude`. Scrive gli argomenti ricevuti (uno per riga, chiamata chiusa da
/// «--fine--») e la cartella di lavoro in `CORTEX_FINTO_DIR`. Il comportamento dipende dal prompt.
enum FakeClaude {
    static let script = #"""
    if [ "$1" = "--version" ]; then echo "9.9.9 (Claude Code finto)"; exit 0; fi
    dir="${CORTEX_FINTO_DIR:-.}"
    prompt="$2"
    sid=""; prev=""; resume=0
    for a in "$@"; do
      case "$prev" in --session-id) sid="$a" ;; --resume) sid="$a"; resume=1 ;; esac
      prev="$a"
    done
    { for a in "$@"; do printf '%s\n' "$a"; done; echo "--fine--"; } >> "$dir/argomenti.txt"
    pwd -P > "$dir/cwd.txt"
    init() { printf '{"type":"system","subtype":"init","session_id":"%s","model":"modello-finto","permissionMode":"default"}\n' "$sid"; }
    result() { printf '{"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":"%s","num_turns":1,"duration_ms":5,"total_cost_usd":0.01,"permission_denials":[]}\n' "$sid"; }
    delta() { printf '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"%s"}},"parent_tool_use_id":null}\n' "$1"; }
    full() { printf '{"type":"assistant","message":{"content":[{"type":"text","text":"%s"}]},"parent_tool_use_id":null}\n' "$1"; }
    printf '{"type":"system","subtype":"hook_started","session_id":"%s"}\n' "$sid"
    case "$prompt" in
      *sessione-mancante*)
        if [ $resume = 1 ]; then
          echo "No conversation found with session ID: $sid"
          printf '{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"%s","errors":["No conversation found with session ID: %s"],"permission_denials":[]}\n' "$sid" "$sid"
          exit 0
        fi
        init; full "nuova sessione"; result ;;
      *fallisci-una-volta*)
        if [ ! -f "$dir/fallito.txt" ]; then
          echo x > "$dir/fallito.txt"
          echo "Errore: rete assente"
          exit 1
        fi
        init; full "Ora va."; result ;;
      *fallisci*)
        init
        delta "Inizio"
        echo "Errore: qualcosa è andato storto"
        exit 1 ;;
      *schianta*)
        init
        delta "Sto per"
        kill -9 $$ ;;
      *blocca*)
        case "$prompt" in *ignora-term*) trap '' TERM ;; esac
        init
        delta "Lavoro"
        /bin/sleep 60 &
        echo $! > "$dir/nipote-$sid.pid"
        echo pronto > "$dir/pronto-$sid.txt"
        wait
        wait ;;
      *molti-delta*)
        init
        i=1
        while [ $i -le 300 ]; do delta "x"; i=$((i + 1)); done
        result ;;
      *nega-tutto*)
        printf '{"type":"system","subtype":"init","session_id":"%s","model":"modello-finto","permissionMode":"default","tools":["Read","Bash","mcp__fx__ping","mcp__plugin_p_s__uno"]}\n' "$sid"
        printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"tb","name":"Bash","input":{"command":"./bin/gws-sacred.sh gmail +triage"}}]},"parent_tool_use_id":null}\n'
        printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"tb","content":"This command requires approval","is_error":true}]},"parent_tool_use_id":null}\n'
        printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"tm","name":"mcp__fx__ping","input":{}}]},"parent_tool_use_id":null}\n'
        printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"tm","content":"Claude requested permissions to use mcp__fx__ping, but you have not granted it yet.","is_error":true}]},"parent_tool_use_id":null}\n'
        full "Non ho potuto."
        printf '{"type":"result","subtype":"success","is_error":false,"result":"no","session_id":"%s","permission_denials":[{"tool_name":"Bash","tool_use_id":"tb","tool_input":{"command":"./bin/gws-sacred.sh gmail +triage"}},{"tool_name":"mcp__fx__ping","tool_use_id":"tm","tool_input":{}}]}\n' "$sid" ;;
      *marcatore*)
        init; delta 'Fatto.\n\n'; delta '◇'; full 'Fatto.\n\n◇'; result ;;
      *permesso*)
        init; full "Non posso scrivere."
        printf '{"type":"result","subtype":"success","is_error":false,"result":"no","session_id":"%s","permission_denials":[{"tool_name":"Write"}]}\n' "$sid" ;;
      *resume-vero*)
        if [ $resume = 1 ]; then
          echo "\#(ClaudeFailureSamples.resumeMissingStderr)" | sed "s/__SID__/$sid/g" >&2
          printf '%s\n' '\#(ClaudeFailureSamples.resumeMissingResult)' | sed "s/__SID__/$sid/g"
          exit 1
        fi
        init; full "ripresa"; result ;;
      *sessione-in-uso*)
        echo "\#(ClaudeFailureSamples.sessionInUseStderr)" | sed "s/__SID__/$sid/g" >&2
        exit 1 ;;
      *non-autenticato*)
        cat <<'CAMPIONE' | sed "s/__SID__/$sid/g"
    \#(ClaudeFailureSamples.notLoggedIn.joined(separator: "\n"))
    CAMPIONE
        exit 1 ;;
      *limite-uso*)
        init
        printf '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1796024400}}\n'
        printf '{"type":"assistant","message":{"content":[{"type":"text","text":"Usage limit reached"}]},"parent_tool_use_id":null,"error":"rate_limit","is_api_error_message":true}\n'
        printf '{"type":"result","subtype":"success","is_error":true,"result":"Usage limit reached","session_id":"%s","permission_denials":[]}\n' "$sid"
        exit 1 ;;
      *solo-stderr*)
        echo "error: unknown option '--qualcosa'" >&2
        echo "Usa claude --help" >&2
        exit 2 ;;
      *senza-result*)
        init; delta "Metà"
        exit 3 ;;
      *segnale-esterno*)
        init; delta "Aspetto"
        echo pronto > "$dir/pronto-$sid.txt"
        exec /bin/sleep 60 ;;
      *malformate*)
        init
        printf '{"type":"assistant", rotto\n'
        printf '{"type":"novita_sconosciuta","x":1}\n'
        printf '{"type":"altra_novita"}\n'
        printf '{non json}\n'
        printf '{"type":"stream_event","event":{"type":"evento_futuro"},"parent_tool_use_id":null}\n'
        full "Ok."; result ;;
      *cartella-ls*)
        ls -1 > "$dir/ls-$sid.txt"
        init; full "Visto."; result ;;
      *isola*)
        r() { /bin/sleep "0.0$(( (RANDOM % 6) + 1 ))"; }
        r; init
        r; delta "[$sid:1]"
        r; delta "[$sid:2]"
        r; printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t-%s","name":"Bash","input":{"command":"echo %s"}}]},"parent_tool_use_id":null}\n' "$sid" "$sid"
        r; printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t-%s","content":"This command requires approval","is_error":true}]},"parent_tool_use_id":null}\n' "$sid"
        r; full "[$sid:1][$sid:2]"
        r; printf '{"type":"result","subtype":"success","is_error":false,"result":"no","session_id":"%s","permission_denials":[{"tool_name":"Bash","tool_use_id":"t-%s","tool_input":{"command":"echo %s"}}]}\n' "$sid" "$sid" "$sid" ;;
      *lento*)
        init
        for i in 1 2 3 4 5; do delta "y"; done
        : > "$dir/fase1-$sid"
        while [ ! -f "$dir/via-$sid" ]; do /bin/sleep 0.02; done
        for i in 1 2 3 4 5; do delta "z"; done
        : > "$dir/fase2-$sid"
        while [ ! -f "$dir/fine-$sid" ]; do /bin/sleep 0.02; done
        full "yyyyyzzzzz"; result ;;
      *nega-echo*)
        allowed=0; prev=""
        for a in "$@"; do
          if [ "$prev" = "--allowedTools" ]; then case "$a" in *"Bash(echo:*)"*) allowed=1 ;; esac; fi
          prev="$a"
        done
        init
        if [ $allowed = 1 ]; then full "Eseguito."; result; exit 0; fi
        printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"te","name":"Bash","input":{"command":"echo ciao"}}]},"parent_tool_use_id":null}\n'
        printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"te","content":"This command requires approval","is_error":true}]},"parent_tool_use_id":null}\n'
        full "Non ho potuto."
        printf '{"type":"result","subtype":"success","is_error":false,"result":"no","session_id":"%s","permission_denials":[{"tool_name":"Bash","tool_use_id":"te","tool_input":{"command":"echo ciao"}}]}\n' "$sid" ;;
      *)
        init
        printf '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796024400}}\n'
        delta "Cia"
        delta "o, mon"
        full "Ciao, mondo! è così"
        printf '{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"Read","input":{}}},"parent_tool_use_id":null}\n'
        printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"Package.swift"}}]},"parent_tool_use_id":null}\n'
        printf 'riga non JSON ignorata\n'
        printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"// swift-tools-version:6.0","is_error":false}]},"parent_tool_use_id":null}\n'
        delta "Fat"
        delta "to."
        full "Fatto."
        result ;;
    esac
    """#
}

/// Ambiente di prova: cartella temporanea, Claude finto nel registro, progetto e store.
@MainActor
final class ChatFixture {
    let temp: TemporaryDirectory
    let support: URL
    let output: URL
    let agents: AgentStore
    let project: Project
    let sessions: SessionStore?
    let store: ConversationStore

    init(sessions: SessionStore? = nil, agents existing: AgentStore? = nil, project existingProject: Project? = nil, killTimeout: Duration = .seconds(5), timer: ChatTimer = .continuous) async throws {
        temp = try TemporaryDirectory()
        support = temp.url.appendingPathComponent("support", isDirectory: true)
        output = try temp.makeDirectory("uscita")
        let script = try writeScript("claude-finto", in: temp.url.appendingPathComponent("bin", isDirectory: true), FakeClaude.script)
        agents = existing ?? AgentStore(directory: support, searchPath: "/usr/bin:/bin")
        var claude = agents.provider(.claude)
        claude.executable = script.path
        claude.environment = ["CORTEX_FINTO_DIR": output.path]
        agents.update(claude)
        await agents.redetect()
        #expect(agents.detection(for: .claude)?.path == script.path)
        project = try existingProject ?? Project(folder: temp.makeDirectory("progetto"))
        self.sessions = sessions
        store = ConversationStore(directory: support, agents: agents, sessions: sessions, killTimeout: killTimeout, drainTimeout: .milliseconds(500), timer: timer)
        sessions?.editLock = store.editLock
    }

    func makeStore() -> ConversationStore {
        ConversationStore(directory: support, agents: agents, sessions: sessions, drainTimeout: .milliseconds(500))
    }

    /// Le chiamate al Claude finto, una lista di argomenti ciascuna.
    func calls() throws -> [[String]] {
        let text = try String(contentsOf: output.appendingPathComponent("argomenti.txt"), encoding: .utf8)
        var calls: [[String]] = []
        var current: [String] = []
        for line in text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init) {
            if line == "--fine--" {
                calls.append(current)
                current = []
            } else {
                current.append(line)
            }
        }
        return calls
    }

    func cwd() throws -> String {
        try String(contentsOf: output.appendingPathComponent("cwd.txt"), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func ready(_ sessionID: String?) async throws {
        try await waitForFile(output.appendingPathComponent("pronto-\(sessionID ?? "").txt"))
    }

    func grandchild(_ sessionID: String?) throws -> pid_t {
        try #require(pid_t(try String(contentsOf: output.appendingPathComponent("nipote-\(sessionID ?? "").pid"), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)))
    }
}

struct TurnTimeout: Error {}

/// Attende la fine del turno, con un limite (nessuno sleep fisso: si attende l'evento).
@MainActor
func waitForTurn(_ store: ConversationStore, _ id: UUID, timeout: Duration = .seconds(20)) async throws {
    try await withThrowingTaskGroup(of: Void.self) { group in
        group.addTask { await store.waitForTurn(id) }
        group.addTask {
            try await Task.sleep(for: timeout)
            throw TurnTimeout()
        }
        try await group.next()
        group.cancelAll()
    }
}

/// Invia senza aspettare la fine del turno (il turno parte prima del ritorno).
@MainActor
func start(_ store: ConversationStore, _ text: String, in id: UUID, project: Project) async throws {
    try await store.send(text, in: id, project: project)
    #expect(store.isActive(id), "il turno non è partito")
}

@MainActor
@Suite(.serialized)
struct ConversationTurnTests {
    @Test func aFullTurnStreamsTextToolAndTextInOrder() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "Che cosa c'è in Package.swift? «è»", in: conversation.id, project: fixture.project)
        // Durante il turno l'invio è disabilitato.
        #expect(store.sendUnavailableReason(conversation.id, project: fixture.project) != nil)
        await #expect(throws: ConversationStore.SendError.busy) {
            try await store.send("altro", in: conversation.id, project: fixture.project)
        }
        try await waitForTurn(store, conversation.id)

        let done = try #require(store.conversation(id: conversation.id))
        #expect(done.title == "Che cosa c'è in Package.swift? «è»")
        #expect(done.messages.map(\.role) == [.user, .assistant, .tool, .assistant])
        #expect(done.messages[0].text == "Che cosa c'è in Package.swift? «è»")
        // Il blocco completo sostituisce i delta, senza duplicare.
        #expect(done.messages[1].text == "Ciao, mondo! è così")
        #expect(done.messages[2].tool?.name == "Read")
        #expect(done.messages[2].tool?.summary == "Package.swift")
        #expect(done.messages[2].tool?.resultPreview == "// swift-tools-version:6.0")
        #expect(done.messages[3].text == "Fatto.")
        #expect(done.messages.allSatisfy { $0.status == .complete })
        #expect(done.sessionStarted)
        #expect(done.model == "modello-finto")
        #expect(!store.isActive(conversation.id))
        #expect(store.sendUnavailableReason(conversation.id, project: fixture.project) == nil)

        let call = try #require(try fixture.calls().first)
        #expect(Array(call.prefix(2)) == ["-p", "Che cosa c'è in Package.swift? «è»"])
        #expect(call.contains("--verbose") && call.contains("--include-partial-messages"))
        #expect(call[call.firstIndex(of: "--output-format")! + 1] == "stream-json")
        #expect(call[call.firstIndex(of: "--permission-mode")! + 1] == "default")
        #expect(call[call.firstIndex(of: "--allowedTools")! + 1] == "Read Glob Grep")
        #expect(call[call.firstIndex(of: "--tools")! + 1] == "Read,Glob,Grep")
        #expect(call[call.firstIndex(of: "--setting-sources")! + 1] == "user")
        let sessionID = call[call.firstIndex(of: "--session-id")! + 1]
        #expect(UUID(uuidString: sessionID) != nil)
        #expect(done.claudeSessionID == sessionID)
        #expect(!call.contains("--resume"))
        #expect(AgentSafety.dangerousArguments(in: call).isEmpty)
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: fixture.project.rootPath))

        // Secondo messaggio: --resume con lo stesso id.
        try await start(store, "e poi?", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let second = try #require(try fixture.calls().last)
        #expect(second[second.firstIndex(of: "--resume")! + 1] == sessionID)
        #expect(!second.contains("--session-id"))
        #expect(store.conversation(id: conversation.id)?.title == "Che cosa c'è in Package.swift? «è»")
    }

    @Test func runnerYieldsEventsThenOneEnd() async throws {
        let fixture = try await ChatFixture()
        await fixture.agents.ensureDetected()
        let arguments = try ChatInvocation.arguments(prompt: "ciao", sessionID: "s-1", resume: false, mode: .readOnly, settings: ChatSettings())
        let command = try fixture.agents.chatCommand(arguments: arguments, workingDirectory: fixture.project.rootURL)
        let runner = ClaudeChatRunner(command: command, drainTimeout: .milliseconds(500))
        try runner.start()
        var items: [ChatStreamItem] = []
        for await item in runner.items { items.append(item) }
        let events = items.compactMap { if case .event(let event) = $0 { event } else { nil } }
        #expect(events.first == .sessionStarted(id: "s-1", model: "modello-finto", permissionMode: "default"))
        #expect(events.contains(.textDelta("Cia")))
        #expect(events.contains(.toolInput(id: "t1", name: "Read", summary: "Package.swift")))
        guard case .finished(let end) = items.last else {
            Issue.record("manca la fine")
            return
        }
        #expect(end.process.exitCode == 0)
        #expect(end.result?.sessionID == "s-1")
        #expect(end.result?.costUSD == 0.01)
        #expect(end.failure == nil)
        // La riga non JSON resta fra quelle utili per un eventuale errore, ma non è un errore.
        #expect(end.plainLines == ["riga non JSON ignorata"])
        #expect(items.count { if case .finished = $0 { true } else { false } } == 1)
    }

    @Test func dangerousArgumentsAreRefusedByTheRegistry() async throws {
        let fixture = try await ChatFixture()
        #expect(throws: AgentStore.LaunchError.self) {
            try fixture.agents.chatCommand(arguments: ["-p", "x", "--dangerously-skip-permissions"], workingDirectory: fixture.project.rootURL)
        }
        #expect(!fixture.agents.updateChatSettings(ChatSettings(extraArguments: ["--permission-mode", "bypassPermissions"])).isEmpty)
        #expect(fixture.agents.chatSettings == ChatSettings())
        #expect(fixture.agents.updateChatSettings(ChatSettings(defaultMode: .plan, model: "sonnet")).isEmpty)
        // Persistito in agents.json insieme al registro.
        #expect(AgentStore(directory: fixture.support, searchPath: "/usr/bin").chatSettings == ChatSettings(defaultMode: .plan, model: "sonnet"))
    }

    @Test func nonZeroExitShowsTheErrorAndRetryDoesNotDuplicate() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "fallisci-una-volta per favore", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        var current = try #require(store.conversation(id: conversation.id))
        let failure = try #require(current.messages.last?.failure)
        #expect(failure.lines == ["Errore: rete assente"])
        #expect(current.messages.last?.status == .error)

        await store.retry(conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        current = try #require(store.conversation(id: conversation.id))
        #expect(current.messages.count { $0.role == .user } == 1)
        #expect(!current.messages.contains { $0.failure != nil })
        #expect(current.messages.last?.text == "Ora va.")
        #expect(try fixture.calls().map { $0[1] } == ["fallisci-una-volta per favore", "fallisci-una-volta per favore"])
    }

    @Test func partialTextBeforeAFailureIsInterruptedAndTheErrorIsLast() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "fallisci", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let messages = try #require(store.conversation(id: conversation.id)?.messages)
        #expect(messages.map(\.role) == [.user, .assistant, .system])
        #expect(messages[1].text == "Inizio")
        #expect(messages[1].status == .interrupted)
        #expect(messages[2].failure?.lines == ["Errore: qualcosa è andato storto"])
    }

    @Test func permissionDenialsAreExplained() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "scrivi senza permesso", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let last = try #require(store.conversation(id: conversation.id)?.messages.last)
        #expect(last.role == .system && last.failure == nil)
        #expect(last.text.contains("Permessi negati"))
    }

    @Test func missingResumeSessionOffersANewSessionKeepingTheHistory() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "ciao", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let firstID = try #require(store.conversation(id: conversation.id)?.claudeSessionID)

        try await start(store, "sessione-mancante?", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let failure = try #require(store.conversation(id: conversation.id)?.messages.last?.failure)
        #expect(failure.kind == .sessionNotFound)
        #expect(failure.hint == AgentFailureHint.claudeSessionMissing)
        #expect(failure.lines == ["No conversation found with session ID: \(firstID)"])
        #expect(store.conversation(id: conversation.id)?.claudeSessionID == firstID)

        await store.startNewSession(conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let after = try #require(store.conversation(id: conversation.id))
        let last = try #require(try fixture.calls().last)
        let newID = last[last.firstIndex(of: "--session-id")! + 1]
        #expect(newID != firstID)
        #expect(!last.contains("--resume"))
        #expect(after.claudeSessionID == newID)
        #expect(after.messages.count { $0.role == .user } == 2)
        #expect(after.messages.contains { $0.text == "Ciao, mondo! è così" })
        #expect(!after.messages.contains { $0.failure != nil })
        #expect(after.messages.last?.text == "nuova sessione")
    }

    @Test func stopTerminatesTheGroupKeepsThePartialAndTheChatIsReusable() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        let sessionID = store.conversation(id: conversation.id)?.claudeSessionID
        let grandchild = try fixture.grandchild(sessionID)
        let pid = try #require(store.processIdentifierForTesting(conversation.id))
        #expect(isAlive(grandchild) && isAlive(pid))

        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(!isAlive(grandchild))
        #expect(!isAlive(pid))
        let messages = try #require(store.conversation(id: conversation.id)?.messages)
        #expect(messages[1].text == "Lavoro")
        #expect(messages[1].status == .interrupted)
        #expect(messages.last?.status == .interrupted)
        #expect(!messages.contains { $0.failure != nil })

        try await start(store, "ciao di nuovo", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        #expect(store.conversation(id: conversation.id)?.messages.last?.text == "Fatto.")
    }

    @Test func stopEscalatesToSIGKILLWhenTermIsIgnored() async throws {
        let fixture = try await ChatFixture(killTimeout: .milliseconds(500))
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca ignora-term", in: conversation.id, project: fixture.project)
        let sessionID = store.conversation(id: conversation.id)?.claudeSessionID
        try await fixture.ready(sessionID)
        let grandchild = try fixture.grandchild(sessionID)
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(!isAlive(grandchild))
        #expect(store.conversation(id: conversation.id)?.messages.last?.status == .interrupted)
    }

    @Test func twoConversationsRunInParallel() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let other = Project(folder: try fixture.temp.makeDirectory("altro"))
        let slow = store.create(in: fixture.project)
        let fast = store.create(in: other)
        try await start(store, "blocca", in: slow.id, project: fixture.project)
        try await start(store, "ciao", in: fast.id, project: other)
        try await waitForTurn(store, fast.id)
        #expect(store.isActive(slow.id))
        #expect(store.conversation(id: fast.id)?.messages.last?.text == "Fatto.")
        #expect(store.status(for: fixture.project.id).running == 1)
        #expect(store.status(for: other.id).running == 0)
        await store.stopAll()
        #expect(!store.hasActiveTurns)
    }

    @Test func deltasAreNotWrittenToDiskOneByOne() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        let before = store.saveCount
        try await start(store, "molti-delta", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        #expect(store.conversation(id: conversation.id)?.messages.last?.text == String(repeating: "x", count: 300))
        // Messaggio dell'utente, avvio, fine turno: poche scritture, non 300.
        #expect(store.saveCount - before <= 6)
    }

    @Test func launchFailureWhenClaudeIsMissingSuggestsInstalling() async throws {
        let temp = try TemporaryDirectory()
        let agents = AgentStore(directory: temp.url, searchPath: "/nessuna-cartella")
        var claude = agents.provider(.claude)
        claude.executable = "claude-che-non-esiste"
        agents.update(claude)
        let store = ConversationStore(directory: temp.url, agents: agents)
        let project = Project(folder: try temp.makeDirectory("p"))
        let conversation = store.create(in: project)
        try await store.send("ciao", in: conversation.id, project: project)
        #expect(!store.isActive(conversation.id))
        let failure = try #require(store.conversation(id: conversation.id)?.messages.last?.failure)
        #expect(failure.kind == .claudeNotFound)
        #expect(failure.hint == AgentFailureHint.claudeNotFound)
    }
}

@MainActor
@Suite(.serialized)
struct ConversationPersistenceTests {
    @Test func roundTripIsVersionedAndStable() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "ciao", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let url = try #require(store.chatFileURL(conversation.id))
        #expect(url.path.hasSuffix("support/conversations/\(fixture.project.id.uuidString)/\(conversation.id.uuidString).json"))
        let json = try String(contentsOf: url, encoding: .utf8)
        #expect(json.contains(#""version" : 1"#))
        #expect(json.contains(#""mode" : "readOnly""#))
        #expect(json.range(of: #"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z"#, options: .regularExpression) != nil)

        let reloaded = fixture.makeStore()
        #expect(reloaded.conversations(for: fixture.project.id).isEmpty)
        reloaded.ensureLoaded(fixture.project.id)
        let loaded = try #require(reloaded.conversation(id: conversation.id))
        let original = try #require(store.conversation(id: conversation.id))
        #expect(loaded.messages.map(\.text) == original.messages.map(\.text))
        #expect(loaded.messages.map(\.tool) == original.messages.map(\.tool))
        #expect(loaded.claudeSessionID == original.claudeSessionID)
        #expect(loaded.sessionStarted)
        #expect(reloaded.warnings[fixture.project.id] == nil)
        // Riscrivere senza modifiche dà lo stesso file (ordine stabile).
        reloaded.rename(conversation.id, to: original.title)
        #expect(try String(contentsOf: url, encoding: .utf8) == json)
    }

    @Test func missingFileMeansNoConversationsAndProjectsAreSeparate() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        store.ensureLoaded(fixture.project.id)
        #expect(store.conversations(for: fixture.project.id).isEmpty)
        #expect(store.warnings.isEmpty)
        let other = Project(folder: try fixture.temp.makeDirectory("altro"))
        let a = store.create(in: fixture.project)
        let b = store.create(in: other)
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(other.id)
        #expect(reloaded.conversations(for: other.id).map(\.id) == [b.id])
        #expect(reloaded.conversation(id: a.id) == nil)
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversations(for: fixture.project.id).map(\.id) == [a.id])
    }

    @Test func corruptFileIsSetAsideNotLost() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        // Il file unico dei round precedenti, illeggibile: messo da parte alla migrazione.
        let url = store.legacyFileURL(for: fixture.project.id)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{ non è json".utf8).write(to: url)
        store.ensureLoaded(fixture.project.id)
        #expect(store.conversations(for: fixture.project.id).isEmpty)
        let warning = try #require(store.warnings[fixture.project.id])
        #expect(warning.contains("corrotto"))
        #expect(!FileManager.default.fileExists(atPath: url.path))
        let backups = try FileManager.default.contentsOfDirectory(atPath: url.deletingLastPathComponent().path).filter { $0.contains(".corrotto-") }
        #expect(backups.count == 1)
        let saved = try String(contentsOf: url.deletingLastPathComponent().appendingPathComponent(backups[0]), encoding: .utf8)
        #expect(saved == "{ non è json")
        // Si riparte vuoti e si può scrivere (nel nuovo layout, mai nel file unico).
        let created = store.create(in: fixture.project)
        #expect(FileManager.default.fileExists(atPath: try #require(store.chatFileURL(created.id)).path))
        #expect(!FileManager.default.fileExists(atPath: url.path))
    }

    @Test func newerVersionIsSetAsideNotOverwritten() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let url = store.legacyFileURL(for: fixture.project.id)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let future = #"{"version":99,"projectID":"\#(fixture.project.id.uuidString)","conversations":[],"novità":true}"#
        try Data(future.utf8).write(to: url)
        store.ensureLoaded(fixture.project.id)
        #expect(store.warnings[fixture.project.id]?.contains("più recente") == true)
        let backups = try FileManager.default.contentsOfDirectory(atPath: url.deletingLastPathComponent().path).filter { $0.contains(".v99-") && $0.hasSuffix(".bak.json") }
        #expect(backups.count == 1)
        #expect(try String(contentsOf: url.deletingLastPathComponent().appendingPathComponent(backups[0]), encoding: .utf8) == future)
    }

    @Test func filesWithoutWorkspaceAndModeLoadAsMainFolderReadOnly() async throws {
        let fixture = try await ChatFixture()
        let url = fixture.store.legacyFileURL(for: fixture.project.id)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let id = UUID()
        let old = #"{"version":1,"projectID":"\#(fixture.project.id.uuidString)","conversations":[{"id":"\#(id.uuidString)","projectID":"\#(fixture.project.id.uuidString)","title":"Vecchia","createdAt":"2026-11-29T10:00:00Z","messages":[{"id":"\#(UUID().uuidString)","role":"assistant","text":"a metà","date":"2026-11-29T10:00:01Z","status":"streaming"}]}]}"#
        try Data(old.utf8).write(to: url)
        fixture.store.ensureLoaded(fixture.project.id)
        let loaded = try #require(fixture.store.conversation(id: id))
        #expect(loaded.workspace == .main)
        #expect(loaded.mode == .readOnly)
        #expect(!loaded.sessionStarted)
        // Ciò che risultava in corso all'uscita è stato interrotto.
        #expect(loaded.messages.first?.status == .interrupted)
    }

    @Test func deletionNeedsAnExplicitCallAndKeepsOtherConversations() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let keep = store.create(in: fixture.project)
        let drop = store.create(in: fixture.project)
        #expect(!store.deletionMessage(for: drop.id).contains("fermato"))
        try await start(store, "blocca", in: drop.id, project: fixture.project)
        #expect(store.deletionMessage(for: drop.id).contains("verrà fermato"))
        store.delete(drop.id)
        try await waitForTurn(store, drop.id)
        #expect(store.conversation(id: drop.id) == nil)
        #expect(store.conversation(id: keep.id) != nil)
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversations(for: fixture.project.id).map(\.id) == [keep.id])
    }

    @Test func modeAndWorkspaceArePersisted() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        let worktree = try fixture.temp.makeDirectory("wt")
        store.setWorkspace(ChatWorkspace(sessionID: UUID(), path: worktree.path, title: "Sessione"), for: conversation.id)
        store.setMode(.edit, for: conversation.id)
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        let loaded = try #require(reloaded.conversation(id: conversation.id))
        #expect(loaded.mode == .edit)
        #expect(loaded.workspace.path == worktree.path)
        #expect(loaded.workspace.title == "Sessione")
    }

    @Test func activityStoreNoLongerMakesUpConversations() {
        let project = Project(id: UUID(uuidString: "00000000-0000-4000-8000-000000000001")!, name: "p", rootPath: "/tmp/p")
        let store = ActivityStore()
        store.sync(with: [project])
        let activity = store.activity(for: project.id)
        #expect(activity.sessions.isEmpty)
        #expect(!activity.attentions.isEmpty)
        // Le conversazioni vengono solo da ConversationStore: nessuno stub.
        let conversations = ConversationStore(directory: FileManager.default.temporaryDirectory.appendingPathComponent("cortex-vuoto-\(UUID().uuidString)"))
        conversations.ensureLoaded(project.id)
        #expect(conversations.conversations(for: project.id).isEmpty)
    }
}
