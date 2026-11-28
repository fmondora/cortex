import SwiftUI

/// Elenco delle note Markdown del progetto e, sotto, dei server MCP (stub).
struct KnowledgeListView: View {
    let project: Project

    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation
    @FocusState private var filterFocused: Bool

    var body: some View {
        @Bindable var navigation = navigation

        VStack(spacing: 0) {
            FilterField(text: $navigation.noteFilter, prompt: "Filtra note", isFocused: $filterFocused)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
            Divider()
            list
        }
        .toolbar {
            ToolbarItem {
                Menu {
                    Button("Nuova nota…") { navigation.prompt = .newNote(folder: navigation.targetFolder) }
                    Button("Nuova cartella…") { navigation.prompt = .newFolder(parent: navigation.targetFolder) }
                } label: {
                    Label("Nuovo", systemImage: "square.and.pencil")
                } primaryAction: {
                    navigation.prompt = .newNote(folder: navigation.targetFolder)
                }
                .help("Nuova nota (⌘N) o nuova cartella (⇧⌘N) nella cartella selezionata")
            }
            ToolbarItem {
                Button {
                    Task { await knowledgeStore.refresh(project) }
                } label: {
                    Label("Ricarica", systemImage: "arrow.clockwise")
                }
                .help("Rileggi le note dal disco (⌘R)")
                .disabled(knowledgeStore.state(for: project.id) == .loading)
            }
        }
        // Rilegge a ogni selezione del progetto: così le modifiche fatte fuori da Cortex compaiono
        // e un errore precedente (es. disco non montato) viene ritentato.
        // Il filtro si azzera in `NavigationModel` quando cambia il progetto.
        .task(id: project.id) {
            await knowledgeStore.refresh(project)
        }
        // ⌘F: la richiesta può arrivare prima che questa vista esista (da un'altra sezione).
        .onAppear(perform: focusFilterIfRequested)
        .onChange(of: navigation.pendingNoteFilterFocus) { focusFilterIfRequested() }
    }

    private func focusFilterIfRequested() {
        guard navigation.consumeNoteFilterFocus() else { return }
        // Al primo frame il campo non è ancora nella gerarchia delle viste: rimanda di un giro.
        Task { @MainActor in filterFocused = true }
    }

    private var list: some View {
        @Bindable var navigation = navigation

        // Albero costruito una sola volta per render (header e contenuto lo condividono).
        let tree = filteredTree
        return List(selection: $navigation.detail) {
            Section {
                notesContent(tree)
            } header: {
                HStack {
                    SectionHeader("Note")
                    Spacer()
                    if !knowledgeStore.notes(for: project.id).isEmpty {
                        Text("\(tree.reduce(0) { $0 + $1.noteCount })")
                            .monospacedDigit()
                    }
                }
            }

            Section {
                ForEach(activityStore.activity(for: project.id).mcpServers) { server in
                    MCPServerRow(server: server)
                        .tag(DetailItem.mcpServer(server.id))
                }
            } header: {
                SectionHeader("MCP")
            } footer: {
                StubNotice(text: "Server MCP di esempio: nessun processo viene avviato.")
            }
        }
    }

    @ViewBuilder
    private func notesContent(_ tree: [KnowledgeTreeNode]) -> some View {
        let state = knowledgeStore.state(for: project.id)
        let hasNotes = !knowledgeStore.notes(for: project.id).isEmpty
        switch state {
        case .loading where hasNotes, .loaded:
            loadedContent(tree)
        case .idle, .loading:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Lettura delle note…").foregroundStyle(.secondary)
            }
        case .failed(let message):
            InlineEmptyState(
                title: "Impossibile leggere la cartella",
                message: message,
                systemImage: "exclamationmark.triangle"
            )
        }
    }

    @ViewBuilder
    private func loadedContent(_ tree: [KnowledgeTreeNode]) -> some View {
        if knowledgeStore.isTruncated(project.id) {
            TruncationNotice(limit: knowledgeStore.noteLimit)
        }
        if knowledgeStore.notes(for: project.id).isEmpty, tree.isEmpty {
            InlineEmptyState(
                title: "Nessuna nota",
                message: "Non ci sono file .md in questa cartella (escluse .git, node_modules e .obsidian).",
                systemImage: "doc.text.magnifyingglass"
            )
        } else if tree.isEmpty {
            InlineEmptyState(
                title: "Nessun risultato",
                message: "Nessuna nota corrisponde a «\(navigation.noteFilter)».",
                systemImage: "magnifyingglass"
            )
        } else {
            KnowledgeTreeRows(nodes: tree, project: project)
        }
    }

    /// Albero delle cartelle già filtrato. Costruito a ogni render dai soli metadati: per 5.000
    /// note è un ordinamento in memoria, nessun accesso al disco.
    private var filteredTree: [KnowledgeTreeNode] {
        KnowledgeTree.filter(knowledgeStore.tree(for: project.id), query: navigation.noteFilter)
    }
}

/// Righe dell'albero: cartelle espandibili (DisclosureGroup) e note. Ricorsiva.
private struct KnowledgeTreeRows: View {
    let nodes: [KnowledgeTreeNode]
    let project: Project

