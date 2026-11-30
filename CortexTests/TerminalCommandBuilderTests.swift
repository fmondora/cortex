import Foundation
import Testing
@testable import Cortex

/// Comando dei terminali: argomenti esatti per ogni programma, ambiente, quoting.
struct TerminalCommandBuilderTests {
    static let base: [String: String] = [
        "HOME": "/Users/prova", "SHELL": "/bin/zsh", "PATH": "/usr/bin:/bin", "LANG": "it_IT.UTF-8",
        "CLAUDECODE": "1", "CLAUDE_CODE_SESSION_ID": "x", "CLAUDE_CODE_USE_BEDROCK": "1", "TERM_PROGRAM": "vscode",
    ]
    static let path = "/opt/homebrew/bin:/usr/bin:/bin:/Users/prova/.local/bin"
    static let workspace = "/tmp/progetto con spazi"

    private func build(_ program: TerminalProgram, provider: AgentProvider? = nil, executable: String? = "/usr/local/bin/agente", claude: TerminalCommandBuilder.ClaudeLaunch = .continueLatest, shell: String = "/bin/zsh") throws -> TerminalCommand {
        try TerminalCommandBuilder.build(
            program: program, workingDirectory: Self.workspace, shell: shell,
            provider: provider ?? program.agentKind.map(AgentProvider.defaults(for:)),
            executablePath: executable, searchPath: Self.path, claude: claude,
            baseEnvironment: Self.base, defaultLocale: "it_IT.UTF-8"
        )
    }

