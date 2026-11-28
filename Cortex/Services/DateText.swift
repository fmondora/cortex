import Foundation

/// Unico punto di formattazione delle date mostrate nell'interfaccia.
/// La locale è fissata a it_IT (non quella di sistema) così l'app resta coerente in italiano.
enum DateText {
    static let locale = Locale(identifier: "it_IT")

    static let nowText = "adesso"

    /// Data relativa: «49 minuti fa», «1 ora fa», «ieri», «adesso».
    /// Mai nel futuro: una data successiva a `now` (orologi sfasati, mtime appena scritto da
    /// un altro processo, file con data futura) diventa «adesso», non «tra 5 secondi».
    static func relative(_ date: Date, now: Date = .now, timeZone: TimeZone = .current) -> String {
        // Sotto il secondo il formatter direbbe «ora»: stessa parola per passato recente e futuro.
        guard now.timeIntervalSince(date) >= 1 else { return nowText }
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = locale
        formatter.calendar = calendar(timeZone)
        formatter.dateTimeStyle = .named
        formatter.unitsStyle = .full
        return formatter.localizedString(for: date, relativeTo: now)
    }

    /// Data e ora: «28 nov 2026 alle 9:28».
    static func dateTime(_ date: Date, timeZone: TimeZone = .current) -> String {
        let day = date.formatted(
            Date.FormatStyle(date: .abbreviated, time: .omitted, locale: locale, calendar: calendar(timeZone), timeZone: timeZone)
        )
        return "\(day) alle \(time(date, timeZone: timeZone))"
    }

    /// Solo ora: «9:28».
    static func time(_ date: Date, timeZone: TimeZone = .current) -> String {
        let formatter = DateFormatter()
        formatter.locale = locale
        formatter.calendar = calendar(timeZone)
        formatter.timeZone = timeZone
        formatter.dateFormat = "H:mm"
        return formatter.string(from: date)
    }

    /// Durata in ore e minuti: «1 ora e 5 minuti».
    static func duration(_ seconds: TimeInterval) -> String {
        Duration.seconds(max(0, seconds))
            .formatted(.units(allowed: [.hours, .minutes], width: .wide).locale(locale))
    }

    /// Durata compatta per righe di stato: «<1m», «12m», «1h», «1h 5m», «2g».
    static func compactDuration(_ seconds: TimeInterval) -> String {
        let minutes = Int(max(0, seconds)) / 60
        switch minutes {
        case 0: return "<1m"
        case ..<60: return "\(minutes)m"
        case ..<(24 * 60):
            let rest = minutes % 60
            return rest == 0 ? "\(minutes / 60)h" : "\(minutes / 60)h \(rest)m"
        default: return "\(minutes / (24 * 60))g"
        }
    }

    private static func calendar(_ timeZone: TimeZone) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.locale = locale
        calendar.timeZone = timeZone
        return calendar
    }
}
