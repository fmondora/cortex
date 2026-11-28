import Foundation
import Testing
@testable import Cortex

/// Casi emersi dalla revisione avversariale del round 3.
@MainActor
struct ReviewFixTests {
    private func makeDocument(_ url: URL, root: URL? = nil) -> NoteDocument {
        let document = NoteDocument(
            url: url,
            relativePath: url.lastPathComponent,
            projectID: UUID(),
            projectRoot: root,
            autosave: Debouncer(delay: .seconds(1), clock: ManualClock()),
            watchesDisk: false
        )
        document.load()
        return document
    }

    @Test func closingWithAnOpenConflictWritesARecoveryCopy() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let document = makeDocument(url)
        document.edit("la mia versione")
        try "esterna".write(to: url, atomically: true, encoding: .utf8)
        document.diskDidChange()
        #expect(document.hasConflict)

        let outcome = document.close()

        let copy = temp.url.appendingPathComponent("nota (copia).md")
        #expect(outcome == .recovered(copy))
        #expect(try String(contentsOf: copy, encoding: .utf8) == "la mia versione")
        #expect(try String(contentsOf: url, encoding: .utf8) == "esterna")
    }

    @Test func closingACleanNoteWritesNothingElse() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "a")
        #expect(makeDocument(url).close() == .saved)
        #expect(try FileManager.default.contentsOfDirectory(atPath: temp.url.path) == ["nota.md"])
    }

    @Test func savingThroughASymlinkUpdatesTheTargetAndKeepsTheLink() throws {
        let temp = try TemporaryDirectory()
        let agents = try temp.write("AGENTS.md", "# Agenti")
        let link = temp.url.appendingPathComponent("CLAUDE.md")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: agents)

        let document = makeDocument(link, root: temp.url)
        document.edit("# Agenti aggiornati")
        #expect(document.save())

        let attributes = try FileManager.default.attributesOfItem(atPath: link.path)
        #expect(attributes[.type] as? FileAttributeType == .typeSymbolicLink)
        #expect(try String(contentsOf: agents, encoding: .utf8) == "# Agenti aggiornati")
    }

    @Test func symlinkPointingOutsideTheProjectIsNeverWrittenThrough() throws {
        let temp = try TemporaryDirectory()
        let outside = try TemporaryDirectory()
        let secret = try outside.write("segreto.md", "fuori")
        let link = temp.url.appendingPathComponent("esterno.md")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: secret)

        #expect(NoteDocument.writableTarget(of: link, projectRoot: temp.url) == link)
        let config = try temp.write("config.txt", "x")
        let disguised = temp.url.appendingPathComponent("travestito.md")
        try FileManager.default.createSymbolicLink(at: disguised, withDestinationURL: config)
        #expect(NoteDocument.writableTarget(of: disguised, projectRoot: temp.url) == disguised)

        let document = makeDocument(link, root: temp.url)
        document.edit("sovrascritto?")
        document.save()
        #expect(try String(contentsOf: secret, encoding: .utf8) == "fuori")
    }

    @Test func renameToTheSameNameOrFailingKeepsTheNoteOpen() throws {
        let temp = try TemporaryDirectory()
        try temp.write("nota.md", "# Nota")
        try temp.write("altra.md", "# Altra")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        let editor = NoteEditorModel()
        editor.open("nota.md", in: project, knowledge: knowledge)

        let same = try KnowledgeActions.renameNote(id: "nota.md", to: "nota", project: project, knowledge: knowledge, editor: editor)
        #expect(same == "nota.md")
        #expect(editor.isOpen("nota.md", in: project.id))

        #expect(throws: NoteFileError.alreadyExists("altra.md")) {
            try KnowledgeActions.renameNote(id: "nota.md", to: "altra", project: project, knowledge: knowledge, editor: editor)
        }
        #expect(editor.isOpen("nota.md", in: project.id))

        // Estensione digitata dall'utente: niente «nuova.md.md».
        let renamed = try KnowledgeActions.renameNote(id: "nota.md", to: "nuova.md", project: project, knowledge: knowledge, editor: editor)
        #expect(renamed == "nuova.md")
        #expect(!editor.isOpen("nota.md", in: project.id))
        editor.close()
    }

    @Test func notesCreatedDuringAScanSurviveIt() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("vecchia.md", "# Vecchia")
        let project = Project(folder: temp.url)
        let store = KnowledgeStore()

        let scan = Task { await store.refresh(project) }
        for _ in 0..<100 where store.state(for: project.id) != .loading { await Task.yield() }
        #expect(store.state(for: project.id) == .loading)

        // La scansione non può finire finché teniamo il main actor: la nota nasce «durante».
        try temp.write("nuova.md", "# Nuova")
        let created = try #require(store.reloadMetadata(relativePath: "nuova.md", in: project))
        try FileManager.default.removeItem(at: temp.url.appendingPathComponent("nuova.md"))
        await scan.value

        #expect(store.note(id: created.id, in: project.id) != nil)
        #expect(store.note(id: "vecchia.md", in: project.id) != nil)
    }

    @Test func partialTypographyAndRadiiFallBackToSystem() throws {
        let json = ##"{ "id": "x", "name": "X", "typography": { "family": "Inter", "body": { "size": 14 } }, "radii": { "md": 8 } }"##
        let theme = try DesignTokens.decode(Data(json.utf8))
        #expect(theme.typography.family == "Inter")
        #expect(theme.typography.body.size == 14)
        #expect(theme.typography.h1 == DesignTokens.system.typography.h1)
        #expect(theme.radii.md == 8)
        #expect(theme.radii.sm == DesignTokens.system.radii.sm)
    }
}
