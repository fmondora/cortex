import Foundation
import Testing
@testable import Cortex

@MainActor
final class Counter {
    var value = 0
}

@MainActor
struct DebouncerTests {
    @Test func firesOnceAfterQuietPeriod() async {
        let clock = ManualClock()
        let debouncer = Debouncer(delay: .seconds(1), clock: clock)
        let fired = Counter()

        debouncer.schedule { fired.value += 1 }
        clock.advance(by: .milliseconds(600))
        await settle()
        #expect(fired.value == 0)

        // Un nuovo tasto fa ripartire l'attesa.
        debouncer.schedule { fired.value += 1 }
        clock.advance(by: .milliseconds(600))
        await settle()
        #expect(fired.value == 0)
        #expect(debouncer.isPending)

        clock.advance(by: .milliseconds(400))
        await debouncer.waitUntilIdle()
        #expect(fired.value == 1)
        #expect(!debouncer.isPending)
    }

    @Test func flushRunsImmediatelyAndCancelDrops() async {
        let clock = ManualClock()
        let debouncer = Debouncer(delay: .seconds(1), clock: clock)
        let fired = Counter()

        debouncer.schedule { fired.value += 1 }
        debouncer.flush()
        #expect(fired.value == 1)

        debouncer.schedule { fired.value += 1 }
        debouncer.cancel()
        clock.advance(by: .seconds(5))
        await settle()
        #expect(fired.value == 1)
    }
}

@MainActor
struct NoteDocumentTests {
    private func makeDocument(_ url: URL, clock: ManualClock = ManualClock()) -> NoteDocument {
        let document = NoteDocument(
            url: url,
            relativePath: url.lastPathComponent,
            projectID: UUID(),
            autosave: Debouncer(delay: .seconds(1), clock: clock)
        )
        document.load()
        return document
    }

    @Test func autosavesOneSecondAfterLastEdit() async throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "uno")
        let clock = ManualClock()
        let document = makeDocument(url, clock: clock)
        let saves = Counter()
        document.onSaved = { _ in saves.value += 1 }

        document.edit("due")
        #expect(document.saveState == .modified)
        clock.advance(by: .milliseconds(900))
        await settle()
        #expect(try String(contentsOf: url, encoding: .utf8) == "uno")

        document.edit("tre")
        clock.advance(by: .seconds(1))
        await document.waitForAutosave()

        #expect(try String(contentsOf: url, encoding: .utf8) == "tre")
        #expect(document.saveState == .saved)
        #expect(saves.value == 1)
    }

    @Test func externalChangeWithLocalEditsRaisesConflict() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let document = makeDocument(url)

        document.edit("la mia versione")
        try "da un altro editor".write(to: url, atomically: true, encoding: .utf8)
        document.diskDidChange()

        #expect(document.hasConflict)
        #expect(!document.save())
        #expect(try String(contentsOf: url, encoding: .utf8) == "da un altro editor")

        #expect(document.overwriteWithMine())
        #expect(!document.hasConflict)
        #expect(try String(contentsOf: url, encoding: .utf8) == "la mia versione")
    }

    @Test func conflictIsAlsoCaughtAtSaveTime() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let document = makeDocument(url)

        document.edit("mia")
        // Nessun evento dal watcher: il confronto dell'impronta al salvataggio basta.
        try "esterna".write(to: url, atomically: true, encoding: .utf8)
        #expect(!document.save())
        #expect(document.hasConflict)

        document.reloadFromDisk()
        #expect(document.text == "esterna")
        #expect(!document.hasUnsavedChanges)
    }

    @Test func externalChangeWithoutLocalEditsReloads() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "prima")
        let document = makeDocument(url)
        let revision = document.revision

        try "dopo".write(to: url, atomically: true, encoding: .utf8)
        document.diskDidChange()

        #expect(!document.hasConflict)
        #expect(document.text == "dopo")
        #expect(document.revision > revision)
    }

    @Test func ownSaveIsNotAConflict() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "a")
        let document = makeDocument(url)
        document.edit("b")
        #expect(document.save())
        document.diskDidChange()
        #expect(!document.hasConflict)
        #expect(document.text == "b")
    }

    @Test func saveAsCopyKeepsBothVersions() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let document = makeDocument(url)
        document.edit("mia")
        try "esterna".write(to: url, atomically: true, encoding: .utf8)
        document.diskDidChange()

        let copy = try document.saveAsCopy()
        #expect(try String(contentsOf: copy, encoding: .utf8) == "mia")
        #expect(try String(contentsOf: url, encoding: .utf8) == "esterna")
        // La nota aperta diventa la copia: il testo locale resta dov'è.
        #expect(document.text == "mia")
        #expect(document.relativePath == "nota (copia).md")
        #expect(!document.hasConflict)
    }
}

struct MarkdownHighlighterTests {
    @Test func findsHeadingsLinksTagsAndCode() {
        let line = "## Piano [[Architettura|arch]] #roadmap `#non-tag [[no]]` C# Issue #12"
        let spans = MarkdownHighlighter.spans(in: line)
        let ns = line as NSString
        func texts(_ kind: MarkdownHighlighter.Kind) -> [String] {
            spans.filter { $0.kind == kind }.map { ns.substring(with: $0.range) }
        }
        #expect(texts(.heading(level: 2)) == [line])
        #expect(texts(.wikilink) == ["[[Architettura|arch]]"])
        #expect(texts(.tag) == ["#roadmap"])
        #expect(texts(.inlineCode) == ["`#non-tag [[no]]`"])
    }

    @Test func hashWithoutSpaceIsNotHeading() {
        #expect(!MarkdownHighlighter.spans(in: "#tag iniziale").contains { if case .heading = $0.kind { true } else { false } })
        #expect(MarkdownHighlighter.spans(in: "#tag iniziale").map(\.kind) == [.tag])
    }
}
