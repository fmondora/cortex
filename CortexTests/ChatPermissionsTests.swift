import Foundation
import Testing
@testable import Cortex

/// Regole, argomenti, proposte dai rifiuti, marcatore «◇»: funzioni pure.
struct ChatPermissionRuleTests {
    @Test func validRulesPass() {
        for rule in ["Bash(./bin/gws-sacred.sh:*)", "Bash(git diff:*)", "Bash(git push origin main)", "Bash(./bin/x.sh mondo:*)", "Bash(rm -rf build)", "Bash(npm test *)", "Bash(~/bin/x:*)", "Bash(python3 scripts/x.py:*)", "Bash(make)"] {
            #expect(ChatPermissionRule.issue(rule) == nil, "\(rule)")
        }
        for rule in ["mcp__fx", "mcp__fx__ping", "mcp__fx__*", "mcp__plugin_teamsystem-bridge_teamsystem-bridge__mail_list", "mcp__claude_ai_Notion"] {
            #expect(ChatPermissionRule.issue(rule) == nil, "\(rule)")
        }
    }

    @Test func invalidAndMaskedFullBashRulesAreRejected() {
        let rejected = [
            "", "   ", "Bash", "Bash()", "Bash(*)", "Bash(:*)", "Bash( *)", "Bash( ls:*)",
            "Bash(ls; rm -rf /:*)", "Bash(ls && touch x:*)", "Bash(echo $(id):*)", "Bash(cat x | sh:*)", "Bash(a*b:*)",
            "Bash(ls\n:*)", "Bash(sh:*)", "Bash(/bin/bash:*)", "Bash(python3:*)", "Bash(sudo:*)", "Bash(env:*)",
            "Bash(sh -c:*)", "Bash(bash -c:*)", "Bash(python3 -c:*)", "Bash(node -e:*)", "Bash(sudo rm:*)", "Bash(sudo ls)",
            "Bash(env FOO=1 ./x:*)", "Bash(xargs rm:*)", "Bash(find . -name x:*)", "Bash(npx:*)", "Bash(git:*)", "Bash(npm *)",
            "Bash(SUDO rm:*)", "Bash(/usr/bin/Env x:*)", "Bash(Python3:*)", "Bash(git -c:*)", "Bash(git config:*)", "Bash(npm exec:*)",
            "Bash(uv run:*)", "Bash(docker run:*)", "Bash(xcrun swift:*)", "Bash(source x:*)", "Bash(claude -p:*)",
            "Bash(A=1:*)", "Bash(FOO=1 ./x:*)", "Bash(PATH=/tmp git status:*)", "Bash(git submodule:*)",
            "Bash(tcsh:*)", "Bash(tmux new:*)", "Bash(rm:*)", "Bash(curl https:*)", "Bash(git push:*)", "Bash(git fetch origin:*)",
            "Bash(claude --dangerously-skip-permissions:*)", "mcp__*", "mcp__", "mcp__fx ping", "mcp__fx__pi.ng", "mcp___x",
            "Read", "WebFetch(domain:x)", "--permission-mode bypassPermissions",
        ]
        for rule in rejected {
            #expect(ChatPermissionRule.issue(rule) != nil, "accettata: \(rule)")
        }
        #expect(ChatPermissionRule.issue("Bash(*)")?.contains("Bash completo") == true)
        #expect(ChatPermissionRule.issue("Bash(sh:*)")?.contains("Bash completo") == true)
        #expect(ChatPermissionRule.issue("mcp__*")?.contains("«Tutti»") == true)
        // Nei permessi: le regole non valide sono un problema (Salva disattivato, lancio rifiutato).
        let permissions = ChatPermissions(bash: .rules, bashRules: ["Bash(*)"], mcp: .allowlist, mcpRules: ["mcp__*"])
        #expect(permissions.issues.count == 2)
        #expect(throws: ChatInvocation.InvalidSettings.self) {
            try ChatInvocation.arguments(prompt: "x", sessionID: "s", resume: false, mode: .readOnly, permissions: permissions, settings: ChatSettings())
        }
    }

    @Test func coverageMatchesTheVerifiedSemantics() {
        #expect(ChatPermissionRule.bashRule("Bash(./bin/x.sh:*)", covers: "./bin/x.sh gmail +triage"))
        #expect(ChatPermissionRule.bashRule("Bash(./bin/x.sh:*)", covers: "./bin/x.sh"))
        #expect(!ChatPermissionRule.bashRule("Bash(./bin/x.sh:*)", covers: "./bin/x.shell"))
        #expect(ChatPermissionRule.bashRule("Bash(rm -rf build)", covers: "rm -rf build"))
        #expect(!ChatPermissionRule.bashRule("Bash(rm -rf build)", covers: "rm -rf build2"))
        #expect(ChatPermissionRule.mcpRule("mcp__fx", covers: "mcp__fx__ping"))
        #expect(ChatPermissionRule.mcpRule("mcp__fx__*", covers: "mcp__fx__ping"))
        #expect(ChatPermissionRule.mcpRule("mcp__fx__ping", covers: "mcp__fx__ping"))
        #expect(!ChatPermissionRule.mcpRule("mcp__fx__ping", covers: "mcp__fx__pong"))
        #expect(!ChatPermissionRule.mcpRule("mcp__f", covers: "mcp__fx__ping"))
        #expect(ChatPermissionRule.mcpServer(ofTool: "mcp__plugin_teamsystem-bridge_teamsystem-bridge__mail_list") == "mcp__plugin_teamsystem-bridge_teamsystem-bridge")
        #expect(ChatPermissionRule.mcpServer(ofTool: "Read") == nil)
        #expect(ChatPermissionRule.mcpPrefix(forServerName: "my server.v2") == "mcp__my_server_v2")
    }

    @Test func projectMCPServersComeFromMcpJson() throws {
        let temp = try TemporaryDirectory()
        #expect(ChatPermissionRule.projectMCPServers(in: temp.url.path).isEmpty)
        try #"{"mcpServers":{"fx":{"command":"python3"},"b.c":{"command":"x"}}}"#.write(to: temp.url.appendingPathComponent(".mcp.json"), atomically: true, encoding: .utf8)
        #expect(ChatPermissionRule.projectMCPServers(in: temp.url.path) == ["mcp__b_c", "mcp__fx"])
        try "{rotto".write(to: temp.url.appendingPathComponent(".mcp.json"), atomically: true, encoding: .utf8)
        #expect(ChatPermissionRule.projectMCPServers(in: temp.url.path).isEmpty)
    }
}

