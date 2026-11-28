import AppKit

/// Selezione di cartelle tramite NSOpenPanel.
@MainActor
enum FolderPicker {
    static func chooseFolders() -> [URL] {
        let panel = NSOpenPanel()
        panel.title = "Aggiungi progetto"
        panel.message = "Scegli una o più cartelle da aggiungere a Cortex."
        panel.prompt = "Aggiungi"
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        panel.canCreateDirectories = true
        return panel.runModal() == .OK ? panel.urls : []
    }
}
