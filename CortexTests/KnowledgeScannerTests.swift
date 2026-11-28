import Foundation
import Testing
@testable import Cortex

struct KnowledgeScannerTests {
    @Test func findsMarkdownRecursivelyAndSkipsExcludedFolders() throws {
        let temp = try TemporaryDirectory()
        try temp.write("README.md", "# Leggimi")
        try temp.write("docs/architettura.md", "# Architettura")
        try temp.write("docs/deep/nested/idea.markdown", "idea")
        try temp.write("docs/immagine.png", "")
        try temp.write("note.txt", "non markdown")
        try temp.write(".git/HEAD.md", "no")
        try temp.write("node_modules/pkg/README.md", "no")
        try temp.write("packages/app/node_modules/lib/CHANGELOG.md", "no")
        try temp.write(".obsidian/workspace.md", "no")

        let notes = try KnowledgeScanner().scan(root: temp.url)

        #expect(notes.map(\.relativePath) == [
            "docs/architettura.md",
            "docs/deep/nested/idea.markdown",
            "README.md",
        ])
    }

    @Test func throwsWhenRootIsMissing() {
        let missing = URL(fileURLWithPath: "/tmp/cortex-non-esiste-\(UUID().uuidString)")
        #expect(throws: KnowledgeScanner.ScanError.rootNotFound(missing.path)) {
            try KnowledgeScanner().scan(root: missing)
        }
    }

    @Test func buildsNoteWithTitleLinksTagsAndDate() throws {
        let temp = try TemporaryDirectory()
        let content = """
        ---
        tags: [progetto, "area/ricerca"]
        ---
        # Piano di lavoro

        Vedi [[Architettura]] e [[docs/Decisioni|le decisioni]] #roadmap #q4-2026.
        Anche ![[diagramma.png]] e [[Architettura#Rischi]].
        """
        try temp.write("piano.md", content)

        let note = try #require(try KnowledgeScanner().scan(root: temp.url).first)

        #expect(note.title == "Piano di lavoro")
        #expect(note.wikilinks == ["Architettura", "docs/Decisioni", "diagramma.png"])
        #expect(note.tags == ["progetto", "area/ricerca", "roadmap", "q4-2026"])
        #expect(note.content == content)
        #expect(abs(note.modifiedAt.timeIntervalSinceNow) < 60)
    }

    @Test func followsSymlinkedMarkdownFilesButNotFolders() throws {
        let temp = try TemporaryDirectory()
        let agents = try temp.write("AGENTS.md", "# Agenti")
        try FileManager.default.createSymbolicLink(
            at: temp.url.appendingPathComponent("CLAUDE.md"),
            withDestinationURL: agents
        )
        let docs = try temp.makeDirectory("docs")
        try temp.write("docs/a.md", "a")
        try FileManager.default.createSymbolicLink(
            at: temp.url.appendingPathComponent("loop"),
            withDestinationURL: docs
        )

        // Symlink verso file fuori dal progetto o non Markdown: ignorati.
        let outside = try TemporaryDirectory()
        let secret = try outside.write("segreto.md", "fuori")
        try FileManager.default.createSymbolicLink(
            at: temp.url.appendingPathComponent("esterno.md"),
            withDestinationURL: secret
        )
        let config = try temp.write("config.txt", "non md")
        try FileManager.default.createSymbolicLink(
            at: temp.url.appendingPathComponent("travestito.md"),
            withDestinationURL: config
        )

        let paths = try KnowledgeScanner().scan(root: temp.url).map(\.relativePath)

        #expect(paths == ["AGENTS.md", "CLAUDE.md", "docs/a.md"])
    }

    @Test func readsNonUTF8Files() throws {
        let temp = try TemporaryDirectory()
        let latin1 = try #require("# Caffè perché".data(using: .isoLatin1))
        try latin1.write(to: temp.url.appendingPathComponent("vecchia.md"))

        let note = try #require(try KnowledgeScanner().scan(root: temp.url).first)

        #expect(note.title == "Caffè perché")
    }

    @MainActor
    @Test func resolvesWikilinksWithExtensionAndFolder() async throws {
        let temp = try TemporaryDirectory()
        try temp.write("docs/Decisioni.md", "# Le decisioni")
        let store = KnowledgeStore()
        let project = Project(folder: temp.url)
        await store.refresh(project)

        #expect(store.resolve(wikilink: "Decisioni", in: project.id)?.relativePath == "docs/Decisioni.md")
        #expect(store.resolve(wikilink: "decisioni.md", in: project.id)?.relativePath == "docs/Decisioni.md")
        #expect(store.resolve(wikilink: "docs/Decisioni", in: project.id)?.relativePath == "docs/Decisioni.md")
        #expect(store.resolve(wikilink: "Le decisioni", in: project.id)?.relativePath == "docs/Decisioni.md")
        #expect(store.resolve(wikilink: "Inesistente", in: project.id) == nil)
    }

    @Test func titleFallsBackToFileName() throws {
        let temp = try TemporaryDirectory()
        try temp.write("senza-titolo.md", "Solo testo, nessun heading.")
        let note = try #require(try KnowledgeScanner().scan(root: temp.url).first)
        #expect(note.title == "senza-titolo")
    }
}

