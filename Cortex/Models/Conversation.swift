import Foundation

/// Conversazione con un agente: un elenco ordinato di messaggi. Solo stub.
struct Conversation: Identifiable, Hashable, Sendable {
    struct Message: Identifiable, Hashable, Sendable {
        enum Role: String, Hashable, Sendable {
            case user
            case assistant
            case system
            case tool

            var label: String {
                switch self {
                case .user: "Tu"
                case .assistant: "Claude"
                case .system: "Sistema"
                case .tool: "Strumento"
                }
            }
        }

        let id: UUID
        var role: Role
        var text: String
        var date: Date

        init(id: UUID = UUID(), role: Role, text: String, date: Date) {
            self.id = id
            self.role = role
            self.text = text
            self.date = date
        }
    }

    let id: UUID
    let projectID: UUID
    var title: String
    var messages: [Message]

    init(id: UUID = UUID(), projectID: UUID, title: String, messages: [Message]) {
        self.id = id
        self.projectID = projectID
        self.title = title
        self.messages = messages
    }

    var lastMessage: Message? { messages.max(by: { $0.date < $1.date }) }
    var updatedAt: Date? { lastMessage?.date }
}
