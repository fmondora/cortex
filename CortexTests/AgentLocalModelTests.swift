import Foundation
import Testing
@testable import Cortex

/// Round 7d: Codex e Qwen su modelli locali (Ollama), variabili d'ambiente per provider,
/// suggerimenti nello stato «errore». Mai i veri agenti: solo lo script finto.
struct LocalModelDefaultsTests {
    @Test func codexAndQwenUseALocalModelWithoutCloudOrYolo() {
        let codex = AgentProvider.defaults(for: .codex)
        #expect(codex.arguments == [
            "exec", "--sandbox", "workspace-write", "--color", "never", "-C", "{worktree}", "{prompt}",
        ])
        #expect(!codex.arguments.contains("--oss"))
        #expect(codex.environment.isEmpty)

        let qwen = AgentProvider.defaults(for: .qwen)
        #expect(qwen.arguments == ["--auth-type", "openai", "-m", "gemma4:26b-a4b-it-q8_0", "--approval-mode", "auto-edit", "--output-format", "text", "{prompt}"])
        #expect(qwen.environment == ["OPENAI_BASE_URL": "http://127.0.0.1:11434/v1", "OPENAI_API_KEY": "local"])

        for provider in [codex, qwen] {
            #expect(provider.dangerousArguments.isEmpty)
            #expect(provider.configurationIssues.isEmpty)
            #expect(!provider.arguments.contains { $0.localizedCaseInsensitiveContains("cloud") })
        }
        // Le variabili del provider vincono su quelle ereditate.
        let command = qwen.command(
            prompt: "ciao", worktree: URL(fileURLWithPath: "/tmp/wt"), executablePath: "/opt/bin/qwen",
            searchPath: "/opt/bin", baseEnvironment: ["OPENAI_API_KEY": "ereditata", "HOME": "/Users/x"]
        )
        #expect(command.environment["OPENAI_API_KEY"] == "local")
        #expect(command.environment["HOME"] == "/Users/x")
        #expect(command.providerEnvironment == qwen.environment)
    }
}

@MainActor
@Suite(.serialized)
struct AgentsFileMigrationTests {
    static func file(_ providers: String) -> String {
        #"{"version":1,"providers":["# + providers + "]}"
    }

    static let oldCodex = #"{"kind":"codex","name":"Codex","executable":"codex","arguments":["exec","--sandbox","workspace-write","--color","never","-C","{worktree}","{prompt}"],"environment":{}}"#
    static let oldQwen = #"{"kind":"qwen","name":"Qwen Code","executable":"qwen","arguments":["--approval-mode","auto-edit","--output-format","text","{prompt}"],"environment":{}}"#

    @Test func anUntouchedOllamaCodexBecomesTheAccountDefault() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let ollama = #"{"kind":"codex","name":"Codex","executable":"codex","arguments":["exec","--oss","--local-provider","ollama","-m","gemma4:26b-a4b-it-q8_0","--sandbox","workspace-write","--color","never","-C","{worktree}","{prompt}"],"continueArguments":["exec","resume","--last","-m","gemma4:26b-a4b-it-q8_0","-c","model_provider=ollama","-c","sandbox_mode=workspace-write","{prompt}"],"environment":{}}"#
        try Data(Self.file(ollama).utf8).write(to: support.appendingPathComponent("agents.json"))

        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(store.provider(.codex) == .defaults(for: .codex))
        #expect(!store.provider(.codex).arguments.contains("--oss"))
    }

    @Test func untouchedOldDefaultsBecomeTheNewOnes() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let url = support.appendingPathComponent("agents.json")
        try Data(Self.file(Self.oldCodex + "," + Self.oldQwen).utf8).write(to: url)

        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(store.provider(.codex) == .defaults(for: .codex))
        #expect(store.provider(.qwen) == .defaults(for: .qwen))
        #expect(store.lastError == nil)
        // Il file è riscritto: al prossimo avvio non serve migrare di nuovo.
        let saved = try String(contentsOf: url, encoding: .utf8)
        #expect(!saved.contains("--oss") && saved.contains("OPENAI_BASE_URL"))
        #expect(AgentStore(directory: support, searchPath: "/usr/bin").provider(.qwen) == .defaults(for: .qwen))
    }

    @Test func customizedProvidersAreLeftAlone() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let url = support.appendingPathComponent("agents.json")
        // Codex con un argomento in più, Qwen con una variabile: personalizzati.
        let codex = Self.oldCodex.replacingOccurrences(of: #""--color","never","#, with: #""--color","always","#)
        let qwen = Self.oldQwen.replacingOccurrences(of: #""environment":{}"#, with: #""environment":{"MIA":"1"}"#)
        let original = Self.file(codex + "," + qwen)
        try Data(original.utf8).write(to: url)

        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(store.provider(.codex).arguments.contains("always"))
        #expect(!store.provider(.codex).arguments.contains("--oss"))
        #expect(store.provider(.qwen).arguments == ["--approval-mode", "auto-edit", "--output-format", "text", "{prompt}"])
        #expect(store.provider(.qwen).environment == ["MIA": "1"])
        // Nulla da migrare: il file resta com'era.
        #expect(try String(contentsOf: url, encoding: .utf8) == original)
    }

    @Test func aFileWithoutEnvironmentIsReadAsEmpty() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let custom = #"{"kind":"custom","name":"Mio","executable":"/bin/echo","arguments":["{prompt}"]}"#
        // Anche un vecchio default senza il campo è riconosciuto e migrato.
        let codex = Self.oldCodex.replacingOccurrences(of: #","environment":{}"#, with: "")
        try Data(Self.file(custom + "," + codex).utf8).write(to: support.appendingPathComponent("agents.json"))

        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(store.lastError == nil)
        #expect(store.provider(.custom).name == "Mio")
        #expect(store.provider(.custom).environment.isEmpty)
        #expect(store.provider(.codex) == .defaults(for: .codex))
    }

    @Test func environmentIsPersistedAndResetToDefault() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        var qwen = store.provider(.qwen)
        qwen.environment["OPENAI_BASE_URL"] = "http://127.0.0.1:9999/v1"
        qwen.environment["QWEN_EXTRA"] = "sì"
        store.update(qwen)
        #expect(AgentStore(directory: support, searchPath: "/usr/bin").provider(.qwen).environment == qwen.environment)
        store.resetToDefault(.qwen)
        #expect(AgentStore(directory: support, searchPath: "/usr/bin").provider(.qwen) == .defaults(for: .qwen))
    }
}

