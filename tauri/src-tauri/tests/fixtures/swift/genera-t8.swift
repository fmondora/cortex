// T8, andata e ritorno con Swift: una cartella dati completa scritta e letta con i modelli e gli
// store veri dell'app (ProjectStore, ConversationArchive, ChatPermissionDefaults; per Sessioni,
// terminali e agenti gli `StoredFile` ricopiati con gli stessi campi ed encoder, come in genera-t2).
//
// Compilazione (in /tmp, i sorgenti dell'app solo letti; il codice al primo livello vuole main.swift):
//   C=<repo>/Cortex; mkdir -p /tmp/cortex-t8-swift; cd /tmp/cortex-t8-swift
//   cp <repo>/tauri/src-tauri/tests/fixtures/swift/genera-t8.swift main.swift
//   swiftc -o genera-t8 $C/Models/Conversation.swift $C/Models/ChatPermissions.swift $C/Models/Project.swift \
//     $C/Models/WorktreeSession.swift $C/Models/AgentProvider.swift $C/Models/TerminalSession.swift \
//     $C/Services/TerminalCommandBuilder.swift $C/Services/ClaudeStreamParser.swift $C/Services/AgentProcess.swift \
//     $C/Services/ProcessGroup.swift $C/Services/DateText.swift $C/Services/CortexData.swift \
//     $C/Stores/ProjectStore.swift $C/Stores/ConversationArchive.swift $C/Stores/ChatPermissionDefaults.swift main.swift
// Uso:
//   ./genera-t8 scrivi <cartella dati> <riassunto.json>   scrive i dati (Swift) e il riassunto di ciò che ha scritto
//   ./genera-t8 leggi <cartella dati> <riassunto.json>    legge i dati (scritti da Tauri) con i loader Swift, controlla
//                                                         che si riscrivano identici byte per byte, scrive il riassunto
// Solo cartelle in /tmp. Uscita 0 se tutto è stato letto senza avvisi e senza differenze.
import Foundation

let args = CommandLine.arguments
guard args.count == 4, ["scrivi", "leggi"].contains(args[1]), args[2].hasPrefix("/tmp/"), args[3].hasPrefix("/tmp/") else {
    FileHandle.standardError.write("uso: genera-t8 scrivi|leggi /tmp/<dati> /tmp/<riassunto.json>\n".data(using: .utf8)!)
    exit(2)
}
let dataDir = URL(fileURLWithPath: args[2], isDirectory: true)
let summaryURL = URL(fileURLWithPath: args[3])
let fm = FileManager.default

func date(_ s: String) -> Date { ISO8601DateFormatter().date(from: s)! }
func uuid(_ s: String) -> UUID { UUID(uuidString: s)! }

// --- Formati degli store (copie con gli stessi campi ed encoder) ---
struct StoredProjects: Codable { var version: Int; var projects: [Project] }
struct StoredPerms: Codable { var version: Int; var projects: [String: ChatPermissions] }
struct StoredTerminals: Codable { var version: Int; var projectID: UUID; var terminals: [TerminalRecord] }
struct ChatSettingsCopy: Codable { var defaultMode: ChatMode = .readOnly; var model = ""; var extraArguments: [String] = []; var hideEndMarker = false; var inactivityTimeout = 120 }
struct StoredAgents: Codable { var version: Int; var providers: [AgentProvider]; var chat: ChatSettingsCopy? }
struct StoredSessions: Codable { var version: Int; var sessions: [WorktreeSession] }
struct Legacy: Codable { var version: Int; var projectID: UUID; var conversations: [Conversation] }
struct VersionOnly: Codable { var version: Int }

func encoder(_ f: JSONEncoder.OutputFormatting, dates: Bool) -> JSONEncoder {
    let e = JSONEncoder(); e.outputFormatting = f
    if dates { e.dateEncodingStrategy = .iso8601 }
    return e
}
let pEnc = encoder([.prettyPrinted, .sortedKeys], dates: true)                          // ProjectStore
let cEnc = encoder([.prettyPrinted, .sortedKeys, .withoutEscapingSlashes], dates: false) // ChatPermissionDefaults
let tEnc = encoder([.prettyPrinted, .sortedKeys, .withoutEscapingSlashes], dates: true)  // TerminalStore
let sEnc = encoder([.prettyPrinted, .sortedKeys, .withoutEscapingSlashes], dates: false) // impostazioni, AgentStore
let wEnc = encoder([.prettyPrinted, .sortedKeys], dates: true)                          // SessionStore
let dec = JSONDecoder(); dec.dateDecodingStrategy = .iso8601

