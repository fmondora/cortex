import Foundation
import Observation
import Testing
@testable import Cortex

// Round 11: stabilizzazione delle chat di progetto. Solo il Claude finto (`FakeClaude`), cartelle
// temporanee e orologi manuali: mai il vero `claude`, mai l'Application Support reale.

/// Attende che la condizione (su stato osservabile del main actor) diventi vera: si ricontrolla
/// a ogni cambiamento osservato, senza sleep fissi; fallisce dopo `timeout`.
@MainActor
func eventually(timeout: Duration = .seconds(15), _ condition: @MainActor () -> Bool) async throws {
    let deadline = ContinuousClock.now + timeout
    while true {
        let satisfied: Bool = await withCheckedContinuation { continuation in
            let once = ResumeOnce(continuation)
            let ok = withObservationTracking { condition() } onChange: {
                Task { @MainActor in once.resume(false) }
            }
            if ok {
                once.resume(true)
            } else {
                once.timeout = Task { @MainActor in
                    try? await Task.sleep(until: deadline)
                    once.resume(false)
                }
            }
        }
        if satisfied { return }
        if ContinuousClock.now >= deadline {
            if condition() { return }
            throw TurnTimeout()
        }
    }
}

@MainActor
private final class ResumeOnce {
    private var continuation: CheckedContinuation<Bool, Never>?
    var timeout: Task<Void, Never>?
    init(_ continuation: CheckedContinuation<Bool, Never>) { self.continuation = continuation }
    func resume(_ value: Bool) {
        timeout?.cancel()
        continuation?.resume(returning: value)
        continuation = nil
    }
}

extension ChatTimer {
    static func manual(_ clock: ManualClock) -> ChatTimer {
        ChatTimer(now: { clock.now.offset }, sleep: { try await clock.sleep(for: $0) })
    }
}

/// Il prompt di una chiamata (può andare a capo: il finto scrive un argomento per riga) e il resto.
private func split(_ call: [String]) throws -> (prompt: String, rest: [String]) {
    let end = try #require(call.firstIndex(of: "--output-format"))
    return (call[1..<end].joined(separator: "\n"), Array(call[end...]))
}

private func value(after flag: String, in call: [String]) -> String? {
    call.firstIndex(of: flag).flatMap { call.indices.contains($0 + 1) ? call[$0 + 1] : nil }
}

// MARK: - 0) Isolamento dei dati

@MainActor
@Suite(.serialized)
struct CortexDataDirectoryTests {
    @Test func theVariableMovesEveryStoreAwayFromApplicationSupport() throws {
        let temp = try TemporaryDirectory()
        let environment = [CortexData.environmentKey: temp.url.path]
        #expect(CortexData.directory(environment: environment).path == temp.url.standardizedFileURL.path)
        #expect(CortexData.isIsolated(environment: environment))
        let locations = CortexData.storeLocations(environment: environment)
        #expect(locations.count >= 8)
        for location in locations {
            #expect(location.path.hasPrefix(temp.url.standardizedFileURL.path), "\(location.path)")
            #expect(!location.path.contains("Application Support"), "\(location.path)")
        }
        #expect(CortexData.defaults(environment: environment) !== UserDefaults.standard)
        // Senza la variabile non cambia nulla.
        #expect(CortexData.directory(environment: [:]).path.hasSuffix("Library/Application Support/Cortex"))
        #expect(CortexData.defaults(environment: [:]) === UserDefaults.standard)
        #expect(!CortexData.isIsolated(environment: [CortexData.environmentKey: "  "]))
    }

    @Test func storesBuiltWithTheirDefaultsFollowTheVariable() throws {
        let temp = try TemporaryDirectory()
        let previous = ProcessInfo.processInfo.environment[CortexData.environmentKey]
        setenv(CortexData.environmentKey, temp.url.path, 1)
        defer {
            if let previous { setenv(CortexData.environmentKey, previous, 1) } else { unsetenv(CortexData.environmentKey) }
        }
        let base = temp.url.standardizedFileURL.path
        #expect(SessionStore.defaultDirectory.path == base)
        #expect(ProjectStore.defaultFileURL.path == base + "/projects.json")
        #expect(ThemeStore.defaultDirectory.path == base + "/Themes")
        // Store costruiti coi valori predefiniti (nessuna lettura reale: cartella vuota).
        let conversations = ConversationStore()
        #expect(conversations.directory.path == base + "/conversations")
        #expect(conversations.permissionDefaults.fileURL.path == base + "/chat-permissions.json")
        #expect(SessionStore(autoload: false).fileURL.path == base + "/sessions.json")
        #expect(ProjectStore(autoload: false).fileURL.path.hasPrefix(base))
        for url in [SessionStore.defaultDirectory, ProjectStore.defaultFileURL, ThemeStore.defaultDirectory, conversations.directory] {
            #expect(!url.path.contains("Application Support"))
        }
    }
}

// MARK: - 1) Persistenza: un file per chat

@MainActor
@Suite(.serialized)
struct ChatFilePersistenceTests {
    @Test func eachChatHasItsOwnFileAndOnlyTheChangedOneIsWritten() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let quiet = store.create(in: fixture.project)
        let busy = store.create(in: fixture.project)
        let quietURL = try #require(store.chatFileURL(quiet.id))
        let quietBefore = try Data(contentsOf: quietURL)
        let recordsBefore = store.saveRecords.count

        try await start(store, "ciao", in: busy.id, project: fixture.project)
        try await waitForTurn(store, busy.id)
        // Si salva solo la chat che cambia.
        #expect(store.saveRecords.dropFirst(recordsBefore).allSatisfy { $0.chatID == busy.id })
        #expect(try Data(contentsOf: quietURL) == quietBefore)

        let busyJSON = try String(contentsOf: try #require(store.chatFileURL(busy.id)), encoding: .utf8)
        #expect(busyJSON.contains(#""version" : 1"#))
        #expect(busyJSON.contains(#""conversation" : {"#))
        let index = try String(contentsOf: store.indexURL(for: fixture.project.id), encoding: .utf8)
        #expect(index.contains(quiet.id.uuidString) && index.contains(busy.id.uuidString))
        #expect(index.contains(#""lastTurn" : "complete""#))
        #expect(!index.contains("Ciao, mondo"), "l'indice non contiene la storia")

        // La lista legge solo l'indice: nessuna storia caricata finché non si apre la chat.
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(Set(reloaded.conversations(for: fixture.project.id).map(\.id)) == [quiet.id, busy.id])
        #expect(reloaded.loadedConversation(id: busy.id) == nil)
        #expect(reloaded.conversations(for: fixture.project.id).first?.id == busy.id, "ordinata per ultima attività")
        #expect(reloaded.summary(id: busy.id)?.preview == "Claude: Fatto.")
        let opened = try #require(reloaded.open(busy.id))
        #expect(opened.messages.map(\.text) == store.conversation(id: busy.id)?.messages.map(\.text))
    }

