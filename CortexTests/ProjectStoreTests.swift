import Foundation
import Testing
@testable import Cortex

@MainActor
struct ProjectStoreTests {
    @Test func startsEmptyWhenFileIsMissing() throws {
        let temp = try TemporaryDirectory()
        let store = ProjectStore(fileURL: temp.url.appendingPathComponent("projects.json"))
        #expect(store.projects.isEmpty)
        #expect(store.lastError == nil)
    }

    @Test func savesAndReloadsProjects() throws {
        let temp = try TemporaryDirectory()
        let fileURL = temp.url.appendingPathComponent("nested/Cortex/projects.json")
        let alpha = try temp.makeDirectory("alpha")
        let beta = try temp.makeDirectory("beta")

        let store = ProjectStore(fileURL: fileURL)
        let first = store.addProject(at: alpha)
        let second = store.addProject(at: beta)

        #expect(FileManager.default.fileExists(atPath: fileURL.path))

        let reloaded = ProjectStore(fileURL: fileURL)
        #expect(reloaded.projects.map(\.id) == [first.id, second.id])
        #expect(reloaded.projects.map(\.name) == ["alpha", "beta"])
        #expect(reloaded.projects[0].rootPath == alpha.standardizedFileURL.path)
        #expect(abs(reloaded.projects[0].dateAdded.timeIntervalSince(first.dateAdded)) < 1)
    }

    @Test func addingSameFolderTwiceDoesNotDuplicate() throws {
        let temp = try TemporaryDirectory()
        let folder = try temp.makeDirectory("alpha")
        let store = ProjectStore(fileURL: temp.url.appendingPathComponent("projects.json"))

        let first = store.addProject(at: folder)
        let again = store.addProject(at: folder.appendingPathComponent("."))

        #expect(first.id == again.id)
        #expect(store.projects.count == 1)
    }

    @Test func removingProjectPersistsAndKeepsFilesOnDisk() throws {
        let temp = try TemporaryDirectory()
        let fileURL = temp.url.appendingPathComponent("projects.json")
        let folder = try temp.makeDirectory("alpha")
        let note = try temp.write("alpha/nota.md", "# Nota")

        let store = ProjectStore(fileURL: fileURL)
        let project = store.addProject(at: folder)
        store.removeProject(id: project.id)

        #expect(store.projects.isEmpty)
        #expect(ProjectStore(fileURL: fileURL).projects.isEmpty)
        #expect(FileManager.default.fileExists(atPath: note.path))
    }

    @Test func corruptFileIsSetAsideNotOverwritten() throws {
        let temp = try TemporaryDirectory()
        let fileURL = try temp.write("projects.json", "{ non è json")

        let store = ProjectStore(fileURL: fileURL)

        #expect(store.projects.isEmpty)
        #expect(store.lastError != nil)
        #expect(!FileManager.default.fileExists(atPath: fileURL.path))
        let backups = try FileManager.default.contentsOfDirectory(atPath: temp.url.path)
            .filter { $0.hasPrefix("projects.corrupt-") }
        #expect(backups.count == 1)
    }
}
