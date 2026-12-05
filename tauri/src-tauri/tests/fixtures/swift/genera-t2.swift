// Fixture T2 scritte dai modelli Swift veri dell'app (JSONEncoder come gli store Swift).
// Compilazione (in /tmp, i sorgenti dell'app solo letti; il codice al primo livello vuole che il
// file si chiami main.swift):
//   C=<repo>/Cortex; mkdir -p /tmp/cortex-t2-swift; cd /tmp/cortex-t2-swift
//   cp <repo>/tauri/src-tauri/tests/fixtures/swift/genera-t2.swift main.swift
//   swiftc -o genera-t2 $C/Models/Conversation.swift $C/Models/ChatPermissions.swift \
//     $C/Models/WorktreeSession.swift $C/Models/AgentProvider.swift $C/Models/TerminalSession.swift \
//     $C/Services/TerminalCommandBuilder.swift $C/Services/ClaudeStreamParser.swift \
//     $C/Services/AgentProcess.swift $C/Services/ProcessGroup.swift $C/Services/DateText.swift main.swift
//   ./genera-t2 <uscita> [<cartella con i file scritti da Tauri da rileggere>]
// I file per la verifica inversa li scrive
//   CORTEX_T2_SWIFT_CHECK=/tmp/cortex-t2-swift-check cargo test --test t2_format
// Gli `StoredFile` degli store sono privati o legati ad AppKit: qui sono ricopiati con gli stessi
// campi e gli stessi encoder.
import Foundation

let out = URL(fileURLWithPath: CommandLine.arguments[1])
try? FileManager.default.removeItem(at: out)
try FileManager.default.createDirectory(at: out.appendingPathComponent("terminals"), withIntermediateDirectories: true)

func date(_ s: String) -> Date { ISO8601DateFormatter().date(from: s)! }

