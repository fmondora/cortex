import Foundation

/// Analisi del Markdown per la modalità Live: blocchi multi-riga (frontmatter, codice recintato)
/// e intervalli per riga. Lavora su `NSString` (UTF-16) e restituisce solo intervalli: il testo
/// non viene mai toccato. Funzioni pure, testabili senza viste.
enum LiveMarkdown {
    enum Kind: Hashable, Sendable {
        case heading(level: Int)
        case bold
        case italic
        case strike
        case inlineCode
        /// Riga dentro un blocco di codice recintato.
        case codeBlock
        /// Riga ``` / ~~~ che apre o chiude un blocco.
        case fence
        case frontmatter
        /// `[testo](url)`: l'intervallo è il testo visibile.
        case link(url: String)
        /// `[[nota]]` / `[[nota|alias]]`: l'intervallo è il testo visibile.
        case wikilink(target: String)
        case tag
        /// Riga di citazione (`>`), per la barra laterale.
        case quote
        /// Il carattere `-`/`*`/`+` di un elenco puntato.
        case bullet
        /// «1.» di un elenco numerato.
        case orderedMarker
        /// `[ ]` / `[x]` di una casella; `toggle` è l'indice del carattere da alternare.
        case task(checked: Bool, toggle: Int)
        /// Testo di una casella spuntata.
        case taskDone
        /// `---` / `***` / `___`.
        case rule
        /// Rientro (in caratteri) del contenuto di un elenco o citazione, per le righe a capo.
        case indent(Int)
        /// Sintassi da nascondere fuori dalla riga del cursore (#, **, `, [[ ]], >, - [ ]…).
        case marker
    }

    struct Span: Hashable, Sendable {
        var range: NSRange
        var kind: Kind
    }

    // MARK: - Blocchi multi-riga

    /// Frontmatter e blocchi di codice del documento, in intervalli di caratteri (righe intere,
    /// fine riga compresa). Le righe di apertura/chiusura dei blocchi sono in `fenceLines`.
    struct Blocks: Equatable, Sendable {
        var frontmatter: NSRange?
        var codeBlocks: [NSRange] = []
        var fenceLines: [NSRange] = []

        enum LineContext: Equatable {
            case normal
            case frontmatter
            case fence
            case code
        }

        func context(ofLineAt location: Int) -> LineContext {
            if let frontmatter, NSLocationInRange(location, frontmatter) { return .frontmatter }
            if Self.containing(location, in: fenceLines) != nil { return .fence }
            if Self.containing(location, in: codeBlocks) != nil { return .code }
            return .normal
        }

        /// Ricerca binaria in intervalli ordinati e disgiunti.
        static func containing(_ location: Int, in ranges: [NSRange]) -> NSRange? {
            var low = 0
            var high = ranges.count - 1
            while low <= high {
                let mid = (low + high) / 2
                let range = ranges[mid]
                if location < range.location {
                    high = mid - 1
                } else if location >= NSMaxRange(range) {
                    low = mid + 1
                } else {
                    return range
                }
            }
            return nil
        }

        /// Spostati dopo una modifica che non tocca recinti né frontmatter.
        func shifted(after location: Int, by delta: Int) -> Blocks {
            func shift(_ range: NSRange) -> NSRange { LiveMarkdown.shift(range, after: location, by: delta) }
            return Blocks(frontmatter: frontmatter.map(shift), codeBlocks: codeBlocks.map(shift), fenceLines: fenceLines.map(shift))
        }
    }

    /// Intervallo dopo una modifica in `location` che cambia la lunghezza di `delta`: sposta ciò
    /// che viene dopo, allunga o accorcia ciò che la contiene.
    static func shift(_ range: NSRange, after location: Int, by delta: Int) -> NSRange {
        if range.location > location { return NSRange(location: max(location, range.location + delta), length: range.length) }
        if NSMaxRange(range) > location { return NSRange(location: range.location, length: max(location - range.location, range.length + delta)) }
        return range
    }

