import AppKit
import SwiftUI
import Testing
@testable import Cortex

/// Regressioni dalla revisione avversariale del round 5 (conflitti, rinomina, Live).
@MainActor
@Suite(.serialized)
struct Round5ReviewTests {
    private func pump(_ host: NSView, timeout: Duration = .milliseconds(200)) async {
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

    /// Clic vero (mouseDown) sul glifo del carattere `index`.
    private func click(_ textView: LiveTextView, at index: Int, window: NSWindow) throws {
        let layoutManager = try #require(textView.layoutManager)
        let glyphs = layoutManager.glyphRange(forCharacterRange: NSRange(location: index, length: 1), actualCharacterRange: nil)
        let rect = layoutManager.boundingRect(forGlyphRange: glyphs, in: try #require(textView.textContainer))
            .offsetBy(dx: textView.textContainerOrigin.x, dy: textView.textContainerOrigin.y)
        let point = textView.convert(NSPoint(x: rect.midX, y: rect.midY), to: nil)
        let event = try #require(NSEvent.mouseEvent(
            with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        textView.mouseDown(with: event)
    }

    /// L'indice della casella era salvato nell'attributo al momento dello stile: una modifica in
    /// un paragrafo precedente (che ristilizza solo quel paragrafo) lo lasciava vecchio, e il clic
    /// cambiava il carattere sbagliato («- [ ]» → «-x[ ]»).
    @Test func checkboxClickAfterAnEditAboveTogglesTheRightBox() async throws {
        let temp = try TemporaryDirectory()
        let original = "# Lista\n\n- [ ] latte\n- [ ] pane\n"
        let url = try temp.write("Lista.md", original)
        let document = NoteDocument(url: url, relativePath: "Lista.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        document.load()
        let host = NSHostingView(rootView: MarkdownEditorView(document: document))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }
        await pump(host)
        let textView = try #require(editor(in: host))

        // Due caratteri nel titolo, senza focus (nessuna riga rivelata).
        textView.insertText("ab", replacementRange: NSRange(location: 7, length: 0))
        let edited = "# Listaab\n\n- [ ] latte\n- [ ] pane\n"
        #expect(textView.string == edited)
        await pump(host, timeout: .milliseconds(60))

        let box = (edited as NSString).range(of: "[ ] pane").location + 1
        try click(textView, at: box, window: window)
        #expect(textView.string == "# Listaab\n\n- [ ] latte\n- [x] pane\n")
        #expect(document.close() == .saved)
    }

    /// Anche un indice vecchio passato direttamente non deve mai cambiare un carattere fuori da una casella.
    @Test func taskToggleRefusesIndicesOutsideABox() {
        let text = "- [ ] latte" as NSString
        #expect(LiveMarkdown.taskToggle(in: text, at: 1) == nil) // lo spazio dopo «-»
        #expect(LiveMarkdown.taskToggle(in: text, at: 3)?.replacement == "x")
        #expect(LiveMarkdown.taskToggle(in: "[x]" as NSString, at: 1)?.replacement == " ")
        #expect(LiveMarkdown.taskToggle(in: "a b" as NSString, at: 1) == nil)
    }

    /// Le righe rivelate appartenevano al testo vecchio: dopo una sostituzione completa (ricarica
    /// da disco più corta) una riga restava con la sintassi visibile anche fuori dalla selezione.
    @Test func replacingTheTextDoesNotLeaveStaleRevealedLines() {
        let theme = LiveTheme(palette: EditorPalette())
        let styler = LiveMarkdownStyler(theme: theme)
        let long = NSMutableAttributedString(string: "# Uno\n\nparagrafo lungo **molto** lungo, con altro testo ancora\n", attributes: theme.base)
        styler.styleAll(long)
        styler.reveal(selection: NSRange(location: 10, length: 0), in: long)

        // Ricarica: testo nuovo, più corto, con un grassetto dove prima c'era la riga rivelata.
        let short = NSMutableAttributedString(string: "# Uno\n\n**b** fine", attributes: theme.base)
        styler.styleAll(short, hasBaseAttributes: true)
        styler.reveal(selection: NSRange(location: 0, length: 0), in: short)
        let marker = (short.string as NSString).range(of: "**").location
        let font = short.attribute(.font, at: marker, effectiveRange: nil) as? NSFont
        #expect((font?.pointSize ?? 99) < 1, "il marcatore «**» fuori dalla selezione deve restare nascosto")
    }
}
