import Foundation

/// Una segnalazione che richiede l'attenzione dell'utente.
struct Attention: Identifiable, Hashable, Sendable {
    enum Severity: Int, Hashable, Sendable, CaseIterable, Comparable {
        case info = 0
        case warning = 1
        case critical = 2

        var label: String {
            switch self {
            case .info: "Info"
            case .warning: "Avviso"
            case .critical: "Critica"
            }
        }

        static func < (lhs: Severity, rhs: Severity) -> Bool { lhs.rawValue < rhs.rawValue }
    }

    let id: UUID
    let projectID: UUID
    var title: String
    var detail: String
    var severity: Severity
    var createdAt: Date
    var isResolved: Bool
    /// Terminale delle Conversazioni che l'ha generata («ti aspetta»), se c'è.
    var terminalID: UUID?

    init(
        id: UUID = UUID(),
        projectID: UUID,
        title: String,
        detail: String,
        severity: Severity,
        createdAt: Date,
        isResolved: Bool = false,
        terminalID: UUID? = nil
    ) {
        self.id = id
        self.projectID = projectID
        self.title = title
        self.detail = detail
        self.severity = severity
        self.createdAt = createdAt
        self.isResolved = isResolved
        self.terminalID = terminalID
    }
}

extension Array where Element == Attention {
    /// Prima le più gravi, a parità di gravità le più recenti.
    func sortedByUrgency() -> [Attention] {
        sorted { lhs, rhs in
            lhs.severity != rhs.severity ? lhs.severity > rhs.severity : lhs.createdAt > rhs.createdAt
        }
    }
}
