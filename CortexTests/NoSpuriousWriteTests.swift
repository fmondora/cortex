import AppKit
import SwiftUI
import Testing
@testable import Cortex

/// Byte, data di modifica e inode di un file: una scrittura atomica cambia almeno l'inode.
struct FileSnapshot: Equatable {
    let data: Data
    let modified: Date?
    let inode: Int?

    init(_ url: URL) throws {
        data = try Data(contentsOf: url)
        let attributes = try FileManager.default.attributesOfItem(atPath: url.path)
        modified = attributes[.modificationDate] as? Date
        inode = (attributes[.systemFileNumber] as? NSNumber)?.intValue
    }
}

/// File «difficili»: nessuno deve cambiare se l'utente non modifica il testo.
enum TrickyNotes {
    static let files: [String: Data] = [
        "Idee.md": Data("---\r\ntitle: Idee\r\ntags: [uno, due]\r\n---\r\n# Idee\r\n\r\nSpazi finali   \r\nSenza newline finale".utf8),
        "latin1.md": Data([0x23, 0x20, 0x43, 0x61, 0x66, 0x66, 0xE8, 0x0D, 0x0A, 0x70, 0x65, 0x72, 0x63, 0x68, 0xE9, 0x20, 0xA0, 0x21]),
        "speciali.md": Data("# Speciali\n\ne\u{301} (NFD) é (NFC) 🚀 \u{00A0}nbsp\ttab \u{200B}zw [[Idee]] #tag\n\n\n".utf8),
        "bom.md": NoteFileService.utf8BOM + Data("# Con BOM\r\nciao".utf8),
        "cr.md": Data("# Mac classico\rriga\r".utf8),
        "vuota.md": Data(),
    ]

    static func make(in temp: TemporaryDirectory) throws -> [String: FileSnapshot] {
        var snapshots: [String: FileSnapshot] = [:]
        for (name, data) in files {
            let url = temp.url.appendingPathComponent(name)
            try data.write(to: url)
            snapshots[name] = try FileSnapshot(url)
        }
        return snapshots
    }
}

@MainActor
struct NoSpuriousWriteTests {
    private func makeDocument(_ url: URL, clock: ManualClock) -> NoteDocument {
        let document = NoteDocument(
            url: url,
            relativePath: url.lastPathComponent,
            projectID: UUID(),
            autosave: Debouncer(delay: .seconds(1), clock: clock)
        )
        document.load()
        return document
    }

    @Test func openingSavingAndClosingNeverTouchUnmodifiedFiles() async throws {
        let temp = try TemporaryDirectory()
        let before = try TrickyNotes.make(in: temp)
        for name in TrickyNotes.files.keys {
            let url = temp.url.appendingPathComponent(name)
            let clock = ManualClock()
            let document = makeDocument(url, clock: clock)
            let writes = Counter()
            document.onSaved = { _ in writes.value += 1 }

            #expect(!document.hasUnsavedChanges, "\(name)")
            document.syncFromEditor()
            #expect(document.save())
            #expect(document.flush())
            // L'editor rimanda lo stesso testo (es. ri-render): non è una modifica.
            document.edit(document.text)
            clock.advance(by: .seconds(1))
            await document.waitForAutosave()
            #expect(document.saveState == .saved, "\(name)")
            #expect(document.close() == .saved)

            #expect(writes.value == 0, "\(name)")
            #expect(try FileSnapshot(url) == before[name], "\(name) è stato riscritto")
        }
    }

    @Test func editThenRevertDoesNotWrite() async throws {
        let temp = try TemporaryDirectory()
        let before = try TrickyNotes.make(in: temp)
        let url = temp.url.appendingPathComponent("Idee.md")
        let clock = ManualClock()
        let document = makeDocument(url, clock: clock)
        let original = document.text

        document.edit(original + "x")
        document.edit(original)
        #expect(document.saveState == .modified)
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()

        #expect(document.saveState == .saved)
        #expect(document.close() == .saved)
        #expect(try FileSnapshot(url) == before["Idee.md"])
    }