    /// Una sola passata sulle righe; si guarda solo l'inizio di ogni riga.
    static func blocks(in text: NSString) -> Blocks {
        var blocks = Blocks()
        let length = text.length
        var location = 0
        var lineIndex = 0
        var openFence: (char: unichar, count: Int, start: Int)?
        var frontmatterOpen: Int?
        var buffer = [unichar](repeating: 0, count: 8)

        while location < length {
            var start = 0, end = 0, contentsEnd = 0
            text.getLineStart(&start, end: &end, contentsEnd: &contentsEnd, for: NSRange(location: location, length: 0))
            let line = NSRange(location: start, length: end - start)
            let probe = min(8, contentsEnd - start)
            if probe > 0 { text.getCharacters(&buffer, range: NSRange(location: start, length: probe)) }

            if lineIndex == 0, probe == 3, buffer[0] == 0x2D, buffer[1] == 0x2D, buffer[2] == 0x2D, contentsEnd - start == 3 {
                frontmatterOpen = start
            } else if let open = frontmatterOpen {
                if contentsEnd - start == 3, probe == 3,
                   (buffer[0] == 0x2D && buffer[1] == 0x2D && buffer[2] == 0x2D) || (buffer[0] == 0x2E && buffer[1] == 0x2E && buffer[2] == 0x2E) {
                    blocks.frontmatter = NSRange(location: open, length: end - open)
                    frontmatterOpen = nil
                }
            } else if let fence = fenceInfo(text, lineStart: start, contentsEnd: contentsEnd) {
                if let open = openFence {
                    if fence.char == open.char, fence.count >= open.count, fence.isBare {
                        blocks.fenceLines.append(line)
                        blocks.codeBlocks.append(NSRange(location: open.start, length: end - open.start))
                        openFence = nil
                    }
                } else {
                    blocks.fenceLines.append(line)
                    openFence = (fence.char, fence.count, start)
                }
            }
            // Un «---» iniziale mai chiuso non è frontmatter: non si attenua mezza nota.
            if frontmatterOpen != nil, lineIndex > 2_000 { frontmatterOpen = nil }
            lineIndex += 1
            location = end
        }
        // Blocco non chiuso: arriva fino in fondo (come CommonMark).
        if let open = openFence { blocks.codeBlocks.append(NSRange(location: open.start, length: length - open.start)) }
        return blocks
    }

    /// La riga (senza fine riga) apre o chiude un blocco di codice.
    static func isFenceLine(_ text: NSString, lineStart: Int, contentsEnd: Int) -> Bool {
        fenceInfo(text, lineStart: lineStart, contentsEnd: contentsEnd) != nil
    }

    /// Riga che apre/chiude un blocco: fino a 3 spazi, poi almeno tre ` o ~.
    private static func fenceInfo(_ text: NSString, lineStart: Int, contentsEnd: Int) -> (char: unichar, count: Int, isBare: Bool)? {
        var index = lineStart
        var spaces = 0
        while index < contentsEnd, text.character(at: index) == 0x20, spaces < 4 { index += 1; spaces += 1 }
        guard spaces <= 3, index < contentsEnd else { return nil }
        let char = text.character(at: index)
        guard char == 0x60 || char == 0x7E else { return nil }
        var count = 0
        while index < contentsEnd, text.character(at: index) == char { index += 1; count += 1 }
        guard count >= 3 else { return nil }
        var isBare = true
        while index < contentsEnd {
            if text.character(at: index) != 0x20 && text.character(at: index) != 0x09 { isBare = false; break }
            index += 1
        }
        return (char, count, isBare)
    }

    // MARK: - Righe

    /// Intervalli di una riga (in coordinate del documento). `lineRange` esclude il fine riga.
    static func spans(in text: NSString, line lineRange: NSRange, context: Blocks.LineContext) -> [Span] {
        switch context {
        case .frontmatter:
            return lineRange.length > 0 ? [Span(range: lineRange, kind: .frontmatter)] : []
        case .fence:
            return [Span(range: lineRange, kind: .fence)]
        case .code:
            return [Span(range: lineRange, kind: .codeBlock)]
        case .normal:
            break
        }
        guard lineRange.length > 0 else { return [] }
        var chars = [unichar](repeating: 0, count: lineRange.length)
        text.getCharacters(&chars, range: lineRange)
        var scanner = LineScanner(chars: chars, base: lineRange.location, text: text)
        scanner.scanLine()
        return scanner.spans
    }

