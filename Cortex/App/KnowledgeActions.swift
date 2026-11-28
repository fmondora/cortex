import Foundation

/// Richiesta di un nome all'utente (nuova nota, rinomina…), mostrata come alert con campo di testo.
enum KnowledgePrompt: Identifiable, Hashable {
    case newNote(folder: String)
    case renameNote(id: String)

    var id: String {
        switch self {
        case .newNote(let folder): "new-note:\(folder)"
        case .renameNote(let id): "rename:\(id)"
        }
    }

    var title: String {
        switch self {
        case .newNote: "Nuova nota"
        case .renameNote: "Rinomina nota"
        }
    }

    var message: String {
        switch self {
        case .newNote(let folder):
            folder.isEmpty ? "La nota verrà creata nella cartella del progetto." : "La nota verrà creata in «\(folder)»."
        case .renameNote:
            "Cambia il nome del file. I wikilink delle altre note non vengono aggiornati."
        }
    }

    var placeholder: String {
        switch self {
        case .newNote: "Titolo"
        case .renameNote: "Nome"
        }
    }

    var actionTitle: String {
        switch self {
        case .newNote: "Crea"
        case .renameNote: "Rinomina"
        }
    }

    var initialText: String {
        switch self {
        case .newNote: ""
        case .renameNote(let id): ((id as NSString).lastPathComponent as NSString).deletingPathExtension
        }
    }
}

/// Azioni sui file della Knowledge condivise fra menu, toolbar e menu contestuali.
@MainActor
enum KnowledgeActions {
    static func perform(
        _ prompt: KnowledgePrompt,
        text: String,
        project: Project,
        knowledge: KnowledgeStore,
        navigation: NavigationModel,
        editor: NoteEditorModel
    ) {
        do {
            switch prompt {
            case .newNote(let folder):
                let relativePath = try createNote(title: text, folder: folder, project: project, knowledge: knowledge)
                navigation.detail = .note(relativePath)
                editor.mode = .edit
            case .renameNote(let id):
                let relativePath = try renameNote(id: id, to: text, project: project, knowledge: knowledge, editor: editor)
                navigation.detail = .note(relativePath)
            }
        } catch {
            navigation.actionError = error.localizedDescription
        }
    }

    /// Crea la nota e la inserisce nella lista senza riscandire. Restituisce il percorso relativo.
    static func createNote(title: String, folder: String, project: Project, knowledge: KnowledgeStore) throws -> String {
        let directory = folder.isEmpty ? project.rootURL : project.rootURL.appendingPathComponent(folder, isDirectory: true)
        let url = try NoteFileService.createNote(title: title, in: directory)
        let relativePath = join(folder, url.lastPathComponent)
        knowledge.reloadMetadata(relativePath: relativePath, in: project)
        return relativePath
    }

    static func renameNote(
        id: String,
        to newName: String,
        project: Project,
        knowledge: KnowledgeStore,
        editor: NoteEditorModel
    ) throws -> String {
        if editor.isOpen(id, in: project.id), let document = editor.document {
            guard document.save() else {
                throw RenameError.unsavedChanges
            }
            editor.close(relativePath: id)
        }
        let url = project.rootURL.appendingPathComponent(id)
        let renamed = try NoteFileService.rename(url, to: newName)
        let folder = (id as NSString).deletingLastPathComponent
        let relativePath = join(folder, renamed.lastPathComponent)
        if relativePath != id { knowledge.removeNote(id: id, in: project.id) }
        knowledge.reloadMetadata(relativePath: relativePath, in: project)
        return relativePath
    }

    enum RenameError: LocalizedError {
        case unsavedChanges

        var errorDescription: String? {
            "La nota ha modifiche non salvate in conflitto con il disco: risolvi prima il conflitto."
        }
    }

    static func join(_ folder: String, _ name: String) -> String {
        folder.isEmpty ? name : folder + "/" + name
    }
}
