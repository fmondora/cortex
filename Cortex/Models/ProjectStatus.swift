import Foundation

/// Stato sintetico di un progetto per la sidebar: «1 ti aspetta · 2 in corso».
struct ProjectStatus: Hashable, Sendable {
    /// Attenzioni aperte di gravità avviso/critica + sessioni in pausa in attesa dell'utente.
    var waiting: Int
    /// Sessioni attive.
    var running: Int

    init(waiting: Int, running: Int) {
        self.waiting = waiting
        self.running = running
    }

    init(activity: ProjectActivity) {
        let attentions = activity.attentions.count { !$0.isResolved && $0.severity >= .warning }
        let paused = activity.sessions.count { $0.status == .paused }
        self.init(waiting: attentions + paused, running: activity.sessions.count { $0.status == .active })
    }

    var isQuiet: Bool { waiting == 0 && running == 0 }

    static let quietText = "Tutto tranquillo"

    var waitingText: String? {
        switch waiting {
        case ...0: nil
        case 1: "1 ti aspetta"
        default: "\(waiting) ti aspettano"
        }
    }

    /// Forma breve per sidebar strette: «1 attesa», «3 attese».
    var shortWaitingText: String? {
        switch waiting {
        case ...0: nil
        case 1: "1 attesa"
        default: "\(waiting) attese"
        }
    }

    var runningText: String? { running > 0 ? "\(running) in corso" : nil }

    /// «3 attese · 1 in corso»: solo a schermo; VoiceOver legge sempre `text`.
    var shortText: String {
        let parts = [shortWaitingText, runningText].compactMap { $0 }
        return parts.isEmpty ? Self.quietText : parts.joined(separator: " · ")
    }

    /// «1 ti aspetta · 2 in corso», oppure «Tutto tranquillo».
    var text: String {
        let parts = [waitingText, runningText].compactMap { $0 }
        return parts.isEmpty ? Self.quietText : parts.joined(separator: " · ")
    }
}