// --- terminals/<projectID>.json (come TerminalStore.save) ---
struct StoredTerminals: Codable { var version: Int; var projectID: UUID; var terminals: [TerminalRecord] }
let tEnc = JSONEncoder(); tEnc.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]; tEnc.dateEncodingStrategy = .iso8601
let pid = UUID(uuidString: "3F2504E0-4F89-11D3-9A0C-0305E82C3301")!
var shell = TerminalRecord(id: UUID(uuidString: "10000000-0000-0000-0000-000000000001")!, projectID: pid, title: "Shell", program: .shell, createdAt: date("2026-12-01T09:00:00Z"))
shell.lastActivity = date("2026-12-01T09:05:00Z")
let claude = TerminalRecord(id: UUID(uuidString: "10000000-0000-0000-0000-000000000002")!, projectID: pid, title: "Claude Code «uno»", program: .claude,
    workspace: ChatWorkspace(sessionID: UUID(uuidString: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")!, path: "/tmp/x y/.cortex-worktrees/alfa/task", title: "Task / uno"),
    claudeSessionID: "6f1c3c1e-2b1a-4c55-9a0e-1d2c3b4a5f60", claudeSessionUsed: true, createdAt: date("2026-12-01T10:00:00Z"))
let codex = TerminalRecord(id: UUID(uuidString: "10000000-0000-0000-0000-000000000003")!, projectID: pid, title: "Codex 2", program: .codex, createdAt: date("2026-12-01T10:00:00Z"))
try tEnc.encode(StoredTerminals(version: 1, projectID: pid, terminals: [shell, claude, codex])).write(to: out.appendingPathComponent("terminals/\(pid.uuidString).json"))
try tEnc.encode(StoredTerminals(version: 1, projectID: pid, terminals: [])).write(to: out.appendingPathComponent("terminals-empty.json"))

// --- terminal-settings.json (come TerminalStore.updateSettings) ---
let sEnc = JSONEncoder(); sEnc.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
try sEnc.encode(TerminalSettings()).write(to: out.appendingPathComponent("terminal-settings-default.json"))
try sEnc.encode(TerminalSettings(fontName: "Menlo", fontSize: 17, scrollback: 20_000, optionAsMeta: true, shellPath: "~/bin/my shell", defaultProgram: .claude)).write(to: out.appendingPathComponent("terminal-settings.json"))

// --- agents.json (come AgentStore.persist; ChatSettings ricopiato: stessi campi, encode sintetizzato) ---
struct ChatSettingsCopy: Codable { var defaultMode: ChatMode = .readOnly; var model = ""; var extraArguments: [String] = []; var hideEndMarker = false; var inactivityTimeout = 120 }
struct StoredAgents: Codable { var version: Int; var providers: [AgentProvider]; var chat: ChatSettingsCopy? }
var providers = AgentProvider.allDefaults
var custom = AgentProvider.defaults(for: .custom)
custom.name = "Agente «finto»"
custom.executable = "/tmp/x y/agente"
custom.arguments = ["--worktree", "{worktree}", "{prompt}"]
custom.environment = ["B_VAR": "2", "A_TOKEN": "local"]
providers[providers.count - 1] = custom
try sEnc.encode(StoredAgents(version: 1, providers: providers, chat: ChatSettingsCopy())).write(to: out.appendingPathComponent("agents.json"))
try sEnc.encode(StoredAgents(version: 1, providers: AgentProvider.allDefaults, chat: ChatSettingsCopy(defaultMode: .edit, model: "sonnet", extraArguments: ["--verbose"], hideEndMarker: true, inactivityTimeout: 300))).write(to: out.appendingPathComponent("agents-chat.json"))

// --- sessions.json (come SessionStore.persist: niente .withoutEscapingSlashes) ---
struct StoredSessions: Codable { var version: Int; var sessions: [WorktreeSession] }
let wEnc = JSONEncoder(); wEnc.outputFormatting = [.prettyPrinted, .sortedKeys]; wEnc.dateEncodingStrategy = .iso8601
let plain = WorktreeSession(id: UUID(uuidString: "20000000-0000-0000-0000-000000000001")!, projectID: pid, title: "Solo worktree", slug: "solo-worktree",
    branch: "cortex/solo-worktree", baseBranch: "main", repositoryPath: "/tmp/x y/alfa", worktreePath: "/tmp/x y/.cortex-worktrees/alfa/solo-worktree",
    createdAt: date("2026-12-02T08:00:00Z"), status: .waiting)
var run = WorktreeSession.AgentRun(provider: .custom, providerName: "Agente finto", prompt: "Crea il file: \"citazione\"\nseconda riga; $HOME", logPath: "/tmp/x y/logs/20000000-0000-0000-0000-000000000002.log")
run.startedAt = date("2026-12-02T09:00:00Z"); run.endedAt = date("2026-12-02T09:00:05Z"); run.exitCode = 0
run.appendFollowUp("e poi un seguito")
run.startedAt = date("2026-12-02T09:10:00Z"); run.endedAt = date("2026-12-02T09:10:02Z"); run.exitCode = 0
var merged = WorktreeSession(id: UUID(uuidString: "20000000-0000-0000-0000-000000000002")!, projectID: pid, title: "Con agente «uno»", slug: "con-agente-uno",
    branch: "cortex/con-agente-uno", baseBranch: "main", repositoryPath: "/tmp/x y/alfa", worktreePath: "/tmp/x y/.cortex-worktrees/alfa/con-agente-uno",
    createdAt: date("2026-12-02T09:00:00Z"), status: .completed, completedAt: date("2026-12-02T09:20:00Z"), mergeCommit: "0123456789abcdef0123456789abcdef01234567", agent: run)
var failedRun = WorktreeSession.AgentRun(provider: .claude, providerName: "Claude Code", prompt: "fallisci", logPath: "/tmp/l.log")
failedRun.startedAt = date("2026-12-02T10:00:00Z"); failedRun.endedAt = date("2026-12-02T10:00:01Z"); failedRun.signal = 9
let failed = WorktreeSession(id: UUID(uuidString: "20000000-0000-0000-0000-000000000003")!, projectID: pid, title: "Fallita", slug: "fallita",
    branch: "cortex/fallita", baseBranch: "main", repositoryPath: "/tmp/r", worktreePath: "/tmp/w", createdAt: date("2026-12-02T10:00:00Z"), status: .failed, agent: failedRun)
let fresh = WorktreeSession(id: UUID(uuidString: "20000000-0000-0000-0000-000000000004")!, projectID: pid, title: "Appena partita", slug: "appena-partita",
    branch: "cortex/appena-partita", baseBranch: "main", repositoryPath: "/tmp/r", worktreePath: "/tmp/w2", createdAt: date("2026-12-02T11:00:00Z"), status: .running,
    agent: WorktreeSession.AgentRun(provider: .qwen, providerName: "Qwen Code", prompt: "-inizia con un trattino", logPath: "/tmp/l2.log"))
try wEnc.encode(StoredSessions(version: 2, sessions: [plain, merged, failed, fresh])).write(to: out.appendingPathComponent("sessions.json"))
try wEnc.encode(StoredSessions(version: 2, sessions: [])).write(to: out.appendingPathComponent("sessions-empty.json"))

// --- verifica inversa: i file scritti da Tauri si leggono con i decoder Swift ---
if CommandLine.arguments.count > 2 {
    let dir = URL(fileURLWithPath: CommandLine.arguments[2])
    let dec = JSONDecoder(); dec.dateDecodingStrategy = .iso8601
    for name in try FileManager.default.contentsOfDirectory(atPath: dir.path).sorted() {
        let data = try Data(contentsOf: dir.appendingPathComponent(name))
        if name.hasPrefix("terminals") { _ = try dec.decode(StoredTerminals.self, from: data) }
        else if name.hasPrefix("terminal-settings") { _ = try dec.decode(TerminalSettings.self, from: data) }
        else if name.hasPrefix("agents") { _ = try dec.decode(StoredAgents.self, from: data) }
        else if name.hasPrefix("sessions") { _ = try dec.decode(StoredSessions.self, from: data) }
        else { continue }
        print("letto da Swift: \(name)")
    }
}
print("scritto in \(out.path)")
