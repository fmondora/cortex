import Foundation
import Testing
@testable import Cortex

/// Script eseguibile scritto dal test (mai i veri agenti).
@discardableResult
func writeScript(_ name: String, in directory: URL, _ body: String) throws -> URL {
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let url = directory.appendingPathComponent(name)
    try Data("#!/bin/sh\n\(body)\n".utf8).write(to: url)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
    return url
}

struct AgentArgumentTests {
    static let prompt = "Sistema il login: \"usa l'API\"\nseconda riga\t con $HOME e `tick` e ; rm -rf /"
    static let worktree = "/tmp/repo con spazi/.cortex-worktrees/p/task"

    @Test func defaultArgumentsAreExactArraysWithThePromptAsOneArgument() {
        let prompt = Self.prompt
        let worktree = Self.worktree
        #expect(AgentProvider.defaults(for: .claude).resolvedArguments(prompt: prompt, worktree: worktree)
            == ["-p", prompt, "--permission-mode", "acceptEdits", "--allowedTools", "Bash Edit Write Read Glob Grep"])
        #expect(AgentProvider.defaults(for: .codex).resolvedArguments(prompt: prompt, worktree: worktree)
            == ["exec", "--oss", "--local-provider", "ollama", "-m", "gemma4:26b-a4b-it-q8_0", "--sandbox", "workspace-write", "--color", "never", "-C", worktree, prompt])
        #expect(AgentProvider.defaults(for: .qwen).resolvedArguments(prompt: prompt, worktree: worktree)
            == ["--auth-type", "openai", "-m", "gemma4:26b-a4b-it-q8_0", "--approval-mode", "auto-edit", "--output-format", "text", prompt])
        #expect(AgentProvider.defaults(for: .gemini).resolvedArguments(prompt: prompt, worktree: worktree)
            == ["-p", prompt, "--approval-mode", "auto_edit"])
        #expect(AgentProvider.defaults(for: .grok).resolvedArguments(prompt: prompt, worktree: worktree)
            == ["-p", prompt, "--permission-mode", "acceptEdits", "--cwd", worktree, "--output-format", "plain", "--no-alt-screen"])
        #expect(AgentProvider.defaults(for: .custom).resolvedArguments(prompt: prompt, worktree: worktree) == [prompt])

        #expect(AgentProvider.defaults(for: .claude).executable == "claude")
        #expect(AgentProvider.defaults(for: .claude).environment == ["CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS": "60000"])
        #expect(AgentProvider.defaults(for: .codex).executable == "codex")
        #expect(AgentProvider.defaults(for: .qwen).executable == "qwen")
        #expect(AgentProvider.defaults(for: .gemini).executable == "gemini")
        #expect(AgentProvider.defaults(for: .grok).executable == "grok")
        #expect(AgentProvider.defaults(for: .grok).name == "Grok Build")
        #expect(AgentProvider.defaults(for: .grok).environment.isEmpty)
    }

    @Test func customPlaceholdersAreSubstitutedInOnePass() {
        var custom = AgentProvider.defaults(for: .custom)
        custom.executable = "/usr/local/bin/mio-agente"
        custom.arguments = ["--cwd={worktree}", "run", "{prompt}", "--note", "prompt={prompt};wt={worktree}", "{{prompt}}"]
        let arguments = custom.resolvedArguments(prompt: "scrivi {worktree} e {prompt}", worktree: "/w")
        #expect(arguments == [
            "--cwd=/w", "run", "scrivi {worktree} e {prompt}", "--note",
            "prompt=scrivi {worktree} e {prompt};wt=/w", "{scrivi {worktree} e {prompt}}",
        ])
    }

    @Test func aPromptStartingWithADashIsNotAnOption() {
        let arguments = AgentProvider.defaults(for: .qwen).resolvedArguments(prompt: "--yolo fai tutto", worktree: "/w")
        #expect(arguments.last == " --yolo fai tutto")
        #expect(AgentProvider.safePrompt("ciao -x") == "ciao -x")
    }

    @Test func commandUsesAbsolutePathEnvironmentAndWorktree() {
        let worktree = URL(fileURLWithPath: Self.worktree, isDirectory: true)
        let command = AgentProvider.defaults(for: .claude).command(
            prompt: "ciao", worktree: worktree, executablePath: "/opt/bin/claude",
            searchPath: "/opt/bin:/usr/bin", baseEnvironment: ["HOME": "/Users/x", "PATH": "/usr/bin", "CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS": "1"]
        )
        #expect(command.executableURL.path == "/opt/bin/claude")
        #expect(command.workingDirectory == worktree)
        #expect(command.environment == ["HOME": "/Users/x", "PATH": "/opt/bin:/usr/bin", "CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS": "60000"])
        #expect(command.arguments.first == "-p")
    }

    @Test func displayStringQuotesForReading() {
        let command = AgentCommand(
            executableURL: URL(fileURLWithPath: "/opt/bin/claude"),
            arguments: ["-p", "fai l'ok", "--allowedTools", "Bash Edit", "--x=1", ""],
            environment: [:], workingDirectory: URL(fileURLWithPath: "/tmp")
        )
        #expect(command.displayString == #"/opt/bin/claude -p 'fai l'\''ok' --allowedTools 'Bash Edit' --x=1 ''"#)
    }

    @Test func noDefaultSkipsPermissions() {
        for provider in AgentProvider.allDefaults {
            #expect(provider.dangerousArguments.isEmpty, "\(provider.name) ha flag pericolosi: \(provider.dangerousArguments)")
            for flag in ["--dangerously-skip-permissions", "--dangerously-bypass-approvals-and-sandbox", "--yolo", "yolo", "danger-full-access", "bypassPermissions", "--always-approve", "-y"] {
                #expect(!provider.arguments.contains { $0.localizedCaseInsensitiveContains(flag) && (flag != "-y" || $0 == flag) })
            }
        }
        #expect(AgentSafety.dangerousArguments(in: ["--dangerously-skip-permissions"]) == ["--dangerously-skip-permissions"])
        #expect(AgentSafety.dangerousArguments(in: ["exec", "--dangerously-bypass-approvals-and-sandbox"]).count == 1)
        #expect(AgentSafety.dangerousArguments(in: ["--approval-mode", "yolo"]) == ["yolo"])
        #expect(AgentSafety.dangerousArguments(in: ["--approval-mode=YOLO"]).count == 1)
        #expect(AgentSafety.dangerousArguments(in: ["-s", "danger-full-access"]) == ["danger-full-access"])
        #expect(AgentSafety.dangerousArguments(in: ["--permission-mode", "bypassPermissions"]) == ["bypassPermissions"])
        #expect(AgentSafety.dangerousArguments(in: ["-y", "{prompt}"]) == ["-y"])
        // Grok Build: --always-approve e --permission-mode bypassPermissions.
        #expect(AgentSafety.dangerousArguments(in: ["-p", "{prompt}", "--always-approve"]) == ["--always-approve"])
        #expect(AgentSafety.dangerousArguments(in: ["--permission-mode=bypassPermissions"]).count == 1)
        var grok = AgentProvider.defaults(for: .grok)
        #expect(grok.dangerousArguments.isEmpty)
        grok.arguments += ["--always-approve"]
        grok.arguments[3] = "bypassPermissions"
        #expect(grok.dangerousArguments == ["bypassPermissions", "--always-approve"])
        #expect(AgentSafety.dangerousArguments(in: ["--approval-mode", "auto-edit", "-yes"]).isEmpty)
    }

    @Test func configurationIssues() {
        #expect(AgentProvider.defaults(for: .claude).configurationIssues.isEmpty)
        #expect(AgentProvider.defaults(for: .custom).configurationIssues == ["Manca l'eseguibile."])
        var custom = AgentProvider.defaults(for: .custom)
        custom.executable = "agente"
        custom.arguments = ["run"]
        #expect(custom.configurationIssues.count == 1)
    }
}