struct NoteParserTests {
    @Test func extractsWikilinkParts() {
        let links = NoteParser.wikilinkMatches(in: "[[Nota#Sezione|alias]] e [[Altra]]")
        #expect(links == [
            .init(target: "Nota", heading: "Sezione", alias: "alias"),
            .init(target: "Altra", heading: nil, alias: nil),
        ])
    }

    @Test func wikilinksAreDeduplicatedCaseInsensitively() {
        #expect(NoteParser.wikilinks(in: "[[Idea]] [[idea]] [[Idea|x]]") == ["Idea"])
    }

    @Test func tagRulesFollowObsidian() {
        let text = """
        # Titolo non è un tag
        ## Neanche questo
        #valido #annidato/tag/ #con_underscore #123 #2026a
        url https://example.com/pagina#ancora e [link](#ancora) e &#160;
        parola#attaccata
        """
        #expect(NoteParser.tags(in: text) == ["valido", "annidato/tag", "con_underscore", "2026a"])
    }

    @Test func ignoresCodeBlocksAndInlineCode() {
        let text = """
        Testo #vero e [[Vero]]
        `#inline [[Inline]]`
        ```swift
        let x = "#fence [[Fence]]"
        ```
        """
        #expect(NoteParser.tags(in: text) == ["vero"])
        #expect(NoteParser.wikilinks(in: text) == ["Vero"])
    }

    @Test func headingEdgeCases() {
        #expect(NoteParser.title(of: "# Learning C#", fallback: "x") == "Learning C#")
        #expect(NoteParser.title(of: "# Titolo chiuso ##", fallback: "x") == "Titolo chiuso")
        #expect(NoteParser.title(of: "# `mytool`", fallback: "x") == "`mytool`")
        #expect(NoteParser.title(of: "---\nmeta:\n  title: annidato\ntitle: Vero\n---\n", fallback: "x") == "Vero")
    }

    @Test func fenceClosesOnlyWithSameMarker() {
        let text = """
        ```
        ~~~
        #dentro
        ```
        #fuori
        """
        #expect(NoteParser.tags(in: text) == ["fuori"])
    }

    @Test func noSpuriousTagsFromHeadingLinksAndHTML() {
        let text = ##"[[#Sezione]] <a href="#features">x</a> #ok"##
        #expect(NoteParser.tags(in: text) == ["ok"])
    }

    @Test func readsFrontmatterTagList() {
        let text = """
        ---
        title: Dal frontmatter
        tags:
          - uno
          - "#due"
        ---
        corpo
        """
        #expect(NoteParser.tags(in: text) == ["uno", "due"])
        #expect(NoteParser.title(of: text, fallback: "x") == "Dal frontmatter")
        #expect(NoteParser.splitFrontmatter(text).body == "corpo")
    }
}

struct MarkdownBlockParserTests {
    @Test func parsesCommonBlocks() {
        let markdown = """
        # Titolo
        Primo paragrafo
        su due righe.

        - punto
          - sotto-punto
        1. primo
        - [x] fatto
        > citazione
        ---
        ```sh
        make build
        ```
        """
        #expect(MarkdownBlockParser.parse(markdown) == [
            .heading(level: 1, text: "Titolo"),
            .paragraph("Primo paragrafo\nsu due righe."),
            .listItem(indent: 0, marker: "•", checked: nil, text: "punto"),
            .listItem(indent: 1, marker: "•", checked: nil, text: "sotto-punto"),
            .listItem(indent: 0, marker: "1.", checked: nil, text: "primo"),
            .listItem(indent: 0, marker: "•", checked: true, text: "fatto"),
            .quote("citazione"),
            .rule,
            .code(language: "sh", text: "make build"),
        ])
    }

    @Test func wikilinksBecomeInternalLinks() throws {
        let rendered = MarkdownInline.attributed("vai a [[Mia Nota|qui]]")
        let url = try #require(rendered.runs.compactMap(\.link).first)
        #expect(MarkdownInline.wikilinkTarget(from: url) == "Mia Nota")
        #expect(String(rendered.characters) == "vai a qui")
    }

    @Test func wikilinksInInlineCodeStayText() {
        let rendered = MarkdownInline.attributed("usa `[[wikilink]]` per collegare")
        #expect(rendered.runs.allSatisfy { $0.link == nil })
        #expect(String(rendered.characters) == "usa [[wikilink]] per collegare")
    }
}
