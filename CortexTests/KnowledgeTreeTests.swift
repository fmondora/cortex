import Foundation
import Testing
@testable import Cortex

struct KnowledgeTreeTests {
    private func notes(_ items: [(String, String)]) -> [KnowledgeNote] {
        items.map { KnowledgeScanner.makeNote(relativePath: $0.0, content: $0.1, modifiedAt: .now) }
    }

    /// Rappresentazione compatta dell'albero: «docs/ (3)», «  nota».
    private func outline(_ nodes: [KnowledgeTreeNode], depth: Int = 0) -> [String] {
        nodes.flatMap { node -> [String] in
            let indent = String(repeating: "  ", count: depth)
            if node.isFolder {
                return ["\(indent)\(node.name)/ (\(node.noteCount))"] + outline(node.children, depth: depth + 1)
            }
            return ["\(indent)\(node.name)"]
        }
    }

    let sample = [
        ("README.md", "# Leggimi"),
        ("nota 10.md", "# Nota 10"),
        ("nota 2.md", "# Nota 2"),
        ("docs/architettura.md", "# Architettura #design"),
        ("docs/deep/idea.md", "# Idea"),
        ("Diario/2026-11-28.md", "# Venerdì"),
    ]

    @Test func buildsFoldersFirstWithRecursiveCountsAndNaturalOrder() {
        let tree = KnowledgeTree.build(notes(sample))
        #expect(outline(tree) == [
            "Diario/ (1)",
            "  Venerdì",
            "docs/ (2)",
            "  deep/ (1)",
            "    Idea",
            "  Architettura",
            "Leggimi",
            "Nota 2",
            "Nota 10",
        ])
        #expect(tree.first { $0.name == "docs" }?.children.first?.path == "docs/deep")
    }

    @Test func emptyFoldersOnlyWhenCreatedByUser() {
        let tree = KnowledgeTree.build(notes([("a.md", "# A")]), extraFolders: ["nuova", "docs/sotto"])
        #expect(outline(tree) == [
            "docs/ (0)",
            "  sotto/ (0)",
            "nuova/ (0)",
            "A",
        ])
    }

    @Test func filterKeepsOnlyFoldersWithResultsAndRecounts() {
        let tree = KnowledgeTree.build(notes(sample), extraFolders: ["vuota"])
        #expect(outline(KnowledgeTree.filter(tree, query: "design")) == ["docs/ (1)", "  Architettura"])
        // Il percorso conta: «deep» trova la nota nella sottocartella.
        #expect(outline(KnowledgeTree.filter(tree, query: "deep")) == ["docs/ (1)", "  deep/ (1)", "    Idea"])
        #expect(KnowledgeTree.filter(tree, query: "nulla").isEmpty)
        #expect(KnowledgeTree.filter(tree, query: "  ") == tree)

        let filtered = KnowledgeTree.filter(tree, query: "a")
        #expect(KnowledgeTree.folderPaths(filtered).isSubset(of: ["Diario", "docs", "docs/deep"]))
    }

    @Test func ancestors() {
        #expect(KnowledgeTree.ancestors(of: "a/b/c.md") == ["a", "a/b"])
        #expect(KnowledgeTree.ancestors(of: "c.md").isEmpty)
    }
}

@MainActor
struct FolderExpansionTests {
    @Test func filterExpandsEverythingAndRestoresPreviousStateWhenCleared() {
        let navigation = NavigationModel()
        navigation.setExpanded("docs", true)
        #expect(navigation.isExpanded("docs"))
        #expect(!navigation.isExpanded("Diario"))

        navigation.noteFilter = "idea"
        #expect(navigation.isExpanded("Diario"))
        navigation.setExpanded("docs", false)
        #expect(!navigation.isExpanded("docs"))

        navigation.noteFilter = ""
        #expect(navigation.isExpanded("docs"))
        #expect(!navigation.isExpanded("Diario"))
    }

    @Test func selectingANoteRevealsItsFolders() {
        let navigation = NavigationModel()
        navigation.detail = .note("docs/deep/idea.md")
        #expect(navigation.isExpanded("docs"))
        #expect(navigation.isExpanded("docs/deep"))
        #expect(navigation.targetFolder == "docs/deep")
        navigation.detail = .folder("Diario")
        #expect(navigation.targetFolder == "Diario")
    }

    @Test func createsFolderWithUniqueName() throws {
        let temp = try TemporaryDirectory()
        let first = try NoteFileService.createFolder(named: "Nuova cartella", in: temp.url)
        let second = try NoteFileService.createFolder(named: "Nuova cartella", in: temp.url)
        #expect(first.lastPathComponent == "Nuova cartella")
        #expect(second.lastPathComponent == "Nuova cartella 2")
        #expect(throws: NoteFileError.invalidName) { try NoteFileService.createFolder(named: "  ", in: temp.url) }
    }
}