    private let agentPrefix = ["-l", "-i", "-c", #"exec "$@""#, "cortex-terminal"]

    @Test func shellIsALoginShellInTheWorkspace() throws {
        let command = try build(.shell, executable: nil)
        #expect(command.executable == "/bin/zsh")
        #expect(command.arguments == ["-l"])
        #expect(command.workingDirectory == Self.workspace)
        #expect(command.program == ["/bin/zsh", "-l"])
    }

    @Test func claudeArgumentsForNewResumeAndContinue() throws {
        let id = "6f1c3c1e-2b1a-4c55-9a0e-1d2c3b4a5f60"
        #expect(try build(.claude, claude: .new(id)).arguments == agentPrefix + ["/usr/local/bin/agente", "--session-id", id])
        #expect(try build(.claude, claude: .resume(id)).arguments == agentPrefix + ["/usr/local/bin/agente", "--resume", id])
        #expect(try build(.claude, claude: .continueLatest).arguments == agentPrefix + ["/usr/local/bin/agente", "--continue"])
        // Mai la forma non interattiva della chat o delle Sessioni.
        #expect(!(try build(.claude, claude: .new(id)).arguments.contains("-p")))
    }

    @Test func codexAndQwenKeepOnlyTheLocalModelArgumentsOfTheRegistry() throws {
        let model = AgentProvider.defaultLocalModel
        #expect(try build(.codex).program == ["/usr/local/bin/agente", "--oss", "--local-provider", "ollama", "-m", model])
        #expect(try build(.qwen).program == ["/usr/local/bin/agente", "--auth-type", "openai", "-m", model])
        // Senza modello locale nel registro: nessun argomento.
        var codex = AgentProvider.defaults(for: .codex)
        codex.arguments = ["exec", "--sandbox", "workspace-write", "{prompt}"]
        #expect(try build(.codex, provider: codex).program == ["/usr/local/bin/agente"])
    }

    @Test func grokAndGeminiStartBare() throws {
        #expect(try build(.grok).arguments == agentPrefix + ["/usr/local/bin/agente"])
        #expect(try build(.gemini).arguments == agentPrefix + ["/usr/local/bin/agente"])
    }

    @Test func noProgramEverGetsPermissionSkippingFlags() throws {
        for program in TerminalProgram.allCases {
            let command = try build(program, claude: .new("id"))
            #expect(AgentSafety.dangerousArguments(in: command.program).isEmpty, "\(program)")
        }
        // Anche con un registro manomesso: gli argomenti fuori elenco non passano.
        var codex = AgentProvider.defaults(for: .codex)
        codex.arguments = ["--dangerously-bypass-approvals-and-sandbox", "--oss", "-s", "danger-full-access", "--yolo"]
        #expect(try build(.codex, provider: codex).program == ["/usr/local/bin/agente", "--oss"])
        var qwen = AgentProvider.defaults(for: .qwen)
        qwen.arguments = ["-m", "yolo"]
        #expect(throws: TerminalCommandBuilder.BuildError.dangerousArguments(["yolo"])) { try build(.qwen, provider: qwen) }
    }

    @Test func agentWithoutExecutableIsRefused() {
        #expect(throws: TerminalCommandBuilder.BuildError.missingExecutable("Claude Code")) { try build(.claude, executable: nil) }
        #expect(throws: TerminalCommandBuilder.BuildError.missingExecutable("Claude Code")) { try build(.claude, executable: "claude") }
    }

    @Test func environmentHasPathTermLocaleAndProviderVariablesWithoutInheritedMarkers() throws {
        let qwen = try build(.qwen)
        #expect(qwen.environment["PATH"] == Self.path)
        #expect(qwen.environment["TERM"] == "xterm-256color")
        #expect(qwen.environment["COLORTERM"] == "truecolor")
        #expect(qwen.environment["LANG"] == "it_IT.UTF-8")
        #expect(qwen.environment["OPENAI_BASE_URL"] == AgentProvider.ollamaBaseURL)
        #expect(qwen.environment["CLAUDECODE"] == nil)
        #expect(qwen.environment["CLAUDE_CODE_SESSION_ID"] == nil)
        #expect(qwen.environment["TERM_PROGRAM"] == nil)
        // Le impostazioni dell'utente restano.
        #expect(qwen.environment["CLAUDE_CODE_USE_BEDROCK"] == "1")
        #expect(qwen.environment["HOME"] == "/Users/prova")
        // La Shell non riceve le variabili di un provider.
        #expect(try build(.shell, executable: nil).environment["OPENAI_BASE_URL"] == nil)
        #expect(qwen.environmentList.first { $0.hasPrefix("TERM=") } == "TERM=xterm-256color")
    }

    @Test func missingOrNonUTF8LocaleIsFixed() {
        let fixed = TerminalCommandBuilder.environment(base: ["LC_ALL": "C", "LC_CTYPE": "C"], searchPath: nil, provider: [:], defaultLocale: "it_IT.UTF-8")
        #expect(fixed["LANG"] == "it_IT.UTF-8")
        #expect(fixed["LC_ALL"] == "it_IT.UTF-8")
        #expect(fixed["LC_CTYPE"] == "it_IT.UTF-8")
        let kept = TerminalCommandBuilder.environment(base: ["LANG": "en_GB.utf8"], searchPath: nil, provider: [:], defaultLocale: "it_IT.UTF-8")
        #expect(kept["LANG"] == "en_GB.utf8")
        #expect(kept["LC_ALL"] == nil)
        #expect(TerminalCommandBuilder.defaultLocale(identifier: "it_IT") == "it_IT.UTF-8")
        #expect(TerminalCommandBuilder.defaultLocale(identifier: "it_IT@rg=itzzzz") == "it_IT.UTF-8")
        #expect(TerminalCommandBuilder.defaultLocale(identifier: "it") == "en_US.UTF-8")
        #expect(TerminalCommandBuilder.defaultLocale(identifier: "en_IT", isInstalled: { _ in false }) == "en_US.UTF-8")
        #expect(TerminalCommandBuilder.defaultLocale(identifier: "en_IT", isInstalled: { $0 == "en_IT.UTF-8" }) == "en_IT.UTF-8")
    }

    @Test func shellChoiceAndUnsupportedShells() throws {
        #expect(TerminalCommandBuilder.shellPath(setting: "", environment: ["SHELL": "/bin/bash"]) == "/bin/bash")
        #expect(TerminalCommandBuilder.shellPath(setting: "  ", environment: [:]) == "/bin/zsh")
        #expect(TerminalCommandBuilder.shellPath(setting: "~/bin/myshell", environment: [:]) == NSHomeDirectory() + "/bin/myshell")
        // Una shell che non conosce -l -i -c: gli agenti partono da /bin/zsh.
        #expect(try build(.grok, shell: "/usr/local/bin/nu").executable == "/bin/zsh")
        #expect(try build(.grok, shell: "/bin/bash").executable == "/bin/bash")
        let fish = try build(.claude, claude: .new("id"), shell: "/opt/homebrew/bin/fish")
        #expect(fish.arguments == ["-l", "-i", "-c", "exec $argv", "/usr/local/bin/agente", "--session-id", "id"])
    }

    @Test func posixAndFishQuoting() {
        #expect(ShellQuoting.quote("/tmp/semplice.txt") == "/tmp/semplice.txt")
        #expect(ShellQuoting.quote("") == "''")
        #expect(ShellQuoting.quote("/tmp/con spazi/l'apice") == #"'/tmp/con spazi/l'\''apice'"#)
        #expect(ShellQuoting.quote("$HOME `x` ; rm") == "'$HOME `x` ; rm'")
        #expect(ShellQuoting.quoteForFish(#"a\b'c d"#) == #"'a\\b\'c d'"#)
        #expect(ShellQuoting.droppedPaths(["/tmp/a b", "/tmp/c"]) == "'/tmp/a b' /tmp/c ")
        #expect(ShellQuoting.droppedPaths([]) == "")
        #expect(ShellQuoting.droppedPaths([#"/tmp/a\b c"#], fish: true) == #"'/tmp/a\\b c' "#)
        // Un nome con a capo o ESC non arriva al programma (sarebbe un Invio).
        #expect(ShellQuoting.droppedPaths(["/tmp/a\nrm -rf ~", "/tmp/ok", "/tmp/\u{1b}[31m"]) == "/tmp/ok ")
        #expect(ShellQuoting.droppedPaths(["/tmp/x\ry"]) == "")
        #expect(!ShellQuoting.hasControlCharacters("/tmp/àèì ✓"))
    }

    /// Il quoting regge davvero con /bin/sh: la stringa torna identica.
    @Test func quotingRoundTripsThroughARealShell() async throws {
        let samples = ["semplice", "con spazi", "l'apice", #"doppie "virgolette""#, "$HOME e `cmd` e $(cmd)", "a\\b", "tab\tnewline\nfine", "àèìòù ✓"]
        let script = "printf '%s\\0' " + samples.map(ShellQuoting.quote).joined(separator: " ")
        let result = await ShortProcess.run(URL(fileURLWithPath: "/bin/sh"), ["-c", script], environment: ["PATH": "/usr/bin:/bin"], timeout: .seconds(5))
        let output = try #require(result).output
        #expect(output.split(separator: "\0", omittingEmptySubsequences: false).dropLast().map(String.init) == samples)
    }

    /// Lo script di lancio passa eseguibile e argomenti senza interpolarli (`exec "$@"`).
    @Test func launchScriptPassesArgumentsVerbatim() async throws {
        let temp = try TemporaryDirectory()
        let agent = try writeScript("agente finto", in: temp.url, #"printf '%s\n' "$PWD" "$@""#)
        let work = try temp.makeDirectory("cartella con spazi")
        var qwen = AgentProvider.defaults(for: .qwen)
        qwen.arguments = ["-m", "modello con 'apici' e $HOME"]
        for shell in ["/bin/sh", "/bin/zsh", "/bin/bash"] {
            let command = try TerminalCommandBuilder.build(
                program: .qwen, workingDirectory: work.path, shell: shell, provider: qwen,
                executablePath: agent.path, searchPath: "/usr/bin:/bin",
                // HOME temporanea: nessun file di avvio dell'utente.
                baseEnvironment: ["HOME": temp.url.path, "PATH": "/usr/bin:/bin"], defaultLocale: "en_US.UTF-8"
            )
            let process = Process()
            process.executableURL = URL(fileURLWithPath: command.executable)
            process.arguments = command.arguments
            process.environment = command.environment
            process.currentDirectoryURL = URL(fileURLWithPath: command.workingDirectory)
            let pipe = Pipe()
            process.standardOutput = pipe
            process.standardError = FileHandle.nullDevice
            process.standardInput = FileHandle.nullDevice
            try process.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            let lines = String(decoding: data, as: UTF8.self).split(separator: "\n").map(String.init)
            #expect(lines.suffix(3) == [WorkspaceEditLock.key(for: work.path), "-m", "modello con 'apici' e $HOME"] || lines.suffix(3) == [work.path, "-m", "modello con 'apici' e $HOME"], "\(shell): \(lines)")
        }
    }
}

/// Modello, impostazioni, euristica d'attesa, palette.
struct TerminalModelTests {
    @Test func recordRoundTripAndDefaultsForMissingKeys() throws {
        let record = TerminalRecord(projectID: UUID(), title: "Claude Code", program: .claude, workspace: ChatWorkspace(sessionID: UUID(), path: "/tmp/w", title: "S"), claudeSessionID: "abc", claudeSessionUsed: true, createdAt: Date(timeIntervalSince1970: 1_000))
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        #expect(try decoder.decode(TerminalRecord.self, from: encoder.encode(record)) == record)
        let minimal = #"{"id":"\#(UUID().uuidString)","projectID":"\#(UUID().uuidString)","title":"T","program":"shell","createdAt":"2026-11-30T10:00:00Z"}"#
        let decoded = try decoder.decode(TerminalRecord.self, from: Data(minimal.utf8))
        #expect(decoded.workspace == .main)
        #expect(!decoded.claudeSessionUsed)
        #expect(decoded.lastActivity == decoded.createdAt)
    }

    @Test func claudeLaunchFromTheRecord() {
        var record = TerminalRecord(projectID: UUID(), title: "C", program: .claude, claudeSessionID: "id-1")
        #expect(record.claudeLaunch == .new("id-1"))
        record.claudeSessionUsed = true
        #expect(record.claudeLaunch == .resume("id-1"))
        record.claudeSessionID = nil
        #expect(record.claudeLaunch == .continueLatest)
    }

    @Test func defaultTitlesAreNumbered() {
        let project = UUID()
        let one = TerminalRecord(projectID: project, title: "Shell", program: .shell)
        #expect(TerminalRecord.defaultTitle(for: .shell, existing: []) == "Shell")
        #expect(TerminalRecord.defaultTitle(for: .shell, existing: [one]) == "Shell 2")
        #expect(TerminalRecord.defaultTitle(for: .claude, existing: [one]) == "Claude Code")
    }

    @Test func settingsDecodeWithDefaultsAndStayInRange() throws {
        let decoded = try JSONDecoder().decode(TerminalSettings.self, from: Data(#"{"fontSize": 200, "scrollback": 5, "defaultProgram": "sconosciuto"}"#.utf8))
        #expect(decoded.fontSize == TerminalSettings.fontSizeRange.upperBound)
        #expect(decoded.scrollback == TerminalSettings.scrollbackRange.lowerBound)
        #expect(decoded.defaultProgram == .shell)
        #expect(decoded.fontName == TerminalSettings.systemFontName)
        #expect(!decoded.optionAsMeta)
        let settings = TerminalSettings(fontSize: 13)
        #expect(settings.zoomed(1).fontSize == 14)
        #expect(settings.zoomed(-1).fontSize == 12)
        #expect(TerminalSettings(fontSize: 20).zoomed(0).fontSize == TerminalSettings.defaultFontSize)
        #expect(TerminalSettings(fontSize: 8).zoomed(-1).fontSize == 8)
    }

    @Test func closeAndWorkspaceRulesArePure() {
        #expect(TerminalStore.closeConfirmation(isRunning: true) == "Il programma è ancora in esecuzione: chiuderlo?")
        #expect(TerminalStore.closeConfirmation(isRunning: false) == nil)
        #expect(TerminalStore.workspaceChangeNeedsRestart(isRunning: true))
        #expect(!TerminalStore.workspaceChangeNeedsRestart(isRunning: false))
        #expect(TerminalStore.conflictMessage(.chat(id: UUID(), title: "Refactor")) == "Un'altra chat sta scrivendo in questa cartella («Refactor»): avviare comunque?")
        #expect(WorkspaceEditLock.Holder.terminal(id: UUID(), title: "Claude Code").byDescription == "dal terminale «Claude Code»")
    }

    // MARK: Euristica d'attesa

    @Test func bellRaisesAnAttentionOnlyForAgentsNotOnScreen() {
        var activity = TerminalActivity()
        #expect(activity.handle(.bell, isAgent: true, isFocusedAndVisible: false).raiseAttention)
        #expect(activity.phase == .waiting)
        var focused = TerminalActivity()
        #expect(!focused.handle(.bell, isAgent: true, isFocusedAndVisible: true).raiseAttention)
        #expect(focused.phase == .waiting)
        var shell = TerminalActivity()
        #expect(!shell.handle(.bell, isAgent: false, isFocusedAndVisible: false).raiseAttention)
    }

    @Test func silenceAfterOutputMeansWaiting() {
        var activity = TerminalActivity()
        // Mai parlato: il silenzio non conta.
        #expect(activity.handle(.silenceElapsed, isAgent: true, isFocusedAndVisible: false) == .none)
        #expect(activity.phase == .idle)
        let output = activity.handle(.output, isAgent: true, isFocusedAndVisible: false)
        #expect(output.armSilenceTimer)
        #expect(activity.phase == .active)
        #expect(activity.handle(.silenceElapsed, isAgent: true, isFocusedAndVisible: false).raiseAttention)
        #expect(activity.phase == .waiting)
        // Un secondo silenzio senza output nuovo non rifà nulla.
        #expect(activity.handle(.silenceElapsed, isAgent: true, isFocusedAndVisible: false) == .none)
    }

    @Test func typingOrComingBackResolves() {
        var activity = TerminalActivity()
        _ = activity.handle(.bell, isAgent: true, isFocusedAndVisible: false)
        let typed = activity.handle(.userInput, isAgent: true, isFocusedAndVisible: true)
        #expect(typed.resolveAttention)
        #expect(activity.phase == .idle)
        _ = activity.handle(.bell, isAgent: true, isFocusedAndVisible: false)
        #expect(activity.handle(.shown, isAgent: true, isFocusedAndVisible: true).resolveAttention)
        let exited = activity.handle(.exited, isAgent: true, isFocusedAndVisible: false)
        #expect(exited.cancelSilenceTimer && exited.resolveAttention)
        #expect(activity.phase == .idle)
    }

    @Test func outputMeterAllowsOneHopInFlight() {
        let meter = TerminalOutputMeter()
        #expect(meter.noteOutput())
        #expect(!meter.noteOutput())
        #expect(!meter.noteOutput())
        meter.hopDelivered()
        #expect(meter.noteOutput())
    }

    // MARK: Palette

    @Test func paletteFollowsTheThemeAndIsReadableInBothAppearances() {
        for dark in [false, true] {
            let palette = TerminalPalette.make(tokens: .system, dark: dark)
            #expect(palette.ansi.count == 16)
            #expect(palette.foreground.contrast(with: palette.background) >= 7, "testo dark=\(dark)")
            for index in 1..<16 where index != 8 || !dark {
                #expect(palette.ansi[index].contrast(with: palette.background) >= 3, "ANSI \(index) dark=\(dark): \(palette.ansi[index].contrast(with: palette.background))")
            }
            #expect(palette.selection == palette.cursor.blended(over: palette.background, alpha: TerminalPalette.selectionAlpha))
        }
        let light = TerminalPalette.make(tokens: .system, dark: false)
        let dark = TerminalPalette.make(tokens: .system, dark: true)
        #expect(light.background.luminance > 0.8)
        #expect(dark.background.luminance < 0.05)
        #expect(light != dark)
    }

    @Test func paletteUsesExplicitThemeColors() throws {
        var tokens = DesignTokens.system
        tokens.colors.surface = ColorToken(try #require(ColorValue(string: "#fafaf7")), dark: ColorValue(string: "#101418"))
        tokens.colors.ink = ColorToken(try #require(ColorValue(string: "#222222")), dark: ColorValue(string: "#eeeeee"))
        tokens.colors.accent = ColorToken(try #require(ColorValue(string: "#3065ab")))
        let light = TerminalPalette.make(tokens: tokens, dark: false)
        #expect(light.background == RGBColor(hex: 0xFAFAF7))
        #expect(light.foreground == RGBColor(hex: 0x222222))
        #expect(light.cursor == RGBColor(hex: 0x3065AB))
        let dark = TerminalPalette.make(tokens: tokens, dark: true)
        #expect(dark.background == RGBColor(hex: 0x101418))
        #expect(dark.foreground == RGBColor(hex: 0xEEEEEE))
    }

    @Test func blendingAndContrastMath() {
        let white = RGBColor(hex: 0xFFFFFF)
        let black = RGBColor(hex: 0x000000)
        #expect(abs(white.contrast(with: black) - 21) < 0.01)
        #expect(black.blended(over: white, alpha: 0.5) == RGBColor(red: 0.5, green: 0.5, blue: 0.5))
    }

    /// Nessun timer ripetuto nel codice di Cortex (CPU a riposo ~0%): solo attese una tantum.
    @Test func noRepeatingTimersInTheSources() throws {
        let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Cortex")
        let enumerator = try #require(FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil))
        var offenders: [String] = []
        var count = 0
        for case let url as URL in enumerator where url.pathExtension == "swift" {
            count += 1
            let text = try String(contentsOf: url, encoding: .utf8)
            for pattern in ["repeats: true", "Timer.publish", "scheduledTimer(", "CADisplayLink", "CVDisplayLink"] where text.contains(pattern) {
                offenders.append("\(url.lastPathComponent): \(pattern)")
            }
        }
        #expect(count > 50)
        #expect(offenders.isEmpty, "\(offenders)")
    }
}