    /// Un file nel formato dei round precedenti, prodotto con le chat dei test (non preso
    /// dall'Application Support): due chat con turni veri del finto, più una nel formato più
    /// vecchio (senza spazio né modalità).
    private func legacyFixture() async throws -> (fixture: ChatFixture, data: Data, conversations: [Conversation]) {
        let source = try await ChatFixture()
        let a = source.store.create(in: source.project)
        try await start(source.store, "ciao", in: a.id, project: source.project)
        try await waitForTurn(source.store, a.id)
        let b = source.store.create(in: source.project)
        try await start(source.store, "nega-tutto", in: b.id, project: source.project)
        try await waitForTurn(source.store, b.id)
        let conversations = try [a.id, b.id].map { try #require(source.store.conversation(id: $0)) }
        let encoder = ConversationArchive.encoder()
        var json = try JSONSerialization.jsonObject(with: encoder.encode(ConversationArchive.LegacyFile(version: 1, projectID: source.project.id, conversations: conversations))) as! [String: Any]
        let oldID = UUID()
        let old: [String: Any] = [
            "id": oldID.uuidString, "projectID": source.project.id.uuidString, "title": "Vecchia", "createdAt": "2026-11-29T10:00:00Z",
            "messages": [["id": UUID().uuidString, "role": "user", "text": "domanda vecchia", "date": "2026-11-29T10:00:00Z", "status": "complete"]],
        ]
        json["conversations"] = (json["conversations"] as! [Any]) + [old]
        let data = try JSONSerialization.data(withJSONObject: json, options: [.prettyPrinted, .sortedKeys])
        // Gli originali come li legge chiunque dal file (date ISO 8601 al secondo).
        let decoded = try ConversationArchive.decoder().decode(ConversationArchive.LegacyFile.self, from: data).conversations
        return (source, data, decoded.filter { [a.id, b.id].contains($0.id) })
    }

    @Test func migrationFromTheSingleFileKeepsEveryMessageAndIsIdempotent() async throws {
        let (fixture, data, conversations) = try await legacyFixture()
        // Un'installazione nuova (altra cartella dati) con il file unico dei round precedenti.
        let support = fixture.temp.url.appendingPathComponent("migrazione", isDirectory: true)
        let legacy = support.appendingPathComponent("conversations/\(fixture.project.id.uuidString).json")
        try FileManager.default.createDirectory(at: legacy.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: legacy)

        let store = ConversationStore(directory: support, agents: fixture.agents)
        store.ensureLoaded(fixture.project.id)
        #expect(store.warnings[fixture.project.id] == nil)
        #expect(store.conversations(for: fixture.project.id).count == 3)
        #expect(!FileManager.default.fileExists(atPath: legacy.path))
        let conversationsDirectory = legacy.deletingLastPathComponent()
        let backups = try FileManager.default.contentsOfDirectory(atPath: conversationsDirectory.path).filter { $0.contains(".pre-v11-") && $0.hasSuffix(".bak.json") }
        #expect(backups.count == 1)
        #expect(try Data(contentsOf: conversationsDirectory.appendingPathComponent(backups[0])) == data)
        // Nessun messaggio perso.
        for original in conversations {
            let migrated = try #require(store.conversation(id: original.id))
            #expect(migrated.messages == original.messages)
            #expect(migrated.claudeSessionID == original.claudeSessionID)
            #expect(migrated.sessionStarted == original.sessionStarted)
            #expect(migrated.permissions == original.permissions)
        }
        let old = try #require(store.conversations(for: fixture.project.id).first { $0.title == "Vecchia" })
        #expect(store.conversation(id: old.id)?.messages.first?.text == "domanda vecchia")
        #expect(store.conversation(id: old.id)?.workspace == .main)

        // Migrazione interrotta a metà: il file unico è ancora lì, una chat già scritta (e poi
        // modificata), un'altra no. Alla riapertura riprende senza duplicare né sovrascrivere.
        try data.write(to: legacy)
        let first = try #require(conversations.first)
        let second = try #require(conversations.last)
        store.rename(first.id, to: "Modificata dopo")
        try FileManager.default.removeItem(at: try #require(store.chatFileURL(second.id)))
        let resumed = ConversationStore(directory: support, agents: fixture.agents)
        resumed.ensureLoaded(fixture.project.id)
        #expect(resumed.conversations(for: fixture.project.id).count == 3)
        #expect(Set(resumed.conversations(for: fixture.project.id).map(\.id)).count == 3)
        #expect(resumed.conversation(id: first.id)?.title == "Modificata dopo")
        #expect(resumed.conversation(id: second.id)?.messages == second.messages)
        #expect(!FileManager.default.fileExists(atPath: legacy.path))
        #expect(try FileManager.default.contentsOfDirectory(atPath: conversationsDirectory.path).filter { $0.contains(".pre-v11-") }.count == 1)
        // Una terza apertura non fa nulla.
        let again = ConversationStore(directory: support, agents: fixture.agents)
        again.ensureLoaded(fixture.project.id)
        #expect(again.conversations(for: fixture.project.id).count == 3)
    }

    @Test func aCorruptChatIsSetAsideAndTheOthersOpen() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let chats = (0..<3).map { _ in store.create(in: fixture.project) }
        for chat in chats {
            try await start(store, "ciao", in: chat.id, project: fixture.project)
            try await waitForTurn(store, chat.id)
        }
        let broken = chats[1]
        let url = try #require(store.chatFileURL(broken.id))
        try Data("{ \"version\": 1, rotto".utf8).write(to: url)

        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversations(for: fixture.project.id).count == 3, "l'indice è intatto")
        #expect(reloaded.open(broken.id) == nil)
        let warning = try #require(reloaded.warnings[fixture.project.id])
        #expect(warning.contains("messa da parte") && warning.contains(".corrotto-"))
        let directory = url.deletingLastPathComponent()
        let aside = try FileManager.default.contentsOfDirectory(atPath: directory.path).filter { $0.hasPrefix(broken.id.uuidString + ".corrotto-") }
        #expect(aside.count == 1)
        #expect(try String(contentsOf: directory.appendingPathComponent(aside[0]), encoding: .utf8) == "{ \"version\": 1, rotto")
        let remaining: Set<UUID> = Set(reloaded.conversations(for: fixture.project.id).map(\.id))
        #expect(remaining == Set([chats[0].id, chats[2].id]))
        for chat in [chats[0], chats[2]] {
            #expect(reloaded.open(chat.id)?.messages.last?.text == "Fatto.")
        }
        // E l'indice riscritto non lo elenca più.
        let third = fixture.makeStore()
        third.ensureLoaded(fixture.project.id)
        #expect(third.conversations(for: fixture.project.id).count == 2)
    }

    @Test func aMissingOrCorruptIndexIsRebuiltFromTheChatFiles() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let a = store.create(in: fixture.project)
        let b = store.create(in: fixture.project)
        store.rename(a.id, to: "Alfa")
        store.rename(b.id, to: "Beta")
        store.archive(b.id)
        let index = store.indexURL(for: fixture.project.id)

        try FileManager.default.removeItem(at: index)
        let missing = fixture.makeStore()
        missing.ensureLoaded(fixture.project.id)
        #expect(missing.conversations(for: fixture.project.id).map(\.title) == ["Alfa"])
        #expect(missing.archivedConversations(for: fixture.project.id).map(\.title) == ["Beta"])
        #expect(FileManager.default.fileExists(atPath: index.path))

        try Data("non è json".utf8).write(to: index)
        let corrupt = fixture.makeStore()
        corrupt.ensureLoaded(fixture.project.id)
        #expect(corrupt.warnings[fixture.project.id]?.contains("ricostruito") == true)
        #expect(Set((corrupt.summariesByProject[fixture.project.id] ?? []).map(\.title)) == ["Alfa", "Beta"])

