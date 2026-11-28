import Foundation
import Testing
@testable import Cortex

struct DesignTokensTests {
    private func decode(_ json: String) throws -> DesignTokens {
        try DesignTokens.decode(Data(json.utf8))
    }

    private func bundled(_ name: String) throws -> DesignTokens {
        let url = try #require(Bundle.main.url(forResource: name, withExtension: "json"))
        return try DesignTokens.decode(Data(contentsOf: url))
    }

    @Test func bundledSystemThemeMatchesTheNativeDefaults() throws {
        // Il JSON incluso e il fallback in codice devono coincidere: è il look attuale.
        #expect(try bundled("theme-system") == DesignTokens.system)
    }

    @Test func bundledTeamSystemThemeUsesBrandTokens() throws {
        let theme = try bundled("theme-teamsystem")
        #expect(theme.name == "TeamSystem")
        #expect(theme.colors.accent.light == ColorValue(string: "#3065ab"))
        #expect(theme.colors.accent.dark == ColorValue(string: "#63bbe8"))
        #expect(theme.colors.tagBackground.light.string == "#cfe8fa")
        #expect(theme.colors.wikilinkForeground.dark?.string == "#7ec4ee")
        #expect(theme.colors.badgeBackground.light.string == "#e63076")
        #expect(theme.colors.danger.light.string == "#bc0d6d")
        #expect(theme.typography.family == "Roboto")
        #expect(theme.typography.body.size == 13)
        #expect(theme.typography.eyebrow?.uppercase == true)
        #expect(theme.spacing == [4, 8, 12, 16, 20, 24, 32, 48, 64])
        #expect(theme.radii == .init(xs: 3, sm: 6, md: 10, lg: 16, pill: 999))
    }

    @Test func parsesColorValues() {
        #expect(ColorValue(string: "#FF8000") == .rgb(red: 1, green: 128.0 / 255, blue: 0, alpha: 1))
        #expect(ColorValue(string: "#ff800080")?.string == "#ff800080")
        #expect(ColorValue(string: "system:accent") == .system("accent"))
        #expect(ColorValue(string: "#12ZZ00") == nil)
        #expect(ColorValue(string: "123456") == nil)
        #expect(ColorValue(string: "system:rosa") == nil)
    }

