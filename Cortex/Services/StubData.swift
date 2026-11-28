import Foundation

/// Dati stub per tutto ciò che non è ancora collegato a qualcosa di reale.
struct ProjectActivity: Hashable, Sendable {
    var mcpServers: [MCPServer] = []
    var sessions: [AgentSession] = []
    var conversations: [Conversation] = []
    var attentions: [Attention] = []
}

enum StubData {
    /// Variante deterministica (stabile fra un avvio e l'altro) ricavata dall'id del progetto:
    /// 0 = progetto molto attivo, 1 = poco attivo, 2 = vuoto (mostra gli stati vuoti).
    static func variant(for project: Project) -> Int {
        Int(project.id.uuid.0 % 3)
    }

    static func activity(for project: Project, now: Date = .now) -> ProjectActivity {
        let variant = variant(for: project)
        return ProjectActivity(
            mcpServers: mcpServers(for: project),
            sessions: Array(sessions(for: project, now: now).prefix([3, 1, 0][variant])),
            conversations: Array(conversations(for: project, now: now).prefix([2, 1, 0][variant])),
            attentions: Array(attentions(for: project, now: now).prefix([4, 1, 0][variant]))
        )
    }

    static func mcpServers(for project: Project) -> [MCPServer] {
        [
            MCPServer(
                name: "filesystem",
                command: "npx",
                arguments: ["-y", "@modelcontextprotocol/server-filesystem", project.rootPath],
                status: .running
            ),
            MCPServer(
                name: "git",
                command: "uvx",
                arguments: ["mcp-server-git", "--repository", project.rootPath],
                status: .stopped
            ),
            MCPServer(
                name: "memory",
                command: "npx",
                arguments: ["-y", "@modelcontextprotocol/server-memory"],
                status: .error
            ),
        ]
    }

    static func sessions(for project: Project, now: Date) -> [AgentSession] {
        [
            AgentSession(
                projectID: project.id,
                title: "Refactoring del modulo di sincronizzazione",
                status: .active,
                startedAt: now.addingTimeInterval(-42 * 60),
                lastActivityAt: now.addingTimeInterval(-2 * 60),
                summary: "Sta estraendo il client HTTP in un servizio dedicato e aggiornando i test.",
                currentActivity: "Estrae il client HTTP",
                model: "Opus"
            ),
            AgentSession(
                projectID: project.id,
                title: "Revisione note di architettura",
                status: .paused,
                startedAt: now.addingTimeInterval(-5 * 3600),
                lastActivityAt: now.addingTimeInterval(-4 * 3600),
                summary: "In attesa di conferma prima di riscrivere la sezione sulle dipendenze.",
                currentActivity: "Aspetta la tua conferma",
                model: "Sonnet"
            ),
            AgentSession(
                projectID: project.id,
                title: "Fix test intermittenti in CI",
                status: .finished,
                startedAt: now.addingTimeInterval(-26 * 3600),
                lastActivityAt: now.addingTimeInterval(-25 * 3600),
                summary: "Individuata una race condition nel setup; 3 file modificati, test verdi.",
                currentActivity: "Chiusa con test verdi",
                model: "Haiku"
            ),
        ]
    }

    static func conversations(for project: Project, now: Date) -> [Conversation] {
        [
            Conversation(
                projectID: project.id,
                title: "Struttura della knowledge base",
                messages: [
                    .init(role: .user, text: "Come organizzeresti le note di \(project.name)?", date: now.addingTimeInterval(-3 * 3600)),
                    .init(role: .assistant, text: "Partirei da tre cartelle: **decisioni**, **riferimenti** e **diario**. Le decisioni collegano i riferimenti con `[[wikilink]]`, il diario usa i tag `#settimana`.", date: now.addingTimeInterval(-3 * 3600 + 40)),
                    .init(role: .user, text: "Ok, e per le note già esistenti?", date: now.addingTimeInterval(-3 * 3600 + 120)),
                    .init(role: .assistant, text: "Le lascerei dove sono e aggiungerei solo i tag: spostare i file rompe i link relativi.", date: now.addingTimeInterval(-3 * 3600 + 150)),
                ]
            ),
            Conversation(
                projectID: project.id,
                title: "Avvio sessione di refactoring",
                messages: [
                    .init(role: .system, text: "Sessione avviata nella cartella \(project.abbreviatedPath).", date: now.addingTimeInterval(-42 * 60)),
                    .init(role: .user, text: "Estrai il client HTTP in un servizio a parte, senza cambiare il comportamento.", date: now.addingTimeInterval(-41 * 60)),
                    .init(role: .tool, text: "grep -rn \"URLSession\" Sources/ → 7 occorrenze in 4 file", date: now.addingTimeInterval(-40 * 60)),
                    .init(role: .assistant, text: "Ho trovato 7 usi diretti di URLSession. Propongo un protocollo `HTTPClient` con un'implementazione di default; procedo?", date: now.addingTimeInterval(-39 * 60)),
                ]
            ),
        ]
    }

    static func attentions(for project: Project, now: Date) -> [Attention] {
        [
            Attention(
                projectID: project.id,
                title: "Un agente aspetta una conferma",
                detail: "La sessione «Revisione note di architettura» è in pausa da 4 ore in attesa di una tua risposta.",
                severity: .warning,
                createdAt: now.addingTimeInterval(-4 * 3600)
            ),
            Attention(
                projectID: project.id,
                title: "Server MCP «memory» non risponde",
                detail: "Il processo è terminato con codice 1 all'avvio. Controlla che Node.js sia installato e nel PATH.",
                severity: .critical,
                createdAt: now.addingTimeInterval(-50 * 60)
            ),
            Attention(
                projectID: project.id,
                title: "Wikilink non risolti",
                detail: "Alcune note puntano a pagine che non esistono ancora nella cartella del progetto.",
                severity: .info,
                createdAt: now.addingTimeInterval(-2 * 86400)
            ),
            Attention(
                projectID: project.id,
                title: "Test in CI di nuovo verdi",
                detail: "La sessione «Fix test intermittenti in CI» si è chiusa con successo.",
                severity: .info,
                createdAt: now.addingTimeInterval(-25 * 3600),
                isResolved: true
            ),
        ]
    }
}