        // Una chat con il file ma senza voce nell'indice (scrittura interrotta) si aggiunge.
        let c = store.create(in: fixture.project)
        let entries = try ConversationArchive.indexDecoder().decode(ConversationArchive.IndexFile.self, from: Data(contentsOf: index))
        try ConversationArchive(root: store.directory).writeIndex(fixture.project.id, entries.chats.filter { $0.id != c.id })
        let reconciled = fixture.makeStore()
        reconciled.ensureLoaded(fixture.project.id)
        #expect(reconciled.summary(id: c.id) != nil)
    }

    @Test func partialTextIsSavedAtMostEveryTwoSecondsAndSurvivesACrash() async throws {
        let clock = ManualClock()
        let fixture = try await ChatFixture(timer: .manual(clock))
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await eventually { store.conversation(id: conversation.id)?.messages.last?.text == "Lavoro" }
        await settle()
        let url = try #require(store.chatFileURL(conversation.id))
        // Il delta è in memoria ma non ancora su disco: nessuna scrittura per delta.
        #expect(try !String(contentsOf: url, encoding: .utf8).contains("Lavoro"))
        let pending = try #require(store.pendingSave(for: conversation.id))
        clock.advance(by: .milliseconds(1_999))
        await settle()
        #expect(try !String(contentsOf: url, encoding: .utf8).contains("Lavoro"))
        clock.advance(by: .milliseconds(1))
        await pending.value
        let saved = try String(contentsOf: url, encoding: .utf8)
        #expect(saved.contains("Lavoro") && saved.contains(#""status" : "streaming""#) && saved.contains(#""turnActive" : true"#))
        #expect(store.saveRecords.last?.deferred == true)

        // «Crash» dell'app: un'altra istanza legge i file mentre il turno è ancora in corso.
        let afterCrash = fixture.makeStore()
        afterCrash.ensureLoaded(fixture.project.id)
        #expect(afterCrash.summary(id: conversation.id)?.lastTurn == .interrupted)
        let reopened = try #require(afterCrash.open(conversation.id))
        let partial = try #require(reopened.messages.first { $0.role == .assistant })
        #expect(partial.text == "Lavoro" && partial.status == .interrupted)
        #expect(reopened.messages.last?.text.contains("Cortex si è chiuso mentre Claude rispondeva") == true)
        #expect(!reopened.turnActive)

        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
    }
}

// MARK: - 2) Chat multiple

@MainActor
@Suite(.serialized)
struct MultipleChatsTests {
    @Test func listIsSortedByActivityAndArchivedChatsHaveTheirSection() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let a = store.create(in: fixture.project)
        let b = store.create(in: fixture.project)
        let c = store.create(in: fixture.project)
        try await start(store, "ciao", in: a.id, project: fixture.project)
        try await waitForTurn(store, a.id)
        #expect(store.conversations(for: fixture.project.id).first?.id == a.id)
        store.archive(b.id)
        #expect(store.conversations(for: fixture.project.id).map(\.id).contains(b.id) == false)
        #expect(store.archivedConversations(for: fixture.project.id).map(\.id) == [b.id])
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.archivedConversations(for: fixture.project.id).map(\.id) == [b.id])
        #expect(Set(reloaded.conversations(for: fixture.project.id).map(\.id)) == [a.id, c.id])
        store.unarchive(b.id)
        #expect(store.archivedConversations(for: fixture.project.id).isEmpty)
        #expect(store.conversations(for: fixture.project.id).first?.id == b.id, "ripristinata = attività recente")
    }

    @Test func duplicateCopiesTheVisibleHistoryWithANewSessionAndTheSummary() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let original = store.create(in: fixture.project)
        try await start(store, "ciao", in: original.id, project: fixture.project)
        try await waitForTurn(store, original.id)
        let source = try #require(store.conversation(id: original.id))

        let copy = try #require(store.duplicate(original.id))
        #expect(copy.id != original.id)
        #expect(copy.title == "ciao (copia)")
        #expect(copy.claudeSessionID == nil && !copy.sessionStarted && copy.resumeSummaryPending)
        #expect(Array(copy.messages.dropLast()).map(\.text) == source.messages.map(\.text))
        #expect(Set(copy.messages.map(\.id)).isDisjoint(with: source.messages.map(\.id)))
        #expect(copy.messages.last?.text.contains("Duplicata da «ciao»") == true)

        try await start(store, "e poi?", in: copy.id, project: fixture.project)
        try await waitForTurn(store, copy.id)
        let call = try #require(try fixture.calls().last)
        let newID = try #require(value(after: "--session-id", in: call))
        #expect(newID != source.claudeSessionID)
        #expect(!call.contains("--resume"))
        let (prompt, _) = try split(call)
        #expect(prompt.hasPrefix(ChatContextSummary.header + "\n"))
        #expect(prompt.contains("Utente: ciao\nClaude: Ciao, mondo! è così Fatto."))
        #expect(prompt.hasSuffix(ChatContextSummary.footer + "\n\ne poi?"))
        #expect(store.conversation(id: copy.id)?.resumeSummaryPending == false)
        // La chat originale non cambia.
        #expect(store.conversation(id: original.id)?.messages == source.messages)

        try await start(store, "terzo", in: copy.id, project: fixture.project)
        try await waitForTurn(store, copy.id)
        let third = try #require(try fixture.calls().last)
        #expect(value(after: "--resume", in: third) == newID)
        #expect(try split(third).prompt == "terzo")
    }

    @Test(arguments: 1...5)
    func threeChatsInTheSameProjectNeverMixTextEventsDenialsOrSessions(round: Int) async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let chats = (0..<3).map { _ in store.create(in: fixture.project) }
        // Turni concorrenti: il finto ha ritardi casuali fra le righe.
        for chat in chats {
            try await start(store, "isola giro \(round)", in: chat.id, project: fixture.project)
        }
        for chat in chats { try await waitForTurn(store, chat.id) }
        // Un secondo giro alternato, sempre in parallelo.
        for chat in chats.reversed() {
            try await start(store, "isola di nuovo", in: chat.id, project: fixture.project)
        }
        for chat in chats { try await waitForTurn(store, chat.id) }

        var sessionIDs = Set<String>()
        for chat in chats {
            let conversation = try #require(store.conversation(id: chat.id))
            let sid = try #require(conversation.claudeSessionID)
            sessionIDs.insert(sid)
            for message in conversation.messages where message.role == .assistant {
                #expect(message.text == "[\(sid):1][\(sid):2]", "testo di un'altra chat in \(sid): \(message.text)")
            }
            for tool in conversation.messages.compactMap(\.tool) {
                #expect(tool.id == "t-\(sid)" && tool.summary == "echo \(sid)")
            }
            let notices = conversation.messages.compactMap(\.permissionNotice)
            #expect(notices.count == 2)
            for notice in notices {
                #expect(notice.denials.map(\.detail) == ["echo \(sid)"])
            }
            #expect(!conversation.messages.contains { $0.failure != nil })
        }
        #expect(sessionIDs.count == 3)
        let calls = try fixture.calls()
        #expect(calls.count == 6)
        #expect(Set(calls.compactMap { value(after: "--session-id", in: $0) }) == sessionIDs)
        #expect(Set(calls.compactMap { value(after: "--resume", in: $0) }) == sessionIDs)
    }
}

