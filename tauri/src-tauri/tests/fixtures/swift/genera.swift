import Foundation

let out = URL(fileURLWithPath: CommandLine.arguments[1])
try? FileManager.default.removeItem(at: out)
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)

func date(_ s: String) -> Date {
    let f = ISO8601DateFormatter()
    f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return f.date(from: s) ?? ISO8601DateFormatter().date(from: s)!
}

// --- projects.json (come ProjectStore) ---
struct StoredProjects: Codable { var version: Int; var projects: [Project] }
let pEnc = JSONEncoder(); pEnc.outputFormatting = [.prettyPrinted, .sortedKeys]; pEnc.dateEncodingStrategy = .iso8601
try pEnc.encode(StoredProjects(version: 1, projects: [])).write(to: out.appendingPathComponent("projects-empty.json"))
try pEnc.encode(StoredProjects(version: 1, projects: [
    Project(id: UUID(uuidString: "3F2504E0-4F89-11D3-9A0C-0305E82C3301")!, name: "alfa «uno» é", rootPath: "/tmp/x y/alfa", dateAdded: date("2026-11-02T09:15:00.789Z")),
    Project(id: UUID(uuidString: "9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D")!, name: "beta", rootPath: "/tmp/beta", dateAdded: date("2026-11-20T17:40:12Z"), themeID: "teamsystem"),
])).write(to: out.appendingPathComponent("projects.json"))

// --- chat-permissions.json (come ChatPermissionDefaults) ---
struct StoredPerms: Codable { var version: Int; var projects: [String: ChatPermissions] }
let cEnc = JSONEncoder(); cEnc.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
try cEnc.encode(StoredPerms(version: 1, projects: [:])).write(to: out.appendingPathComponent("chat-permissions-empty.json"))
try cEnc.encode(StoredPerms(version: 1, projects: [
    "9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D": ChatPermissions(bash: .rules, bashRules: ["Bash(./bin/x.sh:*)", "Bash(git status:*)"], projectServers: false, mcp: .none, mcpRules: []),
    "10AB28BA-2FA1-11D2-883F-0016D3CCA427": ChatPermissions(bash: .off, bashRules: [], projectServers: true, mcp: .allowlist, mcpRules: ["mcp__fx__ping"]),
    "1B4E28BA-2FA1-11D2-883F-0016D3CCA427": ChatPermissions(),
])).write(to: out.appendingPathComponent("chat-permissions.json"))

// --- chats and index (real ConversationArchive) ---
let root = out.appendingPathComponent("conversations")
let archive = ConversationArchive(root: root)
let pid = UUID(uuidString: "3F2504E0-4F89-11D3-9A0C-0305E82C3301")!

// New chat: empty arrays, no optionals.
var empty = Conversation(id: UUID(uuidString: "11111111-2222-3333-4444-555555555555")!, projectID: pid, title: "Nuova conversazione", createdAt: date("2026-12-01T10:00:00.250Z"))
empty.updatedAt = date("2026-12-01T10:00:00.250Z")
try archive.writeChat(empty)

