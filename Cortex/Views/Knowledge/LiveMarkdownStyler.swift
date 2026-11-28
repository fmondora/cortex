import AppKit

extension NSAttributedString.Key {
    /// Decorazione disegnata dal layout manager (chip, barra di citazione, casella…).
    static let liveDecoration = NSAttributedString.Key("cortex.live.decoration")
    /// URL di un link `[testo](url)`, aperto con ⌘-clic.
    static let liveLink = NSAttributedString.Key("cortex.live.link")
    /// Destinazione di un `[[wikilink]]`, aperto con ⌘-clic.
    static let liveWikilink = NSAttributedString.Key("cortex.live.wikilink")
    /// Casella `[ ]` (sui tre caratteri). Il valore è l'indice al momento dello stile: per il clic
    /// conta l'intervallo dell'attributo, che segue il testo.
    static let liveTask = NSAttributedString.Key("cortex.live.task")
}

/// Cosa disegnare dietro il testo: solo attributi, la stringa resta quella del file.
final class LiveDecoration: NSObject {
    enum Kind: Int {
        case chip
        case codeBlock
        case quoteBar
        case rule
        case bullet
        case checkbox
        case checkboxChecked
    }

    let kind: Kind
    let color: NSColor

    init(_ kind: Kind, _ color: NSColor) {
        self.kind = kind
        self.color = color
    }

    override func isEqual(_ object: Any?) -> Bool {
        guard let other = object as? LiveDecoration else { return false }
        return other.kind == kind && other.color == color
    }

    override var hash: Int { kind.rawValue }
}

/// Font e colori della modalità Live, dal tema attivo.
@MainActor
struct LiveTheme {
    let body: NSFont
    let headings: [NSFont]
    let mono: NSFont
    let frontmatterFont: NSFont
    /// Font «invisibile» dei marcatori nascosti: larghezza quasi nulla, il testo non cambia.
    let hidden = NSFont.systemFont(ofSize: 0.01)
    let palette: EditorPalette
    let base: [NSAttributedString.Key: Any]
    let baseParagraph: NSParagraphStyle
    let headingParagraphs: [NSParagraphStyle]

    init(palette: EditorPalette) {
        self.palette = palette
        let size = palette.fontSize
        let body = palette.fontFamily.flatMap { NSFontManager.shared.font(withFamily: $0, traits: [], weight: 5, size: size) }
            ?? NSFont.systemFont(ofSize: size)
        self.body = body
        let scales: [CGFloat] = [1.75, 1.45, 1.25, 1.1, 1.0, 0.95]
        headings = scales.map { scale in
            NSFontManager.shared.convert(body.withSize((size * scale).rounded()), toHaveTrait: .boldFontMask)
        }
        mono = .monospacedSystemFont(ofSize: (size * 0.9).rounded(), weight: .regular)
        frontmatterFont = .monospacedSystemFont(ofSize: (size * 0.82).rounded(), weight: .regular)
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineHeightMultiple = 1.15
        paragraph.paragraphSpacing = 3
        baseParagraph = paragraph
        headingParagraphs = scales.indices.map { index in
            let style = NSMutableParagraphStyle()
            style.lineHeightMultiple = 1.05
            style.paragraphSpacingBefore = index < 3 ? 10 : 6
            style.paragraphSpacing = 4
            return style
        }
        base = [.font: body, .foregroundColor: palette.text, .paragraphStyle: paragraph]
    }
}