let alfa = uuid("3F2504E0-4F89-11D3-9A0C-0305E82C3301")
let beta = uuid("9B1DEB4D-3B7D-4BAD-9BDD-2B0D7B3DCB6D")
let gamma = uuid("1B4E28BA-2FA1-11D2-883F-0016D3CCA427")
let roots = "/tmp/cortex-t8-progetti"

// MARK: - Scrittura (lato Swift)

@MainActor func write() throws {
    try? fm.removeItem(at: dataDir)
    try fm.createDirectory(at: dataDir.appendingPathComponent("terminals"), withIntermediateDirectories: true)
    try fm.createDirectory(at: dataDir.appendingPathComponent("logs"), withIntermediateDirectories: true)
    try fm.createDirectory(at: dataDir.appendingPathComponent("conversations"), withIntermediateDirectories: true)

    // projects.json come ProjectStore.persist.
    try pEnc.encode(StoredProjects(version: 1, projects: [
        Project(id: alfa, name: "alfa «uno»", rootPath: "\(roots)/alfa", dateAdded: date("2026-11-02T09:15:00Z")),
        Project(id: beta, name: "beta", rootPath: "\(roots)/beta", dateAdded: date("2026-11-20T17:40:12Z"), themeID: "teamsystem"),
        Project(id: gamma, name: "gamma", rootPath: "\(roots)/gamma", dateAdded: date("2026-12-01T08:00:00Z")),
    ])).write(to: dataDir.appendingPathComponent("projects.json"), options: .atomic)

    // Chat di alfa con ConversationArchive vero: una piena, una vuota, una archiviata.
    let archive = ConversationArchive(root: dataDir.appendingPathComponent("conversations"))
    var full = Conversation(id: uuid("0F0E0D0C-0B0A-0908-0706-050403020100"), projectID: alfa, title: "Leggi «README» / prova",
        createdAt: date("2026-12-02T08:00:00Z"), mode: .edit,
        permissions: ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"], projectServers: true, mcp: .none, mcpRules: []),
        messages: [
            .init(id: uuid("00000000-0000-0000-0000-000000000001"), role: .user, text: "ciao\n\"virgolette\" 🙂", date: date("2026-12-02T08:00:01Z")),
            .init(id: uuid("00000000-0000-0000-0000-000000000002"), role: .tool, text: "", date: date("2026-12-02T08:00:02Z"), status: .error,
                  tool: .init(id: "toolu_01", name: "Bash", summary: "ls -la", isError: true, resultPreview: "This command requires approval", denial: .denied)),
            .init(id: uuid("00000000-0000-0000-0000-000000000003"), role: .assistant, text: "Fatto.\n\n◇", date: date("2026-12-02T08:00:04Z")),
        ])
    full.claudeSessionID = "fba32e28-2fd8-4a66-adc6-09f6e29ea229"
    full.sessionStarted = true
    full.updatedAt = date("2026-12-02T08:00:04Z")
    try archive.writeChat(full)
    var empty = Conversation(id: uuid("11111111-2222-3333-4444-555555555555"), projectID: alfa, title: "Nuova conversazione", createdAt: date("2026-12-03T10:00:00Z"))
    empty.updatedAt = date("2026-12-03T10:00:00Z")
    try archive.writeChat(empty)
    var old = Conversation(id: uuid("22222222-3333-4444-5555-666666666666"), projectID: alfa, title: "Vecchia", createdAt: date("2026-11-01T09:00:00Z"),
        messages: [.init(id: uuid("00000000-0000-0000-0000-000000000010"), role: .user, text: "prima", date: date("2026-11-01T09:00:01Z"))])
    old.updatedAt = date("2026-11-01T09:00:01Z")
    old.archived = true
    try archive.writeChat(old)
    try archive.writeIndex(alfa, [full.summary, empty.summary, old.summary])

    // beta: file unico pre-v11 (da migrare).
    var l1 = Conversation(id: uuid("33333333-4444-5555-6666-777777777777"), projectID: beta, title: "Legacy uno", createdAt: date("2026-10-01T09:00:00Z"),
        messages: [.init(id: uuid("00000000-0000-0000-0000-000000000020"), role: .user, text: "vecchio formato", date: date("2026-10-01T09:00:01Z")),
                   .init(id: uuid("00000000-0000-0000-0000-000000000021"), role: .assistant, text: "ok", date: date("2026-10-01T09:00:02Z"))])
    l1.updatedAt = date("2026-10-01T09:00:02Z")
    var l2 = Conversation(id: uuid("44444444-5555-6666-7777-888888888888"), projectID: beta, title: "Legacy due", createdAt: date("2026-10-02T09:00:00Z"))
    l2.updatedAt = date("2026-10-02T09:00:00Z")
    try ConversationArchive.encoder().encode(Legacy(version: 1, projectID: beta, conversations: [l1, l2]))
        .write(to: dataDir.appendingPathComponent("conversations/\(beta.uuidString).json"))

    // chat-permissions.json con lo store vero.
    let perms = ChatPermissionDefaults(directory: dataDir)
    perms.set(ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)", "Bash(./bin/x.sh:*)"], projectServers: false, mcp: .none, mcpRules: []), for: alfa)

    // terminals/<alfa>.json come TerminalStore.save (ordinati per createdAt, id).
    var shell = TerminalRecord(id: uuid("10000000-0000-0000-0000-000000000001"), projectID: alfa, title: "Shell", program: .shell, createdAt: date("2026-12-01T09:00:00Z"))
    shell.lastActivity = date("2026-12-01T09:05:00Z")
    let claude = TerminalRecord(id: uuid("10000000-0000-0000-0000-000000000002"), projectID: alfa, title: "Claude Code", program: .claude,
        claudeSessionID: "6f1c3c1e-2b1a-4c55-9a0e-1d2c3b4a5f60", claudeSessionUsed: true, createdAt: date("2026-12-01T10:00:00Z"))
    try tEnc.encode(StoredTerminals(version: 1, projectID: alfa, terminals: [shell, claude]))
        .write(to: dataDir.appendingPathComponent("terminals/\(alfa.uuidString).json"))
    try sEnc.encode(TerminalSettings(fontName: "Menlo", fontSize: 14, scrollback: 20_000, optionAsMeta: true, shellPath: "/bin/sh", defaultProgram: .shell))
        .write(to: dataDir.appendingPathComponent("terminal-settings.json"))

    // agents.json come AgentStore.persist.
    var providers = AgentProvider.allDefaults
    var custom = AgentProvider.defaults(for: .custom)
    custom.name = "Agente «finto»"
    custom.executable = "/tmp/cortex-t8-progetti/agente"
    custom.arguments = ["{prompt}"]
    providers[providers.count - 1] = custom
    try sEnc.encode(StoredAgents(version: 1, providers: providers, chat: ChatSettingsCopy()))
        .write(to: dataDir.appendingPathComponent("agents.json"))

    // sessions.json come SessionStore.persist: una in attesa, una con agente «in corso» (al riavvio
    // diventa interrotta), una completata.
    let waiting = WorktreeSession(id: uuid("20000000-0000-0000-0000-000000000001"), projectID: alfa, title: "Solo worktree", slug: "solo-worktree",
        branch: "cortex/solo-worktree", baseBranch: "main", repositoryPath: "\(roots)/alfa", worktreePath: "\(roots)/.cortex-worktrees/alfa/solo-worktree",
        createdAt: date("2026-12-02T08:00:00Z"), status: .waiting)
    var run = WorktreeSession.AgentRun(provider: .custom, providerName: "Agente finto", prompt: "scrivi pagina.md", logPath: dataDir.appendingPathComponent("logs/20000000-0000-0000-0000-000000000002.log").path)
    run.startedAt = date("2026-12-02T09:00:00Z")
    let running = WorktreeSession(id: uuid("20000000-0000-0000-0000-000000000002"), projectID: alfa, title: "Con agente", slug: "con-agente",
        branch: "cortex/con-agente", baseBranch: "main", repositoryPath: "\(roots)/alfa", worktreePath: "\(roots)/.cortex-worktrees/alfa/con-agente",
        createdAt: date("2026-12-02T09:00:00Z"), status: .running, agent: run)
    let done = WorktreeSession(id: uuid("20000000-0000-0000-0000-000000000003"), projectID: beta, title: "Unita", slug: "unita",
        branch: "cortex/unita", baseBranch: "main", repositoryPath: "\(roots)/beta", worktreePath: "\(roots)/.cortex-worktrees/beta/unita",
        createdAt: date("2026-12-02T10:00:00Z"), status: .completed, completedAt: date("2026-12-02T10:20:00Z"), mergeCommit: "0123456789abcdef0123456789abcdef01234567")
    try wEnc.encode(StoredSessions(version: 2, sessions: [waiting, running, done])).write(to: dataDir.appendingPathComponent("sessions.json"))
    try "riga 1 dell'agente\nriga 2\n".write(to: dataDir.appendingPathComponent("logs/20000000-0000-0000-0000-000000000002.log"), atomically: true, encoding: .utf8)
}

