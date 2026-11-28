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

        let notes = try KnowledgeScanner().scan(root: temp.url).notes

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

        let note = try #require(try KnowledgeScanner().scan(root: temp.url).notes.first)

        #expect(note.title == "Piano di lavoro")
        #expect(NoteParser.wikilinks(in: content) == ["Architettura", "docs/Decisioni", "diagramma.png"])
        #expect(note.tags == ["progetto", "area/ricerca", "roadmap", "q4-2026"])
        #expect(note.fileSize == content.utf8.count)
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

        let paths = try KnowledgeScanner().scan(root: temp.url).notes.map(\.relativePath)

        #expect(paths == ["AGENTS.md", "CLAUDE.md", "docs/a.md"])
    }

    @Test func readsNonUTF8Files() throws {
        let temp = try TemporaryDirectory()
        let latin1 = try #require("# Caffè perché".data(using: .isoLatin1))
        try latin1.write(to: temp.url.appendingPathComponent("vecchia.md"))

        let note = try #require(try KnowledgeScanner().scan(root: temp.url).notes.first)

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
        let note = try #require(try KnowledgeScanner().scan(root: temp.url).notes.first)
        #expect(note.title == "senza-titolo")
    }

    @Test func reportsTruncationWhenMaxNotesIsReached() throws {
        let temp = try TemporaryDirectory()
        for name in ["a", "b", "c"] { try temp.write("\(name).md", "# \(name)") }

        var scanner = KnowledgeScanner()
        scanner.maxNotes = 2
        let truncated = try scanner.scan(root: temp.url)
        #expect(truncated.notes.count == 2)
        #expect(truncated.isTruncated)

        scanner.maxNotes = 3
        let exact = try scanner.scan(root: temp.url)
        #expect(exact.notes.count == 3)
        #expect(!exact.isTruncated)
    }

    @MainActor
    @Test func storeExposesTruncation() async throws {
        let temp = try TemporaryDirectory()
        for name in ["a", "b", "c"] { try temp.write("\(name).md") }
        var scanner = KnowledgeScanner()
        scanner.maxNotes = 1
        let store = KnowledgeStore(scanner: scanner)
        let project = Project(folder: temp.url)

        await store.refresh(project)
        #expect(store.isTruncated(project.id))
        #expect(store.noteLimit == 1)
        #expect(store.notes(for: project.id).count == 1)

        try FileManager.default.removeItem(at: temp.url.appendingPathComponent("b.md"))
        try FileManager.default.removeItem(at: temp.url.appendingPathComponent("c.md"))
        await store.refresh(project)
        #expect(!store.isTruncated(project.id))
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

    @Test func headingTitleDropsInlineTagsButKeepsThemAsTags() {
        #expect(NoteParser.title(of: "# Spazi #ok", fallback: "x") == "Spazi")
        #expect(NoteParser.tags(in: "# Spazi #ok") == ["ok"])
        #expect(NoteParser.title(of: "# Piano #wip di #area/lavoro lavoro", fallback: "x") == "Piano di lavoro")
        #expect(NoteParser.title(of: "# C# guide", fallback: "x") == "C# guide")
        #expect(NoteParser.title(of: "# Issue #12", fallback: "x") == "Issue #12")
        #expect(NoteParser.tags(in: "# Issue #12") == [])
        #expect(NoteParser.title(of: "# Uso di `#define  x` #c", fallback: "x") == "Uso di `#define  x`")
        #expect(NoteParser.title(of: "# Note #wip: dettagli", fallback: "x") == "Note: dettagli")
        #expect(NoteParser.title(of: "# #solo-tag\n# Vero titolo", fallback: "x") == "Vero titolo")
        #expect(NoteParser.title(of: "# #solo-tag", fallback: "file") == "file")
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

struct LazyScanTests {
    @Test func readsOnlyThePrefixForMetadata() throws {
        let temp = try TemporaryDirectory()
        let filler = String(repeating: "testo di riempimento\n", count: 2_000)
        try temp.write("lunga.md", "# Titolo in cima #inizio\n" + filler + "#fondo\n")

        var scanner = KnowledgeScanner()
        scanner.metadataReadLimit = 1_024
        let note = try #require(try scanner.scan(root: temp.url).notes.first)

        #expect(note.title == "Titolo in cima")
        #expect(note.tags == ["inizio"])
    }

    @Test func prefixCutInsideUTF8CharacterStaysUTF8() throws {
        let temp = try TemporaryDirectory()
        // «è» occupa 2 byte: con limite 7 il taglio cade a metà del carattere.
        let url = try temp.write("accenti.md", "# Caffè e tè")
        #expect(KnowledgeScanner.readPrefix(at: url, limit: 7) == "# Caff")
        #expect(KnowledgeScanner.readPrefix(at: url, limit: 1_000) == "# Caffè e tè")
        let empty = try temp.write("vuota.md", "")
        #expect(KnowledgeScanner.readPrefix(at: empty, limit: 10) == "")
    }

    @Test func reusesMetadataOfUnchangedFiles() throws {
        let temp = try TemporaryDirectory()
        try temp.write("a.md", "# A")
        try temp.write("b.md", "# B")
        let first = try KnowledgeScanner().scan(root: temp.url).notes

        // Metadati «falsi» con stessa data e dimensione: se vengono riusati, il file non è stato riletto.
        let fake = first.map {
            KnowledgeNote(title: "cache " + $0.title, relativePath: $0.relativePath, modifiedAt: $0.modifiedAt, fileSize: $0.fileSize, tags: [])
        }
        let fileB = temp.url.appendingPathComponent("b.md")
        try "# B modificata".write(to: fileB, atomically: true, encoding: .utf8)
        let second = try KnowledgeScanner().scan(root: temp.url, previous: fake).notes

        #expect(second.map(\.title) == ["cache A", "B modificata"])
    }
}