/// Applica gli attributi della modalità Live a un testo, riga per riga. Tiene la mappa dei
/// blocchi multi-riga e le righe «rivelate» (quelle della selezione, con la sintassi visibile).
@MainActor
final class LiveMarkdownStyler {
    private(set) var theme: LiveTheme
    private(set) var blocks = LiveMarkdown.Blocks()
    /// Paragrafi della selezione: lì i marcatori restano visibili (attenuati).
    private(set) var revealed: [NSRange] = []
    /// Intervalli ristilizzati dall'ultima chiamata (per i test del restyling incrementale).
    private(set) var lastRestyled: [NSRange] = []
    private var traitCache: [FontTraitKey: NSFont] = [:]
    /// Larghezza dei prefissi degli elenchi («- », «  - [ ] », «1. »…), che si ripetono.
    private var indentCache: [String: CGFloat] = [:]
    private var decorations: [Int: LiveDecoration] = [:]
    /// `true` durante `styleAll` su un testo appena creato con gli attributi base.
    private var startsFromBase = false

    /// Oltre questa lunghezza una selezione rivela solo le righe ai suoi estremi.
    static let maxRevealedLength = 20_000

    init(theme: LiveTheme) {
        self.theme = theme
    }

    func setTheme(_ theme: LiveTheme) {
        self.theme = theme
        traitCache = [:]
        indentCache = [:]
        decorations = [:]
        paragraphCache = [:]
    }

    private func decoration(_ kind: LiveDecoration.Kind, _ color: NSColor, slot: Int) -> LiveDecoration {
        let key = kind.rawValue * 16 + slot
        if let cached = decorations[key] { return cached }
        let decoration = LiveDecoration(kind, color)
        decorations[key] = decoration
        return decoration
    }

    // MARK: - Ingressi

    /// Tutto il documento (apertura, cambio tema o modalità).
    /// - Parameter hasBaseAttributes: il testo ha già ovunque gli attributi base (appena creato).
    func styleAll(_ text: NSMutableAttributedString, hasBaseAttributes: Bool = false) {
        blocks = LiveMarkdown.blocks(in: text.mutableString)
        // Le righe rivelate si riferivano al testo di prima (es. ricarica da disco): tutto
        // formattato, chi chiama rivela di nuovo la selezione attuale.
        revealed = []
        lastRestyled = []
        startsFromBase = hasBaseAttributes
        defer { startsFromBase = false }
        restyle(text, paragraphsIn: NSRange(location: 0, length: text.length))
    }

    /// Dopo una modifica dei caratteri: `editedRange` è nel testo nuovo, `delta` la variazione
    /// di lunghezza. Ristilizza solo i paragrafi toccati, più i blocchi multi-riga cambiati.
    @discardableResult
    func textDidChange(_ text: NSMutableAttributedString, editedRange: NSRange, changeInLength delta: Int, batch: Bool = false) -> [NSRange] {
        lastRestyled = []
        let string = text.mutableString
        let oldLength = text.length - delta
        let oldEdited = NSRange(location: editedRange.location, length: max(0, editedRange.length - delta))
        revealed = revealed.map { LiveMarkdown.shift($0, after: editedRange.location, by: delta) }

        // +1: con un Invio la riga nuova deve perdere gli attributi di quella da cui nasce.
        let extended = NSRange(location: editedRange.location, length: min(editedRange.length + 1, text.length - editedRange.location))
        var affected = string.paragraphRange(for: clamp(extended, to: text.length))

        if needsBlockRescan(string, edited: editedRange, oldEdited: oldEdited, oldLength: oldLength, paragraphs: affected) {
            let previous = blocks.shifted(after: editedRange.location, by: delta)
            blocks = LiveMarkdown.blocks(in: string)
            for range in Self.changedRanges(previous, blocks) {
                affected = NSUnionRange(affected, clamp(range, to: text.length))
            }
        } else {
            let openToEnd = blocks.codeBlocks.last.map { NSMaxRange($0) == oldLength } ?? false
            blocks = blocks.shifted(after: editedRange.location, by: delta)
            // Blocco non chiuso: continua a valere fino in fondo, anche scrivendo in coda.
            if openToEnd, let last = blocks.codeBlocks.last {
                blocks.codeBlocks[blocks.codeBlocks.count - 1] = NSRange(location: last.location, length: text.length - last.location)
            }
        }
        restyle(text, paragraphsIn: affected, batch: batch)
        return lastRestyled
    }