struct ChatPermissionArgumentsTests {
    private func arguments(_ permissions: ChatPermissions, mode: ChatMode = .readOnly, known: [String] = []) throws -> [String] {
        try ChatInvocation.arguments(prompt: "ciao", sessionID: "abc", resume: true, mode: mode, permissions: permissions, knownMCPServers: known, settings: ChatSettings())
    }

    private let head = ["-p", "ciao", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--resume", "abc"]

    @Test func safeDefaultsAreTheRound8Arguments() throws {
        #expect(try arguments(.safe) == head + [
            "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep", "--allowedTools", "Read Glob Grep",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit Bash",
        ])
        // Le regole restano ma con Bash spento e MCP «Nessuno» non entrano negli argomenti.
        #expect(try arguments(ChatPermissions(bashRules: ["Bash(git status:*)"], mcpRules: ["mcp__fx"])) == (try arguments(.safe)))
    }

    @Test func bashRulesAddBashAndOnlyTheRules() throws {
        let permissions = ChatPermissions(bash: .rules, bashRules: ["Bash(./bin/gws-sacred.sh:*)", "Bash(git status:*)"])
        #expect(try arguments(permissions) == head + [
            "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep,Bash",
            "--allowedTools", "Read Glob Grep Bash(./bin/gws-sacred.sh:*) Bash(git status:*)",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit",
        ])
    }

    @Test func fullBashIsAvailableAndPreApproved() throws {
        #expect(try arguments(ChatPermissions(bash: .full), mode: .edit) == head + [
            "--permission-mode", "acceptEdits", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep,Edit,Write,Bash",
            "--allowedTools", "Read Glob Grep Edit Write Bash",
            "--disallowedTools", "MultiEdit NotebookEdit",
        ])
    }

    @Test func projectServersAndMCP() throws {
        #expect(try arguments(ChatPermissions(projectServers: true, mcp: .all, mcpRules: ["mcp__fx__ping"]), known: ["mcp__fx", "mcp__plugin_p_s"]) == head + [
            "--permission-mode", "default", "--setting-sources", "user,project,local",
            "--tools", "Read,Glob,Grep",
            "--allowedTools", "Read Glob Grep mcp__fx mcp__plugin_p_s mcp__fx__ping",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit Bash",
        ])
        #expect(try arguments(ChatPermissions(mcp: .allowlist, mcpRules: ["mcp__plugin_teamsystem-bridge_teamsystem-bridge__mail_list"]), known: ["mcp__fx"]) == head + [
            "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep",
            "--allowedTools", "Read Glob Grep mcp__plugin_teamsystem-bridge_teamsystem-bridge__mail_list",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit Bash",
        ])
        // «Tutti» senza server noti: nessuna regola (il primo uso viene negato).
        #expect(try arguments(ChatPermissions(mcp: .all))[head.count + 7] == "Read Glob Grep")
    }

    @Test func noDangerousFlagWhateverThePermissions() throws {
        for bash in ChatBashAccess.allCases {
            for mcp in ChatMCPAccess.allCases {
                for mode in ChatMode.allCases {
                    let permissions = ChatPermissions(bash: bash, bashRules: ["Bash(git status:*)"], projectServers: true, mcp: mcp, mcpRules: ["mcp__fx"])
                    let all = try arguments(permissions, mode: mode, known: ["mcp__a"])
                    #expect(AgentSafety.dangerousArguments(in: all).isEmpty)
                    #expect(!all.joined(separator: " ").contains("bypassPermissions"))
                }
            }
        }
    }
}

