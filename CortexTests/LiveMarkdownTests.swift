import AppKit
import SwiftUI
import Testing
@testable import Cortex

/// Parser della modalità Live: intervalli per riga e blocchi multi-riga.
struct LiveMarkdownParserTests {
    private func spans(_ line: String, context: LiveMarkdown.Blocks.LineContext = .normal) -> [LiveMarkdown.Span] {
        let ns = line as NSString
        return LiveMarkdown.spans(in: ns, line: NSRange(location: 0, length: ns.length), context: context)
    }

    private func texts(_ line: String, _ match: (LiveMarkdown.Kind) -> Bool) -> [String] {
        spans(line).filter { match($0.kind) }.map { (line as NSString).substring(with: $0.range) }
    }

    private func markers(_ line: String) -> [String] { texts(line) { $0 == .marker } }

    @Test func headingsHideOnlyTheHashes() {
        let line = "## Piano **forte**"
        #expect(texts(line) { $0 == .heading(level: 2) } == [line])
        #expect(markers(line) == ["## ", "**", "**"])
        #expect(texts(line) { $0 == .bold } == ["forte"])
        #expect(spans("#tag non titolo").allSatisfy { if case .heading = $0.kind { false } else { true } })
        #expect(texts("####### sette") { if case .heading = $0 { true } else { false } }.isEmpty)
    }

    @Test func inlineEmphasisCodeAndStrike() {
        let line = "a *cors* e __gras__ e ~~via~~ e `co*de*` e ***tutto***"
        #expect(texts(line) { $0 == .italic } == ["cors", "tutto"])
        #expect(texts(line) { $0 == .bold } == ["gras", "tutto"])
        #expect(texts(line) { $0 == .strike } == ["via"])
        #expect(texts(line) { $0 == .inlineCode } == ["`co*de*`"])
        #expect(markers(line) == ["*", "*", "__", "__", "~~", "~~", "`", "`", "***", "***"])
        // Spazi e parole: niente enfasi.
        #expect(texts("2 * 3 * 4 e snake_case_nome") { $0 == .italic }.isEmpty)
    }

    @Test func wikilinksLinksAndTags() {
        let line = "Vedi [[Architettura|arch]] e [[Piano#Fasi]] e [sito](https://example.com) #roadmap C# #12"
        #expect(texts(line) { if case .wikilink = $0 { true } else { false } } == ["arch", "Piano#Fasi"])
        #expect(spans(line).compactMap { if case .wikilink(let target) = $0.kind { target } else { nil } } == ["Architettura", "Piano"])
        #expect(texts(line) { if case .link = $0 { true } else { false } } == ["sito"])
        #expect(spans(line).contains { $0.kind == .link(url: "https://example.com") })
        #expect(texts(line) { $0 == .tag } == ["#roadmap"])
        #expect(markers(line) == ["[[Architettura|", "]]", "[[", "]]", "[", "](https://example.com)"])
        // Dentro il codice inline niente wikilink né tag.
        #expect(texts("`[[no]] #no`") { $0 == .tag || $0 == .wikilink(target: "no") }.isEmpty)
    }

    @Test func listsTasksQuotesAndRules() {
        #expect(texts("- voce") { $0 == .bullet } == ["-"])
        #expect(spans("- voce").contains { $0.kind == .indent(2) })
        let task = "  - [ ] da fare"
        #expect(texts(task) { if case .task(false, _) = $0 { true } else { false } } == ["[ ]"])
        #expect(spans(task).contains { $0.kind == .task(checked: false, toggle: 5) })
        #expect(markers(task) == ["- "])
        #expect(texts("- [x] fatto") { $0 == .taskDone } == ["fatto"])
        #expect(texts("12. dodici") { $0 == .orderedMarker } == ["12."])
        #expect(texts("> citazione **forte**") { $0 == .quote } == ["> citazione **forte**"])
        #expect(markers("> citazione **forte**") == ["> ", "**", "**"])
        #expect(texts("---") { $0 == .rule } == ["---"])
        #expect(texts("* * *") { $0 == .rule } == ["* * *"])
        #expect(texts("--- no") { $0 == .rule }.isEmpty)
    }

