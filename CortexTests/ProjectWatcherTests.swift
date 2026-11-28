import CoreServices
import Foundation
import Testing
@testable import Cortex

struct ProjectChangesTests {
    private let root = "/private/var/folders/xy/progetto"
    private var roots: [String] { [root, "/var/folders/xy/progetto"] }
    private let excluded = KnowledgeScanner.defaultExcludedDirectories

    private func collect(_ events: [FileSystemEvent]) -> ProjectChanges {
        ProjectChanges.collect(events, roots: roots, excluded: excluded)
    }

    private func file(_ path: String, _ flags: Int...) -> FileSystemEvent {
        FileSystemEvent(path: path, flags: FSEventStreamEventFlags(flags.reduce(kFSEventStreamEventFlagItemIsFile, |)))
    }

    private func folder(_ path: String, _ flags: Int...) -> FileSystemEvent {
        FileSystemEvent(path: path, flags: FSEventStreamEventFlags(flags.reduce(kFSEventStreamEventFlagItemIsDir, |)))
    }

    @Test func keepsMarkdownFilesAndDropsTemporaryOnes() {
        let changes = collect([
            file("\(root)/Idee.md", kFSEventStreamEventFlagItemModified),
            file("\(root)/docs/Piano.markdown", kFSEventStreamEventFlagItemCreated),
            // Salvataggi atomici di altri editor: file temporanei che poi vengono rinominati.
            file("\(root)/Idee.md.tmp.4821", kFSEventStreamEventFlagItemCreated, kFSEventStreamEventFlagItemRenamed),
            file("\(root)/.Idee.md.swp", kFSEventStreamEventFlagItemModified),
            file("\(root)/Idee.md~", kFSEventStreamEventFlagItemRemoved),
            file("\(root)/.dat.nosync1a2b.Xyz", kFSEventStreamEventFlagItemCreated),
            file("\(root)/immagine.png", kFSEventStreamEventFlagItemCreated),
        ])
        #expect(changes.files == ["Idee.md", "docs/Piano.markdown"])
        #expect(changes.folders.isEmpty)
        #expect(!changes.needsRescan)
    }

    @Test func ignoresExcludedFoldersAtAnyDepthAndPathsOutsideTheRoot() {
        let changes = collect([
            file("\(root)/.git/COMMIT_EDITMSG.md", kFSEventStreamEventFlagItemModified),
            file("\(root)/web/node_modules/pkg/README.md", kFSEventStreamEventFlagItemCreated),
            file("\(root)/vault/.obsidian/workspace.md", kFSEventStreamEventFlagItemModified),
            folder("\(root)/.git/refs", kFSEventStreamEventFlagItemCreated),
            file("/private/var/folders/xy/progetto-bis/Idee.md", kFSEventStreamEventFlagItemModified),
            file("/Users/altro/Idee.md", kFSEventStreamEventFlagItemModified),
        ])
        #expect(changes.isEmpty)
    }

    @Test func acceptsTheRootAsChosenByTheUserAndIgnoresCase() {
        let changes = collect([
            file("/var/folders/xy/progetto/a.md", kFSEventStreamEventFlagItemModified),
            file("/private/var/folders/xy/Progetto/b.md", kFSEventStreamEventFlagItemModified),
        ])
        #expect(changes.files == ["a.md", "b.md"])
    }

    @Test func structuralFolderEventsRescanOnlyThatSubtree() {
        let changes = collect([
            folder("\(root)/nuova", kFSEventStreamEventFlagItemCreated),
            file("\(root)/nuova/a.md", kFSEventStreamEventFlagItemCreated),
            folder("\(root)/nuova/sotto", kFSEventStreamEventFlagItemCreated),
            folder("\(root)/vecchia/", kFSEventStreamEventFlagItemRenamed),
            folder("\(root)/rinominata", kFSEventStreamEventFlagItemRenamed),
            // Solo «modificata»: il file dentro arriva con il suo evento.
            folder("\(root)/docs", kFSEventStreamEventFlagItemInodeMetaMod),
            file("\(root)/docs/x.md", kFSEventStreamEventFlagItemModified),
        ])
        #expect(changes.folders == ["nuova", "vecchia", "rinominata"])
        #expect(changes.files == ["docs/x.md"])
        #expect(changes.affects("nuova/sotto/c.md"))
        #expect(changes.affects("docs/x.md"))
        #expect(!changes.affects("docs/y.md"))
        #expect(!changes.affects("nuovax.md"))
    }

