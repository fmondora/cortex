import CoreServices
import Foundation
import Testing
@testable import Cortex

private let fileFlag = kFSEventStreamEventFlagItemIsFile
private let dirFlag = kFSEventStreamEventFlagItemIsDir
private let modified = kFSEventStreamEventFlagItemModified
private let created = kFSEventStreamEventFlagItemCreated
private let removed = kFSEventStreamEventFlagItemRemoved
private let renamed = kFSEventStreamEventFlagItemRenamed

/// Decisioni pure: candidati da un gruppo di eventi e scelta del nuovo percorso.
struct RenameDecisionTests {
    private let roots = ["/p"]

    private func collect(_ events: [FileSystemEvent]) -> ProjectChanges {
        ProjectChanges.collect(events, roots: roots, excluded: KnowledgeScanner.defaultExcludedDirectories)
    }

    @Test func fileRenameAndFolderRenameProduceCandidates() {
        let changes = collect([
            FileSystemEvent(path: "/p/docs/Alfa.md", fileFlag, renamed),
            FileSystemEvent(path: "/p/docs/Beta.md", fileFlag, renamed),
            FileSystemEvent(path: "/p/docs/Gamma.md", fileFlag, modified),
            FileSystemEvent(path: "/p/docs/Alfa.md.tmp", fileFlag, created),
        ])
        #expect(changes.renamed == ["docs/Alfa.md", "docs/Beta.md"])
        #expect(changes.arrived == ["docs/Alfa.md", "docs/Beta.md"])
        #expect(changes.moveCandidates(for: "docs/Alfa.md") == ["docs/Beta.md"])

        // Rinomina di una cartella antenata: FSEvents riporta solo le cartelle.
        let folders = collect([
            FileSystemEvent(path: "/p/progetti", dirFlag, renamed),
            FileSystemEvent(path: "/p/archivio/progetti-2026", dirFlag, renamed),
            FileSystemEvent(path: "/p/archivio", dirFlag, created),
        ])
        let candidates = folders.moveCandidates(for: "progetti/alfa/Alfa.md")
        #expect(candidates.contains("archivio/progetti-2026/alfa/Alfa.md"))
        #expect(!candidates.contains("progetti/alfa/Alfa.md"))
    }

    private let mine = FileIdentity(device: 1, inode: 42)
    private let other = FileIdentity(device: 1, inode: 7)
    private let print = NoteFingerprint(data: Data("# Alfa".utf8))

    private func decide(exists: Bool = false, renamedAtPath: Bool = true, recorded: FileIdentity? = nil, _ candidates: [NoteRelocation.Candidate]) -> String? {
        NoteRelocation.newLocation(recorded: recorded ?? mine, fingerprint: print, existsAtPath: exists, renamedAtPath: renamedAtPath, candidates: candidates)
    }

    @Test func followsTheSameFileByIdentity() {
        #expect(decide([
            .init(relativePath: "Altra.md", identity: other),
            .init(relativePath: "Beta.md", identity: mine),
        ]) == "Beta.md")
    }

    @Test func atomicSaveAtTheSamePathIsNotARename() {
        // Il percorso esiste (ricreato): resta lì anche se un candidato ha la vecchia identità.
        #expect(decide(exists: true, [.init(relativePath: "Alfa~.md", identity: mine)]) == nil)
    }

    @Test func fallsBackToContentOnlyAmongFilesRenamedInTheSameBatch() {
        let copy = NoteRelocation.Candidate(relativePath: "Beta.md", identity: other, fingerprint: print, renamedInBatch: true)
        #expect(decide([copy]) == "Beta.md")
        // Non rinominato nello stesso gruppo, o la nota non risulta rinominata: niente.
        #expect(decide([.init(relativePath: "Beta.md", identity: other, fingerprint: print, renamedInBatch: false)]) == nil)
        #expect(decide(renamedAtPath: false, [copy]) == nil)
        // Contenuto ambiguo (due file identici): meglio «non più su disco» che sbagliare.
        #expect(decide([copy, .init(relativePath: "Gamma.md", identity: FileIdentity(device: 1, inode: 9), fingerprint: print, renamedInBatch: true)]) == nil)
        // Nessun candidato: la nota è davvero sparita.
        #expect(decide([]) == nil)
    }
}

