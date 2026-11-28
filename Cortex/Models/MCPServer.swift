import Foundation

/// Server MCP configurato per un progetto. Per ora solo modello e dati stub.
struct MCPServer: Identifiable, Hashable, Sendable {
    enum Status: String, Hashable, Sendable, CaseIterable {
        case running
        case stopped
        case error

        var label: String {
            switch self {
            case .running: "In esecuzione"
            case .stopped: "Fermo"
            case .error: "Errore"
            }
        }
    }

    let id: UUID
    var name: String
    var command: String
    var arguments: [String]
    var status: Status

    init(id: UUID = UUID(), name: String, command: String, arguments: [String] = [], status: Status) {
        self.id = id
        self.name = name
        self.command = command
        self.arguments = arguments
        self.status = status
    }

    /// Riga di comando completa, per la visualizzazione.
    var commandLine: String { ([command] + arguments).joined(separator: " ") }
}
