import Foundation
import Observation

/// Scelta del tema: progetto > app > «Sistema macOS». Funzione pura, testata.
enum ThemeResolver {
    static func resolve(projectThemeID: String?, appThemeID: String?, available: [DesignTokens]) -> DesignTokens {
        for id in [projectThemeID, appThemeID].compactMap({ $0 }) {
            if let theme = available.first(where: { $0.id == id }) { return theme }
        }
        return available.first { $0.id == DesignTokens.system.id } ?? .system
    }
}

/// Temi disponibili (inclusi nel bundle + personalizzati) e tema scelto per l'app.
@Observable
@MainActor
final class ThemeStore {
    static let appThemeKey = "appThemeID"
    /// Prefisso dei file di tema nel bundle (`theme-system.json`, `theme-teamsystem.json`).
    static let bundlePrefix = "theme-"

    private(set) var builtIn: [DesignTokens] = []
    private(set) var custom: [DesignTokens] = []
    /// Errori di lettura dei temi personalizzati già installati.
    private(set) var loadErrors: [String] = []

    var all: [DesignTokens] { builtIn + custom }

    var appThemeID: String {
        didSet { defaults.set(appThemeID, forKey: Self.appThemeKey) }
    }

    @ObservationIgnored let directory: URL
    @ObservationIgnored private let defaults: UserDefaults

    /// ~/Library/Application Support/Cortex/Themes
    nonisolated static var defaultDirectory: URL {
        URL.applicationSupportDirectory
            .appendingPathComponent("Cortex", isDirectory: true)
            .appendingPathComponent("Themes", isDirectory: true)
    }

    init(directory: URL = ThemeStore.defaultDirectory, defaults: UserDefaults = .standard, bundle: Bundle = .main) {
        self.directory = directory
        self.defaults = defaults
        appThemeID = defaults.string(forKey: Self.appThemeKey) ?? DesignTokens.system.id
        builtIn = Self.loadBuiltIn(from: bundle)
        loadCustom()
    }

    var appTheme: DesignTokens {
        ThemeResolver.resolve(projectThemeID: nil, appThemeID: appThemeID, available: all)
    }

    func tokens(for project: Project?) -> DesignTokens {
        ThemeResolver.resolve(projectThemeID: project?.themeID, appThemeID: appThemeID, available: all)
    }

    func theme(id: String) -> DesignTokens? {
        all.first { $0.id == id }
    }

    // MARK: - Caricamento

    static func loadBuiltIn(from bundle: Bundle) -> [DesignTokens] {
        let urls = (bundle.urls(forResourcesWithExtension: "json", subdirectory: nil) ?? [])
            .filter { $0.lastPathComponent.hasPrefix(bundlePrefix) }
        var themes = urls.compactMap { try? DesignTokens.decode(Data(contentsOf: $0)) }
        if !themes.contains(where: { $0.id == DesignTokens.system.id }) {
            themes.append(.system)
        }
        // «Sistema macOS» per primo, poi in ordine alfabetico.
        return themes.sorted { lhs, rhs in
            if lhs.id == DesignTokens.system.id { return true }
            if rhs.id == DesignTokens.system.id { return false }
            return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
        }
    }

    func loadCustom() {
        let fileManager = FileManager.default
        let files = ((try? fileManager.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)) ?? [])
            .filter { $0.pathExtension.lowercased() == "json" }
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
        var loaded: [DesignTokens] = []
        var errors: [String] = []
        for file in files {
            do {
                let theme = try DesignTokens.decode(Data(contentsOf: file))
                guard !builtIn.contains(where: { $0.id == theme.id }), !loaded.contains(where: { $0.id == theme.id }) else { continue }
                loaded.append(theme)
            } catch {
                errors.append("\(file.lastPathComponent): \(error.localizedDescription)")
            }
        }
        custom = loaded
        loadErrors = errors
    }

    // MARK: - Import

    /// Valida il JSON e lo copia in `directory` come «<id>.json». Un tema personalizzato con lo
    /// stesso id viene sostituito; gli id dei temi inclusi sono riservati.
    @discardableResult
    func importTheme(from url: URL) throws -> DesignTokens {
        let data: Data
        do {
            data = try Data(contentsOf: url)
        } catch {
            throw ThemeError.notJSON(error.localizedDescription)
        }
        let theme = try DesignTokens.decode(data)
        guard !builtIn.contains(where: { $0.id == theme.id }) else { throw ThemeError.reservedID(theme.id) }
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try data.write(to: directory.appendingPathComponent("\(theme.id).json"), options: .atomic)
        loadCustom()
        return theme
    }
}
