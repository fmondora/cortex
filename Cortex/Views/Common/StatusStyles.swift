import SwiftUI

// Aspetto visivo degli stati: tenuto fuori dai modelli, che restano solo Foundation.
// I colori vengono dai token del tema (`DesignTokens`), letti dall'Environment.

extension Attention.Severity {
    func colorToken(_ tokens: DesignTokens) -> ColorToken {
        switch self {
        case .info: tokens.colors.info
        case .warning: tokens.colors.warning
        case .critical: tokens.colors.danger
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

extension WorktreeSession.Status {
    func colorToken(_ tokens: DesignTokens) -> ColorToken {
        switch self {
        case .running: tokens.colors.success
        case .waiting: tokens.colors.warning
        case .completed: tokens.colors.ink2
        case .failed: tokens.colors.danger
        case .interrupted: tokens.colors.ink2
        }
    }

    var systemImage: String {
        switch self {
        case .running: "play.circle.fill"
        case .waiting: "hand.raised.circle.fill"
        case .completed: "checkmark.circle.fill"
        case .failed: "xmark.octagon.fill"
        case .interrupted: "stop.circle.fill"
        }
    }
}

extension AgentSession.Status {
    func colorToken(_ tokens: DesignTokens) -> ColorToken {
        switch self {
        case .active: tokens.colors.success
        case .paused: tokens.colors.warning
        case .finished: tokens.colors.ink2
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
    func colorToken(_ tokens: DesignTokens) -> ColorToken {
        switch self {
        case .running: tokens.colors.success
        case .stopped: tokens.colors.ink2
        case .error: tokens.colors.danger
        }
    }
}

// MARK: - Modificatori a token

private struct ThemedFont: ViewModifier {
    @Environment(\.designTokens) private var tokens
    let role: DesignTokens.Typography.Role

    func body(content: Content) -> some View {
        content.font(tokens.typography.font(role))
    }
}

private struct ThemedForeground: ViewModifier {
    @Environment(\.designTokens) private var tokens
    let color: KeyPath<DesignTokens.Colors, ColorToken>

    func body(content: Content) -> some View {
        content.foregroundStyle(tokens.colors[keyPath: color].style())
    }
}

extension View {
    /// Font della scala tipografica del tema.
    func themedFont(_ role: DesignTokens.Typography.Role) -> some View {
        modifier(ThemedFont(role: role))
    }

    /// Colore di primo piano dal tema.
    func themedForeground(_ color: KeyPath<DesignTokens.Colors, ColorToken>) -> some View {
        modifier(ThemedForeground(color: color))
    }
}

/// Forma per chip e badge: capsula se il raggio è «pill», altrimenti rettangolo arrotondato.
private func chipShape(_ radius: Double) -> AnyShape {
    radius >= 99 ? AnyShape(Capsule()) : AnyShape(RoundedRectangle(cornerRadius: radius))
}

// MARK: - Componenti

/// Etichetta a capsula per stati.
struct StatusPill: View {
    let text: String
    let color: ColorToken
    var systemImage: String?

    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(spacing: 4) {
            if let systemImage { Image(systemName: systemImage) }
            Text(text)
        }
        .font(.caption.weight(.medium))
        .padding(.horizontal, tokens.space(2))
        .padding(.vertical, 3)
        .foregroundStyle(color.style())
        .background(color.style(opacity: 0.12), in: chipShape(tokens.radii.pill))
    }
}

/// Chip di un `#tag`.
struct TagChip: View {
    let tag: String

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Text("#\(tag)")
            .font(.caption.weight(.medium))
            .padding(.horizontal, tokens.space(2))
            .padding(.vertical, 3)
            .foregroundStyle(tokens.colors.tagForeground.style())
            .background(tokens.colors.tagBackground.style(), in: chipShape(tokens.radii.pill))
    }
}

/// Pallino di stato piccolo e sobrio.
struct StatusDot: View {
    let color: ColorToken
    var size: CGFloat = 6

    var body: some View {
        Circle()
            .fill(color.style())
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Contatore a capsula (sostituisce `.badge` dove serve controllare l'accessibilità).
struct CountBadge: View {
    let count: Int

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Text("\(count)")
            .font(.caption.weight(.medium))
            .monospacedDigit()
            .foregroundStyle(tokens.colors.badgeForeground.style())
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(tokens.colors.badgeBackground.style(), in: chipShape(tokens.radii.pill))
            .accessibilityHidden(true)
    }
}

/// Intestazione di sezione: nativa, o «eyebrow» (maiuscolo, spaziato) se il tema la definisce.
struct SectionHeader: View {
    let title: String

    @Environment(\.designTokens) private var tokens

    init(_ title: String) {
        self.title = title
    }

    var body: some View {
        if let eyebrow = tokens.typography.eyebrow {
            Text(title)
                .font(eyebrow.font(family: tokens.typography.installedFamily))
                .kerning(eyebrow.kerning())
                .textCase(eyebrow.uppercase == true ? .uppercase : nil)
                .foregroundStyle(tokens.colors.ink3.style())
        } else {
            Text(title)
        }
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
        .themedForeground(\.ink2)
    }
}