    /// Casella `[ ]` / `[x]` che contiene `index`: intervallo del carattere da alternare e sostituto.
    /// Solo se `index` sta davvero fra «[» e «]»: un indice vecchio non cambia mai altro.
    static func taskToggle(in text: NSString, at index: Int) -> (range: NSRange, replacement: String)? {
        guard index >= 1, index + 1 < text.length,
              text.character(at: index - 1) == 0x5B, text.character(at: index + 1) == 0x5D
        else { return nil }
        let char = text.character(at: index)
        switch char {
        case 0x20: return (NSRange(location: index, length: 1), "x")
        case 0x78, 0x58: return (NSRange(location: index, length: 1), " ")
        default: return nil
        }
    }
}

/// Scansione di una riga, in un solo passaggio sui caratteri UTF-16.
private struct LineScanner {
    let chars: [unichar]
    let base: Int
    let text: NSString
    var spans: [LiveMarkdown.Span] = []

    private static let space: unichar = 0x20
    private static let tab: unichar = 0x09

    init(chars: [unichar], base: Int, text: NSString) {
        self.chars = chars
        self.base = base
        self.text = text
    }

    private mutating func add(_ location: Int, _ length: Int, _ kind: LiveMarkdown.Kind) {
        guard length > 0 else { return }
        spans.append(LiveMarkdown.Span(range: NSRange(location: base + location, length: length), kind: kind))
    }

    private func at(_ index: Int) -> unichar { index < chars.count && index >= 0 ? chars[index] : 0 }

    private func isSpace(_ c: unichar) -> Bool { c == Self.space || c == Self.tab }

    private func isWordChar(_ c: unichar) -> Bool {
        if c < 0x80 {
            return (0x30...0x39).contains(c) || (0x41...0x5A).contains(c) || (0x61...0x7A).contains(c) || c == 0x5F
        }
        guard let scalar = Unicode.Scalar(c) else { return false }
        return CharacterSet.alphanumerics.contains(scalar) || c == 0x5F
    }

    mutating func scanLine() {
        let n = chars.count
        var i = 0
        while i < n, isSpace(chars[i]) { i += 1 }
        let indentEnd = i

        // Citazione: uno o più «>» (con spazio facoltativo).
        if at(i) == 0x3E {
            var j = i
            while at(j) == 0x3E {
                j += 1
                if isSpace(at(j)) { j += 1 }
                while isSpace(at(j)) && at(j + 1) == 0x3E { j += 1 }
            }
            add(0, n, .quote)
            add(i, j - i, .marker)
            i = j
            while i < n, isSpace(chars[i]) { i += 1 }
        }

        // Separatore orizzontale.
        if isRule(from: i) {
            add(i, n - i, .rule)
            add(i, n - i, .marker)
            return
        }

        // Titolo (fino a 3 spazi di rientro, o dentro una citazione).
        if indentEnd <= 3 || spans.contains(where: { $0.kind == .quote }) {
            var hashes = 0
            while at(i + hashes) == 0x23 { hashes += 1 }
            if (1...6).contains(hashes), i + hashes == n || isSpace(at(i + hashes)) {
                var contentStart = i + hashes
                while contentStart < n, isSpace(chars[contentStart]) { contentStart += 1 }
                add(i, n - i, .heading(level: hashes))
                add(i, contentStart - i, .marker)
                scanInline(from: contentStart, to: n, depth: 0)
                return
            }
        }

        // Elenchi: puntato, casella, numerato.
        let bulletChar = at(i)
        if (bulletChar == 0x2D || bulletChar == 0x2A || bulletChar == 0x2B), isSpace(at(i + 1)) {
            var content = i + 2
            if at(content) == 0x5B, [0x20, 0x78, 0x58].contains(at(content + 1)), at(content + 2) == 0x5D,
               content + 3 == n || isSpace(at(content + 3)) {
                let checked = at(content + 1) != 0x20
                add(i, 2, .marker)
                add(content, 3, .task(checked: checked, toggle: base + content + 1))
                let textStart = min(n, content + 4)
                if checked { add(textStart, n - textStart, .taskDone) }
                content = textStart
            } else {
                add(i, 1, .bullet)
            }
            add(0, n, .indent(content))
            scanInline(from: content, to: n, depth: 0)
            return
        }
        var digits = 0
        while digits < 9, (0x30...0x39).contains(at(i + digits)) { digits += 1 }
        if digits > 0, at(i + digits) == 0x2E || at(i + digits) == 0x29, isSpace(at(i + digits + 1)) || i + digits + 1 == n {
            add(i, digits + 1, .orderedMarker)
            let content = min(n, i + digits + 2)
            add(0, n, .indent(content))
            scanInline(from: content, to: n, depth: 0)
            return
        }
        if spans.contains(where: { $0.kind == .quote }) { add(0, n, .indent(i)) }
        scanInline(from: i, to: n, depth: 0)
    }

