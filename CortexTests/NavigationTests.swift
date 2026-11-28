import Foundation
import Testing
@testable import Cortex

@MainActor
struct NavigationTests {
    @Test func noteFilterResetsWhenProjectChanges() {
        let navigation = NavigationModel()
        navigation.selectedProjectID = UUID()
        navigation.noteFilter = "piano"

        navigation.selectedProjectID = navigation.selectedProjectID
        #expect(navigation.noteFilter == "piano")

        navigation.selectedProjectID = UUID()
        #expect(navigation.noteFilter == "")

        navigation.noteFilter = "x"
        navigation.selectedProjectID = nil
        #expect(navigation.noteFilter == "")
    }

    @Test func sessionsSectionIsNamedSessioniAgenti() {
        #expect(ProjectSection.sessions.title == "Sessioni/Agenti")
    }

    @Test func truncationMessageUsesItalianNumbers() {
        #expect(KnowledgeListView.truncationMessage(limit: 5_000)
            == "Mostrate le prime 5.000 note: la cartella ne contiene altre")
    }

    @Test func projectRowAccessibilityLabel() {
        func label(_ count: Int, status: ProjectStatus = .init(waiting: 0, running: 0), exists: Bool = true) -> String {
            ProjectRow.accessibilityLabel(
                name: "cortex-fixture",
                path: "/tmp/cortex-fixture",
                status: status,
                unresolvedAttentions: count,
                folderExists: exists
            )
        }
        #expect(label(3, status: .init(waiting: 1, running: 2))
            == "cortex-fixture, /tmp/cortex-fixture, 1 ti aspetta · 2 in corso, 3 attenzioni da risolvere")
        #expect(label(1, status: .init(waiting: 1, running: 0))
            == "cortex-fixture, /tmp/cortex-fixture, 1 ti aspetta, 1 attenzione da risolvere")
        #expect(label(0) == "cortex-fixture, /tmp/cortex-fixture, Tutto tranquillo, nessuna attenzione")
        #expect(label(2, exists: false)
            == "cortex-fixture, /tmp/cortex-fixture, Tutto tranquillo, 2 attenzioni da risolvere, la cartella non esiste più")
    }
}

struct NoteFilterTests {
    let notes = [
        KnowledgeScanner.makeNote(relativePath: "docs/Piano.md", content: "# Piano di lavoro", modifiedAt: .now),
        KnowledgeScanner.makeNote(relativePath: "idee.md", content: "# Idee\n#ricerca", modifiedAt: .now),
    ]

    @Test func filtersByTitlePathAndTag() {
        #expect(KnowledgeNote.filter(notes, query: "").count == 2)
        #expect(KnowledgeNote.filter(notes, query: "  ").count == 2)
        #expect(KnowledgeNote.filter(notes, query: "lavoro").map(\.relativePath) == ["docs/Piano.md"])
        #expect(KnowledgeNote.filter(notes, query: "DOCS/").map(\.relativePath) == ["docs/Piano.md"])
        #expect(KnowledgeNote.filter(notes, query: "Ricerca").map(\.relativePath) == ["idee.md"])
        #expect(KnowledgeNote.filter(notes, query: "nulla").isEmpty)
    }
}

@MainActor
struct NoteFilterFocusTests {
    @Test func commandFSwitchesToKnowledgeAndRequestsFocusOnce() {
        let navigation = NavigationModel()
        navigation.section = .attentions
        navigation.requestNoteFilterFocus()

        #expect(navigation.section == .knowledge)
        #expect(navigation.consumeNoteFilterFocus())
        #expect(!navigation.consumeNoteFilterFocus())
    }
}