// MARK: - Lettura (con i loader Swift) e riassunto

struct Summary: Codable {
    var agents: [String] = []
    var chats: [String] = []
    var permissions: [String] = []
    var projects: [String] = []
    var sessions: [String] = []
    var terminalSettings = ""
    var terminals: [String] = []
}

var problems: [String] = []
func problem(_ s: String) { problems.append(s); FileHandle.standardError.write("PROBLEMA: \(s)\n".data(using: .utf8)!) }

/// Il valore grezzo di un enum Codable (es. `rules`), come lo scrive JSONEncoder.
func raw<T: Encodable>(_ v: T) -> String {
    let s = String(data: try! JSONEncoder().encode(v), encoding: .utf8)!
    return s.trimmingCharacters(in: CharacterSet(charactersIn: "\""))
}

func sameBytes(_ url: URL, _ data: Data) {
    guard let disk = try? Data(contentsOf: url) else { return problem("non leggo \(url.lastPathComponent)") }
    if disk != data { problem("\(url.path) non si riscrive identico con l'encoder Swift") }
}

@MainActor func read(strict: Bool) throws -> Summary {
    var s = Summary()
    // Progetti con ProjectStore vero.
    let projectsURL = dataDir.appendingPathComponent("projects.json")
    let store = ProjectStore(fileURL: projectsURL)
    if let e = store.lastError { problem("ProjectStore: \(e)") }
    for p in store.projects { s.projects.append("\(p.id.uuidString)|\(p.name)|\(p.rootPath)|\(p.themeID ?? "-")") }
    if strict { sameBytes(projectsURL, try pEnc.encode(StoredProjects(version: 1, projects: store.projects))) }

    // Chat con ConversationArchive vero; il file unico pre-v11 si conta senza migrarlo.
    let archive = ConversationArchive(root: dataDir.appendingPathComponent("conversations"))
    let scratch = ConversationArchive(root: URL(fileURLWithPath: "/tmp/cortex-t8-swift-riscrittura-\(getpid())"))
    defer { try? fm.removeItem(at: scratch.root) }
    for p in store.projects {
        if fm.fileExists(atPath: archive.legacyURL(p.id).path) {
            let legacy = try dec.decode(Legacy.self, from: Data(contentsOf: archive.legacyURL(p.id)))
            for c in legacy.conversations { s.chats.append("\(p.id.uuidString)|\(c.id.uuidString)|\(c.title)|\(c.messages.count)|\(c.archived)") }
            if strict { problem("\(p.name): file pre-v11 ancora presente") }
        }
        guard fm.fileExists(atPath: archive.projectDirectory(p.id).path) else { continue }
        let index = archive.loadIndex(p.id)
        for w in index.warnings { problem("indice di \(p.name): \(w)") }
        if index.rebuilt { problem("indice di \(p.name) ricostruito da Swift") }
        if strict { try scratch.writeIndex(p.id, index.chats); sameBytes(archive.indexURL(p.id), try Data(contentsOf: scratch.indexURL(p.id))) }
        for summary in index.chats {
            switch archive.loadChat(projectID: p.id, chatID: summary.id) {
            case .success(let c):
                s.chats.append("\(p.id.uuidString)|\(c.id.uuidString)|\(c.title)|\(c.messages.count)|\(c.archived)")
                if strict { try scratch.writeChat(c); sameBytes(archive.chatURL(projectID: p.id, chatID: c.id), try Data(contentsOf: scratch.chatURL(projectID: p.id, chatID: c.id))) }
            case .failure(let f):
                problem("chat \(summary.id) di \(p.name): \(f)")
            }
        }
    }

    // Permessi con lo store vero.
    let perms = ChatPermissionDefaults(directory: dataDir)
    if let w = perms.warning { problem("ChatPermissionDefaults: \(w)") }
    for p in store.projects {
        let x = perms.permissions(for: p.id)
        guard x != .safe else { continue }
        s.permissions.append("\(p.id.uuidString)|\(raw(x.bash))|\(x.bashRules.joined(separator: ","))|\(x.projectServers)|\(raw(x.mcp))|\(x.mcpRules.joined(separator: ","))")
    }
    let permsURL = dataDir.appendingPathComponent("chat-permissions.json")
    if strict, fm.fileExists(atPath: permsURL.path) {
        let stored = try dec.decode(StoredPerms.self, from: Data(contentsOf: permsURL))
        sameBytes(permsURL, try cEnc.encode(stored))
    }

    // Terminali, impostazioni, agenti, Sessioni: decoder Swift.
    for p in store.projects {
        let url = dataDir.appendingPathComponent("terminals/\(p.id.uuidString).json")
        guard fm.fileExists(atPath: url.path) else { continue }
        let t = try dec.decode(StoredTerminals.self, from: Data(contentsOf: url))
        for r in t.terminals { s.terminals.append("\(p.id.uuidString)|\(r.id.uuidString)|\(r.title)|\(raw(r.program))") }
        if strict { sameBytes(url, try tEnc.encode(t)) }
    }
    let tsURL = dataDir.appendingPathComponent("terminal-settings.json")
    let ts = try JSONDecoder().decode(TerminalSettings.self, from: Data(contentsOf: tsURL))
    s.terminalSettings = "\(ts.fontName)|\(Int(ts.fontSize))|\(ts.scrollback)|\(ts.shellPath)|\(raw(ts.defaultProgram))"
    if strict { sameBytes(tsURL, try sEnc.encode(ts)) }
    let agURL = dataDir.appendingPathComponent("agents.json")
    let ag = try JSONDecoder().decode(StoredAgents.self, from: Data(contentsOf: agURL))
    for a in ag.providers { s.agents.append("\(raw(a.kind))|\(a.name)|\(a.executable)") }
    if strict { sameBytes(agURL, try sEnc.encode(ag)) }
    let seURL = dataDir.appendingPathComponent("sessions.json")
    let se = try dec.decode(StoredSessions.self, from: Data(contentsOf: seURL))
    if se.version > 2 { problem("sessions.json di versione \(se.version)") }
    for x in se.sessions { s.sessions.append("\(x.id.uuidString)|\(x.title)|\(raw(x.status))") }
    if strict { sameBytes(seURL, try wEnc.encode(se)) }

    s.agents.sort(); s.chats.sort(); s.permissions.sort(); s.projects.sort(); s.sessions.sort(); s.terminals.sort()
    return s
}

MainActor.assumeIsolated {
    do {
        if args[1] == "scrivi" { try write() }
        let summary = try read(strict: args[1] == "leggi")
        try sEnc.encode(summary).write(to: summaryURL)
        print("\(args[1]): \(summary.projects.count) progetti, \(summary.chats.count) chat, \(summary.terminals.count) terminali, \(summary.sessions.count) Sessioni, \(summary.permissions.count) permessi, \(problems.count) problemi")
        exit(problems.isEmpty ? 0 : 1)
    } catch {
        FileHandle.standardError.write("errore: \(error)\n".data(using: .utf8)!)
        exit(1)
    }
}