    @Test func lostEventsAskForAFullRescan() {
        #expect(collect([FileSystemEvent(path: root, kFSEventStreamEventFlagMustScanSubDirs)]).needsRescan)
        #expect(collect([FileSystemEvent(path: "\(root)/a", kFSEventStreamEventFlagUserDropped)]).needsRescan)
        #expect(collect([FileSystemEvent(path: root, kFSEventStreamEventFlagRootChanged)]).needsRescan)
        let sub = collect([FileSystemEvent(path: "\(root)/docs", kFSEventStreamEventFlagMustScanSubDirs)])
        #expect(!sub.needsRescan)
        #expect(sub.folders == ["docs"])
        #expect(collect([FileSystemEvent(path: root, kFSEventStreamEventFlagHistoryDone)]).isEmpty)
    }
}

@MainActor
struct OpenNoteReactionTests {
    private func reaction(_ observation: NoteDocument.DiskObservation, dirty: Bool = false, missing: Bool = false) -> NoteDocument.DiskReaction {
        NoteDocument.reaction(to: observation, hasUnsavedChanges: dirty, isMarkedMissing: missing)
    }

    @Test func decisionTable() {
        // Lettura o Modifica senza modifiche locali: si ricarica in silenzio.
        #expect(reaction(.changed) == .reload)
        // Modifica con modifiche non salvate: foglio di conflitto.
        #expect(reaction(.changed, dirty: true) == .conflict)
        // Evento causato dalla propria scrittura (o touch): stessi byte, niente da fare.
        #expect(reaction(.unchanged) == .none)
        #expect(reaction(.unchanged, dirty: true) == .none)
        // File cancellato: avviso una volta sola, il testo resta.
        #expect(reaction(.missing) == .markMissing)
        #expect(reaction(.missing, dirty: true) == .markMissing)
        #expect(reaction(.missing, missing: true) == .none)
        // Ricreato identico (salvataggio atomico lento): via l'avviso; diverso: ricarica o conflitto.
        #expect(reaction(.unchanged, missing: true) == .restored)
        #expect(reaction(.changed, missing: true) == .reload)
        #expect(reaction(.changed, dirty: true, missing: true) == .conflict)
    }
}

/// Osservatore finto: i test consegnano gli eventi a mano.
@MainActor
final class FakeWatcher: DirectoryWatcher {
    let root: URL
    let onEvents: @MainActor ([FileSystemEvent]) -> Void
    private(set) var isRunning = false

    init(root: URL, onEvents: @escaping @MainActor ([FileSystemEvent]) -> Void) {
        self.root = root
        self.onEvents = onEvents
    }

    func start() { isRunning = true }
    func stop() { isRunning = false }

    /// Evento per un percorso relativo, con il percorso reale come lo darebbe FSEvents.
    func send(_ relativePath: String, _ flags: Int...) {
        let base = ProjectChanges.candidateRoots(for: root)[0]
        onEvents([FileSystemEvent(path: base + "/" + relativePath, flags: FSEventStreamEventFlags(flags.reduce(0, |)))])
    }
}

@MainActor
final class FakeWatcherFactory {
    private(set) var watchers: [FakeWatcher] = []
    var last: FakeWatcher? { watchers.last }

    var factory: DirectoryWatcherFactory {
        { [unowned self] root, onEvents in
            let watcher = FakeWatcher(root: root, onEvents: onEvents)
            watchers.append(watcher)
            return watcher
        }
    }
}

private let fileFlag = kFSEventStreamEventFlagItemIsFile
private let dirFlag = kFSEventStreamEventFlagItemIsDir
private let modified = kFSEventStreamEventFlagItemModified
private let created = kFSEventStreamEventFlagItemCreated
private let removed = kFSEventStreamEventFlagItemRemoved
private let renamed = kFSEventStreamEventFlagItemRenamed

@MainActor
struct ProjectFileMonitorTests {
    private struct Fixture {
        let temp: TemporaryDirectory
        let project: Project
        let knowledge: KnowledgeStore
        let editor: NoteEditorModel
        let watchers: FakeWatcherFactory
        let monitor: ProjectFileMonitor
    }