    @Test func blocksFindFrontmatterAndFences() {
        let text = "---\r\ntitle: x\r\n---\r\n# T\n```swift\nlet a = \"#no\"\n```\ntesto\n~~~\naperto" as NSString
        let blocks = LiveMarkdown.blocks(in: text)
        #expect(blocks.frontmatter.map(text.substring(with:)) == "---\r\ntitle: x\r\n---\r\n")
        #expect(blocks.codeBlocks.map(text.substring(with:)) == ["```swift\nlet a = \"#no\"\n```\n", "~~~\naperto"])
        #expect(blocks.fenceLines.map(text.substring(with:)) == ["```swift\n", "```\n", "~~~\n"])
        #expect(blocks.context(ofLineAt: text.range(of: "let a").location) == .code)
        #expect(blocks.context(ofLineAt: text.range(of: "testo").location) == .normal)
        #expect(blocks.context(ofLineAt: text.range(of: "title").location) == .frontmatter)
        // Un «---» iniziale senza chiusura non è frontmatter.
        #expect(LiveMarkdown.blocks(in: "---\nniente chiusura" as NSString).frontmatter == nil)
    }

    @Test func taskToggleChangesOneCharacter() {
        let text = "- [ ] a\n- [x] b" as NSString
        #expect(LiveMarkdown.taskToggle(in: text, at: 3)?.range == NSRange(location: 3, length: 1))
        #expect(LiveMarkdown.taskToggle(in: text, at: 3)?.replacement == "x")
        #expect(LiveMarkdown.taskToggle(in: text, at: 11)?.replacement == " ")
        #expect(LiveMarkdown.taskToggle(in: text, at: 0) == nil)
    }
}

@MainActor
struct EditorModeTests {
    @Test func cyclesAndRemembersTheMode() throws {
        let suite = "cortex-tests-mode-\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }

        let model = NoteEditorModel(defaults: defaults)
        #expect(model.mode == .live)
        model.toggleMode()
        #expect(model.mode == .source)
        model.toggleMode()
        #expect(model.mode == .read)
        model.toggleMode()
        #expect(model.mode == .live)
        model.mode = .source
        #expect(NoteEditorModel(defaults: defaults).mode == .source)
        // Senza UserDefaults (test) non si ricorda nulla.
        #expect(NoteEditorModel().mode == .live)
        #expect(NoteEditorModel.Mode.allCases.map(\.title) == ["Live", "Sorgente", "Lettura"])
    }
}

/// Styler: attributi, marcatori nascosti o visibili, restyling incrementale.
@MainActor
struct LiveMarkdownStylerTests {
    private func styled(_ text: String, reveal: NSRange? = nil) -> (NSMutableAttributedString, LiveMarkdownStyler) {
        let theme = LiveTheme(palette: EditorPalette())
        let styler = LiveMarkdownStyler(theme: theme)
        let string = NSMutableAttributedString(string: text, attributes: theme.base)
        styler.styleAll(string)
        if let reveal { styler.reveal(selection: reveal, in: string) }
        return (string, styler)
    }

    private func font(_ string: NSAttributedString, at index: Int) -> NSFont? {
        string.attribute(.font, at: index, effectiveRange: nil) as? NSFont
    }

    private func isHidden(_ string: NSAttributedString, at index: Int) -> Bool {
        (font(string, at: index)?.pointSize ?? 99) < 1
            && (string.attribute(.foregroundColor, at: index, effectiveRange: nil) as? NSColor) == .clear
    }

