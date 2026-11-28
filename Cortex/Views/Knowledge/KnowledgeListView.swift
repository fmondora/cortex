import SwiftUI

/// Elenco delle note Markdown del progetto e, sotto, dei server MCP (stub).
struct KnowledgeListView: View {
    let project: Project

    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(ActivityStore.self) private var activityStore
    @Environment(NavigationModel.self) private var navigation

    @State private var filter = ""

    var body: some View {
        @Bindable var navigation = navigation

        List(selection: $navigation.detail) {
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
        .searchable(text: $filter, placement: .toolbar, prompt: "Filtra note")
        .toolbar {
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
        .task(id: project.id) {
            filter = ""
            await knowledgeStore.refresh(project)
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
        if knowledgeStore.notes(for: project.id).isEmpty {
            InlineEmptyState(
                title: "Nessuna nota",
                message: "Non ci sono file .md in questa cartella (escluse .git, node_modules e .obsidian).",
                systemImage: "doc.text.magnifyingglass"
            )
        } else if filteredNotes.isEmpty {
            InlineEmptyState(
                title: "Nessun risultato",
                message: "Nessuna nota corrisponde a «\(filter)».",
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
        let notes = knowledgeStore.notes(for: project.id)
        let query = filter.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return notes }
        return notes.filter {
            $0.title.localizedCaseInsensitiveContains(query)
                || $0.relativePath.localizedCaseInsensitiveContains(query)
                || $0.tags.contains { $0.localizedCaseInsensitiveContains(query) }
        }
    }
}

private struct NoteRow: View {
    let note: KnowledgeNote

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(note.title)
                .lineLimit(1)
            HStack(spacing: 6) {
                Text(note.relativePath)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 4)
                Text(note.modifiedAt, format: .relative(presentation: .named))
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
