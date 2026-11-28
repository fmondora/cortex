import Foundation

/// Richiesta di un nome all'utente (nuova nota, rinomina…), mostrata come alert con campo di testo.
enum KnowledgePrompt: Identifiable, Hashable {
    case newNote(folder: String)
    case newFolder(parent: String)
    case renameNote(id: String)

    var id: String {
        switch self {
        case .newNote(let folder): "new-note:\(folder)"
        case .newFolder(let parent): "new-folder:\(parent)"
        case .renameNote(let id): "rename:\(id)"
        }
    }

    var title: String {
        switch self {
        case .newNote: "Nuova nota"
        case .newFolder: "Nuova cartella"
        case .renameNote: "Rinomina nota"
        }
    }

    var message: String {
        switch self {
        case .newNote(let folder):
            folder.isEmpty ? "La nota verrà creata nella cartella del progetto." : "La nota verrà creata in «\(folder)»."
        case .newFolder(let parent):
            parent.isEmpty ? "La cartella verrà creata nella cartella del progetto." : "La cartella verrà creata in «\(parent)»."
        case .renameNote:
            "Cambia il nome del file. I wikilink delle altre note non vengono aggiornati."
        }
    }

    var placeholder: String {
        switch self {
        case .newNote: "Titolo"
        case .newFolder, .renameNote: "Nome"
        }
    }

    var actionTitle: String {
        switch self {
        case .newNote, .newFolder: "Crea"
        case .renameNote: "Rinomina"
        }
    }

    var initialText: String {
        switch self {
        case .newNote: ""
        case .newFolder: "Nuova cartella"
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
                if !editor.mode.isEditing { editor.mode = .live }
            case .newFolder(let parent):
                let relativePath = try createFolder(name: text, parent: parent, project: project, knowledge: knowledge)
                navigation.reveal(relativePath)
                navigation.setExpanded(relativePath, true)
                navigation.detail = .folder(relativePath)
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

    /// Crea la cartella su disco; resta visibile nell'albero anche finché è vuota.
    static func createFolder(name: String, parent: String, project: Project, knowledge: KnowledgeStore) throws -> String {
        let directory = parent.isEmpty ? project.rootURL : project.rootURL.appendingPathComponent(parent, isDirectory: true)
        let url = try NoteFileService.createFolder(named: name, in: directory)
        let relativePath = join(parent, url.lastPathComponent)
        knowledge.addCreatedFolder(relativePath, in: project.id)
        return relativePath
    }

    static func renameNote(
        id: String,
        to newName: String,
        project: Project,
        knowledge: KnowledgeStore,
        editor: NoteEditorModel
    ) throws -> String {
        // Prima si salva (la nota resta aperta): se la rinomina fallisce o non cambia nulla,
        // l'utente continua a lavorare sulla stessa nota.
        if editor.isOpen(id, in: project.id), let document = editor.document, !document.save() {
            throw RenameError.unsavedChanges(conflict: document.hasConflict)
        }
        let url = project.rootURL.appendingPathComponent(id)
        let renamed = try NoteFileService.rename(url, to: newName)
        let folder = (id as NSString).deletingLastPathComponent
        let relativePath = join(folder, renamed.lastPathComponent)
        guard relativePath != id else { return id }
        // Il file vecchio non esiste più: la nota si riapre col nuovo percorso (già salvata).
        editor.close(relativePath: id)
        knowledge.removeNote(id: id, in: project.id)
        knowledge.reloadMetadata(relativePath: relativePath, in: project)
        return relativePath
    }

    enum RenameError: LocalizedError {
        case unsavedChanges(conflict: Bool)

        var errorDescription: String? {
            switch self {
            case .unsavedChanges(true):
                "La nota è cambiata su disco e ha modifiche non salvate: risolvi prima il conflitto."
            case .unsavedChanges(false):
                "Non è stato possibile salvare la nota prima di rinominarla."
            }
        }
    }

    static func join(_ folder: String, _ name: String) -> String {
        folder.isEmpty ? name : folder + "/" + name
    }
}