    private func makeFixture() async throws -> Fixture {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee\n\n#uno")
        try temp.write("docs/Piano.md", "# Piano")
        try temp.write("docs/Note.md", "# Note")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        let watchers = FakeWatcherFactory()
        let monitor = ProjectFileMonitor(makeWatcher: watchers.factory)
        monitor.watch(project, knowledge: knowledge, editor: editor)
        return Fixture(temp: temp, project: project, knowledge: knowledge, editor: editor, watchers: watchers, monitor: monitor)
    }

    @Test func watchesOnlyTheSelectedProject() async throws {
        let fixture = try await makeFixture()
        let first = try #require(fixture.watchers.last)
        #expect(first.isRunning)

        // Riselezionare lo stesso progetto non riavvia nulla.
        fixture.monitor.watch(fixture.project, knowledge: fixture.knowledge, editor: fixture.editor)
        #expect(fixture.watchers.watchers.count == 1)

        let other = try TemporaryDirectory()
        fixture.monitor.watch(Project(folder: other.url), knowledge: fixture.knowledge, editor: fixture.editor)
        #expect(!first.isRunning)
        #expect(fixture.watchers.watchers.count == 2)
        #expect(fixture.watchers.last?.isRunning == true)

        fixture.monitor.watch(nil, knowledge: fixture.knowledge, editor: fixture.editor)
        #expect(fixture.watchers.last?.isRunning == false)
        #expect(!fixture.monitor.isWatching)
    }

    @Test func listFollowsCreationEditDeletionAndRenames() async throws {
        let fixture = try await makeFixture()
        let watcher = try #require(fixture.watchers.last)
        let knowledge = fixture.knowledge
        let id = fixture.project.id
        let fileManager = FileManager.default

        // Creazione e modifica (titolo e tag nuovi).
        try fixture.temp.write("Nuova.md", "# Nuova nota\n#fresca")
        try fixture.temp.write("Idee.md", "# Idee riviste\n\n#due")
        watcher.send("Nuova.md", fileFlag, created)
        watcher.send("Idee.md", fileFlag, modified)
        await fixture.monitor.waitUntilIdle()
        #expect(knowledge.note(id: "Nuova.md", in: id)?.title == "Nuova nota")
        #expect(knowledge.note(id: "Idee.md", in: id)?.title == "Idee riviste")
        #expect(knowledge.note(id: "Idee.md", in: id)?.tags == ["due"])

        // Rinomina di un file: due eventi, uno per percorso.
        try fileManager.moveItem(at: fixture.temp.url.appendingPathComponent("Nuova.md"), to: fixture.temp.url.appendingPathComponent("Rinominata.md"))
        watcher.send("Nuova.md", fileFlag, renamed)
        watcher.send("Rinominata.md", fileFlag, renamed)
        await fixture.monitor.waitUntilIdle()
        #expect(knowledge.note(id: "Nuova.md", in: id) == nil)
        #expect(knowledge.note(id: "Rinominata.md", in: id)?.title == "Nuova nota")

        // Spostamento di una cartella: i file dentro non hanno eventi propri.
        try fileManager.moveItem(at: fixture.temp.url.appendingPathComponent("docs"), to: fixture.temp.url.appendingPathComponent("archivio"))
        watcher.send("docs", dirFlag, renamed)
        watcher.send("archivio", dirFlag, renamed)
        await fixture.monitor.waitUntilIdle()
        #expect(knowledge.notes(for: id).map(\.relativePath).sorted() == ["Idee.md", "Rinominata.md", "archivio/Note.md", "archivio/Piano.md"])
        let folder = knowledge.tree(for: id).first { $0.name == "archivio" }
        #expect(folder?.noteCount == 2)

        // Cancellazione di file e di cartella.
        try fileManager.removeItem(at: fixture.temp.url.appendingPathComponent("Rinominata.md"))
        try fileManager.removeItem(at: fixture.temp.url.appendingPathComponent("archivio"))
        watcher.send("Rinominata.md", fileFlag, removed)
        watcher.send("archivio", dirFlag, removed)
        await fixture.monitor.waitUntilIdle()
        #expect(knowledge.notes(for: id).map(\.relativePath) == ["Idee.md"])
    }