// MARK: - 3) Ripresa

@MainActor
@Suite(.serialized)
struct ChatResumeTests {
    @Test func afterARestartTheNextMessageResumesWithTheExactArguments() async throws {
        let fixture = try await ChatFixture()
        let conversation = fixture.store.create(in: fixture.project)
        try await start(fixture.store, "ciao", in: conversation.id, project: fixture.project)
        try await waitForTurn(fixture.store, conversation.id)
        let sid = try #require(fixture.store.conversation(id: conversation.id)?.claudeSessionID)

        let restarted = fixture.makeStore()
        restarted.ensureLoaded(fixture.project.id)
        try await start(restarted, "e poi?", in: conversation.id, project: fixture.project)
        try await waitForTurn(restarted, conversation.id)
        #expect(try fixture.calls().last == [
            "-p", "e poi?",
            "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--resume", sid, "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep", "--allowedTools", "Read Glob Grep",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit Bash",
        ])
    }

    @Test func theRealMissingSessionErrorOffersARestartWithASummary() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "ciao", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let firstID = try #require(store.conversation(id: conversation.id)?.claudeSessionID)

        try await start(store, "resume-vero", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let failure = try #require(store.conversation(id: conversation.id)?.messages.last?.failure)
        #expect(failure.kind == .sessionNotFound)
        #expect(failure.lines == ["No conversation found with session ID: \(firstID)"])
        #expect(failure.hint?.contains("Riparti con un riassunto") == true)

        await store.restartWithSummary(conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let call = try #require(try fixture.calls().last)
        let newID = try #require(value(after: "--session-id", in: call))
        #expect(newID != firstID && !call.contains("--resume"))
        let (prompt, _) = try split(call)
        #expect(prompt == ChatContextSummary.prompt("resume-vero", after: Array((store.conversation(id: conversation.id)?.messages ?? []).prefix(4))))
        #expect(prompt.hasPrefix("[Contesto ripreso da Cortex]\n"))
        #expect(prompt.contains("Utente: ciao\nClaude: Ciao, mondo! è così Fatto."))
        #expect(prompt.hasSuffix("\n\nresume-vero"))
        let after = try #require(store.conversation(id: conversation.id))
        #expect(after.messages.last?.text == "ripresa")
        #expect(!after.messages.contains { $0.failure != nil })
        #expect(after.messages.count { $0.role == .user } == 2)
        #expect(!after.resumeSummaryPending)

        try await start(store, "e ora?", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let next = try #require(try fixture.calls().last)
        #expect(value(after: "--resume", in: next) == newID)
        #expect(try split(next).prompt == "e ora?")
    }

    private func message(_ role: Conversation.Message.Role, _ text: String, status: Conversation.Message.Status = .complete) -> Conversation.Message {
        Conversation.Message(role: role, text: text, date: Date(timeIntervalSince1970: 0), status: status)
    }

    @Test func theSummaryIsLocalDeterministicAndBounded() {
        #expect(ChatContextSummary.build(from: []) == nil)
        #expect(ChatContextSummary.build(from: [message(.system, "solo sistema")]) == nil)
        let messages = [
            message(.user, "Prima domanda\n\ncon  spazi"),
            message(.tool, "Read"),
            message(.assistant, "Prima risposta\n\n◇"),
            message(.system, "Permessi negati"),
            message(.user, "Seconda"),
            message(.assistant, "a metà", status: .interrupted),
        ]
        let summary = try! #require(ChatContextSummary.build(from: messages))
        #expect(summary == """
        [Contesto ripreso da Cortex]
        \(ChatContextSummary.intro)

        Utente: Prima domanda con spazi
        Claude: Prima risposta

        Utente: Seconda
        Claude: a metà (interrotto)
        [Fine del contesto ripreso]
        """)
        #expect(ChatContextSummary.build(from: messages) == summary, "deterministico")

        // Tanti scambi lunghi: al massimo ~4.000 caratteri, gli ultimi N, i più recenti restano.
        let long = (1...40).flatMap { index in
            [message(.user, "domanda \(index) " + String(repeating: "u", count: 2_000)), message(.assistant, "risposta \(index) " + String(repeating: "a", count: 2_000))]
        }
        let bounded = try! #require(ChatContextSummary.build(from: long))
        #expect(bounded.count <= ChatContextSummary.maxCharacters)
        #expect(bounded.contains("Utente: domanda 40 ") && bounded.contains("Claude: risposta 40 "))
        #expect(!bounded.contains("domanda 34 "), "al massimo \(ChatContextSummary.maxExchanges) scambi")
        #expect(bounded.contains("…"))
        #expect(bounded.hasPrefix(ChatContextSummary.header) && bounded.hasSuffix(ChatContextSummary.footer))
        // Anche con un limite stretto.
        let tight = try! #require(ChatContextSummary.build(from: long, maxCharacters: 600))
        #expect(tight.count <= 600 && tight.hasSuffix(ChatContextSummary.footer))
        #expect(ChatContextSummary.prompt("ciao", after: []) == "ciao")
    }
}

// MARK: - Testi d'errore veri (Claude Code 2.1.332)

struct RealClaudeFailureTextTests {
    private func end(_ lines: [String], exitCode: Int32 = 1) -> ChatRunEnd {
        var result: ChatTurnResult?
        var plain: [String] = []
        var apiError: String?
        var sawEvents = false
        for line in lines {
            switch ClaudeStreamParser.classify(line) {
            case .events(let events):
                sawEvents = true
                for event in events {
                    if case .result(let value) = event { result = value }
                    if case .apiError(let code, _) = event { apiError = code }
                }
            case .plain: plain.append(line)
            case .ignored: sawEvents = true
            default: break
            }
        }
        var end = ChatRunEnd(process: .init(exitCode: exitCode, signal: nil, stopped: false, killed: false, duration: 1), result: result, plainLines: plain, rateLimit: nil)
        end.sawEvents = sawEvents
        end.apiError = apiError
        return end
    }

    @Test func missingSessionOnResume() throws {
        let sid = "f1927320-e7d3-486d-bdb1-1df139e3be47"
        let lines = ClaudeFailureSamples.lines([ClaudeFailureSamples.resumeMissingStderr, ClaudeFailureSamples.resumeMissingResult], sessionID: sid)
        let failure = try #require(end(lines).failure)
        #expect(failure.kind == .sessionNotFound)
        #expect(failure.lines == ["No conversation found with session ID: \(sid)"])
    }

    @Test func sessionIDAlreadyInUse() throws {
        let lines = ClaudeFailureSamples.lines([ClaudeFailureSamples.sessionInUseStderr], sessionID: "2c6b3f54-0a3d-477f-ae0e-33284fe44a06")
        #expect(ClaudeStreamParser.classify(lines[0]) == .plain)
        let failure = try #require(end(lines).failure)
        #expect(failure.kind == .sessionInUse)
        #expect(failure.hint == AgentFailureHint.claudeSessionInUse)
    }

    @Test func notLoggedInIsAnAPIErrorNotAnAnswer() throws {
        let lines = ClaudeFailureSamples.lines(ClaudeFailureSamples.notLoggedIn, sessionID: "6ab342ac-bbff-4d84-9b69-0f4b55fa4f4b")
        #expect(ClaudeStreamParser.parse(lines[1]) == [.apiError(code: "authentication_failed", text: "Not logged in · Please run /login")])
        let failure = try #require(end(lines).failure)
        #expect(failure.kind == .notAuthenticated)
        #expect(failure.lines == ["Not logged in · Please run /login"])
        #expect(failure.hint == AgentFailureHint.claudeLogin)
    }

    @Test func lineClassification() {
        #expect(ClaudeStreamParser.classify("") == .empty)
        #expect(ClaudeStreamParser.classify("Errore qualsiasi") == .plain)
        #expect(ClaudeStreamParser.classify(#"{"type":"assistant", rotto"#) == .malformed)
        #expect(ClaudeStreamParser.classify(#"{"type":"novita"}"#) == .unknown)
        #expect(ClaudeStreamParser.classify(#"{"senza":"tipo"}"#) == .unknown)
        #expect(ClaudeStreamParser.classify(#"{"type":"system","subtype":"hook_started"}"#) == .ignored)
        #expect(ClaudeStreamParser.classify(ClaudeStreamFixture.lines[2]) != .ignored)
    }
}

// MARK: - 4) Spazio di lavoro

@MainActor
@Suite(.serialized)
struct ChatWorkspaceStabilityTests {
    @Test func theFolderClaudeWorksInIsTheOneShown() async throws {
        let repo = try await TemporaryRepository()
        let sessions = repo.makeStore()
        let fixture = try await ChatFixture(sessions: sessions, project: repo.project)
        let session = try await sessions.start(title: "Cartella", in: repo.project)
        let store = fixture.store
        let marker = "segnaposto-\(UUID().uuidString).txt"
        try repo.write(marker, "x", in: session.worktreeURL)

        let conversation = store.create(in: repo.project, workspace: .session(session))
        try await start(store, "cartella-ls", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        let current = try #require(store.conversation(id: conversation.id))
        let shown = (store.displayedPath(of: current, project: repo.project) as NSString).expandingTildeInPath
        #expect(WorkspaceEditLock.key(for: shown) == WorkspaceEditLock.key(for: session.worktreePath))
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: shown))
        let sid = try #require(current.claudeSessionID)
        let listing = try String(contentsOf: fixture.output.appendingPathComponent("ls-\(sid).txt"), encoding: .utf8)
        #expect(listing.contains(marker))
        #expect(current.lastRun?.workingDirectory == store.workingPath(of: current, project: repo.project))

        // Sulla cartella principale il file non c'è: è un'altra cartella.
        store.setWorkspace(.main, for: conversation.id)
        try await start(store, "cartella-ls", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        let main = try #require(store.conversation(id: conversation.id))
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: (store.displayedPath(of: main, project: repo.project) as NSString).expandingTildeInPath))
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: repo.project.rootPath))
        try await sessions.discard(session.id)
    }

    @Test func aMergedSessionIsAnnouncedAtOnceAndTheChatDoesNotMoveByItself() async throws {
        let repo = try await TemporaryRepository()
        let sessions = repo.makeStore()
        let fixture = try await ChatFixture(sessions: sessions, project: repo.project)
        let merged = try await sessions.start(title: "Da unire", in: repo.project)
        let other = try await sessions.start(title: "Altra", in: repo.project)
        let store = fixture.store
        let conversation = store.create(in: repo.project, workspace: .session(merged))
        #expect(store.setMode(.edit, for: conversation.id))

        sessions.markCompletedForTesting(merged.id)
        try await eventually { store.conversation(id: conversation.id)?.workspaceLost == true }
        let lost = try #require(store.conversation(id: conversation.id))
        #expect(lost.workspace == .session(merged))
        #expect(lost.mode == .edit, "nessun cambio automatico")
        #expect(lost.messages.last?.text.contains("è stata unita") == true)
        #expect(lost.messages.count { $0.text.contains("è stata unita") } == 1)
        #expect(store.sendUnavailableReason(conversation.id, project: repo.project) != nil)
        // Riprova senza worktree: un errore leggibile, nessun processo.
        let callsBefore = (try? fixture.calls().count) ?? 0
        await store.retry(conversation.id, project: repo.project)
        #expect((try? fixture.calls().count) ?? 0 == callsBefore)

        // «Scegli un altro worktree».
        #expect(store.availableWorkspaces(for: repo.project).contains(.session(other)))
        store.setWorkspace(.session(other), for: conversation.id)
        let moved = try #require(store.conversation(id: conversation.id))
        #expect(!moved.workspaceLost && moved.workspace == .session(other) && moved.mode == .readOnly)
        try await start(store, "ciao", in: conversation.id, project: repo.project)
        try await waitForTurn(store, conversation.id)
        #expect(try fixture.cwd() == WorkspaceEditLock.key(for: other.worktreePath))
        try await sessions.discard(other.id)
    }

    @Test func aTurnRunningOnAVanishingWorktreeEndsInterruptedWithAnExplanation() async throws {
        let repo = try await TemporaryRepository()
        let sessions = repo.makeStore()
        let fixture = try await ChatFixture(sessions: sessions, project: repo.project)
        let session = try await sessions.start(title: "Che sparisce", in: repo.project)
        let store = fixture.store
        let conversation = store.create(in: repo.project, workspace: .session(session))
        #expect(store.setMode(.edit, for: conversation.id))
        try await start(store, "blocca", in: conversation.id, project: repo.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        #expect(store.editLock.isHeld(by: conversation.id))

        try await sessions.discard(session.id)
        // L'osservazione delle Sessioni arriva subito: blocco rilasciato senza aspettare il processo.
        try await eventually { !store.editLock.isHeld(by: conversation.id) }
        try await waitForTurn(store, conversation.id)
        let messages = try #require(store.conversation(id: conversation.id)?.messages)
        #expect(messages.first { $0.role == .assistant }?.status == .interrupted)
        let explanation = try #require(messages.last { $0.text.hasPrefix("Turno interrotto:") })
        #expect(explanation.status == .interrupted && explanation.text.contains("Che sparisce"))
        #expect(!messages.contains { $0.failure != nil })
        #expect(store.conversation(id: conversation.id)?.workspaceLost == true)
        #expect(!store.editLock.isHeld(by: conversation.id))
    }
}

// MARK: - 5) Permessi e riquadro dei rifiuti

@MainActor
@Suite(.serialized)
struct PermissionNoticeStabilityTests {
    /// I riquadri mostrati per intero nel turno corrente (dopo l'ultimo messaggio dell'utente).
    private func boxes(after conversation: Conversation) -> [Conversation.Message] {
        let lastUser = conversation.messages.lastIndex { $0.role == .user } ?? 0
        let ids = ConversationStore.noticeBoxIDs(in: conversation.messages)
        return conversation.messages[lastUser...].filter { ids.contains($0.id) }
    }

    @Test func oneNoticePerTurnAndAllowAddsTheRuleAndResumes() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "nega-echo", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let sid = try #require(store.conversation(id: conversation.id)?.claudeSessionID)
        var current = try #require(store.conversation(id: conversation.id))
        #expect(boxes(after: current).count == 1)
        var noticeID = try #require(current.messages.last { $0.permissionNotice != nil }?.id)

        // Una regola che non copre: «Consenti» non rilancia da solo; «Rimanda» sì, e il nuovo
        // rifiuto sostituisce il riquadro (sotto la nuova risposta), senza duplicati.
        #expect(await store.grantAndResend([.rule("Bash(ls:*)")], notice: noticeID, in: conversation.id, project: fixture.project).isEmpty)
        #expect(!store.isActive(conversation.id))
        #expect(try fixture.calls().count == 1)
        await store.resendAfterGrant(notice: noticeID, in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        current = try #require(store.conversation(id: conversation.id))
        #expect(boxes(after: current).map(\.id) == [try #require(current.messages.last?.id)], "un solo riquadro, sotto la risposta nuova")
        #expect(current.messages.last?.permissionNotice?.state == .pending)
        // Il precedente resta nella storia (rimandato), mostrato compatto.
        #expect(current.messages.first { $0.id == noticeID }?.permissionNotice?.state == .resent)
        noticeID = try #require(current.messages.last?.id)

        // «Consenti» con la regola giusta: aggiunge e rilancia subito con --resume.
        #expect(await store.grantAndResend([.rule("Bash(echo:*)")], notice: noticeID, in: conversation.id, project: fixture.project).isEmpty)
        try await waitForTurn(store, conversation.id)
        let calls = try fixture.calls()
        #expect(calls.count == 3)
        let (prompt, rest) = try split(try #require(calls.last))
        #expect(prompt == "[Nota di Cortex: permessi aggiunti in questa chat: Bash(echo:*). Riprova la richiesta.]\n\nnega-echo")
        #expect(rest == [
            "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--resume", sid, "--permission-mode", "default", "--setting-sources", "user",
            "--tools", "Read,Glob,Grep,Bash",
            "--allowedTools", "Read Glob Grep Bash(ls:*) Bash(echo:*)",
            "--disallowedTools", "Edit Write MultiEdit NotebookEdit",
        ])
        current = try #require(store.conversation(id: conversation.id))
        #expect(current.messages.last?.text == "Eseguito.")
        #expect(boxes(after: current).map(\.id) == [noticeID])
        #expect(current.messages.first { $0.id == noticeID }?.permissionNotice?.state == .resent)
        #expect(current.messages.count { $0.role == .user } == 1)
    }

    @Test func projectDefaultsOnlyApplyToNewChatsUnlessAskedExplicitly() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let existing = store.create(in: fixture.project)
        let defaults = ChatPermissions(bash: .rules, bashRules: ["Bash(git status:*)"])
        #expect(store.permissionDefaults.set(defaults, for: fixture.project.id).isEmpty)
        #expect(store.conversation(id: existing.id)?.permissions == .safe)
        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        #expect(reloaded.conversation(id: existing.id)?.permissions == .safe)
        let fresh = store.create(in: fixture.project)
        #expect(fresh.permissions == defaults)
        #expect(store.applyProjectDefaults(to: existing.id).isEmpty)
        #expect(store.conversation(id: existing.id)?.permissions == defaults)
    }
}

// MARK: - 6) Blocco di scrittura

@MainActor
@Suite(.serialized)
struct WriteLockStabilityTests {
    private func editChat(_ fixture: ChatFixture, title: String) -> Conversation {
        let conversation = fixture.store.create(in: fixture.project)
        #expect(fixture.store.setMode(.edit, for: conversation.id, confirmingMainFolderWrite: true))
        fixture.store.rename(conversation.id, to: title)
        return fixture.store.conversation(id: conversation.id) ?? conversation
    }

    @Test func externalSIGKILLOfTheProcessReleasesTheLockWithAReadableError() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = editChat(fixture, title: "Uccisa")
        try await start(store, "segnale-esterno", in: conversation.id, project: fixture.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        #expect(store.editLock.isHeld(by: conversation.id))
        let pid = try #require(store.processIdentifierForTesting(conversation.id))
        kill(pid, SIGKILL)
        try await waitForTurn(store, conversation.id)
        #expect(!store.editLock.isHeld(by: conversation.id))
        let failure = try #require(store.conversation(id: conversation.id)?.messages.last?.failure)
        #expect(failure.kind == .signal)
        #expect(failure.lines == ["Claude Code è stato terminato dal segnale 9."])
        #expect(failure.hint?.contains("SIGKILL") == true)
        #expect(store.conversation(id: conversation.id)?.lastRun?.signal == SIGKILL)
    }

    @Test func archivingDuringATurnStopsItAndReleasesTheLock() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = editChat(fixture, title: "Da archiviare")
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        store.archive(conversation.id)
        #expect(!store.editLock.isHeld(by: conversation.id))
        try await waitForTurn(store, conversation.id)
        let current = try #require(store.conversation(id: conversation.id))
        #expect(current.archived)
        #expect(current.messages.last?.text == "Turno interrotto: la chat è stata archiviata.")
        #expect(!store.editLock.isHeld(by: conversation.id))
    }

    @Test func theHeaderKnowsWhoHoldsTheLockAndTheSecondChatSaysWho() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let first = editChat(fixture, title: "Prima")
        let second = editChat(fixture, title: "Seconda")
        try await start(store, "blocca", in: first.id, project: fixture.project)
        try await fixture.ready(store.conversation(id: first.id)?.claudeSessionID)
        let firstNow = try #require(store.conversation(id: first.id))
        let secondNow = try #require(store.conversation(id: second.id))
        #expect(store.writeHolder(for: firstNow, project: fixture.project) == .chat(id: first.id, title: "Prima"))
        #expect(store.writeHolder(for: secondNow, project: fixture.project) == .chat(id: first.id, title: "Prima"))

        try await start(store, "ciao", in: second.id, project: fixture.project)
        try await waitForTurn(store, second.id)
        let note = try #require(store.conversation(id: second.id)?.messages.first { $0.text.contains("occupata") }?.text)
        #expect(note.contains("dalla chat «Prima»") && note.contains("torna a scrivere da solo"))
        #expect(store.conversation(id: second.id)?.lastRun?.lockHolder == "la chat «Prima»")
        let diagnostics = try #require(store.diagnostics(for: second.id, project: fixture.project))
        #expect(diagnostics.contains("Scrittura all'avvio del turno: la chat «Prima»"))
        store.stop(first.id)
        try await waitForTurn(store, first.id)
        #expect(store.writeHolder(for: secondNow, project: fixture.project) == nil)
    }
}

// MARK: - 7) Errori e turno bloccato

@MainActor
@Suite(.serialized)
struct ChatFailureStabilityTests {
    private func failure(_ prompt: String) async throws -> (Conversation, Conversation.Message.Failure) {
        let fixture = try await ChatFixture()
        let conversation = fixture.store.create(in: fixture.project)
        try await start(fixture.store, prompt, in: conversation.id, project: fixture.project)
        try await waitForTurn(fixture.store, conversation.id)
        let current = try #require(fixture.store.conversation(id: conversation.id))
        return (current, try #require(current.messages.last?.failure, "nessun errore per «\(prompt)»"))
    }

    @Test func onlyStderr() async throws {
        let (_, failure) = try await failure("solo-stderr")
        #expect(failure.kind == .stderrOnly)
        #expect(failure.lines == ["error: unknown option '--qualcosa'", "Usa claude --help"])
        #expect(failure.hint == AgentFailureHint.claudeStderrOnly)
    }

    @Test func nonZeroExitWithoutResult() async throws {
        let (conversation, failure) = try await failure("senza-result")
        #expect(failure.kind == .exitCode)
        #expect(failure.lines == ["Claude Code è uscito con exit code 3."])
        #expect(failure.hint?.contains("codice 3") == true)
        #expect(conversation.messages.first { $0.role == .assistant }?.status == .interrupted)
        #expect(conversation.lastRun?.exitCode == 3)
    }

    @Test func expiredLogin() async throws {
        let (conversation, failure) = try await failure("non-autenticato")
        #expect(failure.kind == .notAuthenticated)
        #expect(failure.hint == AgentFailureHint.claudeLogin)
        // Il messaggio dell'API non diventa una risposta di Claude.
        #expect(!conversation.messages.contains { $0.role == .assistant })
    }

    @Test func usageLimitWithResetTime() async throws {
        let (_, failure) = try await failure("limite-uso")
        #expect(failure.kind == .rateLimited)
        #expect(failure.hint == AgentFailureHint.claudeRateLimit(resetsAt: Date(timeIntervalSince1970: 1_796_024_400)))
        #expect(failure.hint?.contains("si ripristina alle") == true)
    }

    @Test func sessionAlreadyInUseResumesNextTime() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "sessione-in-uso", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let failure = try #require(store.conversation(id: conversation.id)?.messages.last?.failure)
        #expect(failure.kind == .sessionInUse)
        let sid = try #require(store.conversation(id: conversation.id)?.claudeSessionID)
        #expect(failure.lines == ["Error: Session ID \(sid) is already in use."])
        #expect(store.conversation(id: conversation.id)?.sessionStarted == true)
        await store.retry(conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        #expect(value(after: "--resume", in: try #require(try fixture.calls().last)) == sid)
    }

    @Test func malformedAndUnknownLinesAreSkippedAndCounted() async throws {
        let fixture = try await ChatFixture()
        let conversation = fixture.store.create(in: fixture.project)
        try await start(fixture.store, "malformate", in: conversation.id, project: fixture.project)
        try await waitForTurn(fixture.store, conversation.id)
        let current = try #require(fixture.store.conversation(id: conversation.id))
        #expect(!current.messages.contains { $0.failure != nil })
        #expect(current.messages.contains { $0.role == .assistant && $0.text == "Ok." })
        #expect(current.messages.last?.text.contains("4 righe JSON malformate o di tipo sconosciuto") == true)
        #expect(current.lastRun?.unrecognizedLines == 4)
    }

    @Test func missingWorkingFolder() async throws {
        let fixture = try await ChatFixture()
        let store = fixture.store
        let gone = try fixture.temp.makeDirectory("worktree-sparito")
        let conversation = store.create(in: fixture.project)
        store.setWorkspace(ChatWorkspace(sessionID: UUID(), path: gone.path, title: "Sparito"), for: conversation.id)
        try FileManager.default.removeItem(at: gone)
        await #expect(throws: ConversationStore.SendError.workspaceMissing) {
            try await store.send("ciao", in: conversation.id, project: fixture.project)
        }
        let current = try #require(store.conversation(id: conversation.id))
        #expect(current.workspaceLost)
        #expect(current.messages.last?.text.contains("Sparito") == true)
        #expect(store.sendUnavailableReason(conversation.id, project: fixture.project) == ConversationStore.SendError.workspaceMissing.errorDescription)
        #expect((try? fixture.calls()) == nil, "nessun processo lanciato")
    }

    @Test func inactivityWarnsWithoutKillingAndCanBeDismissed() async throws {
        let clock = ManualClock()
        let fixture = try await ChatFixture(timer: .manual(clock))
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca", in: conversation.id, project: fixture.project)
        try await fixture.ready(store.conversation(id: conversation.id)?.claudeSessionID)
        try await eventually { store.conversation(id: conversation.id)?.messages.last?.text == "Lavoro" }
        await settle()
        let pid = try #require(store.processIdentifierForTesting(conversation.id))

        clock.advance(by: .seconds(119))
        await settle()
        #expect(!store.isStalled(conversation.id))
        clock.advance(by: .seconds(2))
        try await eventually { store.isStalled(conversation.id) }
        #expect(store.inactivityText == "Nessuna risposta da 2 min")
        #expect(isAlive(pid) && store.isActive(conversation.id), "non uccide nulla da solo")

        store.continueWaiting(conversation.id)
        #expect(!store.isStalled(conversation.id))
        await settle()
        clock.advance(by: .seconds(119))
        await settle()
        #expect(!store.isStalled(conversation.id))
        clock.advance(by: .seconds(2))
        try await eventually { store.isStalled(conversation.id) }

        // «Ferma» funziona anche col turno bloccato.
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        #expect(!store.isStalled(conversation.id))
        #expect(!isAlive(pid))
    }

    @Test func inactivityTimeoutIsASetting() async throws {
        let fixture = try await ChatFixture()
        #expect(fixture.agents.chatSettings.inactivityTimeout == 120)
        #expect(fixture.agents.updateChatSettings(ChatSettings(inactivityTimeout: 90)).isEmpty)
        #expect(fixture.store.inactivityText == "Nessuna risposta da 90 s")
        #expect(AgentStore(directory: fixture.support, searchPath: "/usr/bin").chatSettings.inactivityTimeout == 90)
        #expect(!ChatSettings(inactivityTimeout: 5).issues.isEmpty)
    }

    @Test func copyDiagnosticsHasVersionsArgumentsOutcomeAndNoSecrets() async throws {
        let fixture = try await ChatFixture()
        var claude = fixture.agents.provider(.claude)
        claude.environment["ANTHROPIC_API_KEY"] = "sk-ant-finto-0123456789abcdef"
        fixture.agents.update(claude)
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "solo-stderr", in: conversation.id, project: fixture.project)
        try await waitForTurn(store, conversation.id)
        let text = try #require(store.diagnostics(for: conversation.id, project: fixture.project))
        #expect(text.contains("Claude Code: 9.9.9 (Claude Code finto)"))
        #expect(text.contains("Cortex: "))
        #expect(text.contains("Argomenti: -p solo-stderr --output-format stream-json"))
        #expect(text.contains("--session-id \(store.conversation(id: conversation.id)?.claudeSessionID ?? "?")"))
        #expect(text.contains("Esito: exit code 2"))
        #expect(text.contains("  error: unknown option '--qualcosa'"))
        #expect(text.contains("Spazio di lavoro: cartella principale del progetto → \(fixture.project.rootPath)"))
        #expect(text.contains("Scrittura ora: libera"))
        #expect(!text.contains("sk-ant-finto"))
        #expect(!text.contains("ANTHROPIC_API_KEY"))
        #expect(!text.contains("CORTEX_FINTO_DIR"))
        #expect(!text.contains(fixture.output.path))
    }

    @Test func redactionHidesSecretsAndTruncatesThePrompt() {
        let arguments = [
            "-p", String(repeating: "lungo ", count: 100), "--session-id", "f1927320-e7d3-486d-bdb1-1df139e3be47",
            "--permission-mode", "default", "--allowedTools", "Read Glob Grep Bash(git status:*)", "--model", "sonnet",
            "--api-key", "segreto", "--token=abc", "--qualcosa", "valore-libero", "--max-turns", "5", "--verbose",
            "sk-ant-0123456789abcdef", "X_TOKEN=valore",
        ]
        let redacted = ChatDiagnostics.redacted(arguments)
        #expect(redacted[1].count <= ChatDiagnostics.promptCharacters)
        // I flag di Cortex restano leggibili.
        #expect(Array(redacted[2...9]) == ["--session-id", "f1927320-e7d3-486d-bdb1-1df139e3be47", "--permission-mode", "default", "--allowedTools", "Read Glob Grep Bash(git status:*)", "--model", "sonnet"])
        // Gli argomenti extra: valori nascosti per default, i numeri no.
        #expect(Array(redacted[10...]) == [
            "--api-key", ChatDiagnostics.hidden, "--token=" + ChatDiagnostics.hidden, "--qualcosa", ChatDiagnostics.hidden,
            "--max-turns", "5", "--verbose", ChatDiagnostics.hidden, "X_TOKEN=" + ChatDiagnostics.hidden,
        ])
        // Un valore che comincia con «-» dopo un flag extra resta nascosto; un flag di Cortex no.
        #expect(ChatDiagnostics.redacted(["--qualcosa", "-segreto", "--verbose", "--altro", "x"]) == ["--qualcosa", ChatDiagnostics.hidden, "--verbose", "--altro", ChatDiagnostics.hidden])
        #expect(ChatDiagnostics.redacted(["--qualcosa", "--resume", "abc"]) == ["--qualcosa", "--resume", "abc"])
        // Anche nel prompt, prima del taglio a 200 caratteri.
        let secretPrompt = String(repeating: "x ", count: 95) + "usa sk-ant-0123456789abcdefghij per favore"
        #expect(!ChatDiagnostics.redacted(["-p", secretPrompt])[1].contains("sk-ant-0123"))
        #expect(ChatDiagnostics.redacted(["-p", "token ANTHROPIC_API_KEY=abc123"])[1] == "token ANTHROPIC_API_KEY=" + ChatDiagnostics.hidden)
        #expect(ChatDiagnostics.redactedText(#"{"api_key": "abc", "nome": "x"}"#) == #"{"api_key":"\#(ChatDiagnostics.hidden)", "nome": "x"}"#)
        #expect(ChatDiagnostics.redactedText("Authorization: Basic dXNlcjpwYXNz") == "Authorization: Basic \(ChatDiagnostics.hidden)")
        #expect(ChatDiagnostics.redactedText("Bearer abc.def") == "Bearer \(ChatDiagnostics.hidden)")
        #expect(ChatDiagnostics.redactedText("/private/tmp/una/cartella/molto/lunga/del/progetto/di/prova") == "/private/tmp/una/cartella/molto/lunga/del/progetto/di/prova")
        #expect(ChatDiagnostics.redactedText("f1927320-e7d3-486d-bdb1-1df139e3be47") == "f1927320-e7d3-486d-bdb1-1df139e3be47")
    }
}

// MARK: - 8) Stop e concorrenza

@MainActor
@Suite(.serialized)
struct ChatStopAndConcurrencyTests {
    @Test func stopEndsTheGroupWithinTwoSecondsAndThePartialIsSaved() async throws {
        let fixture = try await ChatFixture(killTimeout: ConversationStore.defaultKillTimeout)
        let store = fixture.store
        let conversation = store.create(in: fixture.project)
        try await start(store, "blocca ignora-term", in: conversation.id, project: fixture.project)
        let sid = store.conversation(id: conversation.id)?.claudeSessionID
        try await fixture.ready(sid)
        try await eventually { store.conversation(id: conversation.id)?.messages.last?.text == "Lavoro" }
        let grandchild = try fixture.grandchild(sid)
        let started = ContinuousClock.now
        store.stop(conversation.id)
        try await waitForTurn(store, conversation.id)
        let elapsed = ContinuousClock.now - started
        #expect(elapsed < .seconds(2), "Stop in \(elapsed)")
        #expect(!isAlive(grandchild))
        #expect(store.conversation(id: conversation.id)?.lastRun?.killed == true)

        let reloaded = fixture.makeStore()
        reloaded.ensureLoaded(fixture.project.id)
        let messages = try #require(reloaded.open(conversation.id)?.messages)
        #expect(messages.first { $0.role == .assistant }?.text == "Lavoro")
        #expect(messages.first { $0.role == .assistant }?.status == .interrupted)
        #expect(messages.last?.text == "Interrotto.")
    }

    @Test func threeStreamingChatsCoalescePerChatAndWriteAtMostEveryTwoSeconds() async throws {
        let clock = ManualClock()
        let fixture = try await ChatFixture(timer: .manual(clock))
        let store = fixture.store
        let chats = (0..<3).map { _ in store.create(in: fixture.project) }
        for chat in chats { try await start(store, "lento", in: chat.id, project: fixture.project) }
        let sids = try chats.map { try #require(store.conversation(id: $0.id)?.claudeSessionID) }
        func file(_ name: String, _ sid: String) -> URL { fixture.output.appendingPathComponent("\(name)-\(sid)") }
        func text(_ id: UUID) -> String? { store.conversation(id: id)?.messages.last { $0.role == .assistant }?.text }
        func deferred(_ id: UUID) -> [Duration] { store.saveRecords.filter { $0.chatID == id && $0.deferred }.map(\.at) }

        for sid in sids { try await waitForFile(file("fase1", sid)) }
        try await eventually { chats.allSatisfy { text($0.id) == "yyyyy" } }
        await settle()
        let before = store.saveCount
        // Cinque delta per chat in memoria, nessuna scrittura finché l'orologio non avanza.
        clock.advance(by: .seconds(1))
        await settle()
        #expect(store.saveCount == before)
        clock.advance(by: .seconds(1))
        for chat in chats { await store.pendingSave(for: chat.id)?.value }
        await settle()
        #expect(chats.allSatisfy { deferred($0.id).count == 1 })

        for sid in sids { FileManager.default.createFile(atPath: file("via", sid).path, contents: nil) }
        for sid in sids { try await waitForFile(file("fase2", sid)) }
        try await eventually { chats.allSatisfy { text($0.id) == "yyyyyzzzzz" } }
        await settle()
        clock.advance(by: .milliseconds(1_900))
        await settle()
        #expect(chats.allSatisfy { deferred($0.id).count == 1 }, "non prima di 2 s")
        clock.advance(by: .milliseconds(100))
        for chat in chats { await store.pendingSave(for: chat.id)?.value }
        await settle()
        for chat in chats {
            let times = deferred(chat.id)
            #expect(times.count == 2)
            #expect(zip(times, times.dropFirst()).allSatisfy { $1 - $0 >= .seconds(2) })
        }

        for sid in sids { FileManager.default.createFile(atPath: file("fine", sid).path, contents: nil) }
        for chat in chats { try await waitForTurn(store, chat.id) }
        for (chat, sid) in zip(chats, sids) {
            let conversation = try #require(store.conversation(id: chat.id))
            #expect(conversation.claudeSessionID == sid)
            #expect(conversation.messages.filter { $0.role == .assistant }.map(\.text) == ["yyyyyzzzzz"])
            // Messaggio, avvio, due differite, fine (più l'eventuale session init): mai 10 per 10 delta.
            #expect(store.saveRecords.count { $0.chatID == chat.id } <= 6)
        }
    }
}
