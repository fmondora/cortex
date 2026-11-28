import AppKit
import SwiftUI
import Testing
@testable import Cortex

/// Editor finto: tiene il testo vivo come farebbe l'NSTextView.
@MainActor
final class FakeBuffer: NoteTextBuffer {
    var text: String
    private(set) var replacements = 0

    init(_ text: String = "") { self.text = text }

    var bufferText: String? { text }

    func replaceBuffer(with text: String) {
        self.text = text
        replacements += 1
    }

    /// Digitazione: cambia il buffer e lo segnala al documento, come `textDidChange`.
    func type(_ string: String, into document: NoteDocument) {
        text += string
        document.markEdited()
    }
}

/// Con modifiche locali non salvate il contenuto esterno non entra mai nell'editor finché
/// l'utente non sceglie «Ricarica», e durante il conflitto non si scrive nulla su disco.
@MainActor
struct ConflictGuardTests {
    private struct Fixture {
        let temp: TemporaryDirectory
        let url: URL
        let clock: ManualClock
        let document: NoteDocument
        let buffer: FakeBuffer
        let writes: Counter
    }

    private func makeFixture(_ content: String = "# Alfa\nProgetto di sperimentazione\n") throws -> Fixture {
        let temp = try TemporaryDirectory()
        let url = try temp.write("Alfa.md", content)
        let clock = ManualClock()
        let document = NoteDocument(url: url, relativePath: "Alfa.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: clock))
        document.load()
        let buffer = FakeBuffer()
        buffer.text = document.attach(buffer)
        let writes = Counter()
        document.onSaved = { _ in writes.value += 1 }
        return Fixture(temp: temp, url: url, clock: clock, document: document, buffer: buffer, writes: writes)
    }

    private func disk(_ url: URL) throws -> Data { try Data(contentsOf: url) }

    @Test func externalChangeNeverEntersADirtyBuffer() async throws {
        let f = try makeFixture()
        f.buffer.type("LOCALE2", into: f.document)
        let local = f.buffer.text
        let external = Data("# Alfa\nmodifica ESTERNA\n".utf8)
        try external.write(to: f.url, options: .atomic)

        f.document.diskDidChange()
        #expect(f.document.hasConflict)
        #expect(Data(f.buffer.text.utf8) == Data(local.utf8))
        #expect(f.buffer.replacements == 0)

        // Digitazione durante il conflitto: resta nel buffer locale; l'autosave non scrive.
        f.buffer.type("XY", into: f.document)
        f.clock.advance(by: .seconds(2))
        await f.document.waitForAutosave()
        #expect(f.buffer.text == local + "XY")
        #expect(f.document.hasConflict)
        // Altri eventi e salvataggi espliciti durante il conflitto non toccano nulla.
        f.document.diskDidChange()
        #expect(!f.document.save())
        #expect(f.buffer.text == local + "XY")
        #expect(try disk(f.url) == external)
        #expect(f.writes.value == 0)

        // «Ricarica»: il buffer prende il contenuto esterno.
        f.document.reloadFromDisk()
        #expect(f.buffer.text == "# Alfa\nmodifica ESTERNA\n")
        #expect(!f.document.hasConflict)
        #expect(!f.document.hasUnsavedChanges)
        #expect(try disk(f.url) == external)
    }

    @Test func keepMineLeavesTheBufferAndWritesTheLocalText() throws {
        let f = try makeFixture()
        f.buffer.type("LOCALE2", into: f.document)
        let local = f.buffer.text
        try "esterna".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()
        #expect(f.document.hasConflict)

        #expect(f.document.overwriteWithMine())
        #expect(f.buffer.text == local)
        #expect(f.buffer.replacements == 0)
        #expect(try String(contentsOf: f.url, encoding: .utf8) == local)
        #expect(!f.document.hasConflict)
    }

    @Test func saveAsCopyWritesTheCopyWithoutTouchingTheBuffer() throws {
        let f = try makeFixture()
        f.buffer.type("LOCALE2", into: f.document)
        let local = f.buffer.text
        try "esterna".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()

        let copy = try f.document.saveAsCopy()
        #expect(try String(contentsOf: copy, encoding: .utf8) == local)
        #expect(try String(contentsOf: f.url, encoding: .utf8) == "esterna")
        #expect(f.buffer.text == local)
        #expect(f.buffer.replacements == 0)
        // La nota aperta ora è la copia, pulita: chiuderla non scrive nulla.
        #expect(f.document.relativePath == "Alfa (copia).md")
        #expect(!f.document.hasConflict)
        #expect(!f.document.hasUnsavedChanges)
        let before = try FileSnapshot(copy)
        #expect(f.document.close() == .saved)
        #expect(try FileSnapshot(copy) == before)
        #expect(try String(contentsOf: f.url, encoding: .utf8) == "esterna")
    }

    @Test func revertingDuringAConflictDoesNotReloadOrWrite() throws {
        let f = try makeFixture("originale")
        f.buffer.type(" mia", into: f.document)
        try "esterna".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()

        // L'utente annulla la modifica: il buffer resta suo finché non sceglie.
        f.buffer.text = "originale"
        f.document.markEdited()
        #expect(!f.document.save())
        #expect(f.buffer.text == "originale")
        #expect(f.buffer.replacements == 0)
        #expect(f.document.hasConflict)
        // Chiudere non scrive nulla e non serve una copia: non c'è niente da difendere.
        #expect(f.document.close() == .saved)
        #expect(try String(contentsOf: f.url, encoding: .utf8) == "esterna")
        #expect(f.writes.value == 0)
    }

    @Test func fileRestoredDuringAConflictClosesItAndKeepsTheBuffer() async throws {
        let f = try makeFixture("originale")
        f.buffer.type(" mia", into: f.document)
        try "esterna".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()
        #expect(f.document.hasConflict)

        try "originale".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()
        #expect(!f.document.hasConflict)
        #expect(f.buffer.text == "originale mia")
        f.clock.advance(by: .seconds(1))
        await f.document.waitForAutosave()
        #expect(try String(contentsOf: f.url, encoding: .utf8) == "originale mia")
    }

    @Test func cleanBufferStillReloadsInSilence() throws {
        let f = try makeFixture("prima")
        try "dopo".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()
        #expect(f.buffer.text == "dopo")
        #expect(f.buffer.replacements == 1)
        #expect(!f.document.hasConflict)
    }

    /// La causa radice: un editor smontato dopo quello nuovo staccava il documento dall'editor
    /// vivo. Il documento non vedeva più il testo digitato e ricaricava il disco sopra di esso.
    @Test func aStaleEditorCannotBlindTheDocument() throws {
        let f = try makeFixture("uno")
        let newer = FakeBuffer()
        f.buffer.type(" due", into: f.document)
        // Il nuovo editor si aggancia mentre il vecchio è ancora vivo: eredita il testo vivo.
        newer.text = f.document.attach(newer)
        #expect(newer.text == "uno due")
        // Il vecchio si sgancia dopo: non conta più.
        f.document.detach(f.buffer)
        #expect(f.document.isAttached(newer))
        newer.type(" tre", into: f.document)
        #expect(f.document.currentText == "uno due tre")
        #expect(f.document.hasUnsavedChanges)

        try "esterna".write(to: f.url, atomically: true, encoding: .utf8)
        f.document.diskDidChange()
        #expect(f.document.hasConflict)
        #expect(newer.text == "uno due tre")
        #expect(newer.replacements == 0)
    }
}

/// Le stesse garanzie con l'NSTextView vero, anche quando SwiftUI ricrea l'editor.
@MainActor
@Suite(.serialized)
struct ConflictGuardViewTests {
    private func pump(_ host: NSView, timeout: Duration = .milliseconds(300)) async {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            await settle()
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .milliseconds(15))
        }
    }

    private func editorTextView(in view: NSView) -> NSTextView? {
        if let textView = view as? NSTextView, textView.accessibilityLabel() == "Testo della nota" { return textView }
        for subview in view.subviews {
            if let found = editorTextView(in: subview) { return found }
        }
        return nil
    }

    @Test func recreatedEditorKeepsTheDocumentLinkedAndTheBufferSafe() async throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("Alfa.md", "# Alfa\nProgetto di sperimentazione\n")
        let clock = ManualClock()
        let document = NoteDocument(url: url, relativePath: "Alfa.md", projectID: UUID(), autosave: Debouncer(delay: .seconds(1), clock: clock))
        document.load()
        let host = NSHostingView(rootView: AnyView(MarkdownEditorView(document: document)))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }
        await pump(host)
        let first = try #require(editorTextView(in: host))
        first.setSelectedRange(NSRange(location: 34, length: 0))
        first.insertText("LOC", replacementRange: first.selectedRange())

        // Identità della vista cambiata: SwiftUI crea il nuovo editor prima di smontare il vecchio.
        host.rootView = AnyView(VStack { MarkdownEditorView(document: document) })
        await pump(host)
        let second = try #require(editorTextView(in: host))
        #expect(first !== second)
        #expect(second.string == "# Alfa\nProgetto di sperimentazioneLOC\n")
        second.setSelectedRange(NSRange(location: 37, length: 0))
        second.insertText("ALE2", replacementRange: second.selectedRange())
        let local = second.string
        #expect(document.hasUnsavedChanges)

        let external = Data("# Alfa\nmodifica ESTERNA\n".utf8)
        try external.write(to: url, options: .atomic)
        document.diskDidChange()
        #expect(document.hasConflict)
        #expect(second.string == local)
        second.setSelectedRange(NSRange(location: (local as NSString).length, length: 0))
        second.insertText("Z", replacementRange: second.selectedRange())
        clock.advance(by: .seconds(2))
        await document.waitForAutosave()
        await pump(host)
        #expect(second.string == local + "Z")
        #expect(try Data(contentsOf: url) == external)

        document.reloadFromDisk()
        #expect(second.string == "# Alfa\nmodifica ESTERNA\n")
        #expect(document.close() == .saved)
    }
}