/// Integrazione con il monitor (eventi consegnati a mano) e file veri in una cartella temporanea.
@MainActor
struct RenameFollowTests {
    private struct Fixture {
        let temp: TemporaryDirectory
        let project: Project
        let knowledge: KnowledgeStore
        let editor: NoteEditorModel
        let navigation: NavigationModel
        let watcher: FakeWatcher
        let monitor: ProjectFileMonitor
    }

    private func makeFixture() async throws -> Fixture {
        let temp = try TemporaryDirectory()
        try temp.write("progetti/alfa/Alfa.md", "# Alfa\n\ncontenuto")
        try temp.write("Altro.md", "# Altro")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        let navigation = NavigationModel()
        editor.onNoteMoved = { from, to in
            if navigation.detail == .note(from) { navigation.detail = .note(to) }
        }
        let watchers = FakeWatcherFactory()
        let monitor = ProjectFileMonitor(makeWatcher: watchers.factory)
        monitor.watch(project, knowledge: knowledge, editor: editor)
        navigation.detail = .note("progetti/alfa/Alfa.md")
        editor.open("progetti/alfa/Alfa.md", in: project, knowledge: knowledge)
        return Fixture(temp: temp, project: project, knowledge: knowledge, editor: editor, navigation: navigation, watcher: try #require(watchers.last), monitor: monitor)
    }

    private func mv(_ from: String, _ to: String, in temp: TemporaryDirectory) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/mv")
        process.arguments = [temp.url.appendingPathComponent(from).path, temp.url.appendingPathComponent(to).path]
        try process.run()
        process.waitUntilExit()
        try #require(process.terminationStatus == 0)
    }

    @Test func renamedOpenNoteKeepsBufferDirtyStateAndSelection() async throws {
        let f = try await makeFixture()
        let document = try #require(f.editor.document)
        let buffer = FakeBuffer()
        buffer.text = document.attach(buffer)
        buffer.type("\nnon salvato", into: document)

        try mv("progetti/alfa/Alfa.md", "progetti/alfa/Beta.md", in: f.temp)
        f.watcher.send("progetti/alfa/Alfa.md", fileFlag, renamed)
        f.watcher.send("progetti/alfa/Beta.md", fileFlag, renamed)
        await f.monitor.waitUntilIdle()

        #expect(document.relativePath == "progetti/alfa/Beta.md")
        #expect(!document.isMissingOnDisk)
        #expect(f.editor.isOpen("progetti/alfa/Beta.md", in: f.project.id))
        #expect(f.navigation.detail == .note("progetti/alfa/Beta.md"))
        #expect(f.knowledge.note(id: "progetti/alfa/Beta.md", in: f.project.id) != nil)
        #expect(f.knowledge.note(id: "progetti/alfa/Alfa.md", in: f.project.id) == nil)
        // Buffer e stato «modificata» intatti; il salvataggio va nel file nuovo.
        #expect(buffer.text == "# Alfa\n\ncontenuto\nnon salvato")
        #expect(buffer.replacements == 0)
        #expect(document.saveState == .modified)
        #expect(document.save())
        #expect(try String(contentsOf: f.temp.url.appendingPathComponent("progetti/alfa/Beta.md"), encoding: .utf8) == buffer.text)
        #expect(!FileManager.default.fileExists(atPath: f.temp.url.appendingPathComponent("progetti/alfa/Alfa.md").path))
        f.editor.close()
    }

    @Test func followsAFolderMove() async throws {
        let f = try await makeFixture()
        let document = try #require(f.editor.document)
        try FileManager.default.createDirectory(at: f.temp.url.appendingPathComponent("archivio"), withIntermediateDirectories: true)
        try mv("progetti", "archivio/progetti-vecchi", in: f.temp)
        f.watcher.send("progetti", dirFlag, renamed)
        f.watcher.send("archivio/progetti-vecchi", dirFlag, renamed)
        await f.monitor.waitUntilIdle()
        #expect(document.relativePath == "archivio/progetti-vecchi/alfa/Alfa.md")
        #expect(document.text == "# Alfa\n\ncontenuto")
        #expect(f.navigation.detail == .note("archivio/progetti-vecchi/alfa/Alfa.md"))
        f.editor.close()
    }

