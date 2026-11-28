import AppKit
import SwiftUI
import Testing
@testable import Cortex

/// Salvare dopo una modifica in mezzo cambia solo i byte modificati: newline finale, fine riga
/// CRLF/LF/CR e BOM restano esattamente com'erano.
@MainActor
@Suite(.serialized)
struct ByteRoundTripTests {
    /// File con la parola «MEZZO» in mezzo, da sostituire con «centro».
    static let cases: [(name: String, data: Data)] = [
        ("lf-finale.md", Data("# Titolo\n\nprima MEZZO riga\nultima riga\n".utf8)),
        ("crlf-finale.md", Data("# Titolo\n\nprima MEZZO riga\nultima riga\r\n".utf8)),
        ("senza-finale.md", Data("# Titolo\n\nprima MEZZO riga\nultima riga".utf8)),
        ("crlf-ovunque.md", Data("# Titolo\r\n\r\nprima MEZZO riga\r\nultima riga\r\n".utf8)),
        ("crlf-senza-finale.md", Data("# Titolo\r\n\r\nprima MEZZO riga\r\nultima riga".utf8)),
        ("bom.md", NoteFileService.utf8BOM + Data("# Titolo\r\n\r\nprima MEZZO riga\r\nultima riga\r\n".utf8)),
        ("bom-lf-senza-finale.md", NoteFileService.utf8BOM + Data("# Titolo\n\nprima MEZZO riga\nultima riga".utf8)),
        ("cr.md", Data("# Titolo\r\rprima MEZZO riga\rultima riga\r".utf8)),
        ("doppio-finale.md", Data("# Titolo\n\nprima MEZZO riga\n\n\n".utf8)),
        ("emoji-nfd.md", Data("# 🚀 e\u{301}\n\nprima MEZZO riga 👩‍👩‍👧\n".utf8)),
    ]

    /// I byte attesi: solo «MEZZO» → «centro».
    static func expected(_ data: Data) -> Data {
        let mezzo = Data("MEZZO".utf8)
        let range = data.firstRange(of: mezzo)!
        var result = data
        result.replaceSubrange(range, with: Data("centro".utf8))
        return result
    }

    private func pump(_ host: NSView, timeout: Duration = .milliseconds(150)) async {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            await settle()
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .milliseconds(15))
        }
    }

    private func textView(in view: NSView) -> NSTextView? {
        if let textView = view as? NSTextView { return textView }
        for subview in view.subviews {
            if let found = textView(in: subview) { return found }
        }
        return nil
    }

    @Test(arguments: [EditorStyle.live, .source])
    func editingAWordInTheMiddleChangesOnlyThoseBytes(style: EditorStyle) async throws {
        let temp = try TemporaryDirectory()
        for (name, data) in Self.cases {
            let url = temp.url.appendingPathComponent(name)
            try data.write(to: url)
            let clock = ManualClock()
            let document = NoteDocument(url: url, relativePath: name, projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: clock))
            document.load()
            let host = NSHostingView(rootView: MarkdownEditorView(document: document, style: style))
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = host
            window.orderFrontRegardless()
            defer { window.orderOut(nil) }
            await pump(host)
            let textView = try #require(textView(in: host))
            window.makeFirstResponder(textView)

            let word = (textView.string as NSString).range(of: "MEZZO")
            #expect(word.location != NSNotFound, "\(name)")
            // Selezione e digitazione come farebbe l'utente.
            textView.setSelectedRange(word)
            for character in "centro" {
                let key = String(character)
                let event = try #require(NSEvent.keyEvent(
                    with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                    windowNumber: window.windowNumber, context: nil,
                    characters: key, charactersIgnoringModifiers: key, isARepeat: false, keyCode: 0
                ))
                textView.keyDown(with: event)
            }
            #expect((textView.string as NSString).range(of: "centro").location == word.location, "\(name): digitazione")
            await pump(host, timeout: .milliseconds(100))
            #expect(document.saveState == .modified, "\(name)")
            clock.advance(by: .seconds(1))
            await document.waitForAutosave()
            #expect(try Data(contentsOf: url) == Self.expected(data), "\(name): autosalvataggio")

            // Salvataggio manuale dopo un'altra modifica tolta a mano: nessun cambio.
            let end = (textView.string as NSString).length
            textView.insertText("x", replacementRange: NSRange(location: end, length: 0))
            textView.insertText("", replacementRange: NSRange(location: end, length: 1))
            #expect(document.save(), "\(name)")
            #expect(try Data(contentsOf: url) == Self.expected(data), "\(name): salvataggio manuale")
            #expect(document.close() == .saved)
            #expect(try Data(contentsOf: url) == Self.expected(data), "\(name): chiusura")
        }
    }

    @Test func openingWithoutEditingNeverWrites() async throws {
        let temp = try TemporaryDirectory()
        for (name, data) in Self.cases {
            let url = temp.url.appendingPathComponent(name)
            try data.write(to: url)
            // mtime nel passato: una riscrittura lo porterebbe ad adesso.
            let past = Date(timeIntervalSinceNow: -3600)
            try FileManager.default.setAttributes([.modificationDate: past], ofItemAtPath: url.path)
            let before = try FileSnapshot(url)
            let clock = ManualClock()
            let document = NoteDocument(url: url, relativePath: name, projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: clock))
            document.load()
            for style in [EditorStyle.live, .source] {
                let host = NSHostingView(rootView: MarkdownEditorView(document: document, style: style))
                let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 600, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
                window.isReleasedWhenClosed = false
                window.contentView = host
                window.orderFrontRegardless()
                await pump(host)
                if let textView = textView(in: host) {
                    window.makeFirstResponder(textView)
                    textView.moveToEndOfDocument(nil)
                    textView.moveToBeginningOfDocument(nil)
                }
                await pump(host, timeout: .milliseconds(100))
                window.orderOut(nil)
            }
            clock.advance(by: .seconds(1))
            await document.waitForAutosave()
            #expect(document.save())
            #expect(document.close() == .saved)
            #expect(try FileSnapshot(url) == before, "\(name) è stato riscritto")
        }
    }

    /// Il percorso completo dell'app: dettaglio nota, modello editor, FSEvents veri, autosalvataggio
    /// reale, passaggi fra Live, Sorgente e Lettura, ricarica dopo una modifica esterna.
    @Test func fullAppPathKeepsUntouchedBytes() async throws {
        let temp = try TemporaryDirectory()
        for (name, data) in Self.cases {
            try data.write(to: temp.url.appendingPathComponent(name))
        }
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let navigation = NavigationModel()
        let editor = NoteEditorModel()
        let monitor = ProjectFileMonitor()
        monitor.watch(project, knowledge: knowledge, editor: editor)
        defer { monitor.stop() }

        func detail(_ name: String) throws -> AnyView {
            let note = try #require(knowledge.note(id: name, in: project.id))
            return AnyView(NoteDetailView(note: note, project: project).environment(knowledge).environment(navigation).environment(editor))
        }
        let host = NSHostingView(rootView: AnyView(Text("vuota")))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }

        for (name, data) in Self.cases {
            let url = temp.url.appendingPathComponent(name)
            host.rootView = try detail(name)
            editor.mode = .live
            await pump(host, timeout: .milliseconds(400))
            let textView = try #require(textView(in: host), "\(name)")
            window.makeFirstResponder(textView)
            let word = (textView.string as NSString).range(of: "MEZZO")
            textView.setSelectedRange(word)
            for character in "centro" {
                let key = String(character)
                textView.keyDown(with: try #require(NSEvent.keyEvent(
                    with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                    windowNumber: window.windowNumber, context: nil,
                    characters: key, charactersIgnoringModifiers: key, isARepeat: false, keyCode: 0
                )))
            }
            // Autosalvataggio reale (1 s) ed evento FSEvents della nostra scrittura.
            await pump(host, timeout: .milliseconds(1_900))
            #expect(try Data(contentsOf: url) == Self.expected(data), "\(name): autosalvataggio")
            for mode in [NoteEditorModel.Mode.source, .read, .live] {
                editor.mode = mode
                await pump(host, timeout: .milliseconds(150))
            }
            editor.saveNow()
            #expect(try Data(contentsOf: url) == Self.expected(data), "\(name): cambio modalità")
        }
        host.rootView = AnyView(Text("chiusa"))
        await pump(host)
        editor.close()
        for (name, data) in Self.cases {
            #expect(try Data(contentsOf: temp.url.appendingPathComponent(name)) == Self.expected(data), "\(name): chiusura")
        }
    }
}