    @Test func unchangedFilesAreNotReread() async throws {
        let fixture = try await makeFixture()
        let id = fixture.project.id
        let current = try #require(fixture.knowledge.note(id: "Idee.md", in: id))
        // Stessa data e dimensione (come dopo una scrittura di Cortex già registrata): niente lettura.
        let marker = KnowledgeNote(title: "non riletta", relativePath: "Idee.md", modifiedAt: current.modifiedAt, fileSize: current.fileSize, tags: [])
        fixture.knowledge.upsert(marker, in: id)
        fixture.watchers.last?.send("Idee.md", fileFlag, modified)
        await fixture.monitor.waitUntilIdle()
        #expect(fixture.knowledge.note(id: "Idee.md", in: id)?.title == "non riletta")
    }

    @Test func openNoteReloadsWhenCleanAndConflictsWhenDirty() async throws {
        let fixture = try await makeFixture()
        let watcher = try #require(fixture.watchers.last)
        fixture.editor.open("Idee.md", in: fixture.project, knowledge: fixture.knowledge)
        let document = try #require(fixture.editor.document)

        // Un evento per un'altra nota non tocca quella aperta.
        try fixture.temp.write("Idee.md", "cambiata senza evento")
        watcher.send("docs/Piano.md", fileFlag, modified)
        #expect(document.text == "# Idee\n\n#uno")

        // Evento sulla nota, nessuna modifica locale: ricarica in silenzio.
        watcher.send("Idee.md", fileFlag, modified)
        #expect(document.text == "cambiata senza evento")
        #expect(!document.hasConflict)

        // Modifica locale non salvata + cambio su disco: conflitto, nessuna scrittura.
        document.edit("la mia")
        try fixture.temp.write("Idee.md", "di Claude")
        watcher.send("Idee.md", fileFlag, modified)
        #expect(document.hasConflict)
        #expect(try String(contentsOf: fixture.temp.url.appendingPathComponent("Idee.md"), encoding: .utf8) == "di Claude")
        document.reloadFromDisk()
        #expect(document.text == "di Claude")

        // La propria scrittura non è un cambiamento.
        document.edit("scritta da Cortex")
        #expect(document.save())
        let revision = document.revision
        watcher.send("Idee.md", fileFlag, modified)
        #expect(document.revision == revision)
        #expect(!document.hasConflict)
        fixture.editor.close()
    }

    @Test func deletedOpenNoteKeepsTheTextAndCanBeRecreated() async throws {
        let fixture = try await makeFixture()
        let watcher = try #require(fixture.watchers.last)
        let url = fixture.temp.url.appendingPathComponent("docs/Piano.md")
        fixture.editor.open("docs/Piano.md", in: fixture.project, knowledge: fixture.knowledge)
        let document = try #require(fixture.editor.document)
        document.edit("# Piano\n\nmodifiche in corso")

        try FileManager.default.removeItem(at: fixture.temp.url.appendingPathComponent("docs"))
        watcher.send("docs", dirFlag, removed)
        await fixture.monitor.waitUntilIdle()
        #expect(document.isMissingOnDisk)
        #expect(document.currentText == "# Piano\n\nmodifiche in corso")
        // Sparita dalla lista, ma il dettaglio la mostra ancora.
        #expect(fixture.knowledge.note(id: "docs/Piano.md", in: fixture.project.id) == nil)
        #expect(fixture.editor.openNote(id: "docs/Piano.md", in: fixture.project.id) != nil)
        // L'autosalvataggio non la resuscita da solo.
        #expect(!document.save())
        #expect(!FileManager.default.fileExists(atPath: url.path))

        #expect(document.recreateOnDisk())
        #expect(!document.isMissingOnDisk)
        #expect(try String(contentsOf: url, encoding: .utf8) == "# Piano\n\nmodifiche in corso")
        #expect(fixture.knowledge.note(id: "docs/Piano.md", in: fixture.project.id) != nil)
        fixture.editor.close()
    }

