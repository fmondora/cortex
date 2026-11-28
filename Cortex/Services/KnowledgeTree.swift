import Foundation

/// Nodo dell'albero Knowledge: una cartella (con figli e conteggio ricorsivo) o una nota.
struct KnowledgeTreeNode: Identifiable, Hashable, Sendable {
    /// Percorso relativo della cartella o della nota.
    let path: String
    let name: String
    /// `nil` per le cartelle.
    let note: KnowledgeNote?
    var children: [KnowledgeTreeNode]
    /// Note contenute, sottocartelle comprese (per una nota: 1).
    var noteCount: Int

    var id: String { (isFolder ? "dir:" : "note:") + path }
    var isFolder: Bool { note == nil }
}

/// Costruzione e filtro dell'albero, funzioni pure (testate in `KnowledgeTreeTests`).
enum KnowledgeTree {
    /// Albero dai metadati delle note (i loro percorsi relativi). Cartelle prima, poi note,
    /// ordinamento naturale («nota 2» prima di «nota 10»). Compaiono le cartelle che contengono
    /// note e quelle in `extraFolders` (cartelle della Knowledge lette dal disco, anche vuote).
    static func build(_ notes: [KnowledgeNote], extraFolders: Set<String> = []) -> [KnowledgeTreeNode] {
        let root = Folder()
        for note in notes {
            let components = note.relativePath.split(separator: "/").map(String.init)
            root.folder(at: components.dropLast()).notes.append(note)
        }
        for path in extraFolders where !path.isEmpty {
            _ = root.folder(at: path.split(separator: "/").map(String.init)[...])
        }
        return root.nodes(prefix: "")
    }

    /// Solo le note che corrispondono a `query` (titolo, percorso, tag) e le cartelle che le
    /// contengono, con i conteggi ricalcolati. Query vuota: albero invariato.
    static func filter(_ nodes: [KnowledgeTreeNode], query: String) -> [KnowledgeTreeNode] {
        let query = query.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return nodes }
        return nodes.compactMap { node in
            if let note = node.note {
                return note.matches(query) ? node : nil
            }
            let children = filter(node.children, query: query)
            guard !children.isEmpty else { return nil }
            var folder = node
            folder.children = children
            folder.noteCount = children.reduce(0) { $0 + $1.noteCount }
            return folder
        }
    }

    /// Percorsi di tutte le cartelle dell'albero (per espanderle durante il filtro).
    static func folderPaths(_ nodes: [KnowledgeTreeNode]) -> Set<String> {
        var paths = Set<String>()
        for node in nodes where node.isFolder {
            paths.insert(node.path)
            paths.formUnion(folderPaths(node.children))
        }
        return paths
    }

    /// Cartelle antenate di un percorso: «a/b/c.md» → ["a", "a/b"].
    static func ancestors(of path: String) -> [String] {
        let components = path.split(separator: "/").dropLast()
        return components.indices.map { components[...$0].joined(separator: "/") }
    }

    private final class Folder {
        var folders: [String: Folder] = [:]
        var notes: [KnowledgeNote] = []

        func folder(at components: ArraySlice<String>) -> Folder {
            var current = self
            for name in components {
                if let next = current.folders[name] {
                    current = next
                } else {
                    let next = Folder()
                    current.folders[name] = next
                    current = next
                }
            }
            return current
        }

        func nodes(prefix: String) -> [KnowledgeTreeNode] {
            let folderNodes = folders.keys
                .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
                .map { name -> KnowledgeTreeNode in
                    let path = prefix.isEmpty ? name : prefix + "/" + name
                    let children = folders[name]!.nodes(prefix: path)
                    return KnowledgeTreeNode(
                        path: path,
                        name: name,
                        note: nil,
                        children: children,
                        noteCount: children.reduce(0) { $0 + $1.noteCount }
                    )
                }
            let noteNodes = notes
                .sorted {
                    let order = $0.title.localizedStandardCompare($1.title)
                    return order == .orderedSame
                        ? $0.fileName.localizedStandardCompare($1.fileName) == .orderedAscending
                        : order == .orderedAscending
                }
                .map { KnowledgeTreeNode(path: $0.relativePath, name: $0.title, note: $0, children: [], noteCount: 1) }
            return folderNodes + noteNodes
        }
    }
}
