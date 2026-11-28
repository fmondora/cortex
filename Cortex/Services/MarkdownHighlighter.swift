import Foundation

/// Intervalli da evidenziare nell'editor, calcolati su un paragrafo (una riga) alla volta:
/// l'editor ricolora solo il paragrafo modificato. Regole di tag e wikilink da `NoteParser`.
enum MarkdownHighlighter {
    enum Kind: Hashable, Sendable {
        case heading(level: Int)
        case wikilink
        case tag
        case inlineCode
    }

    struct Span: Hashable, Sendable {
        let range: NSRange
        let kind: Kind
    }

    /// Le righe dentro un blocco di codice recintato non vengono distinte (servirebbe
    /// conoscere le righe precedenti): limite voluto dell'evidenziazione incrementale.
    static func spans(in line: String) -> [Span] {
        var spans: [Span] = []

        let trimmed = line.drop(while: { $0 == " " })
        let hashes = trimmed.prefix(while: { $0 == "#" }).count
        if (1...6).contains(hashes), trimmed.dropFirst(hashes).first == " " {
            let content = line.trimmingCharacters(in: .newlines)
            spans.append(Span(range: NSRange(location: 0, length: (content as NSString).length), kind: .heading(level: hashes)))
        }

        let code = NoteParser.inlineCodeRanges(in: line)
        spans += code.map { Span(range: $0, kind: .inlineCode) }
        func outsideCode(_ range: NSRange) -> Bool {
            !code.contains { NSIntersectionRange($0, range).length > 0 }
        }
        spans += NoteParser.wikilinkRanges(in: line).filter(outsideCode).map { Span(range: $0, kind: .wikilink) }
        spans += NoteParser.tagRanges(in: line).filter(outsideCode).map { Span(range: $0, kind: .tag) }
        return spans
    }
}