@Suite(.serialized)
struct AgentDetectionTests {
    @Test func locatesExecutablesInTheGivenPathAndReadsTheVersion() async throws {
        let temp = try TemporaryDirectory()
        let bin = temp.url.appendingPathComponent("bin", isDirectory: true)
        let other = temp.url.appendingPathComponent("altro", isDirectory: true)
        try writeScript("claude", in: bin, #"[ "$1" = "--version" ] && echo "2.1.332 (Claude Code)""#)
        // Qwen gira con node via `env`: il PATH passato deve arrivare al processo.
        try writeScript("qwen", in: other, #"[ "$1" = "--version" ] && echo "$PATH" | /usr/bin/grep -q altro && echo "0.15.10""#)
        // Un file non eseguibile non conta.
        try Data("x".utf8).write(to: bin.appendingPathComponent("codex"))
        let searchPath = "/nonesiste:\(bin.path):\(other.path)"

        #expect(AgentDetector.locate("claude", searchPath: searchPath) == bin.appendingPathComponent("claude").path)
        #expect(AgentDetector.locate("codex", searchPath: searchPath) == nil)
        #expect(AgentDetector.locate(bin.appendingPathComponent("claude").path, searchPath: "") == bin.appendingPathComponent("claude").path)
        #expect(AgentDetector.locate("", searchPath: searchPath) == nil)

        let detections = await AgentDetector.detectAll(AgentProvider.allDefaults, searchPath: searchPath, versionTimeout: .seconds(5))
        #expect(detections[.claude]?.state == .available(path: bin.appendingPathComponent("claude").path, version: .found("2.1.332 (Claude Code)")))
        #expect(detections[.qwen]?.state == .available(path: other.appendingPathComponent("qwen").path, version: .found("0.15.10")))
        #expect(detections[.codex]?.state == .unavailable(reason: "non trovato nel PATH"))
        #expect(detections[.gemini]?.isAvailable == false)
        #expect(detections[.gemini]?.summary == "non trovato nel PATH")
        // Senza home le cartelle note (~/.grok/bin) non si guardano: solo il PATH.
        #expect(detections[.grok]?.state == .unavailable(reason: "non trovato nel PATH"))
        #expect(detections[.custom]?.isAvailable == false)
    }

    @Test func grokIsFoundInThePathOrInItsKnownDirectory() async throws {
        let temp = try TemporaryDirectory()
        let home = temp.url.appendingPathComponent("home", isDirectory: true).path
        let bin = temp.url.appendingPathComponent("bin", isDirectory: true)
        let grokBin = URL(fileURLWithPath: home).appendingPathComponent(".grok/bin", isDirectory: true)
        let grok = AgentProvider.defaults(for: .grok)
        #expect(AgentProvider.knownDirectories(for: .grok, home: home) == [grokBin.path])
        #expect(AgentProvider.knownDirectories(for: .claude, home: home).isEmpty)

        // Assente dal PATH finto e dalla home finta: disattivato, col motivo.
        let missing = await AgentDetector.detect(grok, searchPath: bin.path, versionTimeout: .seconds(5), home: home)
        #expect(missing.state == .unavailable(reason: "non trovato nel PATH né in ~/.grok/bin"))
        #expect(!missing.isAvailable)

        // Solo in ~/.grok/bin (come lo installa xAI; lì `grok` è un link simbolico): trovato lì.
        let real = try writeScript("grok-1.0.92-macos-aarch64", in: temp.url.appendingPathComponent("downloads"), #"[ "$1" = "--version" ] && echo "grok 1.0.92""#)
        try FileManager.default.createDirectory(at: grokBin, withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(at: grokBin.appendingPathComponent("grok"), withDestinationURL: real)
        let known = await AgentDetector.detect(grok, searchPath: bin.path, versionTimeout: .seconds(5), home: home)
        #expect(known.state == .available(path: grokBin.appendingPathComponent("grok").path, version: .found("grok 1.0.92")))
        #expect(known.summary == "grok 1.0.92")

        // Nel PATH (dalla login shell): il PATH ha la precedenza sulla cartella nota.
        try writeScript("grok", in: bin, #"[ "$1" = "--version" ] && echo "grok 1.0.93""#)
        let inPath = await AgentDetector.detect(grok, searchPath: bin.path, versionTimeout: .seconds(5), home: home)
        #expect(inPath.state == .available(path: bin.appendingPathComponent("grok").path, version: .found("grok 1.0.93")))

        // La cartella nota vale solo per i nomi, non per un percorso esplicito.
        var custom = grok
        custom.executable = "/nonesiste/grok"
        #expect(await AgentDetector.detect(custom, searchPath: "", versionTimeout: .seconds(5), home: home).state
            == .unavailable(reason: "eseguibile non trovato: /nonesiste/grok"))
    }

    @MainActor
    @Test func storeFindsGrokInItsKnownDirectoryAndAddsItToThePath() async throws {
        let temp = try TemporaryDirectory()
        let home = temp.url.appendingPathComponent("home", isDirectory: true)
        let grokBin = home.appendingPathComponent(".grok/bin", isDirectory: true)
        try writeScript("grok", in: grokBin, #"[ "$1" = "--version" ] && echo "grok 1.0.92""#)
        let empty = temp.url.appendingPathComponent("vuota", isDirectory: true).path

        // Con un PATH fisso e nessuna home esplicita (come negli altri test) la cartella nota è ignorata.
        let isolated = AgentStore(directory: temp.url.appendingPathComponent("a"), searchPath: empty, versionTimeout: .seconds(5))
        await isolated.ensureDetected()
        #expect(isolated.detection(for: .grok)?.isAvailable == false)

        let store = AgentStore(directory: temp.url.appendingPathComponent("b"), searchPath: empty, versionTimeout: .seconds(5), home: home.path)
        await store.ensureDetected()
        #expect(store.detection(for: .grok)?.summary == "grok 1.0.92")
        let worktree = temp.url.appendingPathComponent("wt", isDirectory: true)
        let command = try store.command(for: .grok, prompt: "aggiungi i test", worktree: worktree)
        #expect(command.executableURL.path == grokBin.appendingPathComponent("grok").path)
        #expect(command.arguments == ["-p", "aggiungi i test", "--permission-mode", "acceptEdits", "--cwd", worktree.path, "--output-format", "plain", "--no-alt-screen"])
        #expect(command.workingDirectory == worktree)
        #expect(command.environment["PATH"] == "\(empty):\(grokBin.path)")
    }

    @Test func versionTimesOut() async throws {
        let temp = try TemporaryDirectory()
        let bin = temp.url.appendingPathComponent("bin", isDirectory: true)
        try writeScript("gemini", in: bin, "/bin/sleep 30")
        let start = ContinuousClock.now
        let detection = await AgentDetector.detect(.defaults(for: .gemini), searchPath: bin.path, versionTimeout: .milliseconds(300))
        #expect(ContinuousClock.now - start < .seconds(5))
        #expect(detection.state == .available(path: bin.appendingPathComponent("gemini").path, version: .timedOut))
        #expect(detection.summary == "versione non letta (timeout)")
    }

    @Test func readsThePathFromTheLoginShell() async throws {
        let temp = try TemporaryDirectory()
        // Shell finta: rumore prima e dopo, il PATH fra i marcatori come lo stamperebbe zsh.
        let shell = try writeScript("finta-shell", in: temp.url, """
        echo "benvenuto"
        for last; do :; done
        PATH="/finto/bin:/usr/bin" /bin/sh -c "$last"
        echo "ciao"
        """)
        #expect(await AgentDetector.loginShellPATH(shell: shell.path, timeout: .seconds(5)) == "/finto/bin:/usr/bin")
        #expect(AgentDetector.extractPATH(from: "x__CORTEX_PATH_BEGIN____CORTEX_PATH_END__") == nil)

        // Una shell che non risponde: nil entro il timeout (due tentativi).
        let slow = try writeScript("shell-lenta", in: temp.url, "/bin/sleep 30")
        let start = ContinuousClock.now
        #expect(await AgentDetector.loginShellPATH(shell: slow.path, timeout: .milliseconds(300)) == nil)
        #expect(ContinuousClock.now - start < .seconds(5))

        let fallback = AgentDetector.fallbackPATH(appPATH: "/usr/bin:/bin", home: "/Users/x")
        #expect(fallback.hasPrefix("/usr/bin:/bin:"))
        #expect(fallback.contains("/opt/homebrew/bin") && fallback.contains("/Users/x/.local/bin"))
    }

    @MainActor
    @Test func storeDetectsOnceAndBuildsTheCommand() async throws {
        let temp = try TemporaryDirectory()
        let bin = temp.url.appendingPathComponent("bin", isDirectory: true)
        try writeScript("codex", in: bin, #"echo "codex-cli 0.140.0-alpha.2""#)
        let store = AgentStore(directory: temp.url.appendingPathComponent("support"), searchPath: bin.path, versionTimeout: .seconds(5))
        #expect(throws: AgentStore.LaunchError.notDetected) {
            try store.command(for: .codex, prompt: "x", worktree: temp.url)
        }
        store.detectIfNeeded()
        await store.waitForDetection()
        #expect(store.detection(for: .codex)?.summary == "codex-cli 0.140.0-alpha.2")
        #expect(store.detection(for: .claude)?.isAvailable == false)
        let command = try store.command(for: .codex, prompt: "fai", worktree: temp.url)
        #expect(command.executableURL.path == bin.appendingPathComponent("codex").path)
        #expect(command.arguments == ["exec", "--oss", "--local-provider", "ollama", "-m", "gemma4:26b-a4b-it-q8_0", "--sandbox", "workspace-write", "--color", "never", "-C", temp.url.path, "fai"])
        #expect(command.providerEnvironment.isEmpty)
        #expect(command.environment["PATH"] == bin.path)
        #expect(throws: AgentStore.LaunchError.self) {
            try store.command(for: .claude, prompt: "x", worktree: temp.url)
        }
    }

    @MainActor
    @Test func storePersistsEditsAndFillsMissingProviders() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        let store = AgentStore(directory: support, searchPath: "/usr/bin")
        var custom = store.provider(.custom)
        custom.name = "Il mio agente"
        custom.executable = "~/bin/agente"
        custom.arguments = ["--in", "{worktree}", "{prompt}"]
        custom.environment = ["X": "1"]
        store.update(custom)
        let reloaded = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(reloaded.provider(.custom) == custom)
        #expect(reloaded.providers.map(\.kind) == AgentProvider.Kind.allCases)

        // File con un solo provider: gli altri tornano ai default.
        let only = #"{"version":1,"providers":[{"kind":"qwen","name":"Q","executable":"qwen","arguments":["{prompt}"],"environment":{}}]}"#
        try Data(only.utf8).write(to: store.fileURL)
        let partial = AgentStore(directory: support, searchPath: "/usr/bin")
        #expect(partial.provider(.qwen).name == "Q")
        #expect(partial.provider(.claude) == .defaults(for: .claude))
        partial.resetToDefault(.qwen)
        #expect(partial.provider(.qwen) == .defaults(for: .qwen))
    }
}