    private func isRule(from start: Int) -> Bool {
        let first = at(start)
        guard first == 0x2D || first == 0x2A || first == 0x5F else { return false }
        var count = 0
        var i = start
        while i < chars.count {
            if chars[i] == first { count += 1 } else if !isSpace(chars[i]) { return false }
            i += 1
        }
        return count >= 3
    }

    /// Trova `needle` (una sequenza di caratteri) a partire da `from`, prima di `limit`.
    private func find(_ needle: [unichar], from: Int, limit: Int) -> Int? {
        guard !needle.isEmpty, from + needle.count <= limit else { return nil }
        var i = from
        while i + needle.count <= limit {
            if chars[i] == 0x5C { i += 2; continue }
            if chars[i] == needle[0] {
                var match = true
                for k in 1..<needle.count where chars[i + k] != needle[k] { match = false; break }
                if match { return i }
            }
            i += 1
        }
        return nil
    }

    mutating func scanInline(from start: Int, to end: Int, depth: Int) {
        var i = start
        while i < end {
            let c = chars[i]
            switch c {
            case 0x5C: // \ escape
                i += 2
                continue
            case 0x60: // `
                var run = 0
                while i + run < end, chars[i + run] == 0x60 { run += 1 }
                var j = i + run
                var closing: Int?
                while j < end {
                    if chars[j] == 0x60 {
                        var other = 0
                        while j + other < end, chars[j + other] == 0x60 { other += 1 }
                        if other == run { closing = j; break }
                        j += other
                    } else {
                        j += 1
                    }
                }
                if let closing {
                    add(i, closing + run - i, .inlineCode)
                    add(i, run, .marker)
                    add(closing, run, .marker)
                    i = closing + run
                } else {
                    i += run
                }
                continue
            case 0x5B where at(i + 1) == 0x5B: // [[
                if let close = find([0x5D, 0x5D], from: i + 2, limit: end), close > i + 2 {
                    let inner = (i + 2)..<close
                    let pipe = inner.first { chars[$0] == 0x7C }
                    let targetEnd = pipe ?? close
                    let hash = (i + 2..<targetEnd).first { chars[$0] == 0x23 }
                    let target = String(utf16CodeUnits: Array(chars[(i + 2)..<(hash ?? targetEnd)]), count: (hash ?? targetEnd) - i - 2)
                    if !target.contains("[") {
                        let visibleStart = pipe.map { $0 + 1 } ?? i + 2
                        add(visibleStart, close - visibleStart, .wikilink(target: target))
                        add(i, visibleStart - i, .marker)
                        add(close, 2, .marker)
                        i = close + 2
                        continue
                    }
                }
                i += 2
                continue
            case 0x21 where at(i + 1) == 0x5B && at(i + 2) != 0x5B, 0x5B: // ![ o [
                let open = c == 0x21 ? i + 1 : i
                if let close = find([0x5D], from: open + 1, limit: end), at(close + 1) == 0x28,
                   let paren = find([0x29], from: close + 2, limit: end) {
                    let url = String(utf16CodeUnits: Array(chars[(close + 2)..<paren]), count: paren - close - 2)
                        .trimmingCharacters(in: .whitespaces)
                    add(open + 1, close - open - 1, .link(url: url))
                    add(i, open + 1 - i, .marker)
                    add(close, paren - close + 1, .marker)
                    if depth < 2 { scanInline(from: open + 1, to: close, depth: depth + 1) }
                    i = paren + 1
                    continue
                }
                i += 1
                continue
            case 0x2A, 0x5F: // * _
                var run = 0
                while i + run < end, chars[i + run] == c, run < 3 { run += 1 }
                let next = at(i + run)
                // Apertura: non seguita da spazio; «_» solo a inizio parola.
                let opens = i + run < end && !isSpace(next) && (c == 0x2A || !isWordChar(at(i - 1)))
                if opens, let close = closingDelimiter(c, run: run, from: i + run, end: end) {
                    let kinds: [LiveMarkdown.Kind] = run == 1 ? [.italic] : run == 2 ? [.bold] : [.bold, .italic]
                    for kind in kinds { add(i + run, close - i - run, kind) }
                    add(i, run, .marker)
                    add(close, run, .marker)
                    if depth < 2 { scanInline(from: i + run, to: close, depth: depth + 1) }
                    i = close + run
                } else {
                    while i < end, chars[i] == c { i += 1 }
                }
                continue
            case 0x7E where at(i + 1) == 0x7E: // ~~
                if !isSpace(at(i + 2)), let close = find([0x7E, 0x7E], from: i + 2, limit: end), close > i + 2 {
                    add(i + 2, close - i - 2, .strike)
                    add(i, 2, .marker)
                    add(close, 2, .marker)
                    if depth < 2 { scanInline(from: i + 2, to: close, depth: depth + 1) }
                    i = close + 2
                } else {
                    i += 2
                }
                continue
            case 0x23: // #tag (stesse regole di NoteParser)
                if let tagEnd = tagEnd(at: i, end: end) {
                    add(i, tagEnd - i, .tag)
                    i = tagEnd
                    continue
                }
            default:
                break
            }
            i += 1
        }
    }

