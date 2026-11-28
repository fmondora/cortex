import Foundation
import Testing
@testable import Cortex

/// Repository git vero in una cartella temporanea, con un commit iniziale. I worktree finiscono
/// in `<temp>/.cortex-worktrees/…`, dentro la stessa cartella temporanea.
@MainActor
final class TemporaryRepository {
    let temp: TemporaryDirectory
    let url: URL
    let project: Project
    let watchers = FakeWatcherFactory()

    init(name: String = "progetto") async throws {
        temp = try TemporaryDirectory()
        // Percorso reale (/private/var…), come lo riporta git.
        url = temp.url.resolvingSymlinksInPath().appendingPathComponent(name, isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        project = Project(folder: url)
        try await git("init", "-q", "-b", "main")
        // Configurazione locale: niente firma, niente hook globali, identità di test.
        try await git("config", "user.name", "Cortex Test")
        try await git("config", "user.email", "cortex-test@example.invalid")
        try await git("config", "commit.gpgsign", "false")
        try await git("config", "core.hooksPath", "/dev/null")
        try write("README.md", "# Progetto\n\nprima riga\nseconda riga\n")
        try await git("add", ".")
        try await git("commit", "-q", "-m", "Commit iniziale")
    }

    @discardableResult
    func git(_ arguments: String..., in directory: URL? = nil) async throws -> String {
        try await Git.check(arguments, in: directory ?? url).stdout
    }

    func write(_ path: String, _ text: String, in directory: URL? = nil) throws {
        let file = (directory ?? url).appendingPathComponent(path)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: file)
    }

    func head(_ ref: String = "HEAD") async throws -> String {
        try await git("rev-parse", ref).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func makeStore(
        makeWatcher: DirectoryWatcherFactory? = nil,
        debouncer: Debouncer? = nil,
        agents: AgentStore? = nil,
        killTimeout: Duration = .seconds(5)
    ) -> SessionStore {
        SessionStore(
            directory: temp.url.appendingPathComponent("support", isDirectory: true),
            makeWatcher: makeWatcher ?? watchers.factory,
            debouncer: debouncer ?? Debouncer(delay: .seconds(1), clock: ManualClock()),
            agents: agents,
            killTimeout: killTimeout,
            drainTimeout: .milliseconds(500)
        )
    }
}

@MainActor
struct WorktreeSlugTests {
    @Test func slugIsLowercaseASCII() {
        #expect(WorktreeService.slug(from: "Rivedi l'API dei Pagamenti!") == "rivedi-l-api-dei-pagamenti")
        #expect(WorktreeService.slug(from: "Perché è così? Ça va") == "perche-e-cosi-ca-va")
        #expect(WorktreeService.slug(from: "  --Fix   #42 / login--  ") == "fix-42-login")
        #expect(WorktreeService.slug(from: "日本語") == "ri-ben-yu")
        #expect(WorktreeService.slug(from: "🚀") == "sessione")
        #expect(WorktreeService.slug(from: "") == "sessione")
        let long = WorktreeService.slug(from: String(repeating: "parola ", count: 20))
        #expect(long.count <= 48 && !long.hasSuffix("-"))
        #expect(long.allSatisfy { $0.isASCII && ($0.isLowercase || $0.isNumber || $0 == "-") })
    }

    @Test func uniqueSlugAddsAnIncreasingSuffix() {
        #expect(WorktreeService.uniqueSlug("task") { _ in false } == "task")
        #expect(WorktreeService.uniqueSlug("task") { ["task"].contains($0) } == "task-2")
        #expect(WorktreeService.uniqueSlug("task") { ["task", "task-2", "task-3"].contains($0) } == "task-4")
    }

    @Test func parsesNumstatAndWorktreeList() {
        let files = DiffSummary.parseNumstat("3\t1\tREADME.md\n-\t-\tlogo.png\n10\t0\tdir/nuovo file.md\n")
        #expect(files == [
            .init(path: "README.md", added: 3, removed: 1),
            .init(path: "logo.png", added: nil, removed: nil),
            .init(path: "dir/nuovo file.md", added: 10, removed: 0),
        ])
        let summary = DiffSummary(files: files)
        #expect(summary.text == "3 file · +13 −1")
        #expect(summary.accessibilityText == "3 file cambiati, 13 righe aggiunte, 1 righe rimosse")
        #expect(DiffSummary().text == "Nessuna modifica")

