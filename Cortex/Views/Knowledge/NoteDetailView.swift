import SwiftUI

/// Contenuto della nota analizzato fuori dal main thread per la modalità Lettura.
private struct ParsedNote: Sendable {
    var blocks: [MarkdownBlock]
    var tags: [String]
    var wikilinks: [String]

    init(text: String) {
        blocks = MarkdownBlockParser.parse(NoteParser.splitFrontmatter(text).body)
        tags = NoteParser.tags(in: text)
        wikilinks = NoteParser.wikilinks(in: text)
    }
}

struct NoteDetailView: View {
    let note: KnowledgeNote
    let project: Project

    @Environment(KnowledgeStore.self) private var knowledgeStore
    @Environment(NavigationModel.self) private var navigation
    @Environment(NoteEditorModel.self) private var editor
    @Environment(\.designTokens) private var tokens

    @State private var parsedNote: (id: String, value: ParsedNote)?

    /// Contenuto analizzato, solo se appartiene alla nota mostrata (mai quello della precedente).
    private var parsed: ParsedNote? {
        parsedNote?.id == note.id ? parsedNote?.value : nil
    }

    private var document: NoteDocument? {
        editor.isOpen(note.id, in: project.id) ? editor.document : nil
    }

    var body: some View {
        @Bindable var editor = editor

        content
            .safeAreaInset(edge: .top, spacing: 0) {
                if let document, document.isMissingOnDisk {
                    missingBanner(document)
                }
            }
            // Il corpo della nota si legge solo adesso, all'apertura.
            .task(id: note.id) {
                editor.open(note.id, in: project, knowledge: knowledgeStore)
            }
            .onDisappear { editor.close(relativePath: note.id) }
            .navigationTitle(note.title)
            .toolbar {
                ToolbarItem {
                    saveIndicator
                }
                ToolbarItem {
                    Picker("Modalità editor", selection: $editor.mode) {
                        ForEach(NoteEditorModel.Mode.allCases) { mode in
                            Text(mode.title)
                                .accessibilityLabel(mode.accessibilityTitle)
                                .help(mode.accessibilityTitle)
                                .tag(mode)
                        }
                    }
                    .pickerStyle(.segmented)
                    .accessibilityLabel("Modalità editor")
                    .help("Live / Sorgente / Lettura (⌘E per passare alla successiva)")
                }
                ToolbarItemGroup {
                    Button {
                        navigation.prompt = .renameNote(id: note.id)
                    } label: {
                        Label("Rinomina…", systemImage: "character.cursor.ibeam")
                    }
                    .help("Rinomina il file della nota")

                    Button {
                        NSWorkspace.shared.activateFileViewerSelecting([fileURL])
                    } label: {
                        Label("Mostra nel Finder", systemImage: "folder")
                    }
                    .help("Mostra nel Finder")
                }
            }
            .alert(
                "«\(note.fileName)» è cambiata su disco",
                isPresented: Binding(
                    get: { document?.hasConflict == true },
                    set: { _ in }
                )
            ) {
                Button("Ricarica da disco") { document?.reloadFromDisk() }
                Button("Mantieni la mia versione (sovrascrivi)") { document?.overwriteWithMine() }
                Button("Salva come copia", action: saveAsCopy)
            } message: {
                Text("Il file è stato modificato fuori da Cortex mentre lo stavi modificando. Le tue modifiche non sono ancora salvate.")
            }
    }

    @ViewBuilder
    private var content: some View {
        if let document, document.isLoaded {
            if let error = document.loadError {
                ContentUnavailableView(
                    "Impossibile aprire la nota",
                    systemImage: "exclamationmark.triangle",
                    description: Text(error)
                )
            } else if editor.mode.isEditing {
                // Live e Sorgente condividono lo stesso editor: cambiare modalità non tocca il testo.
                MarkdownEditorView(
                    document: document,
                    palette: EditorPalette(tokens: tokens),
                    style: editor.mode == .source ? .source : .live,
                    onOpenLink: openLiveLink
                )
            } else {
                reader(document)
            }
        } else {
            ProgressView().controlSize(.small)
        }
    }

    @ViewBuilder
    private var saveIndicator: some View {
        switch document?.saveState {
        case .modified:
            Text("Modificata")
                .font(.caption)
                .foregroundStyle(.secondary)
                .help("Salvataggio automatico tra poco (⌘S per salvare subito)")
        case .failed(let message):
            Label("Non salvata", systemImage: "exclamationmark.triangle.fill")
                .labelStyle(.titleAndIcon)
                .font(.caption)
                .foregroundStyle(tokens.colors.danger.style())
                .help(message)
        case .saved where editor.mode.isEditing:
            Text("Salvata")
                .font(.caption)
                .foregroundStyle(.tertiary)
        default:
            EmptyView()
        }
    }