    @Test func markersAreHiddenExceptOnTheCursorLine() {
        let text = "# Titolo\n**grassetto** e [[Nota]]\n`codice` #tag"
        let (string, _) = styled(text)
        #expect(string.string == text)
        #expect(isHidden(string, at: 0))        // «#»
        #expect(!isHidden(string, at: 2))       // «T»
        #expect((font(string, at: 2)?.pointSize ?? 0) > LiveTheme(palette: EditorPalette()).body.pointSize)
        let bold = (text as NSString).range(of: "grassetto")
        #expect(isHidden(string, at: bold.location - 1))
        #expect(font(string, at: bold.location).map { NSFontManager.shared.traits(of: $0).contains(.boldFontMask) } == true)
        let wiki = (text as NSString).range(of: "Nota")
        #expect(isHidden(string, at: wiki.location - 1))
        #expect(string.attribute(.liveWikilink, at: wiki.location, effectiveRange: nil) as? String == "Nota")
        let code = (text as NSString).range(of: "codice")
        #expect(font(string, at: code.location)?.isFixedPitch == true)
        #expect(isHidden(string, at: code.location - 1))
        let tag = (text as NSString).range(of: "#tag")
        #expect(!isHidden(string, at: tag.location))
        #expect((string.attribute(.liveDecoration, at: tag.location, effectiveRange: nil) as? LiveDecoration)?.kind == .chip)

        // Cursore sulla seconda riga: lì la sintassi è visibile (attenuata), altrove no.
        let (revealed, _) = styled(text, reveal: NSRange(location: bold.location, length: 0))
        #expect(!isHidden(revealed, at: bold.location - 1))
        #expect(!isHidden(revealed, at: wiki.location - 1))
        #expect(isHidden(revealed, at: 0))
        #expect(revealed.string == text)
    }

    @Test func tasksAndBulletsAreDecorationsOnly() {
        let text = "- [ ] uno\n- due"
        let (string, _) = styled(text)
        #expect((string.attribute(.liveTask, at: 2, effectiveRange: nil) as? NSNumber)?.intValue == 3)
        #expect((string.attribute(.liveDecoration, at: 2, effectiveRange: nil) as? LiveDecoration)?.kind == .checkbox)
        #expect((string.attribute(.liveDecoration, at: 10, effectiveRange: nil) as? LiveDecoration)?.kind == .bullet)
        #expect(string.string == text)
    }

    @Test func codeBlockAndFrontmatterAreMonospaced() {
        let text = "---\ntags: [a]\n---\n```\n# non titolo\n```\n# titolo"
        let (string, _) = styled(text)
        let inside = (text as NSString).range(of: "# non").location
        #expect(font(string, at: inside)?.isFixedPitch == true)
        #expect(!isHidden(string, at: inside))
        #expect(font(string, at: 5)?.isFixedPitch == true)
        let heading = (text as NSString).range(of: "# titolo").location
        #expect(isHidden(string, at: heading))
    }

    @Test func editRestylesOnlyTheEditedParagraph() {
        let lines = (0..<200).map { "Riga \($0) con **grassetto** e [[link]]" }
        let text = lines.joined(separator: "\n")
        let (string, styler) = styled(text)
        let target = (text as NSString).range(of: "Riga 100 ")
        string.replaceCharacters(in: NSRange(location: target.location + 5, length: 0), with: "X")
        let restyled = styler.textDidChange(string, editedRange: NSRange(location: target.location + 5, length: 1), changeInLength: 1)
        let paragraph = (string.string as NSString).paragraphRange(for: NSRange(location: target.location, length: 0))
        #expect(restyled == [paragraph])
        #expect(styler.blocks.codeBlocks.isEmpty)
    }

