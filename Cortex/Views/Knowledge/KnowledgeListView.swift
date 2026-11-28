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
                Button {
                    navigation.prompt = .newNote(folder: navigation.targetFolder)
                } label: {
                    Label("Nuova nota", systemImage: "square.and.pencil")
                }
                .help("Nuova nota (⌘N)")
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

        return List(selection: $navigation.detail) {
            Section {
                notesContent
            } header: {
                HStack {
                    Text("Note")
                    Spacer()
                    if !knowledgeStore.notes(for: project.id).isEmpty {
                        Text("\(filteredNotes.count)")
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
                Text("MCP")
            } footer: {
                StubNotice(text: "Server MCP di esempio: nessun processo viene avviato.")
            }
        }
    }

    @ViewBuilder
    private var notesContent: some View {
        let state = knowledgeStore.state(for: project.id)
        let hasNotes = !knowledgeStore.notes(for: project.id).isEmpty
        switch state {
        case .loading where hasNotes, .loaded:
            loadedContent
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
    private var loadedContent: some View {
        if knowledgeStore.isTruncated(project.id) {
            TruncationNotice(limit: knowledgeStore.noteLimit)
        }
        if knowledgeStore.notes(for: project.id).isEmpty {
            InlineEmptyState(
                title: "Nessuna nota",
                message: "Non ci sono file .md in questa cartella (escluse .git, node_modules e .obsidian).",
                systemImage: "doc.text.magnifyingglass"
            )
        } else if filteredNotes.isEmpty {
            InlineEmptyState(
                title: "Nessun risultato",
                message: "Nessuna nota corrisponde a «\(navigation.noteFilter)».",
                systemImage: "magnifyingglass"
            )
        } else {
            ForEach(filteredNotes) { note in
                NoteRow(note: note)
                    .tag(DetailItem.note(note.id))
            }
        }
    }

    private var filteredNotes: [KnowledgeNote] {
        KnowledgeNote.filter(knowledgeStore.notes(for: project.id), query: navigation.noteFilter)
    }
}

/// Campo di ricerca in cima alla lista, con pulsante per svuotarlo.
private struct FilterField: View {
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
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 6))
    }
}

/// Avviso mostrato quando la scansione si è fermata al tetto di note.
private struct TruncationNotice: View {
    let limit: Int

    var body: some View {
        Label {
            Text(KnowledgeListView.truncationMessage(limit: limit))
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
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
                Text(note.relativePath)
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

    var body: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(server.status.color)
                .frame(width: 8, height: 8)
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
                .foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(message)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 6)
        .selectionDisabled()
    }
}
