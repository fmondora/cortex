import SwiftUI
import UniformTypeIdentifiers

/// Impostazioni (⌘,): aspetto (temi), agenti, chat e terminale.
struct SettingsView: View {
    var body: some View {
        TabView {
            AppearanceSettingsView()
                .tabItem { Label("Aspetto", systemImage: "paintpalette") }
            AgentSettingsView()
                .tabItem { Label("Agenti", systemImage: "terminal") }
            ChatSettingsView()
                .tabItem { Label("Chat", systemImage: "bubble.left.and.bubble.right") }
            TerminalSettingsView()
                .tabItem { Label("Terminale", systemImage: "apple.terminal") }
        }
    }
}

/// Tema dell'app e temi personalizzati da file JSON di token.
struct AppearanceSettingsView: View {
    @Environment(ThemeStore.self) private var themeStore
    @State private var message: (text: String, isError: Bool)?

    var body: some View {
        @Bindable var themeStore = themeStore

        Form {
            Section {
                Picker("Tema", selection: $themeStore.appThemeID) {
                    ForEach(themeStore.all) { theme in
                        Text(theme.name).tag(theme.id)
                    }
                }
                ThemeSwatches(tokens: themeStore.appTheme)
            } footer: {
                Text("Ogni progetto può usare un tema diverso: menu contestuale del progetto › Tema del progetto.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Section {
                Button("Carica token da file JSON…", action: importTheme)
                if let message {
                    Label(message.text, systemImage: message.isError ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(message.isError ? Color.red : Color.green)
                        .fixedSize(horizontal: false, vertical: true)
                }
                ForEach(themeStore.loadErrors, id: \.self) { error in
                    Label(error, systemImage: "exclamationmark.triangle")
                        .font(.caption)
                        .foregroundStyle(.orange)
                }
            } header: {
                Text("Temi personalizzati")
            } footer: {
                Text("Il file contiene solo token (colori «#RRGGBB» o «system:nome», tipografia, spaziature, raggi): le chiavi assenti prendono i valori di «Sistema macOS». Viene copiato in ~/Library/Application Support/Cortex/Themes/.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .formStyle(.grouped)
        .frame(width: 480)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func importTheme() {
        let panel = NSOpenPanel()
        panel.title = "Carica token"
        panel.prompt = "Carica"
        panel.allowedContentTypes = [.json]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            let theme = try themeStore.importTheme(from: url)
            themeStore.appThemeID = theme.id
            message = ("Tema «\(theme.name)» caricato.", false)
        } catch {
            message = (error.localizedDescription, true)
        }
    }
}

/// Anteprima dei colori principali del tema.
private struct ThemeSwatches: View {
    let tokens: DesignTokens

    var body: some View {
        let colors = tokens.colors
        HStack(spacing: 6) {
            ForEach(Array([colors.accent, colors.ink, colors.success, colors.warning, colors.danger, colors.info,
                           colors.tagBackground, colors.badgeBackground].enumerated()), id: \.offset) { _, token in
                RoundedRectangle(cornerRadius: 4)
                    .fill(token.style())
                    .frame(width: 22, height: 22)
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(.separator))
            }
        }
        .accessibilityHidden(true)
    }
}
