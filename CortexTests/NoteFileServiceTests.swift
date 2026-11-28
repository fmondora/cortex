import Foundation
import Testing
@testable import Cortex

struct NoteFileServiceTests {
    @Test func saveIsAtomicAndPreservesEncoding() throws {
        let temp = try TemporaryDirectory()
        let url = temp.url.appendingPathComponent("vecchia.md")
        try #require("# Caffè".data(using: .windowsCP1252)).write(to: url)

        let loaded = try NoteFileService.load(url)
        #expect(loaded.encoding == .windowsCP1252)
        let result = try NoteFileService.save("# Caffè perché", to: url, encoding: loaded.encoding, expected: loaded.fingerprint)

        #expect(result.encoding == .windowsCP1252)
        #expect(try Data(contentsOf: url) == "# Caffè perché".data(using: .windowsCP1252))
        // Nessun file temporaneo lasciato accanto alla nota.
        #expect(try FileManager.default.contentsOfDirectory(atPath: temp.url.path) == ["vecchia.md"])
    }

    @Test func atomicSaveReplacesTheFile() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "prima")
        let inodeBefore = try FileManager.default.attributesOfItem(atPath: url.path)[.systemFileNumber] as? Int
        let loaded = try NoteFileService.load(url)
        try NoteFileService.save("dopo", to: url, expected: loaded.fingerprint)
        let inodeAfter = try FileManager.default.attributesOfItem(atPath: url.path)[.systemFileNumber] as? Int

        #expect(try String(contentsOf: url, encoding: .utf8) == "dopo")
        // Scrittura atomica = file nuovo rinominato sopra il vecchio: chi legge non vede mai metà file.
        #expect(inodeBefore != inodeAfter)
    }

    @Test func unencodableTextFallsBackToUTF8() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "x")
        let result = try NoteFileService.save("emoji 🚀", to: url, encoding: .windowsCP1252, expected: nil)
        #expect(result.encoding == .utf8)
        #expect(try String(contentsOf: url, encoding: .utf8) == "emoji 🚀")
    }

    @Test func detectsExternalChangeBetweenLoadAndSave() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "originale")
        let loaded = try NoteFileService.load(url)

        try "cambiata da un altro editor".write(to: url, atomically: true, encoding: .utf8)

        #expect(throws: NoteFileError.conflict) {
            try NoteFileService.save("la mia versione", to: url, expected: loaded.fingerprint)
        }
        #expect(try String(contentsOf: url, encoding: .utf8) == "cambiata da un altro editor")

        // Sovrascrittura esplicita.
        try NoteFileService.save("la mia versione", to: url, expected: nil)
        #expect(try String(contentsOf: url, encoding: .utf8) == "la mia versione")
    }

    @Test func newNoteGetsUniqueNameFromTitle() throws {
        let temp = try TemporaryDirectory()
        let first = try NoteFileService.createNote(title: "", in: temp.url)
        let second = try NoteFileService.createNote(title: "  ", in: temp.url)
        let titled = try NoteFileService.createNote(title: "Piano: Q1/Q2", in: temp.url)
        let hidden = try NoteFileService.createNote(title: ".segreto", in: temp.url.appendingPathComponent("sub"))

        #expect(first.lastPathComponent == "Senza titolo.md")
        #expect(second.lastPathComponent == "Senza titolo 2.md")
        #expect(titled.lastPathComponent == "Piano- Q1-Q2.md")
        #expect(hidden.lastPathComponent == "segreto.md")
        #expect(try String(contentsOf: titled, encoding: .utf8) == "# Piano: Q1/Q2\n\n")
        #expect(try String(contentsOf: first, encoding: .utf8) == "# Senza titolo\n\n")
    }

    @Test func renameChangesFileNameAndRefusesCollisions() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("docs/vecchio.markdown", "# Contenuto")
        try temp.write("docs/occupato.markdown", "x")

        let renamed = try NoteFileService.rename(url, to: "Nuovo nome")
        #expect(renamed.lastPathComponent == "Nuovo nome.markdown")
        #expect(!FileManager.default.fileExists(atPath: url.path))
        #expect(try String(contentsOf: renamed, encoding: .utf8) == "# Contenuto")

        #expect(throws: NoteFileError.alreadyExists("occupato.markdown")) {
            try NoteFileService.rename(renamed, to: "occupato")
        }
        #expect(throws: NoteFileError.invalidName) {
            try NoteFileService.rename(renamed, to: "  ")
        }

        // Solo maiuscole/minuscole: funziona anche su filesystem case-insensitive.
        let recased = try NoteFileService.rename(renamed, to: "NUOVO NOME")
        #expect(recased.lastPathComponent == "NUOVO NOME.markdown")
        let names = try FileManager.default.contentsOfDirectory(atPath: temp.url.appendingPathComponent("docs").path).sorted()
        #expect(names == ["NUOVO NOME.markdown", "occupato.markdown"])
    }

    @Test func saveCopyDoesNotOverwrite() throws {
        let temp = try TemporaryDirectory()
        let url = try temp.write("nota.md", "disco")
        let copy = try NoteFileService.saveCopy("mia", of: url, encoding: .utf8)
        let copy2 = try NoteFileService.saveCopy("mia 2", of: url, encoding: .utf8)
        #expect(copy.lastPathComponent == "nota (copia).md")
        #expect(copy2.lastPathComponent == "nota (copia) 2.md")
        #expect(try String(contentsOf: url, encoding: .utf8) == "disco")
    }
}