    /// La selezione è cambiata: ristilizza solo i paragrafi che entrano o escono dalla rivelazione.
    @discardableResult
    func reveal(selection: NSRange, in text: NSMutableAttributedString) -> [NSRange] {
        let string = text.mutableString
        let selection = clamp(selection, to: text.length)
        var target = [string.paragraphRange(for: selection)]
        if target[0].length > Self.maxRevealedLength {
            target = [
                string.paragraphRange(for: NSRange(location: selection.location, length: 0)),
                string.paragraphRange(for: NSRange(location: NSMaxRange(selection), length: 0)),
            ]
        }
        guard target != revealed else { return [] }
        let previous = revealed
        revealed = target
        lastRestyled = []
        for range in Set(previous + target) where NSMaxRange(range) <= text.length {
            restyle(text, paragraphsIn: range)
        }
        return lastRestyled
    }

    /// Nessuna riga rivelata (es. editor senza focus): tutto formattato.
    func clearReveal(in text: NSMutableAttributedString) {
        let previous = revealed
        revealed = []
        for range in previous where NSMaxRange(range) <= text.length { restyle(text, paragraphsIn: range) }
    }

    // MARK: - Blocchi

    private func needsBlockRescan(_ string: NSMutableString, edited: NSRange, oldEdited: NSRange, oldLength: Int, paragraphs: NSRange) -> Bool {
        // Una riga di recinto (vecchia) toccata dalla modifica.
        if blocks.fenceLines.contains(where: { $0.location <= NSMaxRange(oldEdited) && NSMaxRange($0) >= oldEdited.location }) { return true }
        // Frontmatter: modifica dentro o subito dopo, o una nota che comincia con «---».
        if let frontmatter = blocks.frontmatter, oldEdited.location <= NSMaxRange(frontmatter) { return true }
        if blocks.frontmatter == nil, edited.location <= 3 { return true }
        let mayCloseFrontmatter = blocks.frontmatter == nil && string.length >= 3 && string.substring(to: 3) == "---"
        // Una riga di recinto (o di chiusura del frontmatter) nuova nei paragrafi modificati.
        var location = paragraphs.location
        while location < NSMaxRange(paragraphs) {
            var start = 0, end = 0, contentsEnd = 0
            string.getLineStart(&start, end: &end, contentsEnd: &contentsEnd, for: NSRange(location: location, length: 0))
            if LiveMarkdown.isFenceLine(string, lineStart: start, contentsEnd: contentsEnd) { return true }
            if mayCloseFrontmatter, contentsEnd - start == 3 {
                let line = string.substring(with: NSRange(location: start, length: 3))
                if line == "---" || line == "..." { return true }
            }
            guard end > location else { break }
            location = end
        }
        return false
    }

    /// Intervalli che hanno cambiato contesto fra la mappa vecchia (spostata) e quella nuova.
    static func changedRanges(_ old: LiveMarkdown.Blocks, _ new: LiveMarkdown.Blocks) -> [NSRange] {
        let oldSet = Set(old.codeBlocks + [old.frontmatter].compactMap { $0 })
        let newSet = Set(new.codeBlocks + [new.frontmatter].compactMap { $0 })
        return Array(oldSet.symmetricDifference(newSet))
    }

    // MARK: - Righe

    private func clamp(_ range: NSRange, to length: Int) -> NSRange {
        let location = min(max(0, range.location), length)
        return NSRange(location: location, length: min(range.length, length - location))
    }