        let list = "worktree /tmp/repo\nHEAD abc\nbranch refs/heads/main\n\nworktree /tmp/.cortex-worktrees/repo/task\nHEAD def\nbranch refs/heads/cortex/task\n"
        #expect(WorktreeService.parseWorktreeList(list) == [
            WorktreeService.standardized("/tmp/repo"), WorktreeService.standardized("/tmp/.cortex-worktrees/repo/task"),
        ])
    }
}

@MainActor
@Suite(.serialized)
struct WorktreeSessionTests {
    @Test func startCreatesBranchAndWorktreeWhereExpected() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        #expect(await store.checkRepository(repo.project) == .repository)

        let session = try await store.start(title: "Sistema il login", in: repo.project)
        let expected = repo.temp.url.resolvingSymlinksInPath()
            .appendingPathComponent(".cortex-worktrees/progetto/sistema-il-login").path
        #expect(session.branch == "cortex/sistema-il-login")
        #expect(session.baseBranch == "main")
        #expect(session.status == .running)
        #expect(session.worktreePath == expected)
        #expect(FileManager.default.fileExists(atPath: expected + "/README.md"))
        #expect(try await WorktreeService.branchExists("cortex/sistema-il-login", in: repo.url))
        #expect(try await WorktreeService.worktreePaths(in: repo.url).contains(expected))
        // Il branch parte dal branch corrente.
        #expect(try await repo.head("cortex/sistema-il-login") == repo.head("main"))

