import Foundation

/// Estrae titolo, `[[wikilink]]` e `#tag` stile Obsidian dal testo di una nota.
///
/// Regole (sottoinsieme volutamente semplice di Obsidian):
/// - wikilink: `[[Nota]]`, `[[Nota|alias]]`, `[[Nota#Heading]]`, `![[embed]]` → destinazione `Nota`;
/// - tag: `#tag`, `#nested/tag`, `#tag-con_trattini`; serve almeno un carattere non numerico;
///   non è tag se preceduto da lettera, cifra, `/`, `(`, `[`, `&`, `=`, virgolette o `#`
///   (URL, ancore, `[[#heading]]`, attributi HTML, heading);
/// - tag anche da frontmatter YAML (`tags: [a, b]`, `tags: a, b` o lista con `- a`);
/// - blocchi di codice e codice inline vengono ignorati.
enum NoteParser {
    struct Wikilink: Hashable, Sendable {
        let target: String
        let heading: String?
        let alias: String?

        var displayText: String { alias ?? target }
    }

    private static let wikilinkRegex = try! NSRegularExpression(
        pattern: #"!?\[\[([^\[\]\|#\n]+)(?:#([^\[\]\|\n]*))?(?:\|([^\[\]\n]*))?\]\]"#
    )
    private static let tagRegex = try! NSRegularExpression(
        pattern: #"(?<![\p{L}\p{N}_#/&(\[\]"'=])#([\p{L}\p{N}_\-/]+)"#
    )
    private static let inlineCodeRegex = try! NSRegularExpression(
        pattern: #"`+[^`\n]*`+"#
    )

    // MARK: - Frontmatter

    /// Separa il frontmatter YAML (delimitato da `---`) dal corpo della nota.
    static func splitFrontmatter(_ content: String) -> (frontmatter: String?, body: String) {
        let text = content.replacingOccurrences(of: "\r\n", with: "\n")
        guard text.hasPrefix("---\n") else { return (nil, text) }
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        for index in 1..<lines.count {
            let trimmed = lines[index].trimmingCharacters(in: .whitespaces)
            if trimmed == "---" || trimmed == "..." {
                let frontmatter = lines[1..<index].joined(separator: "\n")
                let body = index + 1 < lines.count ? lines[(index + 1)...].joined(separator: "\n") : ""
                return (frontmatter, body)
            }
        }
        return (nil, text)
    }

    /// Valore scalare di una chiave di primo livello nel frontmatter (es. `title`).
    static func frontmatterValue(_ key: String, in frontmatter: String) -> String? {
        for line in frontmatter.split(separator: "\n") {
            guard let first = line.first, !first.isWhitespace else { continue }
            let parts = line.split(separator: ":", maxSplits: 1)
            guard parts.count == 2,
                  parts[0].trimmingCharacters(in: .whitespaces).lowercased() == key.lowercased()
            else { continue }
            let value = unquote(parts[1].trimmingCharacters(in: .whitespaces))
            return value.isEmpty ? nil : value
        }
        return nil
    }

    static func frontmatterTags(_ frontmatter: String) -> [String] {
        let lines = frontmatter.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        guard let start = lines.firstIndex(where: {
            let key = $0.split(separator: ":", maxSplits: 1).first?.trimmingCharacters(in: .whitespaces).lowercased()
            return (key == "tags" || key == "tag") && !$0.hasPrefix(" ") && $0.contains(":")
        }) else { return [] }

        var raw: [String] = []
        let inline = lines[start].split(separator: ":", maxSplits: 1).dropFirst().first
            .map { $0.trimmingCharacters(in: .whitespaces) } ?? ""
        if !inline.isEmpty {
            let list = inline.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
            raw = list.split(whereSeparator: { $0 == "," || $0 == " " }).map(String.init)
        } else {
            for line in lines[(start + 1)...] {
                let trimmed = line.trimmingCharacters(in: .whitespaces)
                guard trimmed.hasPrefix("-") else { break }
                raw.append(String(trimmed.dropFirst()))
            }
        }
        return raw
            .map { unquote($0.trimmingCharacters(in: .whitespaces)) }
            .map { $0.hasPrefix("#") ? String($0.dropFirst()) : $0 }
            .filter { !$0.isEmpty }
    }