struct ChatPermissionAdvisorTests {
    private func proposal(_ command: String) -> ChatPermissionAdvisor.BashProposal {
        ChatPermissionAdvisor.bashProposal(for: command)
    }

    @Test func bashRuleIsTheNarrowestReasonablePrefix() {
        #expect(proposal("./bin/gws-sacred.sh gmail +triage") == .init(rule: "Bash(./bin/gws-sacred.sh:*)", note: nil))
        #expect(proposal("./bin/x.sh").rule == "Bash(./bin/x.sh:*)")
        #expect(proposal("bin/x.sh a").rule == "Bash(bin/x.sh:*)")
        // Elenco di ammessi: prefisso solo per gli script dello spazio e i sottocomandi sicuri.
        #expect(proposal("git status --short").rule == "Bash(git status:*)")
        #expect(proposal("swift build -c release").rule == "Bash(swift build:*)")
        #expect(proposal("git push origin main").rule == "Bash(git push origin main)")
        #expect(proposal("git -C x status").rule == "Bash(git -C x status)")
        #expect(proposal("npm run build").rule == "Bash(npm run build)")
        #expect(proposal("uv run pytest").rule == "Bash(uv run pytest)")
        #expect(proposal("/usr/local/bin/tool x").rule == "Bash(/usr/local/bin/tool x)")
        #expect(proposal("../fuori/x.sh").rule == "Bash(../fuori/x.sh)")
        #expect(proposal("gws gmail +triage").rule == "Bash(gws gmail +triage)")
        // Distruttivi: il comando esatto.
        #expect(proposal("rm -rf build").rule == "Bash(rm -rf build)")
        #expect(proposal("rm -rf \"a b\"").rule == nil)
    }

    @Test func compoundCommandsProposeOnlyTheFirstSimpleCommand() {
        let piped = proposal("./bin/gws-sacred.sh gmail +triage | head -5")
        #expect(piped.rule == "Bash(./bin/gws-sacred.sh:*)")
        #expect(piped.note?.contains("Comando composto") == true)
        let chained = proposal("./bin/hello.sh a && touch y.txt")
        #expect(chained.rule == "Bash(./bin/hello.sh:*)")
        #expect(chained.note?.contains("le altre parti") == true)
        #expect(proposal("cd sub && make test") == .init(rule: "Bash(make test)", note: nil))
        #expect(ChatPermissionAdvisor.simpleCommands("echo 'a && b' | wc") == [["echo", "a && b"], ["wc"]])
    }

