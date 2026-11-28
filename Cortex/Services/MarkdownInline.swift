import Foundation

/// Conversione del Markdown inline in `AttributedString`, con i `[[wikilink]]`
/// trasformati in link interni `cortex-note://open?target=…`.
enum MarkdownInline {
    static let wikilinkScheme = "cortex-note"

    static func attributed(_ text: String) -> AttributedString {
        let linked = NoteParser.replacingWikilinks(in: text) { link in
            let label = link.displayText
                .replacingOccurrences(of: "[", with: "\\[")
                .replacingOccurrences(of: "]", with: "\\]")
            return "[\(label)](\(wikilinkURLString(for: link.target)))"
        }
        let options = AttributedString.MarkdownParsingOptions(
            interpretedSyntax: .inlineOnlyPreservingWhitespace,
            failurePolicy: .returnPartiallyParsedIfPossible
        )
        return (try? AttributedString(markdown: linked, options: options)) ?? AttributedString(text)
    }

    static func wikilinkURLString(for target: String) -> String {
        let encoded = target.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? target
        return "\(wikilinkScheme)://open?target=\(encoded)"
    }

    /// Schemi che un link dentro una nota o un messaggio può aprire nel sistema.
    /// Le note vengono da cartelle arbitrarie: niente `file://` né schemi di altre app.
    static let externalSchemes: Set<String> = ["http", "https", "mailto"]

    static func isSafeExternalLink(_ url: URL) -> Bool {
        guard let scheme = url.scheme?.lowercased() else { return false }
        return externalSchemes.contains(scheme)
    }

    static func wikilinkTarget(from url: URL) -> String? {
        guard url.scheme == wikilinkScheme,
              let components = URLComponents(url: url, resolvingAgainstBaseURL: false)
        else { return nil }
        return components.queryItems?.first { $0.name == "target" }?.value
    }
}
