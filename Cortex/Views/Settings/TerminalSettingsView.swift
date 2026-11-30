import SwiftUI

/// Impostazioni › Terminale: font, dimensione, scrollback, ⌥ come Meta, shell, programma
/// predefinito di «Nuovo terminale». Si applicano subito ai terminali aperti.
struct TerminalSettingsView: View {
    @Environment(TerminalStore.self) private var store

    var body: some View {
        let settings = store.settings
        Form {
            Section {
                Picker("Font", selection: binding(\.fontName)) {
                    ForEach(fontChoices(current: settings.fontName), id: \.self) { family in
                        Text(family == TerminalSettings.systemFontName ? "SF Mono (sistema)" : family).tag(family)
                    }
                }
                Stepper(value: binding(\.fontSize), in: TerminalSettings.fontSizeRange, step: 1) {
                    LabeledContent("Dimensione", value: "\(Int(settings.fontSize)) pt")
                }
                .help("Anche dentro il terminale: ⌘+ ingrandisce, ⌘− rimpicciolisce, ⌘0 torna a \(Int(TerminalSettings.defaultFontSize)) pt")
            } header: {
                Text("Testo")
            }

            Section {
                Stepper(value: binding(\.scrollback), in: TerminalSettings.scrollbackRange, step: 1_000) {
                    LabeledContent("Scrollback", value: "\(settings.scrollback.formatted()) righe")
                }
                Toggle("Usa ⌥ come Meta", isOn: binding(\.optionAsMeta))
                    .help("⌥ manda il prefisso ESC (scorciatoie Meta di Emacs, readline). Spento, ⌥ compone i caratteri come @ # [ ] sulla tastiera italiana.")
            } header: {
                Text("Comportamento")
            } footer: {
                Text("Lo scrollback non viene salvato: chiudendo l'app i terminali si riaprono vuoti.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Section {
                TextField("Shell", text: binding(\.shellPath), prompt: Text(ProcessInfo.processInfo.environment["SHELL"] ?? TerminalCommandBuilder.fallbackShell))
                Picker("«Nuovo terminale» apre", selection: binding(\.defaultProgram)) {
                    ForEach(TerminalProgram.allCases) { program in
                        Text(program.label).tag(program)
                    }
                }
            } header: {
                Text("Avvio")
            } footer: {
                Text("Vuoto = la shell dell'utente ($SHELL), avviata come login shell (-l) per avere lo stesso PATH di Terminal.app. Gli agenti partono dalla stessa shell con -l -i e i comandi di Impostazioni › Agenti, in forma interattiva (senza -p).")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .formStyle(.grouped)
        .frame(width: 480)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func binding<Value>(_ keyPath: WritableKeyPath<TerminalSettings, Value>) -> Binding<Value> {
        Binding(
            get: { store.settings[keyPath: keyPath] },
            set: { value in
                var settings = store.settings
                settings[keyPath: keyPath] = value
                store.updateSettings(settings)
            }
        )
    }

    private func fontChoices(current: String) -> [String] {
        let families = TerminalFonts.monospacedFamilies
        return families.contains(current) ? families : families + [current]
    }
}
