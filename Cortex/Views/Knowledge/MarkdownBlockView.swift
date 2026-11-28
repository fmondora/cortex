import SwiftUI

/// Renderer minimale di un singolo blocco Markdown (blocchi da `MarkdownBlockParser`,
/// inline da `AttributedString`). Chi lo ospita lo mette in un `LazyVStack`, così le note
/// lunghe non creano migliaia di viste in una volta.
/// I `[[wikilink]]` diventano link interni (vedi `MarkdownInline`) gestiti da chi ospita la vista.
struct MarkdownBlockView: View {
    let block: MarkdownBlock

    @Environment(\.designTokens) private var tokens

    var body: some View {
        content
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private var content: some View {
        switch block {
        case .heading(let level, let text):
            Text(Self.inline(text))
                .font(headingFont(level))
                .padding(.top, level <= 2 ? 10 : 4)

        case .paragraph(let text):
            Text(Self.inline(text))
                .fixedSize(horizontal: false, vertical: true)

        case .listItem(let indent, let marker, let checked, let text):
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let checked {
                    Image(systemName: checked ? "checkmark.square.fill" : "square")
                        .foregroundStyle((checked ? tokens.colors.accent : tokens.colors.ink2).style())
                } else {
                    Text(marker)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
                Text(Self.inline(text))
                    .strikethrough(checked == true, color: .secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.leading, CGFloat(indent) * 18)

        case .quote(let text):
            Text(Self.inline(text))
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.leading, 12)
                .overlay(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 1.5)
                        .fill(.tertiary)
                        .frame(width: 3)
                }

        case .code(let language, let text):
            VStack(alignment: .leading, spacing: 4) {
                if let language {
                    Text(language)
                        .font(.caption2.weight(.medium))
                        .foregroundStyle(.secondary)
                }
                monospacedBox(text)
            }

        case .table(let text):
            monospacedBox(text)

        case .rule:
            Divider().padding(.vertical, 4)
        }
    }

    private func monospacedBox(_ text: String) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            Text(text)
                .font(.system(.callout, design: .monospaced))
                .padding(10)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(tokens.colors.surfaceMuted.style(), in: RoundedRectangle(cornerRadius: tokens.radii.sm))
    }

    private static func inline(_ text: String) -> AttributedString {
        MarkdownInline.attributed(text)
    }

    private func headingFont(_ level: Int) -> Font {
        switch level {
        case 1: tokens.typography.font(.h1)
        case 2: tokens.typography.font(.h2)
        case 3: tokens.typography.font(.h3)
        default: .headline
        }
    }
}
