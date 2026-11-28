import SwiftUI

struct NoteDetailView: View {
    let note: KnowledgeNote
    let project: Project

    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NavigationModel.self) private var navigation

    /// Blocchi parsati fuori dal main thread; `nil` finché il parsing non è finito.
    @State private var blocks: [MarkdownBlock]?

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
                header
                if !note.tags.isEmpty || !note.wikilinks.isEmpty {
                    metadata.padding(.top, 6)
                }
                Divider().padding(.vertical, 6)
                if let blocks {
                    ForEach(blocks.indices, id: \.self) { index in
                        MarkdownBlockView(block: blocks[index])
                    }
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            .padding(28)
            .frame(maxWidth: 780, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        // Nuova nota → nuova ScrollView: riparte dall'inizio.
        .id(note.id)
        .task(id: parseKey) {
            blocks = nil
            let body = note.body
            blocks = await Task.detached(priority: .userInitiated) {
                MarkdownBlockParser.parse(body)
            }.value
        }
        .environment(\.openURL, OpenURLAction(handler: open))
        .navigationTitle(note.title)
        .toolbar {
            ToolbarItemGroup {
                Button {
                    NSWorkspace.shared.open(fileURL)
                } label: {
                    Label("Apri nell'editor", systemImage: "square.and.pencil")
                }
                .help("Apri con l'app predefinita per i file .md")

                Button {
                    NSWorkspace.shared.activateFileViewerSelecting([fileURL])
                } label: {
                    Label("Mostra nel Finder", systemImage: "folder")
                }
                .help("Mostra nel Finder")
            }
        }
    }

    private var parseKey: String {
        "\(note.relativePath)|\(note.modifiedAt.timeIntervalSinceReferenceDate)"
    }

    private var fileURL: URL {
        project.rootURL.appendingPathComponent(note.relativePath)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(note.title)
                .font(.largeTitle.weight(.semibold))
                .textSelection(.enabled)
            HStack(spacing: 8) {
                Text(note.relativePath)
                Text("·")
                Text("modificata \(note.modifiedAt.formatted(.relative(presentation: .named)))")
            }
            .font(.callout)
            .foregroundStyle(.secondary)
        }
    }

    private var metadata: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !note.tags.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(note.tags, id: \.self) { tag in
                            StatusPill(text: "#\(tag)", color: .purple)
                        }
                    }
                }
            }
            if !note.wikilinks.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Image(systemName: "link")
                            .foregroundStyle(.secondary)
                        ForEach(note.wikilinks, id: \.self) { target in
                            let resolved = knowledgeStore.resolve(wikilink: target, in: project.id)
                            Button(target) {
                                if let resolved { navigation.detail = .note(resolved.id) }
                            }
                            .buttonStyle(.link)
                            .disabled(resolved == nil)
                            .help(resolved?.relativePath ?? "Nota non trovata nel progetto")
                        }
                    }
                    .font(.callout)
                }
            }
        }
    }

    /// Gestisce i wikilink (`cortex-note://…`) e i link Markdown relativi a un'altra nota
    /// (`[x](altra.md)`); al sistema vanno solo http/https/mailto, il resto viene scartato.
    private func open(_ url: URL) -> OpenURLAction.Result {
        if let target = MarkdownInline.wikilinkTarget(from: url) {
            return select(knowledgeStore.resolve(wikilink: target, in: project.id))
        }
        if url.scheme != nil {
            if MarkdownInline.isSafeExternalLink(url) { return .systemAction }
            NSSound.beep()
            return .discarded
        }
        let path = (url.relativeString.removingPercentEncoding ?? url.relativeString)
            .split(separator: "#", maxSplits: 1).first.map(String.init) ?? ""
        guard !path.isEmpty else { return .handled }
        let relative = path.hasPrefix("/") ? String(path.dropFirst()) : (note.folder as NSString).appendingPathComponent(path)
        return select(knowledgeStore.note(atRelativePath: relative, in: project.id))
    }

    private func select(_ target: KnowledgeNote?) -> OpenURLAction.Result {
        if let target {
            navigation.detail = .note(target.id)
        } else {
            NSSound.beep()
        }
        return .handled
    }
}