        // Stesso titolo: slug univoco.
        let second = try await store.start(title: "Sistema il login", in: repo.project)
        #expect(second.slug == "sistema-il-login-2")
        #expect(second.branch == "cortex/sistema-il-login-2")
        // Anche un branch creato fuori da Cortex conta.
        try await repo.git("branch", "cortex/altro")
        #expect(try await store.start(title: "Altro", in: repo.project).slug == "altro-2")
        #expect(store.status(for: repo.project.id) == ProjectStatus(waiting: 0, running: 3))
    }

    @Test func diffSummaryIncludesCommittedAndUncommittedChanges() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let session = try await store.start(title: "Task", in: repo.project)
        let worktree = session.worktreeURL

        try repo.write("README.md", "# Progetto\n\nprima riga cambiata\nseconda riga\nterza\n", in: worktree)
        try repo.write("docs/nuovo.md", "uno\ndue\ntre", in: worktree)
        try repo.write("committato.md", "a\nb\n", in: worktree)
        try await repo.git("add", "committato.md", in: worktree)
        try await repo.git("commit", "-q", "-m", "Nel branch", in: worktree)
        // Il branch base va avanti per conto suo: non conta nel diff della sessione.
        try repo.write("base.md", "solo sulla base\n")
        try await repo.git("add", "base.md")
        try await repo.git("commit", "-q", "-m", "Sulla base")

        await store.refresh(repo.project)
        let diff = try #require(store.diffs[session.id])
        #expect(diff.files.map(\.path) == ["committato.md", "docs/nuovo.md", "README.md"])
        #expect(diff.files.first { $0.path == "README.md" } == .init(path: "README.md", added: 2, removed: 1))
        #expect(diff.files.first { $0.path == "docs/nuovo.md" } == .init(path: "docs/nuovo.md", added: 3, removed: 0))
        #expect(diff.added == 7 && diff.removed == 1)
        #expect(!store.missingWorktrees.contains(session.id))
    }

    @Test func approveMergesWithNoFastForwardAndCleansUp() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let session = try await store.start(title: "Nuova pagina", in: repo.project)
        try repo.write("pagina.md", "# Pagina\n", in: session.worktreeURL)
        try await repo.git("add", ".", in: session.worktreeURL)
        try await repo.git("commit", "-q", "-m", "Aggiunge la pagina", in: session.worktreeURL)
        let branchHead = try await repo.head(session.branch)
        let baseBefore = try await repo.head("main")
        store.setStatus(.waiting, for: session.id)
        #expect(store.status(for: repo.project.id) == ProjectStatus(waiting: 1, running: 0))

        #expect(try await store.approve(session.id) == nil)
        // Commit di merge con due genitori: la base di prima e il branch (niente fast-forward).
        let parents = try await repo.git("rev-list", "--parents", "-n", "1", "main")
            .split(separator: " ").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        #expect(parents.count == 3)
        #expect(parents[1] == baseBefore && parents[2] == branchHead)
        #expect(FileManager.default.fileExists(atPath: repo.url.appendingPathComponent("pagina.md").path))
        #expect(!FileManager.default.fileExists(atPath: session.worktreePath))
        #expect(try await !WorktreeService.branchExists(session.branch, in: repo.url))
        #expect(try await !WorktreeService.worktreePaths(in: repo.url).contains(session.worktreePath))
        let done = try #require(store.session(id: session.id))
        #expect(done.status == .completed)
        #expect(done.mergeCommit == parents[0])
        #expect(store.status(for: repo.project.id).isQuiet)
    }

    @Test func conflictingMergeIsAbortedAndNothingChanges() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let session = try await store.start(title: "Conflitto", in: repo.project)
        try repo.write("README.md", "# Progetto\n\nprima riga DAL BRANCH\nseconda riga\n", in: session.worktreeURL)
        try await repo.git("commit", "-q", "-am", "Branch", in: session.worktreeURL)
        try repo.write("README.md", "# Progetto\n\nprima riga DALLA BASE\nseconda riga\n")
        try await repo.git("commit", "-q", "-am", "Base")
        let baseBefore = try await repo.head("main")
        let branchBefore = try await repo.head(session.branch)

        await #expect {
            try await store.approve(session.id)
        } throws: { error in
            guard case WorktreeService.ServiceError.mergeFailed(let message) = error else { return false }
            return message.contains("CONFLICT")
        }
        #expect(try await repo.head("main") == baseBefore)
        #expect(try await repo.head(session.branch) == branchBefore)
        #expect(try await !Git.run(["rev-parse", "-q", "--verify", "MERGE_HEAD"], in: repo.url).succeeded)
        #expect(try await repo.git("status", "--porcelain").isEmpty)
        #expect(try String(contentsOf: repo.url.appendingPathComponent("README.md"), encoding: .utf8).contains("DALLA BASE"))
        #expect(FileManager.default.fileExists(atPath: session.worktreePath))
        #expect(store.session(id: session.id)?.status == .running)
        #expect(store.busy.isEmpty)
    }

    @Test func approveRefusesADirtyMainRepositoryOrWorktree() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let session = try await store.start(title: "Task", in: repo.project)
        try repo.write("pagina.md", "x\n", in: session.worktreeURL)
        try await repo.git("add", ".", in: session.worktreeURL)
        try await repo.git("commit", "-q", "-m", "x", in: session.worktreeURL)
        let baseBefore = try await repo.head("main")

        try repo.write("README.md", "modificato ma non committato\n")
        await #expect(throws: WorktreeService.ServiceError.mainRepositoryDirty) { try await store.approve(session.id) }
        try await repo.git("checkout", "--", "README.md")

        try repo.write("pagina.md", "x\nnon committato\n", in: session.worktreeURL)
        await #expect(throws: WorktreeService.ServiceError.worktreeDirty) { try await store.approve(session.id) }
        #expect(try await repo.head("main") == baseBefore)
        #expect(store.session(id: session.id)?.status == .running)
    }

    @Test func discardRemovesWorktreeAndBranchEvenWithChanges() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let session = try await store.start(title: "Da buttare", in: repo.project)
        try repo.write("bozza.md", "non committata\n", in: session.worktreeURL)
        try repo.write("README.md", "cambiato\n", in: session.worktreeURL)
        let baseBefore = try await repo.head("main")

        try await store.discard(session.id)
        #expect(!FileManager.default.fileExists(atPath: session.worktreePath))
        #expect(try await !WorktreeService.branchExists(session.branch, in: repo.url))
        #expect(store.session(id: session.id) == nil)
        #expect(!FileManager.default.fileExists(atPath: repo.temp.url.appendingPathComponent(".cortex-worktrees").path))
        #expect(try await repo.head("main") == baseBefore)
        #expect(try await repo.git("status", "--porcelain").isEmpty)
    }

    @Test func sessionsPersistAndReconcileWithWorktreeList() async throws {
        let repo = try await TemporaryRepository()
        let store = repo.makeStore()
        let kept = try await store.start(title: "Resta", in: repo.project)
        let removed = try await store.start(title: "Sparisce", in: repo.project)
        store.setStatus(.waiting, for: kept.id)

        let data = try Data(contentsOf: store.fileURL)
        let json = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(json["version"] as? Int == SessionStore.fileVersion)
        #expect(store.fileURL.lastPathComponent == "sessions.json")

        // Worktree rimosso fuori da Cortex.
        try await repo.git("worktree", "remove", "--force", removed.worktreePath)

        let reloaded = repo.makeStore()
        #expect(reloaded.sessions == store.sessions)
        await reloaded.refresh(repo.project)
        #expect(reloaded.missingWorktrees == [removed.id])
        #expect(reloaded.session(id: kept.id)?.status == .waiting)
    }

    @Test func corruptOrNewerFilesAreNotOverwritten() throws {
        let temp = try TemporaryDirectory()
        let support = temp.url.appendingPathComponent("support", isDirectory: true)
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let file = support.appendingPathComponent("sessions.json")
        try Data("{ rotto".utf8).write(to: file)
        let store = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(store.sessions.isEmpty)
        #expect(store.lastError != nil)
        #expect(try FileManager.default.contentsOfDirectory(atPath: support.path).contains { $0.hasPrefix("sessions.corrupt-") })

        let newer = Data(#"{"version": 99, "sessions": []}"#.utf8)
        try newer.write(to: file)
        let future = SessionStore(directory: support, makeWatcher: FakeWatcherFactory().factory)
        #expect(future.lastError != nil)
        #expect(try Data(contentsOf: file) == newer)
    }

    @Test func nonGitProjectCannotStartSessions() async throws {
        let temp = try TemporaryDirectory()
        let folder = temp.url.appendingPathComponent("note", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let project = Project(folder: folder)
        let watchers = FakeWatcherFactory()
        let store = SessionStore(directory: temp.url.appendingPathComponent("support"), makeWatcher: watchers.factory)
        #expect(await store.checkRepository(project) == .notRepository)
        await #expect(throws: WorktreeService.ServiceError.notARepository) {
            try await store.start(title: "Task", in: project)
        }
        #expect(store.sessions.isEmpty)
        #expect(!FileManager.default.fileExists(atPath: temp.url.appendingPathComponent(".cortex-worktrees").path))
        #expect(SessionListView.notRepositoryText == "Il progetto non è un repository git")
    }

    @Test func worktreeEventsRefreshTheDiffWithADebounce() async throws {
        let repo = try await TemporaryRepository()
        let watchers = FakeWatcherFactory()
        let clock = ManualClock()
        let store = repo.makeStore(makeWatcher: watchers.factory, debouncer: Debouncer(delay: .seconds(1), clock: clock))
        let session = try await store.start(title: "Osservata", in: repo.project)
        #expect(store.watchedWorktreeCount == 0)
        store.watch(repo.project)
        #expect(store.watchedWorktreeCount == 1)
        let watcher = try #require(watchers.last)
        #expect(watcher.isRunning)

        try repo.write("nuovo.md", "uno\n", in: session.worktreeURL)
        // Più eventi ravvicinati: un solo ricalcolo, dopo il debounce.
        watcher.send("nuovo.md")
        watcher.send("nuovo.md")
        #expect(store.diffs[session.id]?.isEmpty == true)
        clock.advance(by: .seconds(1))
        store.flushPendingRefresh()
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline, store.diffs[session.id]?.files.count != 1 {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(store.diffs[session.id]?.files.map(\.path) == ["nuovo.md"])

        // Una sessione completata o scartata non si osserva più; lasciando la vista nemmeno le altre.
        try await store.discard(session.id)
        #expect(store.watchedWorktreeCount == 0)
        #expect(!watcher.isRunning)
        store.watch(nil)
    }
}
