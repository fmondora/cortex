import CoreServices
import Foundation
import Testing
@testable import Cortex

/// Le cartelle vuote sono nodi dell'albero: lette dal disco, non tenute in memoria.
@MainActor
@Suite(.serialized)
struct EmptyFolderTests {
    private func folders(_ tree: [KnowledgeTreeNode]) -> Set<String> {
        KnowledgeTree.folderPaths(tree)
    }

    @Test func scanIncludesEmptyFoldersButNotCodeOrHiddenOnes() throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        _ = try temp.makeDirectory("vuota")
        _ = try temp.makeDirectory("annidata/solo-sotto")
        try temp.write("docs/Piano.md", "# Piano")
        try temp.write("docs/.DS_Store", "x")
        try temp.write("src/main.swift", "print(1)")
        _ = try temp.makeDirectory("src/Vuota")
        try temp.write("immagini/foto.png", "png")
        _ = try temp.makeDirectory(".claude/vuota")
        _ = try temp.makeDirectory("node_modules/pkg")

        let result = try KnowledgeScanner().scan(root: temp.url)
        #expect(result.folders == ["", "vuota", "annidata", "annidata/solo-sotto", "docs", "src/Vuota"])

        let tree = KnowledgeTree.build(result.notes, extraFolders: result.folders.subtracting([""]))
        #expect(folders(tree) == ["vuota", "annidata", "annidata/solo-sotto", "docs", "src", "src/Vuota"])
        #expect(tree.first { $0.path == "vuota" }?.noteCount == 0)
    }

    @Test func coldScanFindsFoldersCreatedByTheApp() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)

        let created = try KnowledgeActions.createFolder(name: "Progetti", parent: "", project: project, knowledge: knowledge)
        let nested = try KnowledgeActions.createFolder(name: "2026", parent: created, project: project, knowledge: knowledge)
        var isDirectory: ObjCBool = false
        #expect(FileManager.default.fileExists(atPath: temp.url.appendingPathComponent(nested).path, isDirectory: &isDirectory))
        #expect(isDirectory.boolValue)
        #expect(folders(knowledge.tree(for: project.id)) == ["Progetti", "Progetti/2026"])

        // Riavvio simulato: store nuovo, nessuno stato in memoria.
        let restarted = KnowledgeStore()
        await restarted.refresh(project)
        #expect(folders(restarted.tree(for: project.id)) == ["Progetti", "Progetti/2026"])
        // E anche una riscansione dello stesso store le conserva.
        await knowledge.refresh(project)
        #expect(folders(knowledge.tree(for: project.id)) == ["Progetti", "Progetti/2026"])
    }

    /// `mv` esterno con gli eventi che FSEvents produrrebbe (cartella vecchia e nuova, rinominate).
    @Test func externalMoveWithSyntheticEvents() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        _ = try temp.makeDirectory("vuota")
        _ = try temp.makeDirectory("contenitore/interna")
        _ = try temp.makeDirectory("archivio")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        #expect(folders(knowledge.tree(for: project.id)) == ["vuota", "contenitore", "contenitore/interna", "archivio"])

        let fileManager = FileManager.default
        try fileManager.moveItem(at: temp.url.appendingPathComponent("vuota"), to: temp.url.appendingPathComponent("archivio/vuota"))
        try fileManager.moveItem(at: temp.url.appendingPathComponent("contenitore"), to: temp.url.appendingPathComponent("spostato"))
        let root = temp.url.resolvingSymlinksInPath().path
        let renamedDir = [kFSEventStreamEventFlagItemIsDir, kFSEventStreamEventFlagItemRenamed]
        let events = ["vuota", "archivio/vuota", "contenitore", "spostato"].map {
            FileSystemEvent(path: root + "/" + $0, flags: FSEventStreamEventFlags(renamedDir.reduce(0, |)))
        }
        let changes = ProjectChanges.collect(events, roots: ProjectChanges.candidateRoots(for: temp.url), excluded: KnowledgeScanner.defaultExcludedDirectories)
        await knowledge.apply(changes, in: project)
        #expect(folders(knowledge.tree(for: project.id)) == ["archivio", "archivio/vuota", "spostato", "spostato/interna"])
    }

    /// Lo stesso con un FSEventStream vero e `mv` come da Terminale.
    @Test func externalMoveWithRealFSEvents() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        _ = try temp.makeDirectory("vuota")
        _ = try temp.makeDirectory("contenitore/interna")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        let monitor = ProjectFileMonitor()
        monitor.watch(project, knowledge: knowledge, editor: editor)
        defer { monitor.stop() }
        try await Task.sleep(for: .milliseconds(300))

        for (from, to) in [("vuota", "rinominata"), ("contenitore", "altrove")] {
            let mv = Process()
            mv.executableURL = URL(fileURLWithPath: "/bin/mv")
            mv.arguments = [temp.url.appendingPathComponent(from).path, temp.url.appendingPathComponent(to).path]
            try mv.run()
            mv.waitUntilExit()
            #expect(mv.terminationStatus == 0)
        }
        let expected: Set<String> = ["rinominata", "altrove", "altrove/interna"]
        let deadline = ContinuousClock.now + .seconds(8)
        while ContinuousClock.now < deadline, folders(knowledge.tree(for: project.id)) != expected {
            try await Task.sleep(for: .milliseconds(50))
        }
        await monitor.waitUntilIdle()
        #expect(folders(knowledge.tree(for: project.id)) == expected)
    }

    @Test func inAppMoveKeepsEmptyFoldersAndFollowsTheOpenNote() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("Idee.md", "# Idee")
        _ = try temp.makeDirectory("vuota")
        _ = try temp.makeDirectory("contenitore/interna")
        try temp.write("piena/Nota.md", "# Nota")
        _ = try temp.makeDirectory("archivio")
        let project = Project(folder: temp.url)
        let knowledge = KnowledgeStore()
        await knowledge.refresh(project)
        let editor = NoteEditorModel()
        editor.open("piena/Nota.md", in: project, knowledge: knowledge)
        let document = try #require(editor.document)
        document.edit("# Nota\n\nmodificata")

        #expect(try await KnowledgeActions.moveFolder("vuota", into: "archivio", project: project, knowledge: knowledge, editor: editor) == "archivio/vuota")
        #expect(try await KnowledgeActions.moveFolder("contenitore", into: "archivio", project: project, knowledge: knowledge, editor: editor) == "archivio/contenitore")
        #expect(try await KnowledgeActions.moveFolder("piena", into: "archivio", project: project, knowledge: knowledge, editor: editor) == "archivio/piena")
        #expect(folders(knowledge.tree(for: project.id)) == ["archivio", "archivio/vuota", "archivio/contenitore", "archivio/contenitore/interna", "archivio/piena"])
        #expect(knowledge.note(id: "archivio/piena/Nota.md", in: project.id) != nil)
        #expect(knowledge.note(id: "piena/Nota.md", in: project.id) == nil)
        // La nota aperta è stata salvata prima e ora sta al percorso nuovo.
        #expect(document.relativePath == "archivio/piena/Nota.md")
        #expect(try String(contentsOf: temp.url.appendingPathComponent("archivio/piena/Nota.md"), encoding: .utf8) == "# Nota\n\nmodificata")

        // Di nuovo alla root; dentro sé stessa no.
        #expect(try await KnowledgeActions.moveFolder("archivio/vuota", into: "", project: project, knowledge: knowledge, editor: editor) == "vuota")
        await #expect(throws: NoteFileError.invalidDestination) {
            try await KnowledgeActions.moveFolder("archivio", into: "archivio/contenitore", project: project, knowledge: knowledge, editor: editor)
        }
        #expect(folders(knowledge.tree(for: project.id)).contains("vuota"))

        // Dopo un riavvio simulato l'albero è lo stesso.
        let restarted = KnowledgeStore()
        await restarted.refresh(project)
        #expect(folders(restarted.tree(for: project.id)) == folders(knowledge.tree(for: project.id)))
        editor.close()
    }
}