    /// - Parameter batch: `false` dentro `didProcessEditing` dello storage: lì gli attributi si
    ///   cambiano direttamente, senza aprire un'altra modifica annidata.
    private func restyle(_ text: NSMutableAttributedString, paragraphsIn range: NSRange, batch: Bool = true) {
        let string = text.mutableString
        let full = string.paragraphRange(for: clamp(range, to: text.length))
        guard full.length > 0 else { return }
        if batch { text.beginEditing() }
        var location = full.location
        while location < NSMaxRange(full) {
            var start = 0, end = 0, contentsEnd = 0
            string.getLineStart(&start, end: &end, contentsEnd: &contentsEnd, for: NSRange(location: location, length: 0))
            styleLine(text, string, line: NSRange(location: start, length: end - start), contents: NSRange(location: start, length: contentsEnd - start))
            guard end > location else { break }
            location = end
        }
        if batch { text.endEditing() }
        lastRestyled.append(full)
    }

    func isRevealed(_ line: NSRange) -> Bool {
        revealed.contains { NSIntersectionRange($0, line).length > 0 || $0.location == line.location }
    }

    private func styleLine(_ text: NSMutableAttributedString, _ string: NSMutableString, line: NSRange, contents: NSRange) {
        if !startsFromBase { text.setAttributes(theme.base, range: line) }
        let context = blocks.context(ofLineAt: line.location)
        let spans = LiveMarkdown.spans(in: string, line: contents, context: context)
        guard !spans.isEmpty else { return }
        let revealed = isRevealed(line)
        let palette = theme.palette
        // Stile di paragrafo: pochi casi che si ripetono, condivisi (immutabili) da tutte le righe.
        var paragraphKind = 0 // 0 normale, 1…6 titolo, 7 codice
        var isRuleLine = false
        var indentPrefix: Int?
        var quoted = false

        // Prima i blocchi, poi l'inline, per ultimi i marcatori (nascosti sopra tutto).
        for span in spans {
            let range = span.range
            switch span.kind {
            case .heading(let level):
                text.addAttributes([.font: theme.headings[level - 1], .foregroundColor: palette.heading], range: range)
                paragraphKind = level
            case .codeBlock, .fence:
                text.addAttributes([
                    .font: theme.mono,
                    .foregroundColor: span.kind == .fence ? palette.faint : palette.text,
                    .liveDecoration: decoration(.codeBlock, palette.codeBackground, slot: 0),
                ], range: line)
                paragraphKind = 7
            case .frontmatter:
                text.addAttributes([.font: theme.frontmatterFont, .foregroundColor: palette.faint], range: range)
            case .quote:
                quoted = true
                text.addAttributes([.foregroundColor: palette.muted, .liveDecoration: decoration(.quoteBar, palette.rule, slot: 0)], range: line)
            case .rule:
                isRuleLine = true
                if !revealed { text.addAttribute(.liveDecoration, value: decoration(.rule, palette.rule, slot: 0), range: line) }
            case .indent(let prefix):
                indentPrefix = prefix
            default:
                break
            }
        }
        for span in spans {
            let range = span.range
            switch span.kind {
            case .bold:
                applyTrait(.boldFontMask, to: text, range: range)
            case .italic:
                applyTrait(.italicFontMask, to: text, range: range)
            case .strike:
                text.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
            case .inlineCode:
                text.addAttributes([.font: theme.mono, .liveDecoration: decoration(.chip, palette.codeBackground, slot: 0)], range: range)
            case .link(let url):
                text.addAttributes([
                    .foregroundColor: palette.link,
                    .underlineStyle: NSUnderlineStyle.single.rawValue,
                    .liveLink: url,
                    .toolTip: "⌘-clic per aprire \(url)",
                ], range: range)
            case .wikilink(let target):
                text.addAttributes([
                    .foregroundColor: palette.wikilink,
                    .liveDecoration: decoration(.chip, palette.wikilinkBackground, slot: 1),
                    .liveWikilink: target,
                    .toolTip: "⌘-clic per aprire «\(target)»",
                ], range: range)
            case .tag:
                text.addAttributes([.foregroundColor: palette.tag, .liveDecoration: decoration(.chip, palette.tagBackground, slot: 2)], range: range)
            case .bullet:
                if revealed {
                    text.addAttribute(.foregroundColor, value: palette.faint, range: range)
                } else {
                    text.addAttributes([.foregroundColor: NSColor.clear, .liveDecoration: decoration(.bullet, palette.muted, slot: 0)], range: range)
                }
            case .orderedMarker:
                text.addAttribute(.foregroundColor, value: palette.muted, range: range)
            case .task(let checked, let toggle):
                if revealed {
                    text.addAttribute(.foregroundColor, value: palette.faint, range: range)
                } else {
                    text.addAttributes([
                        .foregroundColor: NSColor.clear,
                        .liveDecoration: decoration(checked ? .checkboxChecked : .checkbox, checked ? palette.link : palette.muted, slot: 0),
                        .liveTask: NSNumber(value: toggle),
                        .toolTip: checked ? "Segna come da fare" : "Segna come fatto",
                    ], range: range)
                }
            case .taskDone:
                text.addAttribute(.foregroundColor, value: palette.faint, range: range)
            default:
                break
            }
        }
        for span in spans where span.kind == .marker {
            if revealed {
                text.addAttribute(.foregroundColor, value: palette.faint, range: span.range)
            } else if isRuleLine {
                // Il separatore deve tenere l'altezza della riga: trasparente, non minuscolo.
                text.addAttribute(.foregroundColor, value: NSColor.clear, range: span.range)
            } else {
                text.addAttributes([.font: theme.hidden, .foregroundColor: NSColor.clear], range: span.range)
            }
        }
        var firstIndent: CGFloat = 0
        var indent: CGFloat = 0
        if quoted || indentPrefix != nil {
            if quoted { indent += 14 }
            if let prefix = indentPrefix, prefix > 0 {
                // Le righe a capo si allineano al testo dell'elemento, non al marcatore.
                let prefixRange = NSRange(location: contents.location, length: min(prefix, contents.length))
                let key = (revealed ? "1" : "0") + string.substring(with: prefixRange)
                if let width = indentCache[key] {
                    indent += width
                } else {
                    let width = text.attributedSubstring(from: prefixRange).size().width
                    indentCache[key] = width
                    indent += width
                }
            }
            firstIndent = quoted ? 14 : 0
        }
        if paragraphKind != 0 || indent != 0 {
            text.addAttribute(.paragraphStyle, value: paragraphStyle(kind: paragraphKind, firstIndent: firstIndent, indent: indent), range: line)
        }
    }

