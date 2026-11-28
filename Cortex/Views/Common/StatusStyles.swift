import SwiftUI

// Aspetto visivo degli stati: tenuto fuori dai modelli, che restano solo Foundation.

extension Attention.Severity {
    var color: Color {
        switch self {
        case .info: .blue
        case .warning: .orange
        case .critical: .red
        }
    }

    var systemImage: String {
        switch self {
        case .info: "info.circle.fill"
        case .warning: "exclamationmark.triangle.fill"
        case .critical: "xmark.octagon.fill"
        }
    }
}

extension AgentSession.Status {
    var color: Color {
        switch self {
        case .active: .green
        case .paused: .orange
        case .finished: .secondary
        }
    }

    var systemImage: String {
        switch self {
        case .active: "play.circle.fill"
        case .paused: "pause.circle.fill"
        case .finished: "checkmark.circle.fill"
        }
    }
}

extension MCPServer.Status {
    var color: Color {
        switch self {
        case .running: .green
        case .stopped: .secondary
        case .error: .red
        }
    }
}

/// Etichetta a capsula per stati e tag.
struct StatusPill: View {
    let text: String
    var color: Color = .secondary
    var systemImage: String?

    var body: some View {
        HStack(spacing: 4) {
            if let systemImage { Image(systemName: systemImage) }
            Text(text)
        }
        .font(.caption.weight(.medium))
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .foregroundStyle(color)
        .background(color.opacity(0.12), in: Capsule())
    }
}

/// Pallino di stato piccolo e sobrio.
struct StatusDot: View {
    let color: Color
    var size: CGFloat = 6

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Contatore a capsula (sostituisce `.badge` dove serve controllare l'accessibilità).
struct CountBadge: View {
    let count: Int

    var body: some View {
        Text("\(count)")
            .font(.caption.weight(.medium))
            .monospacedDigit()
            .foregroundStyle(.secondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(.quaternary.opacity(0.6), in: Capsule())
            .accessibilityHidden(true)
    }
}

/// Data relativa («3 minuti fa») che si aggiorna da sola una volta al minuto.
/// `TimelineView` lavora solo finché la vista è a schermo: nelle List lazy, solo le righe visibili.
struct RelativeDateText: View {
    let date: Date
    var prefix = ""

    var body: some View {
        TimelineView(.everyMinute) { context in
            Text(prefix + DateText.relative(date, now: context.date))
        }
    }
}

/// Avviso che la vista mostra dati finti.
struct StubNotice: View {
    var text = "Dati di esempio: questa sezione non è ancora collegata a Claude Code."

    var body: some View {
        Label {
            Text(text)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "hammer")
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }
}
