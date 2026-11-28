import Foundation
import Testing
@testable import Cortex

struct DateTextTests {
    let rome = TimeZone(identifier: "Europe/Rome")!
    /// 28 novembre 2026, 9:28 a Roma.
    let now = ISO8601DateFormatter().date(from: "2026-11-28T08:28:00Z")!

    @Test func relativeDatesAreItalian() {
        #expect(DateText.relative(now.addingTimeInterval(-49 * 60), now: now, timeZone: rome) == "49 minuti fa")
        #expect(DateText.relative(now.addingTimeInterval(-3600), now: now, timeZone: rome) == "1 ora fa")
        #expect(DateText.relative(now.addingTimeInterval(-86400), now: now, timeZone: rome) == "ieri")
        #expect(DateText.relative(now, now: now, timeZone: rome) == "adesso")
    }

    @Test func relativeDatesAreNeverInTheFuture() {
        // Piccoli sfasamenti di orologio o di mtime: «adesso», non «tra 5 secondi».
        #expect(DateText.relative(now.addingTimeInterval(5), now: now, timeZone: rome) == "adesso")
        #expect(DateText.relative(now.addingTimeInterval(0.4), now: now, timeZone: rome) == "adesso")
        // Sotto il secondo nel passato: la stessa parola, non «ora».
        #expect(DateText.relative(now.addingTimeInterval(-0.5), now: now, timeZone: rome) == "adesso")
        // Anche una data davvero futura (file con mtime sballato).
        #expect(DateText.relative(now.addingTimeInterval(3 * 86400), now: now, timeZone: rome) == "adesso")
        // Il passato resta com'è.
        #expect(DateText.relative(now.addingTimeInterval(-5), now: now, timeZone: rome) == "5 secondi fa")
        #expect(!DateText.relative(now.addingTimeInterval(-1), now: now, timeZone: rome).hasPrefix("tra"))
    }

    @Test func absoluteDatesAreItalian() {
        #expect(DateText.dateTime(now, timeZone: rome) == "28 nov 2026 alle 9:28")
        #expect(DateText.time(now, timeZone: rome) == "9:28")
        #expect(DateText.duration(65 * 60) == "1 ora e 5 minuti")
    }
}