    @Test func openingAFenceRestylesTheBlockItChanges() {
        let text = "uno\n\ndue **x**\ntre\n```\ncodice\n```\nfine"
        let (string, styler) = styled(text)
        // Un nuovo recinto prima di «due»: «due» e «tre» diventano codice, il resto si riallinea.
        string.replaceCharacters(in: NSRange(location: 4, length: 0), with: "```")
        let restyled = styler.textDidChange(string, editedRange: NSRange(location: 4, length: 3), changeInLength: 3)
        let new = string.string as NSString
        #expect(restyled.count == 1)
        #expect(NSLocationInRange(new.range(of: "due").location, restyled[0]))
        #expect(styler.blocks.context(ofLineAt: new.range(of: "due").location) == .code)
        #expect(font(string, at: new.range(of: "due").location)?.isFixedPitch == true)
        // «uno» è prima della modifica e fuori dal blocco: non viene toccato.
        #expect(!NSLocationInRange(0, restyled[0]))
    }

    @Test func movingTheCursorRestylesOnlyOldAndNewParagraphs() {
        let text = (0..<50).map { "**riga \($0)**" }.joined(separator: "\n")
        let (string, styler) = styled(text, reveal: NSRange(location: 0, length: 0))
        let ns = text as NSString
        let target = ns.range(of: "riga 30").location
        let restyled = styler.reveal(selection: NSRange(location: target, length: 0), in: string)
        #expect(Set(restyled) == [ns.paragraphRange(for: NSRange(location: 0, length: 0)), ns.paragraphRange(for: NSRange(location: target, length: 0))])
        // Stessa riga: niente da fare.
        #expect(styler.reveal(selection: NSRange(location: target + 2, length: 0), in: string).isEmpty)
    }
}