struct AgentEnvironmentTests {
    @Test func sensitiveNamesAreMasked() {
        for name in ["OPENAI_API_KEY", "api_key", "GITHUB_TOKEN", "MySecret", "DB_PASSWORD", "keychain", "DB_PASS", "GH_AUTH", "AWS_CREDENTIALS", "SESSION_COOKIE", "PRIVATE_PEM"] {
            #expect(AgentEnvironment.isSensitive(name), "\(name)")
            #expect(AgentEnvironment.displayValue(name: name, value: "valore") == AgentEnvironment.mask)
        }
        for name in ["OPENAI_BASE_URL", "PATH", "CORTEX_PROVA"] {
            #expect(!AgentEnvironment.isSensitive(name), "\(name)")
            #expect(AgentEnvironment.displayValue(name: name, value: "valore") == "valore")
        }
        // Credenziali dentro un URL: tolte anche se il nome non è sensibile.
        #expect(AgentEnvironment.displayValue(name: "OPENAI_BASE_URL", value: "https://io:segreto@host:8080/v1?x=a@b")
            == "https://\(AgentEnvironment.mask)@host:8080/v1?x=a@b")
        #expect(AgentEnvironment.displayValue(name: "OPENAI_BASE_URL", value: "http://127.0.0.1:11434/v1") == "http://127.0.0.1:11434/v1")
        // Lunghezza fissa: la maschera non rivela quella del valore.
        #expect(AgentEnvironment.displayValue(name: "K_KEY", value: "x") == AgentEnvironment.displayValue(name: "K_KEY", value: String(repeating: "x", count: 80)))
        #expect(AgentEnvironment.displayLines(AgentProvider.defaults(for: .qwen).environment)
            == ["OPENAI_API_KEY=\(AgentEnvironment.mask)", "OPENAI_BASE_URL=http://127.0.0.1:11434/v1"])
    }

    @Test func namesAreValidatedAndDuplicatesRejected() {
        for name in ["A", "_", "_X1", "OPENAI_BASE_URL", "abc_9"] {
            #expect(AgentEnvironment.isValidName(name), "\(name)")
        }
        for name in ["", "9X", "A-B", "A B", "À", "X=", "$X"] {
            #expect(!AgentEnvironment.isValidName(name), "\(name)")
        }
        typealias Row = AgentEnvironment.Row
        let ok = AgentEnvironment.validate([Row(name: " A ", value: " 1 "), Row(name: "", value: ""), Row(name: "VUOTA", value: "")])
        #expect(ok.environment == ["A": " 1 ", "VUOTA": ""])
        #expect(ok.issues.isEmpty)

        let bad = AgentEnvironment.validate([
            Row(name: "A", value: "1"), Row(name: "A", value: "2"), Row(name: "A", value: "3"),
            Row(name: "9X", value: "no"), Row(name: "", value: "orfano"),
        ])
        #expect(bad.environment == ["A": "1"])
        #expect(bad.issues.count == 3)
        #expect(bad.issues.contains("Variabile ripetuta: A."))
        #expect(bad.issues.contains { $0.contains("«9X»") })
        #expect(bad.issues.contains("Una variabile ha un valore ma nessun nome."))

        let rows = AgentEnvironment.rows(["B": "2", "A": "1"])
        #expect(rows.map(\.name) == ["A", "B"])
        #expect(AgentEnvironment.validate(rows).environment == ["A": "1", "B": "2"])
    }

    @Test func theLogHeaderShowsNamesButNeverSecretValues() {
        let command = AgentProvider.defaults(for: .qwen).command(
            prompt: "fai", worktree: URL(fileURLWithPath: "/tmp/wt"), executablePath: "/opt/bin/qwen",
            searchPath: "/opt/bin", baseEnvironment: ["ALTRO_TOKEN": "ereditato-non-mostrato"]
        )
        let header = AgentLog.header(command: command, startedAt: Date(timeIntervalSince1970: 0))
        #expect(header.contains("── Cortex · env OPENAI_API_KEY=\(AgentEnvironment.mask)\n"))
        #expect(header.contains("── Cortex · env OPENAI_BASE_URL=http://127.0.0.1:11434/v1\n"))
        #expect(!header.contains("=local"))
        // L'ambiente ereditato non compare affatto.
        #expect(!header.contains("ALTRO_TOKEN") && !header.contains("ereditato"))
        // Le righe d'ambiente sono di Cortex: non entrano nelle ultime righe d'uscita.
        #expect(AgentLog.lastOutputLines(in: header + "uscita\n", count: 10) == ["uscita"])
    }
}