    @Test func editAndAutosaveWritesExactlyOnce() async throws {
        let temp = try TemporaryDirectory()
        _ = try TrickyNotes.make(in: temp)
        let url = temp.url.appendingPathComponent("Idee.md")
        let clock = ManualClock()
        let document = makeDocument(url, clock: clock)
        let writes = Counter()
        document.onSaved = { _ in writes.value += 1 }

        for suffix in ["a", "ab", "abc"] { document.edit(document.text + suffix) }
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()
        #expect(writes.value == 1)
        let saved = try FileSnapshot(url)

        // Dopo il salvataggio, chiudere, salvare di nuovo o ritoccare con lo stesso testo non scrive.
        #expect(document.save())
        document.edit(document.text)
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()
        #expect(document.close() == .saved)
        #expect(writes.value == 1)
        #expect(try FileSnapshot(url) == saved)
        // CRLF e frontmatter restano com'erano, si aggiunge solo il testo nuovo.
        #expect(saved.data == TrickyNotes.files["Idee.md"]! + Data("aababc".utf8))
    }

    @Test func modifiedFilesKeepEncodingAndBOM() async throws {
        let temp = try TemporaryDirectory()
        _ = try TrickyNotes.make(in: temp)

        let bom = makeDocument(temp.url.appendingPathComponent("bom.md"), clock: ManualClock())
        bom.edit(bom.text + "!")
        #expect(bom.save())
        #expect(try Data(contentsOf: temp.url.appendingPathComponent("bom.md")) == TrickyNotes.files["bom.md"]! + Data("!".utf8))

        let latin = makeDocument(temp.url.appendingPathComponent("latin1.md"), clock: ManualClock())
        latin.edit(latin.text + "è")
        #expect(latin.save())
        #expect(try Data(contentsOf: temp.url.appendingPathComponent("latin1.md")) == TrickyNotes.files["latin1.md"]! + Data([0xE8]))
    }

    @Test func serviceSkipsIdenticalBytes() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "stesso")
        let before = try FileSnapshot(url)
        let loaded = try NoteFileService.load(url)
        let result = try NoteFileService.save("stesso", to: url, expected: loaded.fingerprint)
        #expect(!result.didWrite)
        #expect(try FileSnapshot(url) == before)
    }

    @Test func revertedTextDuringAConflictWritesNothing() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let document = makeDocument(url, clock: ManualClock())
        document.edit("mia")
        try "esterna".write(to: url, atomically: true, encoding: .utf8)
        #expect(!document.save())
        #expect(document.hasConflict)

        // L'utente annulla la sua modifica: il testo esterno entra solo con «Ricarica».
        document.edit("originale")
        #expect(!document.save())
        #expect(document.hasConflict)
        #expect(document.text == "originale")
        #expect(try String(contentsOf: url, encoding: .utf8) == "esterna")
        #expect(document.close() == .saved)
        #expect(try String(contentsOf: url, encoding: .utf8) == "esterna")
    }
}