    private func reader(_ document: NoteDocument) -> some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
                header
                if let parsed, !parsed.tags.isEmpty || !parsed.wikilinks.isEmpty {
                    metadata(parsed).padding(.top, 6)
                }
                Divider().padding(.vertical, 6)
                if let parsed {
                    ForEach(parsed.blocks.indices, id: \.self) { index in
                        MarkdownBlockView(block: parsed.blocks[index])
                    }
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            .padding(28)
            .themedFont(.body)
            .frame(maxWidth: 780, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        // Nuova nota → nuova ScrollView: riparte dall'inizio.
        .id(note.id)
        .task(id: "\(note.id)|\(document.textVersion)") {
            let text = document.text
            let id = note.id
            let value = await Task.detached(priority: .userInitiated) {
                ParsedNote(text: text)
            }.value
            parsedNote = (id, value)
        }
        .environment(\.openURL, OpenURLAction(handler: open))
    }

    private var fileURL: URL {
        project.rootURL.appendingPathComponent(note.relativePath)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(note.title)
                .themedFont(.title)
                .themedForeground(\.ink)
                .textSelection(.enabled)
            HStack(spacing: 8) {
                Text(note.relativePath)
                Text("·")
                RelativeDateText(date: note.modifiedAt, prefix: "modificata ")
            }
            .themedFont(.small)
            .themedForeground(\.ink2)
        }
    }

    private func metadata(_ parsed: ParsedNote) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if !parsed.tags.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(parsed.tags, id: \.self) { tag in
                            TagChip(tag: tag)
                        }
                    }
                }
            }
            if !parsed.wikilinks.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Image(systemName: "link")
                            .foregroundStyle(.secondary)
                        ForEach(parsed.wikilinks, id: \.self) { target in
                            let resolved = knowledgeStore.resolve(wikilink: target, in: project.id)
                            Button(target) {
                                if let resolved { navigation.detail = .note(resolved.id) }
                            }
                            .buttonStyle(.plain)
                            .foregroundStyle((resolved == nil ? tokens.colors.ink3 : tokens.colors.wikilinkForeground).style())
                            .onHover { inside in
                                if resolved != nil { (inside ? NSCursor.pointingHand : NSCursor.arrow).set() }
                            }
                            .disabled(resolved == nil)
                            .help(resolved?.relativePath ?? "Nota non trovata nel progetto")
                        }
                    }
                    .font(.callout)
                }
            }
        }
    }

    /// Avviso discreto: il file è sparito, il testo no. Si ricrea solo su richiesta.
    private func missingBanner(_ document: NoteDocument) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "exclamationmark.triangle")
                .foregroundStyle(tokens.colors.danger.style())
                .accessibilityHidden(true)
            Text("Il file non esiste più su disco")
                .themedForeground(\.ink)
            Spacer(minLength: 8)
            Button("Ricrea il file") {
                if !document.recreateOnDisk() {
                    navigation.actionError = "Non è stato possibile ricreare «\(note.fileName)»."
                }
            }
            .help("Riscrive «\(note.relativePath)» con il testo attuale")
        }
        .font(.callout)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
        .overlay(alignment: .bottom) { Divider() }
        .accessibilityElement(children: .combine)
    }

    private func saveAsCopy() {
        guard let document else { return }
        do {
            // La nota aperta diventa la copia, con l'editor intatto: la si seleziona.
            _ = try document.saveAsCopy()
            navigation.detail = .note(document.relativePath)
        } catch {
            navigation.actionError = error.localizedDescription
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

    /// ⌘-clic nell'editor Live: stessa risoluzione della Lettura; i link esterni sicuri vanno al browser.
    private func openLiveLink(_ target: LiveLinkTarget) {
        switch target {
        case .wikilink(let name):
            _ = select(knowledgeStore.resolve(wikilink: name, in: project.id))
        case .url(let string):
            guard let url = URL(string: string) ?? string.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed).flatMap(URL.init(string:)) else {
                NSSound.beep()
                return
            }
            if url.scheme != nil {
                if MarkdownInline.isSafeExternalLink(url) { NSWorkspace.shared.open(url) } else { NSSound.beep() }
            } else {
                _ = open(url)
            }
        }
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