struct AgentFailureHintTests {
    @Test func modelNotSupported() {
        let lines = ["ERROR: unexpected status 400 Bad Request: {\"detail\":\"The 'gpt-5-codex' model is not supported when using Codex with a ChatGPT account.\"}"]
        #expect(AgentFailureHint.hint(for: lines) == AgentFailureHint.model)
        #expect(AgentFailureHint.hint(for: "Error: model foo is not supported") == AgentFailureHint.model)
        #expect(AgentFailureHint.model.contains("gemma4:26b-a4b-it-q8_0"))
    }

    @Test func missingAuthentication() {
        for log in ["[API Error: Missing API key for OpenAI-compatible auth]", "Invalid API key provided", "You are not logged in.", "HTTP 401", "error: Unauthorized"] {
            #expect(AgentFailureHint.hint(for: [log]) == AgentFailureHint.authentication, "\(log)")
        }
        #expect(AgentFailureHint.authentication.contains("OPENAI_BASE_URL") && AgentFailureHint.authentication.contains("OPENAI_API_KEY"))
    }

    @Test func ollamaDown() {
        for log in ["connect ECONNREFUSED 127.0.0.1:11434", "error sending request: Connection refused (os error 61)", "Failed to connect to Ollama"] {
            #expect(AgentFailureHint.hint(for: [log]) == AgentFailureHint.ollamaDown, "\(log)")
        }
    }

    @Test func neutralLogHasNoHint() {
        #expect(AgentFailureHint.hint(for: ["inizio", "test falliti: 3 su 40", "porta 4011 occupata", "exit 1"]) == nil)
        #expect(AgentFailureHint.hint(for: []) == nil)
        #expect(AgentFailureHint.hint(for: ["(nessuna uscita)"]) == nil)
    }
}

/// Le variabili arrivano al processo finto; il valore sensibile non finisce mai nel log.
@MainActor
@Suite(.serialized)
struct AgentEnvironmentProcessTests {
    @Test func providerVariablesReachTheProcessAndSecretsStayOutOfTheLog() async throws {
        let repo = try await TemporaryRepository()
        let agents = try await makeFakeAgent(in: repo)
        var custom = agents.provider(.custom)
        custom.environment = ["CORTEX_PROVA": "valore-visibile", "OPENAI_API_KEY": "segreto-finto-123"]
        agents.update(custom)
        let store = repo.makeStore(agents: agents)
        let session = try await store.start(title: "Ambiente", in: repo.project, agent: .init(provider: .custom, prompt: "stampa l'ambiente"))
        await store.waitForAgent(session.id)

        #expect(store.session(id: session.id)?.status == .failed)
        let lines = try #require(store.failureLines[session.id])
        #expect(lines.contains("variabile: valore-visibile"))
        #expect(lines.contains("chiave presente"))
        #expect(lines.contains("chiave giusta"))
        let log = try String(contentsOf: try #require(store.session(id: session.id)?.agent?.logURL), encoding: .utf8)
        #expect(!log.contains("segreto-finto-123"))
        #expect(log.contains("── Cortex · env OPENAI_API_KEY=\(AgentEnvironment.mask)"))
        #expect(log.contains("── Cortex · env CORTEX_PROVA=valore-visibile"))
        #expect(!lines.joined().contains("segreto-finto-123"))
        // Log neutro: nessun suggerimento.
        #expect(AgentFailureHint.hint(for: lines) == nil)
    }
}