/// Le stesse garanzie con le viste vere (NSTextView, SwiftUI) in una finestra.
@MainActor
@Suite(.serialized)
struct NoSpuriousWriteViewTests {
    private func pump(_ host: NSView, until condition: () -> Bool = { false }, timeout: Duration = .milliseconds(400)) async {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline, !condition() {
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

    private func makeWindow(_ view: NSView) -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.orderFrontRegardless()
        return window
    }

    @Test func browsingNotesInBothModesNeverWrites() async throws {
        let temp = try TemporaryDirectory()
        let before = try TrickyNotes.make(in: temp)
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let navigation = NavigationModel()
        let editor = NoteEditorModel()

        func detail(_ name: String) throws -> AnyView {
            let note = try #require(knowledge.note(id: name, in: project.id))
            return AnyView(
                NoteDetailView(note: note, project: project)
                    .environment(knowledge)
                    .environment(navigation)
                    .environment(editor)
            )
        }

        let host = NSHostingView(rootView: try detail("Idee.md"))
        let window = makeWindow(host)
        defer { window.orderOut(nil) }

        // Apri, seleziona, passa fra Lettura e Modifica, cambia nota in entrambe le modalità.
        let tour: [(String, NoteEditorModel.Mode)] = [
            ("Idee.md", .read), ("Idee.md", .live), ("Idee.md", .source), ("latin1.md", .live), ("speciali.md", .live),
            ("speciali.md", .source), ("speciali.md", .read), ("bom.md", .read), ("bom.md", .live), ("cr.md", .source),
            ("cr.md", .live), ("vuota.md", .live), ("Idee.md", .live), ("Idee.md", .read),
        ]
        for (name, mode) in tour {
            host.rootView = try detail(name)
            editor.mode = mode
            await pump(host, until: { editor.isOpen(name, in: project.id) && editor.document?.isLoaded == true })
            await pump(host)
            if mode.isEditing {
                // Il giro in Modifica deve passare davvero dall'editor.
                let textView = try #require(textView(in: host), "\(name): editor assente")
                window.makeFirstResponder(textView)
                textView.selectAll(nil)
                textView.moveToEndOfDocument(nil)
                await pump(host)
            }
            #expect(editor.document?.saveState == .saved, "\(name) \(mode)")
        }

        // Chiusura della nota (la vista sparisce) e dell'editor.
        host.rootView = AnyView(Text("chiusa"))
        await pump(host)
        editor.close()

        for (name, snapshot) in before {
            #expect(try FileSnapshot(temp.url.appendingPathComponent(name)) == snapshot, "\(name) è stato riscritto")
        }
    }

    @Test func typingThenUndoDoesNotWrite() async throws {
        let temp = try TemporaryDirectory()
        let before = try TrickyNotes.make(in: temp)
        let url = temp.url.appendingPathComponent("Idee.md")
        let clock = ManualClock()
        let document = NoteDocument(
            url: url,
            relativePath: "Idee.md",
            projectID: UUID(),
            autosave: Debouncer(delay: .seconds(1), clock: clock)
        )
        document.load()
        let writes = Counter()
        document.onSaved = { _ in writes.value += 1 }

        let host = NSHostingView(rootView: MarkdownEditorView(document: document))
        let window = makeWindow(host)
        defer { window.orderOut(nil) }
        await pump(host)
        let textView = try #require(textView(in: host))
        window.makeFirstResponder(textView)

        textView.setSelectedRange(NSRange(location: (textView.string as NSString).length, length: 0))
        textView.insertText("x", replacementRange: textView.selectedRange())
        #expect(document.saveState == .modified)
        textView.undoManager?.undo()
        #expect(textView.string == document.text)
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()
        #expect(writes.value == 0)
        #expect(document.saveState == .saved)
        #expect(try FileSnapshot(url) == before["Idee.md"])

        // Digitare davvero scrive, una volta sola.
        textView.insertText("y", replacementRange: textView.selectedRange())
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()
        #expect(writes.value == 1)
        #expect(try Data(contentsOf: url) == TrickyNotes.files["Idee.md"]! + Data("y".utf8))
        #expect(document.close() == .saved)
        #expect(writes.value == 1)
    }

    @Test func externalReloadInEditKeepsSelectionAndUpdatesTheEditorAtOnce() async throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "# Titolo\n\nprima riga\nseconda riga\n")
        let document = NoteDocument(url: url, relativePath: "nota.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: ManualClock()))
        document.load()
        let host = NSHostingView(rootView: MarkdownEditorView(document: document))
        let window = makeWindow(host)
        defer { window.orderOut(nil) }
        await pump(host)
        let textView = try #require(textView(in: host))
        window.makeFirstResponder(textView)
        textView.setSelectedRange(NSRange(location: 12, length: 5))

        try "# Titolo\n\nprima riga cambiata da Claude\nseconda riga\n".write(to: url, atomically: true, encoding: .utf8)
        document.diskDidChange()
        // Subito, senza aspettare SwiftUI: un tasto adesso finirebbe nel testo nuovo.
        #expect(textView.string == "# Titolo\n\nprima riga cambiata da Claude\nseconda riga\n")
        #expect(textView.selectedRange() == NSRange(location: 12, length: 5))
        #expect(document.saveState == .saved)
        await pump(host)
        #expect(textView.selectedRange() == NSRange(location: 12, length: 5))
        #expect(document.close() == .saved)
    }
}