    @Test func partialThemeFallsBackToSystemValues() throws {
        let theme = try decode(##"{ "id": "mio", "name": "Mio", "colors": { "accent": "#112233" } }"##)
        #expect(theme.colors.accent.light.string == "#112233")
        #expect(theme.colors.ink == DesignTokens.system.colors.ink)
        #expect(theme.typography == DesignTokens.system.typography)
        #expect(theme.radii == DesignTokens.system.radii)
    }

    @Test func invalidThemesHaveClearErrors() {
        #expect(throws: ThemeError.self) { try decode("{ non è json") }
        #expect(throws: ThemeError.missingKey(path: "id")) { try decode(##"{ "name": "X" }"##) }
        #expect(throws: ThemeError.invalidValue(path: "colors.accent", value: "blu", expected: "un colore «#RRGGBB» o «system:nome»")) {
            try decode(##"{ "id": "x", "name": "X", "colors": { "accent": "blu" } }"##)
        }
        #expect(throws: ThemeError.invalidValue(path: "colors.ink", value: "#12", expected: "un colore «#RRGGBB» o «system:nome»")) {
            try decode(##"{ "id": "x", "name": "X", "colors": { "ink": { "light": "#12" } } }"##)
        }
        #expect(throws: ThemeError.unknownKey(path: "colors.acent")) {
            try decode(##"{ "id": "x", "name": "X", "colors": { "acent": "#112233" } }"##)
        }
        #expect(throws: ThemeError.self) {
            try decode(##"{ "id": "con spazi", "name": "X" }"##)
        }
        let typography = #"""
        { "id": "x", "name": "X", "typography": {
          "title": { "size": 20 }, "h1": { "size": 20 }, "h2": { "size": 18 }, "h3": { "size": 16 },
          "body": { "size": 13, "weight": "grassetto" }, "small": { "size": 11 }, "caption": { "size": 10 } } }
        """#
        #expect(throws: ThemeError.self) { try decode(typography) }

        // Il messaggio dice dove e cosa.
        let message = ThemeError.invalidValue(path: "colors.accent", value: "blu", expected: "un colore").errorDescription
        #expect(message == "Valore non valido per «colors.accent»: «blu». Atteso un colore.")
    }

    @Test func resolvesProjectThenAppThenDefault() {
        let teamsystem = DesignTokens(id: "teamsystem", name: "TS", colors: DesignTokens.system.colors,
                                      typography: DesignTokens.system.typography, spacing: [], radii: DesignTokens.system.radii)
        var custom = teamsystem
        custom.id = "mio"
        let available = [DesignTokens.system, teamsystem, custom]

        #expect(ThemeResolver.resolve(projectThemeID: "mio", appThemeID: "teamsystem", available: available).id == "mio")
        #expect(ThemeResolver.resolve(projectThemeID: nil, appThemeID: "teamsystem", available: available).id == "teamsystem")
        // Tema del progetto non più disponibile (file cancellato): si passa a quello dell'app.
        #expect(ThemeResolver.resolve(projectThemeID: "sparito", appThemeID: "teamsystem", available: available).id == "teamsystem")
        #expect(ThemeResolver.resolve(projectThemeID: nil, appThemeID: nil, available: available).id == "system")
        #expect(ThemeResolver.resolve(projectThemeID: "x", appThemeID: "y", available: []) == .system)
    }
}

@MainActor
struct ThemeStoreTests {
    private func makeStore(_ temp: TemporaryDirectory) throws -> ThemeStore {
        let defaults = try #require(UserDefaults(suiteName: "cortex-tests-\(UUID().uuidString)"))
        return ThemeStore(directory: temp.url.appendingPathComponent("Themes"), defaults: defaults)
    }

    @Test func includesBundledThemesWithSystemFirst() throws {
        let store = try makeStore(TemporaryDirectory())
        #expect(store.builtIn.first?.id == "system")
        #expect(store.builtIn.map(\.id).contains("teamsystem"))
        #expect(store.appTheme.id == "system")
    }

    @Test func importsValidThemeAndRejectsInvalidOnes() throws {
        let temp = try TemporaryDirectory()
        let store = try makeStore(temp)

        let valid = try temp.write("mio.json", ##"{ "id": "mio", "name": "Il mio tema", "colors": { "accent": "#aa0000" } }"##)
        let theme = try store.importTheme(from: valid)
        #expect(theme.id == "mio")
        #expect(store.custom.map(\.id) == ["mio"])
        #expect(FileManager.default.fileExists(atPath: temp.url.appendingPathComponent("Themes/mio.json").path))

        let broken = try temp.write("rotto.json", ##"{ "id": "rotto", "name": "R", "colors": { "accent": "rosso" } }"##)
        #expect(throws: ThemeError.self) { try store.importTheme(from: broken) }
        let reserved = try temp.write("finto.json", ##"{ "id": "teamsystem", "name": "Finto" }"##)
        #expect(throws: ThemeError.reservedID("teamsystem")) { try store.importTheme(from: reserved) }

        let installed = try FileManager.default.contentsOfDirectory(atPath: temp.url.appendingPathComponent("Themes").path)
        #expect(installed == ["mio.json"])
    }

    @Test func persistsAppTheme() throws {
        let temp = try TemporaryDirectory()
        let suite = "cortex-tests-\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suite))
        let store = ThemeStore(directory: temp.url, defaults: defaults)
        store.appThemeID = "teamsystem"
        #expect(ThemeStore(directory: temp.url, defaults: defaults).appTheme.id == "teamsystem")
        defaults.removePersistentDomain(forName: suite)
    }

    @Test func projectThemeOverridesAppTheme() throws {
        let store = try makeStore(TemporaryDirectory())
        store.appThemeID = "teamsystem"
        #expect(store.tokens(for: Project(name: "p", rootPath: "/tmp/p")).id == "teamsystem")
        #expect(store.tokens(for: Project(name: "p", rootPath: "/tmp/p", themeID: "system")).id == "system")
        #expect(store.tokens(for: nil).id == "teamsystem")
    }
}

@MainActor
struct ProjectThemeCompatibilityTests {
    @Test func decodesProjectsFileWrittenBeforeThemeID() throws {
        let temp = try TemporaryDirectory()
        let legacy = """
        {
          "projects" : [
            {
              "dateAdded" : "2026-11-27T08:00:00Z",
              "id" : "6F1C2B8E-0D7A-4C7B-9A4E-2F7E7D1B3C11",
              "name" : "cortex",
              "rootPath" : "/tmp/cortex"
            }
          ],
          "version" : 1
        }
        """
        let fileURL = try temp.write("projects.json", legacy)
        let store = ProjectStore(fileURL: fileURL)
        #expect(store.lastError == nil)
        #expect(store.projects.count == 1)
        #expect(store.projects.first?.themeID == nil)
    }

    @Test func savesAndReloadsProjectTheme() throws {
        let temp = try TemporaryDirectory()
        let fileURL = temp.url.appendingPathComponent("projects.json")
        let store = ProjectStore(fileURL: fileURL)
        let project = store.addProject(at: try temp.makeDirectory("alpha"))
        store.setTheme("teamsystem", for: project.id)
        #expect(ProjectStore(fileURL: fileURL).projects.first?.themeID == "teamsystem")
        store.setTheme(nil, for: project.id)
        #expect(ProjectStore(fileURL: fileURL).projects.first?.themeID == nil)
    }
}