    // MARK: - Contenuto

    /// Titolo: `title:` nel frontmatter, poi il primo heading H1 (senza `#tag`), infine il nome del file.
    static func title(of content: String, fallback: String) -> String {
        let (frontmatter, body) = splitFrontmatter(content)
        if let frontmatter, let title = frontmatterValue("title", in: frontmatter) {
            return title
        }
        // Solo i recinti vanno tolti: un H1 può contenere codice inline (`# \`tool\``).
        for line in stripFences(body).split(separator: "\n") where line.hasPrefix("# ") {
            let title = removingTags(from: headingText(line.dropFirst(2)))
            if !title.isEmpty { return title }
        }
        return fallback
    }

    /// Toglie i `#tag` inline (stesse regole di `tags(in:)`) con lo spazio che li precede.
    /// `C# guide` e `Issue #12` non contengono tag e restano invariati; il codice inline è intatto.
    static func removingTags(from text: String) -> String {
        let ns = text as NSString
        let fullRange = NSRange(location: 0, length: ns.length)
        let codeRanges = inlineCodeRegex.matches(in: text, range: fullRange).map(\.range)
        let ranges = tagMatches(in: text)
            .map(\.range)
            .filter { range in !codeRanges.contains { NSIntersectionRange($0, range).length > 0 } }
        guard !ranges.isEmpty else { return text }
        let result = NSMutableString(string: text)
        for var range in ranges.reversed() {
            // Via anche lo spazio prima del tag, così `Piano #wip di` diventa `Piano di`.
            if range.location > 0, [" ", "\t"].contains(ns.substring(with: NSRange(location: range.location - 1, length: 1))) {
                range = NSRange(location: range.location - 1, length: range.length + 1)
            }
            result.replaceCharacters(in: range, with: "")
        }
        return (result as String).trimmingCharacters(in: .whitespaces)
    }