    @Test func noteRecreatedLaterIsPickedUpAgain() async throws {
        let fixture = try await makeFixture()
        let watcher = try #require(fixture.watchers.last)
        let url = fixture.temp.url.appendingPathComponent("Idee.md")
        fixture.editor.open("Idee.md", in: fixture.project, knowledge: fixture.knowledge)
        let document = try #require(fixture.editor.document)

        // Salvataggio «lento» di un altro programma: cancella, e ricrea dopo un po'.
        try FileManager.default.removeItem(at: url)
        watcher.send("Idee.md", fileFlag, removed)
        #expect(document.isMissingOnDisk)
        try "# Idee\n\nversione nuova".write(to: url, atomically: true, encoding: .utf8)
        watcher.send("Idee.md", fileFlag, created, renamed)
        #expect(!document.isMissingOnDisk)
        #expect(document.text == "# Idee\n\nversione nuova")

        // Ricreato identico: nessuna ricarica, sparisce solo l'avviso.
        try FileManager.default.removeItem(at: url)
        watcher.send("Idee.md", fileFlag, removed)
        try "# Idee\n\nversione nuova".write(to: url, atomically: true, encoding: .utf8)
        let revision = document.revision
        watcher.send("Idee.md", fileFlag, created)
        #expect(!document.isMissingOnDisk)
        #expect(document.revision == revision)
        fixture.editor.close()
    }

    @Test func closingWithEditsOnADeletedNoteRecreatesIt() async throws {
        let fixture = try await makeFixture()
        let url = fixture.temp.url.appendingPathComponent("Idee.md")
        fixture.editor.open("Idee.md", in: fixture.project, knowledge: fixture.knowledge)
        let document = try #require(fixture.editor.document)
        document.edit("non perdermi")
        try FileManager.default.removeItem(at: url)
        fixture.watchers.last?.send("Idee.md", fileFlag, removed)
        #expect(document.close() == .recreated)
        #expect(try String(contentsOf: url, encoding: .utf8) == "non perdermi")
    }
}

/// FSEventStream vero su una cartella temporanea. Gli eventi arrivano dopo la latenza
/// (~0,4 s): si aspetta con un timeout generoso, senza dipendere da tempi esatti.
@MainActor
@Suite(.serialized)
struct FSEventsIntegrationTests {
    private func wait(timeout: Duration = .seconds(8), until condition: () -> Bool) async -> Bool {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return condition()
    }

    @Test func realStreamUpdatesListAndOpenNote() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        let monitor = ProjectFileMonitor()
        monitor.watch(project, knowledge: knowledge, editor: editor)
        defer { monitor.stop() }
        editor.open("Idee.md", in: project, knowledge: knowledge)
        let document = try #require(editor.document)
        // Il flusso parte «da adesso»: lascia che si agganci prima di toccare i file.
        try await Task.sleep(for: .milliseconds(300))

        // Creazione in una cartella nuova, cartelle escluse ignorate.
        try temp.write("nuova/Piano.md", "# Piano #fsevents")
        try temp.write("node_modules/pkg/README.md", "# no")
        #expect(await wait { knowledge.note(id: "nuova/Piano.md", in: project.id)?.title == "Piano" })
        #expect(knowledge.note(id: "node_modules/pkg/README.md", in: project.id) == nil)

        // Modifica esterna della nota aperta (salvataggio atomico): ricarica.
        try "# Idee\n\nda Claude".write(to: temp.url.appendingPathComponent("Idee.md"), atomically: true, encoding: .utf8)
        #expect(await wait { document.text == "# Idee\n\nda Claude" })

        // Cancellata e ricreata dopo più di 0,3 s: la nota resta agganciata.
        try FileManager.default.removeItem(at: temp.url.appendingPathComponent("Idee.md"))
        #expect(await wait { document.isMissingOnDisk })
        try await Task.sleep(for: .milliseconds(600))
        try "# Idee\n\nricreata".write(to: temp.url.appendingPathComponent("Idee.md"), atomically: false, encoding: .utf8)
        #expect(await wait { document.text == "# Idee\n\nricreata" && !document.isMissingOnDisk })
        // E continua a seguire le modifiche successive.
        try "# Idee\n\nancora".write(to: temp.url.appendingPathComponent("Idee.md"), atomically: false, encoding: .utf8)
        #expect(await wait { document.text == "# Idee\n\nancora" })

        // Rinomina di cartella.
        try FileManager.default.moveItem(at: temp.url.appendingPathComponent("nuova"), to: temp.url.appendingPathComponent("spostata"))
        #expect(await wait {
            knowledge.note(id: "spostata/Piano.md", in: project.id) != nil && knowledge.note(id: "nuova/Piano.md", in: project.id) == nil
        })
        editor.close()
    }
}