    @Test func noRuleForLaunchersSubstitutionsOrEnvironment() {
        for command in ["sh -c 'rm -rf x'", "bash script.sh", "python3 x.py", "sudo ls", "env A=1 x", "find . -exec rm {} +", "npx cowsay", "xargs -n1 echo",
                        "SUDO ls", "git config alias.x '!sh'", "echo 'a && b'", "FOO=1 ./bin/x.sh", "echo $(whoami)", "ls `pwd`", "echo 'aperta", "", "cd x"] {
            let result = proposal(command)
            #expect(result.rule == nil, "\(command) → \(result.rule ?? "")")
            #expect(result.note != nil)
        }
    }

    private func suggestion(_ denial: ChatPermissionDenial, _ permissions: ChatPermissions = .safe, mode: ChatMode = .readOnly, known: [String] = [], declared: [String] = []) -> ChatPermissionSuggestion {
        ChatPermissionAdvisor.suggestion(for: denial, permissions: permissions, mode: mode, knownServers: known, projectServersDeclared: declared)
    }

    @Test func suggestionsPerKind() {
        let bash = ChatPermissionDenial(toolName: "Bash", toolUseID: "b", detail: "./bin/gws-sacred.sh gmail +triage")
        #expect(suggestion(bash, ChatPermissions(bash: .rules)) == .rule("Bash(./bin/gws-sacred.sh:*)", alternative: nil, note: nil))
        if case .explain = suggestion(bash, ChatPermissions(bash: .full)) {} else { Issue.record("Bash completo: solo spiegazione") }

        let mcp = ChatPermissionDenial(toolName: "mcp__plugin_tb_tb__mail_list", toolUseID: "m", detail: "mcp__plugin_tb_tb__mail_list")
        #expect(suggestion(mcp) == .rule("mcp__plugin_tb_tb__mail_list", alternative: "mcp__plugin_tb_tb", note: nil))
        if case .alreadyAllowed = suggestion(mcp, ChatPermissions(mcp: .all), known: ["mcp__plugin_tb_tb"]) {} else { Issue.record("server noto con «Tutti»: basta rimandare") }

        let write = ChatPermissionDenial(toolName: "Write", toolUseID: "w", detail: "/tmp/x/b.txt")
        #expect(suggestion(write) == .switchToEdit)
        #expect(suggestion(write, mode: .plan) == .switchToEdit)
        if case .explain = suggestion(write, mode: .edit) {} else { Issue.record("già in Modifica: spiegazione") }

        let missing = ChatPermissionDenial(toolName: "mcp__fx__ping", toolUseID: "u", detail: "mcp__fx__ping", kind: .unavailable)
        #expect(suggestion(missing, declared: ["mcp__fx"]) == .enableProjectServers(server: "mcp__fx"))
        if case .explain(let text) = suggestion(missing) { #expect(text.contains("non esiste")) } else { Issue.record("inesistente: spiegazione") }
        if case .explain = suggestion(missing, ChatPermissions(projectServers: true), declared: ["mcp__fx"]) {} else { Issue.record("già caricato: spiegazione") }
        let plugin = ChatPermissionDenial(toolName: "mcp__plugin_p_s__uno", toolUseID: "p", detail: "", kind: .unavailable)
        #expect(suggestion(plugin) == .enableProjectServers(server: "mcp__plugin_p_s"))
    }
}

struct ChatPermissionParsingTests {
    @Test func denialsAreExtractedFromTheResult() {
        let line = #"{"type":"result","subtype":"success","is_error":false,"session_id":"s","permission_denials":[{"tool_name":"Write","tool_use_id":"tw","tool_input":{"file_path":"/private/tmp/cortex-perm-fx/b.txt","content":"ciao"}},{"tool_name":"Bash","tool_use_id":"tb","tool_input":{"command":"./bin/other.sh x","description":"d"}},{"tool_name":"mcp__fx__ping","tool_use_id":"tm","tool_input":{}}]}"#
        let events = ClaudeStreamParser.parse(line)
        #expect(events.count == 2)
        guard case .result(let result) = events.first, case .permissionDenials(let denials) = events.last else {
            Issue.record("eventi attesi: result, permissionDenials")
            return
        }
        #expect(result.permissionDenials == 3)
        #expect(denials == result.denials)
        #expect(denials == [
            ChatPermissionDenial(toolName: "Write", toolUseID: "tw", detail: "/private/tmp/cortex-perm-fx/b.txt"),
            ChatPermissionDenial(toolName: "Bash", toolUseID: "tb", detail: "./bin/other.sh x"),
            ChatPermissionDenial(toolName: "mcp__fx__ping", toolUseID: "tm", detail: "mcp__fx__ping"),
        ])
        #expect(denials[1].title == "Bash (./bin/other.sh x)")
        #expect(denials[2].title == "mcp__fx__ping")
        // Nessun rifiuto: nessun evento in più.
        #expect(ClaudeStreamParser.parse(#"{"type":"result","subtype":"success","is_error":false,"permission_denials":[]}"#).count == 1)
    }

    @Test func deniedAndMissingToolResultsAreTyped() {
        func result(_ text: String) -> [ChatEvent] {
            ClaudeStreamParser.parse(#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","is_error":true,"content":"\#(text)"}]},"parent_tool_use_id":null}"#)
        }
        #expect(result("Claude requested permissions to write to /tmp/b.txt, but you haven't granted it yet.").last == .toolDenied(id: "t"))
        #expect(result("This command requires approval").last == .toolDenied(id: "t"))
        #expect(result("touch in '/tmp/x' needs approval. The path is inside…").last == .toolDenied(id: "t"))
        #expect(result("<tool_use_error>Error: No such tool available: mcp__fx__ping</tool_use_error>").last == .toolUnavailable(id: "t", name: "mcp__fx__ping"))
        #expect(result("File does not exist.").count == 1)
    }

    @Test func initListsTheMCPServers() {
        let events = ClaudeStreamParser.parse(#"{"type":"system","subtype":"init","session_id":"s","tools":["Read","mcp__fx__ping","mcp__fx__pong","mcp__plugin_a_b__c"]}"#)
        #expect(events.last == .mcpServers(["mcp__fx", "mcp__plugin_a_b"]))
        #expect(ClaudeStreamParser.parse(#"{"type":"system","subtype":"init","session_id":"s","tools":["Read"]}"#).count == 1)
    }

    @Test func deniedToolRowIsReconciledByID() {
        var messages: [Conversation.Message] = []
        let now = Date()
        for event: ChatEvent in [
            .toolInput(id: "tb", name: "Bash", summary: "./bin/x.sh"),
            .toolResult(id: "tb", isError: true, preview: "This command requires approval"),
            .toolInput(id: "tr", name: "Read", summary: "a.txt"),
            .toolResult(id: "tr", isError: true, preview: "File does not exist."),
            .toolInput(id: "tw", name: "Write", summary: "b.txt"),
            .toolResult(id: "tw", isError: true, preview: "…"),
            .permissionDenials([ChatPermissionDenial(toolName: "Write", toolUseID: "tw", detail: "b.txt"), ChatPermissionDenial(toolName: "Bash", toolUseID: "tb", detail: "./bin/x.sh")]),
        ] {
            ChatTranscript.apply(event, to: &messages, now: now)
        }
        #expect(messages.map(\.tool?.denial) == [.denied, nil, .denied])
        #expect(messages.map(\.status) == [.error, .error, .error])
        // Strumento inesistente: dalla riga, una volta.
        var missing: [Conversation.Message] = []
        ChatTranscript.apply(.toolInput(id: "u", name: "mcp__fx__ping", summary: ""), to: &missing, now: now)
        ChatTranscript.apply(.toolUnavailable(id: "u", name: "mcp__fx__ping"), to: &missing, now: now)
        #expect(ChatTranscript.denials(result: [], newMessages: missing) == [ChatPermissionDenial(toolName: "mcp__fx__ping", toolUseID: "u", detail: "mcp__fx__ping", kind: .unavailable)])
    }
}

struct ChatEndMarkerTests {
    @Test func splitsOnlyAnIsolatedFinalMarker() {
        #expect(ChatEndMarker.split("Fatto.") == ("Fatto.", false))
        #expect(ChatEndMarker.split("Fatto.\n\n◇") == ("Fatto.", true))
        #expect(ChatEndMarker.split("Fatto.\n◇") == ("Fatto.", true))
        #expect(ChatEndMarker.split("Fatto.\n\n  ◇  \n\n") == ("Fatto.", true))
        #expect(ChatEndMarker.split("◇") == ("", true))
        #expect(ChatEndMarker.split("\n◇\n") == ("", true))
        #expect(ChatEndMarker.split("") == ("", false))
        // Due «◇»: solo l'ultimo è il marcatore.
        #expect(ChatEndMarker.split("a\n\n◇\n\n◇") == ("a\n\n◇", true))
        #expect(ChatEndMarker.split("a\n◇◇") == ("a\n◇◇", false))
        // Dentro il testo o sulla stessa riga: non si tocca.
        #expect(ChatEndMarker.split("Il simbolo ◇ indica…") == ("Il simbolo ◇ indica…", false))
        #expect(ChatEndMarker.split("Fine ◇") == ("Fine ◇", false))
        #expect(ChatEndMarker.split("a\n◇\nb") == ("a\n◇\nb", false))
        // In un blocco di codice: chiuso dopo il ◇, o aperto (non chiuso) prima.
        #expect(ChatEndMarker.split("```\n◇\n```") == ("```\n◇\n```", false))
        #expect(ChatEndMarker.split("```text\ncodice\n◇") == ("```text\ncodice\n◇", false))
        #expect(ChatEndMarker.split("```\ncodice\n```\n\n◇") == ("```\ncodice\n```", true))
    }
}

/// Predefiniti per progetto in `chat-permissions.json`: solo cartelle temporanee.
@MainActor
struct ChatPermissionDefaultsTests {
    @Test func missingCorruptAndRoundTrip() throws {
        let temp = try TemporaryDirectory()
        let project = UUID()
        let defaults = ChatPermissionDefaults(directory: temp.url)
        #expect(defaults.permissions(for: project) == .safe)
        #expect(defaults.warning == nil)
        #expect(!FileManager.default.fileExists(atPath: defaults.fileURL.path))

        let custom = ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"], mcp: .allowlist, mcpRules: ["mcp__fx"])
        #expect(defaults.set(custom, for: project).isEmpty)
        #expect(!defaults.set(ChatPermissions(bash: .rules, bashRules: ["Bash(*)"]), for: project).isEmpty)
        let json = try String(contentsOf: defaults.fileURL, encoding: .utf8)
        #expect(json.contains(#""version" : 1"#) && json.contains(project.uuidString))
        #expect(ChatPermissionDefaults(directory: temp.url).permissions(for: project) == custom)

        try "{rotto".write(to: defaults.fileURL, atomically: true, encoding: .utf8)
        let reloaded = ChatPermissionDefaults(directory: temp.url)
        #expect(reloaded.permissions(for: project) == .safe)
        #expect(reloaded.warning?.contains("rinominato") == true)
        #expect(!FileManager.default.fileExists(atPath: defaults.fileURL.path))
    }

    @Test func oldConversationFilesAndHandWrittenRulesDecodeSafely() throws {
        let old = #"{"id":"\#(UUID().uuidString)","projectID":"\#(UUID().uuidString)","title":"t","createdAt":"2026-11-30T09:00:00Z","messages":[]}"#
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        let conversation = try decoder.decode(Conversation.self, from: Data(old.utf8))
        #expect(conversation.permissions == .safe)
        #expect(conversation.knownMCPServers.isEmpty)
        let permissions = try JSONDecoder().decode(ChatPermissions.self, from: Data(#"{"bash":"rules","bashRules":["Bash(*)","Bash(git status:*)"],"mcp":"futuro","mcpRules":["mcp__*"]}"#.utf8))
        #expect(permissions == ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"]))
    }
}