/// L'editor vero (NSTextView TextKit 1) in una finestra.
@MainActor
@Suite(.serialized)
struct LiveEditorViewTests {
    private func pump(_ host: NSView, timeout: Duration = .milliseconds(250)) async {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            await settle()
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .milliseconds(15))
        }
    }

    private func editor(in view: NSView) -> LiveTextView? {
        if let textView = view as? LiveTextView { return textView }
        for subview in view.subviews {
            if let found = editor(in: subview) { return found }
        }
        return nil
    }

    private func makeWindow(_ view: NSView) -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.orderFrontRegardless()
        return window
    }

    @Test func storageStringIsAlwaysTheFileContent() async throws {
        let temp = try TemporaryDirectory()
        let before = try TrickyNotes.make(in: temp)
        let extra: [String: Data] = [
            "crlf.md": Data("---\r\ntitle: CRLF\r\n---\r\n# Titolo\r\n- [ ] casella\r\n> citazione\r\n```\r\ncodice\r\n```".utf8),
            "emoji.md": Data("# 🚀 Razzo **👩‍💻 dev** [[Nota|🙂]] #tag-é\n\n---\nfine senza a capo".utf8),
        ]
        var snapshots = before
        for (name, data) in extra {
            let url = temp.url.appendingPathComponent(name)
            try data.write(to: url)
            snapshots[name] = try FileSnapshot(url)
        }
        for name in snapshots.keys.sorted() {
            let url = temp.url.appendingPathComponent(name)
            let document = NoteDocument(url: url, relativePath: name, projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
            document.load()
            let host = NSHostingView(rootView: MarkdownEditorView(document: document, style: .live))
            let window = makeWindow(host)
            await pump(host)
            let textView = try #require(editor(in: host))
            window.makeFirstResponder(textView)
            #expect(textView.string == document.text, "\(name)")
            // Passare in Sorgente e tornare in Live cambia solo gli attributi.
            host.rootView = MarkdownEditorView(document: document, style: .source)
            await pump(host)
            #expect(textView.string == document.text, "\(name)")
            host.rootView = MarkdownEditorView(document: document, style: .live)
            textView.setSelectedRange(NSRange(location: (textView.string as NSString).length, length: 0))
            await pump(host)
            #expect(textView.string == document.text, "\(name)")
            #expect(!document.hasUnsavedChanges, "\(name)")
            #expect(document.close() == .saved)
            window.orderOut(nil)
            #expect(try FileSnapshot(url) == snapshots[name], "\(name) è stato riscritto")
        }
    }

    @Test func clickingACheckboxChangesExactlyOneCharacter() async throws {
        let temp = try TemporaryDirectory()
        let original = "# Lista\n\n- [ ] latte\n- [x] pane\n"
        let url = try temp.write("Lista.md", original)
        let clock = ManualClock()
        let document = NoteDocument(url: url, relativePath: "Lista.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: clock))
        document.load()
        let host = NSHostingView(rootView: MarkdownEditorView(document: document))
        let window = makeWindow(host)
        defer { window.orderOut(nil) }
        await pump(host)
        let textView = try #require(editor(in: host))
        let coordinator = try #require(textView.actions as? MarkdownEditorView.Coordinator)
        let box = (original as NSString).range(of: "[ ]").location + 1

        // Il clic sul glifo della casella arriva all'azione con l'indice giusto.
        let glyphs = try #require(textView.layoutManager).glyphRange(forCharacterRange: NSRange(location: box, length: 1), actualCharacterRange: nil)
        var rect = try #require(textView.layoutManager).boundingRect(forGlyphRange: glyphs, in: try #require(textView.textContainer))
        rect = rect.offsetBy(dx: textView.textContainerOrigin.x, dy: textView.textContainerOrigin.y)
        #expect(textView.characterIndex(at: NSPoint(x: rect.midX, y: rect.midY)).map { (textView.textStorage?.attribute(.liveTask, at: $0, effectiveRange: nil) as? NSNumber)?.intValue } == box)

        coordinator.toggleTask(at: box)
        let after = textView.string
        #expect(after == original.replacingOccurrences(of: "- [ ] latte", with: "- [x] latte"))
        #expect(zip(after.utf16, original.utf16).filter { $0 != $1 }.count == 1)
        #expect(after.utf16.count == original.utf16.count)
        #expect(document.saveState == .modified)
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()
        #expect(try String(contentsOf: url, encoding: .utf8) == after)
        // Ed è annullabile come un tasto.
        textView.undoManager?.undo()
        #expect(textView.string == original)
        #expect(document.close() == .saved)
    }

    @Test func commandClickOpensWikilinksAndExternalLinks() async throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("Nota.md", "Vedi [[Altra nota]] e [sito](https://example.com)")
        let document = NoteDocument(url: url, relativePath: "Nota.md", projectID: UUID())
        document.load()
        var opened: [LiveLinkTarget] = []
        let host = NSHostingView(rootView: MarkdownEditorView(document: document, onOpenLink: { opened.append($0) }))
        let window = makeWindow(host)
        defer { window.orderOut(nil) }
        await pump(host)
        let textView = try #require(editor(in: host))
        let text = textView.string as NSString
        for word in ["Altra", "sito"] {
            let index = text.range(of: word).location
            let layoutManager = try #require(textView.layoutManager)
            let glyphs = layoutManager.glyphRange(forCharacterRange: NSRange(location: index, length: 1), actualCharacterRange: nil)
            let rect = layoutManager.boundingRect(forGlyphRange: glyphs, in: try #require(textView.textContainer))
                .offsetBy(dx: textView.textContainerOrigin.x, dy: textView.textContainerOrigin.y)
            let point = textView.convert(NSPoint(x: rect.midX, y: rect.midY), to: nil)
            let event = try #require(NSEvent.mouseEvent(
                with: .leftMouseDown, location: point, modifierFlags: .command, timestamp: 0,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
            ))
            textView.mouseDown(with: event)
        }
        #expect(opened == [.wikilink("Altra nota"), .url("https://example.com")])
        #expect(document.close() == .saved)
        #expect(try String(contentsOf: url, encoding: .utf8) == "Vedi [[Altra nota]] e [sito](https://example.com)")
    }
}