/// Difetti di byte trovati cercando la causa: confronto canonico e BOM nelle copie.
@MainActor
struct ByteFidelityTests {
    @Test func normalizationOnlyEditIsSaved() throws {
        let temp = try TemporaryDirectory()
        let url = temp.url.appendingPathComponent("nfd.md")
        try Data("caffe\u{301}\n".utf8).write(to: url)
        let document = NoteDocument(url: url, relativePath: "nfd.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        document.load()
        let buffer = FakeBuffer()
        _ = document.attach(buffer)
        buffer.text = document.text
        // L'utente riscrive «é» precomposta: per Swift le due stringhe sono «uguali».
        buffer.text = "caff\u{E9}\n"
        document.markEdited()
        #expect(document.hasUnsavedChanges)
        #expect(document.save())
        #expect(try Data(contentsOf: url) == Data("caff\u{E9}\n".utf8))
        #expect(!document.hasUnsavedChanges)
    }

    @Test func copiesKeepBOMLineEndingsAndFinalNewline() throws {
        let temp = try TemporaryDirectory()
        let url = temp.url.appendingPathComponent("bom.md")
        let original = NoteFileService.utf8BOM + Data("# Con BOM\r\nriga\r\nfine".utf8)
        try original.write(to: url)
        let document = NoteDocument(url: url, relativePath: "bom.md", projectID: UUID(), projectRoot: temp.url, autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        document.load()
        document.edit(document.text + "!")
        // Conflitto: l'utente sceglie «Salva come copia».
        try Data("esterno".utf8).write(to: url)
        #expect(!document.save())
        let copy = try document.saveAsCopy()
        #expect(try Data(contentsOf: copy) == original + Data("!".utf8))
        #expect(document.saveState == .saved)

        // Copia di recupero alla chiusura (file cancellato): stessi byte anche lì.
        let other = temp.url.appendingPathComponent("altra.md")
        try original.write(to: other)
        let closing = NoteDocument(url: other, relativePath: "altra.md", projectID: UUID(), projectRoot: temp.url, autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        closing.load()
        closing.edit(closing.text + "?")
        try FileManager.default.removeItem(at: other)
        closing.diskDidChange()
        guard case .recovered(let recovered) = closing.close() else {
            Issue.record("attesa una copia di recupero")
            return
        }
        #expect(try Data(contentsOf: recovered) == original + Data("?".utf8))
    }
}
