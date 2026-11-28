import SwiftUI

/// Dettaglio di una cartella della Knowledge: conteggio e azioni.
struct FolderDetailView: View {
    let path: String
    let project: Project

    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NavigationModel.self) private var navigation

    private var count: Int {
        knowledgeStore.notes(for: project.id).count { $0.relativePath.hasPrefix(path + "/") }
    }

    var body: some View {
        let name = (path as NSString).lastPathComponent
        ContentUnavailableView {
            Label(name, systemImage: "folder")
        } description: {
            Text(count == 0 ? "Cartella vuota." : count == 1 ? "1 nota, sottocartelle comprese." : "\(count) note, sottocartelle comprese.")
        } actions: {
            Button("Nuova nota qui…") { navigation.prompt = .newNote(folder: path) }
            Button("Nuova cartella qui…") { navigation.prompt = .newFolder(parent: path) }
            Button("Mostra nel Finder") {
                NSWorkspace.shared.activateFileViewerSelecting([project.rootURL.appendingPathComponent(path)])
            }
        }
        .navigationTitle(name)
    }
}