    /// Testo di un heading senza la sequenza di chiusura opzionale (` ##`).
    /// Come in CommonMark, i `#` finali contano solo se preceduti da spazio: `C#` resta `C#`.
    static func headingText<S: StringProtocol>(_ raw: S) -> String {
        var text = raw.trimmingCharacters(in: .whitespaces)
        let withoutHashes = text.replacingOccurrences(of: #"(^|\s)#+$"#, with: "", options: .regularExpression)
        if withoutHashes != text { text = withoutHashes.trimmingCharacters(in: .whitespaces) }
        return text
    }

    /// Tutti i wikilink del testo, nell'ordine in cui compaiono (codice escluso).
    static func wikilinkMatches(in content: String) -> [Wikilink] {
        let text = stripCode(splitFrontmatter(content).body)
        let ns = text as NSString
        return wikilinkRegex.matches(in: text, range: NSRange(location: 0, length: ns.length)).compactMap { match in
            wikilink(from: match, in: ns)
        }
    }

    /// Destinazioni uniche dei wikilink (deduplicate ignorando maiuscole).
    static func wikilinks(in content: String) -> [String] {
        uniqued(wikilinkMatches(in: content).map(\.target))
    }

    /// Tag unici (frontmatter + corpo), senza `#`, deduplicati ignorando maiuscole.
    static func tags(in content: String) -> [String] {
        let (frontmatter, body) = splitFrontmatter(content)
        var found = frontmatter.map(frontmatterTags) ?? []

        found += tagMatches(in: stripCode(body)).map(\.tag)
        return uniqued(found)
    }

    /// Tag validi nel testo (senza `#`) con il loro intervallo, `#` compreso.
    /// Il testo deve essere già senza codice se il codice va ignorato.
    private static func tagMatches(in text: String) -> [(range: NSRange, tag: String)] {
        let ns = text as NSString
        return tagRegex.matches(in: text, range: NSRange(location: 0, length: ns.length)).compactMap { match in
            var tag = ns.substring(with: match.range(at: 1))
            while tag.hasSuffix("/") { tag.removeLast() }
            guard tag.contains(where: { !$0.isNumber }) else { return nil }
            return (match.range, tag)
        }
    }

    // MARK: - Intervalli (evidenziazione nell'editor)

    /// Intervalli dei `#tag` validi, `#` compreso (stesse regole di `tags(in:)`, codice non escluso).
    static func tagRanges(in text: String) -> [NSRange] {
        tagMatches(in: text).map(\.range)
    }

    /// Intervalli dei `[[wikilink]]` (parentesi comprese).
    static func wikilinkRanges(in text: String) -> [NSRange] {
        wikilinkRegex.matches(in: text, range: NSRange(location: 0, length: (text as NSString).length)).map(\.range)
    }

    /// Intervalli del codice inline (backtick compresi).
    static func inlineCodeRanges(in text: String) -> [NSRange] {
        inlineCodeRegex.matches(in: text, range: NSRange(location: 0, length: (text as NSString).length)).map(\.range)
    }

    /// Sostituisce ogni wikilink con il risultato di `transform` (usato dal renderer).
    /// I wikilink dentro codice inline restano testo.
    static func replacingWikilinks(in text: String, with transform: (Wikilink) -> String) -> String {
        let ns = text as NSString
        let fullRange = NSRange(location: 0, length: ns.length)
        let matches = wikilinkRegex.matches(in: text, range: fullRange)
        guard !matches.isEmpty else { return text }
        let codeRanges = inlineCodeRegex.matches(in: text, range: fullRange).map(\.range)
        let result = NSMutableString(string: text)
        for match in matches.reversed() {
            guard !codeRanges.contains(where: { NSIntersectionRange($0, match.range).length > 0 }),
                  let link = wikilink(from: match, in: ns)
            else { continue }
            result.replaceCharacters(in: match.range, with: transform(link))
        }
        return result as String
    }

    /// Rimuove blocchi di codice recintati e codice inline.
    static func stripCode(_ text: String) -> String {
        let joined = stripFences(text)
        return inlineCodeRegex.stringByReplacingMatches(
            in: joined,
            range: NSRange(location: 0, length: (joined as NSString).length),
            withTemplate: " "
        )
    }

    /// Svuota le righe dei blocchi recintati. Un recinto si chiude solo con lo stesso
    /// carattere con cui è stato aperto (``` non è chiuso da ~~~).
    static func stripFences(_ text: String) -> String {
        var kept: [Substring] = []
        var openFence: String?
        for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            let fence = trimmed.hasPrefix("```") ? "```" : trimmed.hasPrefix("~~~") ? "~~~" : nil
            if let fence, openFence == nil || openFence == fence {
                openFence = openFence == nil ? fence : nil
                kept.append("")
                continue
            }
            kept.append(openFence == nil ? line : "")
        }
        return kept.joined(separator: "\n")
    }

    // MARK: - Helpers

    private static func wikilink(from match: NSTextCheckingResult, in ns: NSString) -> Wikilink? {
        func group(_ index: Int) -> String? {
            let range = match.range(at: index)
            guard range.location != NSNotFound else { return nil }
            let value = ns.substring(with: range).trimmingCharacters(in: .whitespaces)
            return value.isEmpty ? nil : value
        }
        guard let target = group(1) else { return nil }
        return Wikilink(target: target, heading: group(2), alias: group(3))
    }

    private static func unquote(_ value: String) -> String {
        value.trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
    }

    private static func uniqued(_ values: [String]) -> [String] {
        var seen = Set<String>()
        return values.filter { seen.insert($0.lowercased()).inserted }
    }
}