    /// Chiusura con lo stesso numero di delimitatori, non preceduta da spazio.
    private func closingDelimiter(_ c: unichar, run: Int, from start: Int, end: Int) -> Int? {
        var j = start
        while j < end {
            if chars[j] == 0x5C { j += 2; continue }
            if chars[j] == 0x60 { // salta il codice inline
                var k = j + 1
                while k < end, chars[k] != 0x60 { k += 1 }
                j = k + 1
                continue
            }
            if chars[j] == c {
                var other = 0
                while j + other < end, chars[j + other] == c { other += 1 }
                if other >= run, j > start, !isSpace(chars[j - 1]), c == 0x2A || !isWordChar(at(j + other)) {
                    return j + (other - run)
                }
                j += other
                continue
            }
            j += 1
        }
        return nil
    }

    private func tagEnd(at i: Int, end: Int) -> Int? {
        let previous = at(i - 1)
        if i > 0 {
            let forbidden: Set<unichar> = [0x5F, 0x23, 0x2F, 0x26, 0x28, 0x5B, 0x5D, 0x22, 0x27, 0x3D]
            if forbidden.contains(previous) || isWordChar(previous) { return nil }
        }
        var j = i + 1
        var hasNonDigit = false
        while j < end {
            let ch = chars[j]
            if isWordChar(ch) || ch == 0x2D || ch == 0x2F {
                if !(0x30...0x39).contains(ch) && ch != 0x2F { hasNonDigit = true }
                j += 1
            } else {
                break
            }
        }
        while j > i + 1, chars[j - 1] == 0x2F { j -= 1 }
        return j > i + 1 && hasNonDigit ? j : nil
    }
}