// Full chat: every field.
let sid = UUID(uuidString: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")!
var full = Conversation(
    id: UUID(uuidString: "0F0E0D0C-0B0A-0908-0706-050403020100")!, projectID: pid, title: "Leggi «README» / test",
    createdAt: date("2026-12-02T08:00:00Z"), mode: .edit,
    workspace: ChatWorkspace(sessionID: sid, path: "/tmp/wt/sessione uno", title: "Sessione uno"),
    permissions: ChatPermissions(bash: .rules, bashRules: ["Bash(./bin/x.sh:*)"], projectServers: true, mcp: .allowlist, mcpRules: ["mcp__fx", "mcp__fx__ping"]),
    messages: [
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000001")!, role: .user, text: "ciao\n\"virgolette\" \\ tab\t ctrl\u{1} emoji 🙂", date: date("2026-12-02T08:00:01Z")),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000002")!, role: .tool, text: "", date: date("2026-12-02T08:00:02Z"), status: .error,
              tool: .init(id: "toolu_01", name: "Bash", summary: "ls -la", isError: true, resultPreview: "This command requires approval", denial: .denied)),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000003")!, role: .tool, text: "", date: date("2026-12-02T08:00:03Z"), status: .streaming,
              tool: .init(id: "toolu_02", name: "Read", summary: "", isError: nil, resultPreview: nil, denial: nil)),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000004")!, role: .assistant, text: "Fatto.\n\n◇", date: date("2026-12-02T08:00:04Z"), status: .interrupted),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000005")!, role: .system, text: "Permessi negati: Claude non ha potuto usare Bash (ls -la).", date: date("2026-12-02T08:00:05Z"),
              permissionNotice: PermissionNotice(denials: [ChatPermissionDenial(toolName: "Bash", toolUseID: "toolu_01", detail: "ls -la"), ChatPermissionDenial(toolName: "mcp__x__y", toolUseID: "", detail: "mcp__x__y", kind: .unavailable)], state: .allowed, added: ["Bash(ls -la)"])),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000006")!, role: .system, text: "No conversation found", date: date("2026-12-02T08:00:06Z"), status: .error,
              failure: .init(lines: ["No conversation found with session ID: x"], hint: "Riparti", kind: .sessionNotFound)),
        .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000007")!, role: .system, text: "x", date: date("2026-12-02T08:00:07Z"), status: .error,
              failure: .init(lines: [], hint: nil, kind: .generic)),
    ]
)
full.claudeSessionID = "fba32e28-2fd8-4a66-adc6-09f6e29ea229"
full.sessionStarted = true
full.updatedAt = date("2026-12-02T08:00:07.5Z")
full.knownMCPServers = ["mcp__fx", "mcp__plugin_p_s"]
full.model = "claude-opus-5-5"
full.lastTurnDirectory = "/tmp/wt/sessione uno"
full.archived = true
full.resumeSummaryPending = true
full.workspaceLost = true
full.turnActive = true
full.lastRun = ChatRunDiagnostics(arguments: ["-p", "ciao", "--resume", "x"], workingDirectory: "/tmp/wt/sessione uno", startedAt: date("2026-12-02T08:00:01Z"), endedAt: nil, exitCode: 1, signal: nil, stopped: false, killed: false, stderrTail: ["err"], lockHolder: "questa chat", unrecognizedLines: 2)
try archive.writeChat(full)

// Second, «finished» chat with a complete lastRun.
var done = Conversation(id: UUID(uuidString: "22222222-3333-4444-5555-666666666666")!, projectID: pid, title: "Finita", createdAt: date("2026-12-03T09:00:00Z"),
    messages: [.init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000010")!, role: .user, text: "ciao", date: date("2026-12-03T09:00:01Z")),
               .init(id: UUID(uuidString: "00000000-0000-0000-0000-000000000011")!, role: .assistant, text: "Ciao!", date: date("2026-12-03T09:00:02Z"))])
done.updatedAt = date("2026-12-03T09:00:02.123Z")
done.claudeSessionID = "0b9e7c4e-1d2a-4f00-9a51-3f4f5e6d7c8b"
done.sessionStarted = true
done.lastRun = ChatRunDiagnostics(arguments: ["-p"], workingDirectory: "/tmp/p", startedAt: date("2026-12-03T09:00:01Z"), endedAt: date("2026-12-03T09:00:02Z"), exitCode: 0, signal: 15, stopped: true, killed: true, stderrTail: [], lockHolder: nil, unrecognizedLines: 0)
try archive.writeChat(done)

try archive.writeIndex(pid, [full.summary, empty.summary, done.summary])

// Single file of the earlier rounds.
struct Legacy: Codable { var version: Int; var projectID: UUID; var conversations: [Conversation] }
try ConversationArchive.encoder().encode(Legacy(version: 1, projectID: pid, conversations: [done, empty])).write(to: out.appendingPathComponent("legacy.json"))
print("scritto in \(out.path)")