    @Test func atomicSaveAtTheSamePathStillReloads() async throws {
        let f = try await makeFixture()
        let document = try #require(f.editor.document)
        let url = f.temp.url.appendingPathComponent("progetti/alfa/Alfa.md")
        let before = document.fileIdentity
        try "# Alfa\n\nriscritta".write(to: url, atomically: true, encoding: .utf8)
        f.watcher.send("progetti/alfa/Alfa.md", fileFlag, created, renamed, modified)
        await f.monitor.waitUntilIdle()
        #expect(document.relativePath == "progetti/alfa/Alfa.md")
        #expect(document.text == "# Alfa\n\nriscritta")
        #expect(document.fileIdentity != before)
        f.editor.close()
    }

    @Test func ownSaveUpdatesTheIdentitySoALaterRenameIsFollowed() async throws {
        let f = try await makeFixture()
        let document = try #require(f.editor.document)
        let before = document.fileIdentity
        document.edit("# Alfa\n\nsalvata da Cortex")
        #expect(document.save())
        #expect(document.fileIdentity != before)
        try mv("progetti/alfa/Alfa.md", "Gamma.md", in: f.temp)
        f.watcher.send("progetti/alfa/Alfa.md", fileFlag, renamed)
        f.watcher.send("Gamma.md", fileFlag, renamed)
        await f.monitor.waitUntilIdle()
        #expect(document.relativePath == "Gamma.md")
        f.editor.close()
    }

    @Test func deletedNoteWithNoCandidateIsStillMissing() async throws {
        let f = try await makeFixture()
        let document = try #require(f.editor.document)
        try FileManager.default.removeItem(at: f.temp.url.appendingPathComponent("progetti/alfa/Alfa.md"))
        f.watcher.send("progetti/alfa/Alfa.md", fileFlag, removed)
        // Un file nuovo qualunque non viene scambiato per la nota.
        try f.temp.write("Nuova.md", "# Nuova")
        f.watcher.send("Nuova.md", fileFlag, created)
        await f.monitor.waitUntilIdle()
        #expect(document.isMissingOnDisk)
        #expect(document.relativePath == "progetti/alfa/Alfa.md")
        f.editor.close()
    }
}

/// Con FSEventStream vero e `mv` da terminale.
@MainActor
@Suite(.serialized)
struct RenameFollowFSEventsTests {
    private func wait(timeout: Duration = .seconds(8), until condition: () -> Bool) async -> Bool {
        let deadline = ContinuousClock.now + timeout
        while ContinuousClock.now < deadline {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return condition()
    }

    @Test func realMvIsFollowed() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("docs/Alfa.md", "# Alfa")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        let monitor = ProjectFileMonitor()
        monitor.watch(project, knowledge: knowledge, editor: editor)
        defer { monitor.stop() }
        editor.open("docs/Alfa.md", in: project, knowledge: knowledge)
        let document = try #require(editor.document)
        document.edit("# Alfa\n\nin corso")
        try await Task.sleep(for: .milliseconds(300))

        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/mv")
        process.arguments = [temp.url.appendingPathComponent("docs/Alfa.md").path, temp.url.appendingPathComponent("Rinominata.md").path]
        try process.run()
        process.waitUntilExit()

        #expect(await wait { document.relativePath == "Rinominata.md" })
        #expect(!document.isMissingOnDisk)
        #expect(document.saveState == .modified)
        #expect(await wait { knowledge.note(id: "Rinominata.md", in: project.id) != nil && knowledge.note(id: "docs/Alfa.md", in: project.id) == nil })
        #expect(document.close() == .saved)
        #expect(try String(contentsOf: temp.url.appendingPathComponent("Rinominata.md"), encoding: .utf8) == "# Alfa\n\nin corso")
    }
}
