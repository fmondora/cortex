import Foundation

/// Dove Cortex tiene i suoi dati. Di norma `~/Library/Application Support/Cortex` e
/// `UserDefaults.standard`; con la variabile d'ambiente `CORTEX_DATA_DIR` (prove isolate) TUTTI
/// gli store usano quella cartella e le preferenze stanno nella suite `cortex-data-dir`, così una
/// prova dal vivo non tocca mai i dati reali.
enum CortexData {
    static let environmentKey = "CORTEX_DATA_DIR"
    static let isolatedDefaultsSuite = "cortex-data-dir"

    /// La cartella scelta con `CORTEX_DATA_DIR` (`nil` = nessuna, si usano i dati reali).
    static func overrideDirectory(environment: [String: String] = ProcessInfo.processInfo.environment) -> URL? {
        guard let raw = environment[environmentKey]?.trimmingCharacters(in: .whitespaces), !raw.isEmpty else { return nil }
        let expanded = (raw as NSString).expandingTildeInPath
        return URL(fileURLWithPath: expanded, isDirectory: true).standardizedFileURL
    }

    /// Cartella dei dati: `CORTEX_DATA_DIR` o `~/Library/Application Support/Cortex`.
    static func directory(environment: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        overrideDirectory(environment: environment)
            ?? URL.applicationSupportDirectory.appendingPathComponent("Cortex", isDirectory: true)
    }

    static func isIsolated(environment: [String: String] = ProcessInfo.processInfo.environment) -> Bool {
        overrideDirectory(environment: environment) != nil
    }

    /// Preferenze: la suite isolata con `CORTEX_DATA_DIR`, altrimenti `.standard`.
    static func defaults(environment: [String: String] = ProcessInfo.processInfo.environment) -> UserDefaults {
        guard isIsolated(environment: environment) else { return .standard }
        return UserDefaults(suiteName: isolatedDefaultsSuite) ?? .standard
    }

    /// Tutti i percorsi che gli store risolvono dalla cartella dei dati (per i test e per la
    /// diagnostica): progetti, sessioni e log, agenti, conversazioni, terminali, permessi, temi.
    static func storeLocations(environment: [String: String] = ProcessInfo.processInfo.environment) -> [URL] {
        let base = directory(environment: environment)
        return [
            base.appendingPathComponent("projects.json"),
            base.appendingPathComponent("sessions.json"),
            base.appendingPathComponent("logs", isDirectory: true),
            base.appendingPathComponent("agents.json"),
            base.appendingPathComponent("conversations", isDirectory: true),
            base.appendingPathComponent("terminals", isDirectory: true),
            base.appendingPathComponent("chat-permissions.json"),
            base.appendingPathComponent("terminal-settings.json"),
            base.appendingPathComponent("Themes", isDirectory: true),
        ]
    }
}