/// Note grandi: tempo di styling iniziale e per singola modifica su ~2 MB.
@MainActor
@Suite(.serialized)
struct LiveMarkdownBenchmarkTests {
    static func bigNote(bytes: Int = 2_000_000) -> String {
        let block = """
        ## Sezione con **grassetto** e *corsivo*

        Paragrafo con [[Wikilink|alias]], un #tag, `codice inline` e un [link](https://example.com) per vedere.
        - voce di elenco con ~~barrato~~
        - [ ] casella da fare
        - [x] casella fatta
        > citazione con **enfasi**
        1. primo
        ```swift
        let x = "# non è un titolo"
        ```
        ---

        """
        var text = "---\ntitle: Grande\ntags: [bench]\n---\n"
        text.reserveCapacity(bytes + block.utf8.count)
        while text.utf8.count < bytes { text += block }
        return text
    }

    @Test func twoMegabyteNoteStylesFastEnough() async throws {
        let text = Self.bigNote()
        let clock = ContinuousClock()
        let theme = LiveTheme(palette: EditorPalette())
        let styler = LiveMarkdownStyler(theme: theme)
        let string = NSMutableAttributedString(string: text, attributes: theme.base)
        let initial = clock.measure { styler.styleAll(string, hasBaseAttributes: true) }
        #expect(string.string == text)
        let ns = text as NSString
        let blocksTime = clock.measure { _ = LiveMarkdown.blocks(in: ns) }
        let blocks = LiveMarkdown.blocks(in: ns)
        let spansTime = clock.measure {
            ns.enumerateSubstrings(in: NSRange(location: 0, length: ns.length), options: [.byParagraphs, .substringNotRequired]) { _, range, _, _ in
                _ = LiveMarkdown.spans(in: ns, line: range, context: blocks.context(ofLineAt: range.location))
            }
        }
        print("BENCHMARK parti: blocchi \(blocksTime), spans \(spansTime)")

        // Nell'editor vero: storage + layout manager TextKit 1, modifica da tastiera a metà.
        let temp = try TemporaryDirectory()
        let url = try temp.write("Grande.md", text)
        let document = NoteDocument(url: url, relativePath: "Grande.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        let load = clock.measure { document.load() }
        let host = NSHostingView(rootView: MarkdownEditorView(document: document))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 600), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let open = clock.measure {
            window.contentView = host
            window.orderFrontRegardless()
            host.layoutSubtreeIfNeeded()
            window.displayIfNeeded()
        }
        await settle()
        let textView = try #require({ () -> LiveTextView? in
            func find(_ view: NSView) -> LiveTextView? {
                if let textView = view as? LiveTextView { return textView }
                return view.subviews.lazy.compactMap(find).first
            }
            return find(host)
        }())
        window.makeFirstResponder(textView)
        let middle = (textView.string as NSString).range(of: "Paragrafo", range: NSRange(location: text.utf16.count / 2, length: 10_000)).location
        textView.setSelectedRange(NSRange(location: middle, length: 0))
        textView.scrollRangeToVisible(textView.selectedRange())
        var edits: [Duration] = []
        for _ in 0..<20 {
            edits.append(clock.measure {
                textView.insertText("x", replacementRange: textView.selectedRange())
                textView.displayIfNeeded()
            })
        }
        let fence = clock.measure {
            textView.insertText("\n```\n", replacementRange: textView.selectedRange())
            textView.displayIfNeeded()
        }
        let move = clock.measure {
            textView.setSelectedRange(NSRange(location: 100, length: 0))
            textView.displayIfNeeded()
        }
        let sortedEdits = edits.sorted()
        let median = sortedEdits[sortedEdits.count / 2]
        let worst = sortedEdits.last ?? .zero
        print("BENCHMARK 2MB: \(text.utf8.count) byte, styling iniziale \(initial), lettura \(load), apertura editor \(open), modifica mediana \(median), peggiore \(worst), recinto nuovo \(fence), spostamento cursore \(move)")
        #expect(initial < .seconds(4))
        #expect(median < .milliseconds(50))
        #expect(textView.string.utf16.count == text.utf16.count + 25)
        _ = document.close()
        let teardown = clock.measure {
            window.contentView = nil
            window.orderOut(nil)
        }
        print("BENCHMARK smontaggio \(teardown)")
    }
}