    @Environment(NavigationModel.self) private var navigation
    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NoteEditorModel.self) private var editor

    var body: some View {
        ForEach(nodes) { node in
            if let note = node.note {
                NoteRow(note: note)
                    .tag(DetailItem.note(note.id))
                    .contextMenu {
                        Button("Rinomina…") { navigation.prompt = .renameNote(id: note.id) }
                        Button("Nuova nota qui…") { navigation.prompt = .newNote(folder: note.folder) }
                        Divider()
                        Button("Mostra nel Finder") { reveal(note.relativePath) }
                    }
            } else {
                DisclosureGroup(isExpanded: Binding(
                    get: { navigation.isExpanded(node.path) },
                    set: { navigation.setExpanded(node.path, $0) }
                )) {
                    KnowledgeTreeRows(nodes: node.children, project: project)
                } label: {
                    FolderRow(node: node)
                        .tag(DetailItem.folder(node.path))
                        .contextMenu {
                            Button("Nuova nota qui…") { navigation.prompt = .newNote(folder: node.path) }
                            Button("Nuova cartella qui…") { navigation.prompt = .newFolder(parent: node.path) }
                            moveMenu(node.path)
                            Divider()
                            Button("Mostra nel Finder") { reveal(node.path) }
                        }
                }
            }
        }
    }

    private func reveal(_ relativePath: String) {
        NSWorkspace.shared.activateFileViewerSelecting([project.rootURL.appendingPathComponent(relativePath)])
    }

    /// «Sposta in ▸»: la root del progetto e le altre cartelle dell'albero (non sé stessa né le sue sottocartelle).
    private func moveMenu(_ path: String) -> some View {
        let parent = (path as NSString).deletingLastPathComponent
        let destinations = KnowledgeTree.folderPaths(knowledgeStore.tree(for: project.id))
            .filter { $0 != path && !$0.hasPrefix(path + "/") && $0 != parent }
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
        return Menu("Sposta in") {
            Button("Cartella del progetto") { move(path, into: "") }
                .disabled(parent.isEmpty)
            if !destinations.isEmpty { Divider() }
            ForEach(destinations, id: \.self) { destination in
                Button(destination) { move(path, into: destination) }
            }
        }
        .accessibilityLabel("Sposta la cartella in un'altra cartella")
    }

    private func move(_ path: String, into parent: String) {
        let wasExpanded = navigation.isExpanded(path)
        Task {
            do {
                let destination = try await KnowledgeActions.moveFolder(path, into: parent, project: project, knowledge: knowledgeStore, editor: editor)
                navigation.reveal(destination)
                navigation.setExpanded(destination, wasExpanded)
                if navigation.detail == .folder(path) { navigation.detail = .folder(destination) }
            } catch {
                navigation.actionError = error.localizedDescription
            }
        }
    }
}

private struct FolderRow: View {
    let node: KnowledgeTreeNode

    var body: some View {
        HStack(spacing: 6) {
            Label(node.name, systemImage: "folder")
                .lineLimit(2)
            Spacer(minLength: 4)
            Text("\(node.noteCount)")
                .font(.caption)
                .monospacedDigit()
                .themedForeground(\.ink2)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Self.accessibilityLabel(name: node.name, count: node.noteCount))
    }

    static func accessibilityLabel(name: String, count: Int) -> String {
        "\(name), cartella, " + (count == 1 ? "1 nota" : "\(count) note")
    }
}

/// Campo di ricerca in cima alla lista, con pulsante per svuotarlo.
private struct FilterField: View {
    @Environment(\.designTokens) private var tokens
    @Binding var text: String
    let prompt: String
    var isFocused: FocusState<Bool>.Binding

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            TextField(prompt, text: $text)
                .textFieldStyle(.plain)
                .focused(isFocused)
                .help("Filtra per titolo, percorso o tag (⌘F)")
                .onExitCommand { text = "" }
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .help("Svuota il filtro")
                .accessibilityLabel("Svuota il filtro")
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
        .background(tokens.colors.surfaceMuted.style(), in: RoundedRectangle(cornerRadius: tokens.radii.sm))
    }
}

/// Avviso mostrato quando la scansione si è fermata al tetto di note.
private struct TruncationNotice: View {
    let limit: Int

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Label {
            Text(KnowledgeListView.truncationMessage(limit: limit))
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(tokens.colors.warning.style())
        }
        .font(.callout)
        .padding(.vertical, 4)
        .selectionDisabled()
    }
}

extension KnowledgeListView {
    /// «Mostrate le prime 5.000 note: la cartella ne contiene altre».
    static func truncationMessage(limit: Int) -> String {
        // A mano: per la CLDR italiana i numeri di 4 cifre non si raggruppano («5000»).
        var grouped = ""
        for (index, digit) in String(limit).reversed().enumerated() {
            if index > 0, index % 3 == 0 { grouped.append(".") }
            grouped.append(digit)
        }
        return "Mostrate le prime \(String(grouped.reversed())) note: la cartella ne contiene altre"
    }
}

private struct NoteRow: View {
    let note: KnowledgeNote

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(note.title)
                .lineLimit(2)
            HStack(spacing: 6) {
                // Nell'albero la cartella è già visibile: basta il nome del file.
                Text(note.fileName)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 4)
                RelativeDateText(date: note.modifiedAt)
                    .lineLimit(1)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
    }
}

private struct MCPServerRow: View {
    let server: MCPServer

    @Environment(\.designTokens) private var tokens

    var body: some View {
        HStack(spacing: 8) {
            StatusDot(color: server.status.colorToken(tokens), size: 8)
                .help(server.status.label)
            VStack(alignment: .leading, spacing: 2) {
                Text(server.name)
                Text(server.commandLine)
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
        }
        .padding(.vertical, 2)
    }
}

/// Stato vuoto compatto, da usare dentro una sezione di List.
struct InlineEmptyState: View {
    let title: String
    let message: String
    let systemImage: String

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: systemImage)
                .font(.title3)
                .themedForeground(\.ink2)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                    .themedForeground(\.ink)
                Text(message)
                    .font(.callout)
                    .themedForeground(\.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 6)
        .selectionDisabled()
    }
}