    private struct ParagraphKey: Hashable {
        let kind: Int
        let firstIndent: CGFloat
        let indent: CGFloat
    }

    private var paragraphCache: [ParagraphKey: NSParagraphStyle] = [:]

    private func paragraphStyle(kind: Int, firstIndent: CGFloat, indent: CGFloat) -> NSParagraphStyle {
        let key = ParagraphKey(kind: kind, firstIndent: firstIndent, indent: indent)
        if let cached = paragraphCache[key] { return cached }
        let source: NSParagraphStyle = (1...6).contains(kind) ? theme.headingParagraphs[kind - 1] : theme.baseParagraph
        let style = (source.mutableCopy() as? NSMutableParagraphStyle) ?? NSMutableParagraphStyle()
        if kind == 7 {
            style.lineHeightMultiple = 1.0
            style.paragraphSpacing = 0
        }
        style.firstLineHeadIndent = firstIndent
        style.headIndent = indent
        paragraphCache[key] = style
        return style
    }

    private struct FontTraitKey: Hashable {
        let font: NSFont
        let trait: UInt
    }

    private func applyTrait(_ trait: NSFontTraitMask, to text: NSMutableAttributedString, range: NSRange) {
        text.enumerateAttribute(.font, in: range) { value, subrange, _ in
            guard let font = value as? NSFont else { return }
            let key = FontTraitKey(font: font, trait: trait.rawValue)
            let converted = traitCache[key] ?? {
                let font = NSFontManager.shared.convert(font, toHaveTrait: trait)
                traitCache[key] = font
                return font
            }()
            text.addAttribute(.font, value: converted, range: subrange)
        }
    }
}
