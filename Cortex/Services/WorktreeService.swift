import Foundation

/// Ciclo di vita git delle sessioni: branch + worktree, diff, merge, scarto. Solo git via
/// `Git` (Process, argomenti in array), mai sul main thread. Nessun agente viene lanciato.
enum WorktreeService {
    static let branchPrefix = "cortex/"
    static let worktreesFolder = ".cortex-worktrees"

    enum ServiceError: LocalizedError, Equatable {
        case notARepository
        case detachedHead
        case emptyTitle
        case mainRepositoryDirty
        case mainRepositoryOnOtherBranch(current: String, base: String)
        case worktreeDirty
        case mergeFailed(String)

        var errorDescription: String? {
            switch self {
            case .notARepository:
                "Il progetto non è un repository git."
            case .detachedHead:
                "Il repository non è su un branch (HEAD staccato): passa a un branch prima di avviare una sessione."
            case .emptyTitle:
                "Scrivi un titolo per il task."
            case .mainRepositoryDirty:
                "Il repository principale ha modifiche non committate: committale o mettile da parte prima di unire."
            case .mainRepositoryOnOtherBranch(let current, let base):
                "Il repository principale è su «\(current)», non sul branch base «\(base)»: passa a «\(base)» prima di unire."
            case .worktreeDirty:
                "Il worktree della sessione ha modifiche non committate: committale prima di unire (o scarta la sessione)."
            case .mergeFailed(let message):
                "Unione non riuscita, il branch base è rimasto com'era.\n\(message)"
            }
        }
    }

    // MARK: - Nomi

    /// Slug ASCII minuscolo dal titolo: «Rivedi l'API dei Pagamenti!» → «rivedi-l-api-dei-pagamenti».
    static func slug(from title: String, maxLength: Int = 48) -> String {
        let latin = title.applyingTransform(.toLatin, reverse: false) ?? title
        let folded = latin.folding(options: [.diacriticInsensitive, .caseInsensitive, .widthInsensitive], locale: Locale(identifier: "en_US_POSIX"))
        var slug = ""
        var pendingDash = false
        for scalar in folded.unicodeScalars {
            if scalar.isASCII, CharacterSet.alphanumerics.contains(scalar) {
                if pendingDash, !slug.isEmpty { slug.append("-") }
                pendingDash = false
                slug.unicodeScalars.append(scalar)
            } else {
                pendingDash = true
            }
        }
        slug = slug.lowercased()
        if slug.count > maxLength {
            slug = String(slug.prefix(maxLength))
            while slug.hasSuffix("-") { slug.removeLast() }
        }
        return slug.isEmpty ? "sessione" : slug
    }

    /// `base`, poi `base-2`, `base-3`… finché `isTaken` lo rifiuta.
    static func uniqueSlug(_ base: String, isTaken: (String) -> Bool) -> String {
        guard isTaken(base) else { return base }
        var index = 2
        while isTaken("\(base)-\(index)") { index += 1 }
        return "\(base)-\(index)"
    }

    /// `<repo>/../.cortex-worktrees/<progetto>/<slug>`.
    static func worktreeURL(repository: URL, projectName: String, slug: String) -> URL {
        repository.deletingLastPathComponent()
            .appendingPathComponent(worktreesFolder, isDirectory: true)
            .appendingPathComponent(projectName.replacingOccurrences(of: "/", with: "-"), isDirectory: true)
            .appendingPathComponent(slug, isDirectory: true)
    }

    // MARK: - Repository

    /// Cartella principale del repository che contiene `directory`, `nil` se non è in un repository.
    static func repositoryRoot(of directory: URL) async -> URL? {
        guard FileManager.default.fileExists(atPath: directory.path),
              let result = try? await Git.run(["rev-parse", "--show-toplevel"], in: directory), result.succeeded
        else { return nil }
        let path = result.stdout.trimmingCharacters(in: .newlines)
        return path.isEmpty ? nil : URL(fileURLWithPath: path, isDirectory: true)
    }

    /// Branch corrente, `nil` con HEAD staccato.
    static func currentBranch(in directory: URL) async throws -> String? {
        let result = try await Git.run(["symbolic-ref", "--quiet", "--short", "HEAD"], in: directory)
        guard result.succeeded else { return nil }
        let branch = result.stdout.trimmingCharacters(in: .whitespacesAndNewlines)
        return branch.isEmpty ? nil : branch
    }

    static func branchExists(_ branch: String, in repository: URL) async throws -> Bool {
        try await Git.run(["show-ref", "--verify", "--quiet", "refs/heads/\(branch)"], in: repository).succeeded
    }

    /// Modifiche non committate. `includeUntracked: false` = solo file già tracciati.
    static func isDirty(_ directory: URL, includeUntracked: Bool = true) async throws -> Bool {
        let arguments = ["status", "--porcelain"] + (includeUntracked ? [] : ["--untracked-files=no"])
        return try await !Git.check(arguments, in: directory).stdout.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// Percorsi dei worktree registrati (`git worktree list --porcelain`).
    static func worktreePaths(in repository: URL) async throws -> Set<String> {
        let output = try await Git.check(["worktree", "list", "--porcelain"], in: repository).stdout
        return parseWorktreeList(output)
    }

    static func parseWorktreeList(_ output: String) -> Set<String> {
        Set(output.split(whereSeparator: \.isNewline).compactMap { line in
            line.hasPrefix("worktree ") ? standardized(String(line.dropFirst("worktree ".count))) : nil
        })
    }

    static func standardized(_ path: String) -> String {
        URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath().path
    }

    // MARK: - Ciclo di vita

    /// Crea `cortex/<slug>` dal branch corrente e il worktree accanto al repository.
    /// - Parameter isSlugTaken: slug già usati da altre sessioni (anche completate).
    static func createSession(
        title: String,
        projectID: UUID,
        projectName: String,
        directory: URL,
        isSlugTaken: @Sendable (String) -> Bool = { _ in false }
    ) async throws -> WorktreeSession {
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty else { throw ServiceError.emptyTitle }
        guard let repository = await repositoryRoot(of: directory) else { throw ServiceError.notARepository }
        guard let base = try await currentBranch(in: repository) else { throw ServiceError.detachedHead }

        // Branch esistenti e cartelle occupate si leggono prima: la scelta dello slug è sincrona.
        let branches = Set(try await Git.check(["for-each-ref", "--format=%(refname:short)", "refs/heads/\(branchPrefix)"], in: repository)
            .stdout.split(whereSeparator: \.isNewline).map(String.init))
        let slug = uniqueSlug(slug(from: title)) { candidate in
            isSlugTaken(candidate)
                || branches.contains(branchPrefix + candidate)
                || FileManager.default.fileExists(atPath: worktreeURL(repository: repository, projectName: projectName, slug: candidate).path)
        }
        let branch = branchPrefix + slug
        let worktree = worktreeURL(repository: repository, projectName: projectName, slug: slug)
        try FileManager.default.createDirectory(at: worktree.deletingLastPathComponent(), withIntermediateDirectories: true)
        try await Git.check(["worktree", "add", "-b", branch, worktree.path, base], in: repository)
        return WorktreeSession(
            id: UUID(),
            projectID: projectID,
            title: title,
            slug: slug,
            branch: branch,
            baseBranch: base,
            repositoryPath: repository.path,
            worktreePath: standardized(worktree.path),
            createdAt: wholeSecondsNow(),
            status: .running
        )
    }

    /// Differenze rispetto al punto in cui la sessione si è staccata dal branch base: commit del
    /// branch più le modifiche non committate (tracciate e nuove) nel worktree.
    static func diffSummary(of session: WorktreeSession) async throws -> DiffSummary {
        let worktree = session.worktreeURL
        guard FileManager.default.fileExists(atPath: worktree.path) else {
            // Worktree sparito: resta il branch, se c'è.
            let output = try await Git.check(["diff", "--numstat", "--no-renames", "\(session.baseBranch)...\(session.branch)"], in: session.repositoryURL).stdout
            return DiffSummary(files: DiffSummary.parseNumstat(output))
        }
        let mergeBase = try await Git.check(["merge-base", session.baseBranch, "HEAD"], in: worktree).stdout
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let tracked = try await Git.check(["diff", "--numstat", "--no-renames", mergeBase], in: worktree).stdout
        var files = DiffSummary.parseNumstat(tracked)
        let untracked = try await Git.check(["ls-files", "--others", "--exclude-standard", "-z"], in: worktree).stdout
        for path in untracked.split(separator: "\0").map(String.init) where !path.isEmpty {
            files.append(DiffSummary.File(path: path, added: lineCount(of: worktree.appendingPathComponent(path)), removed: 0))
        }
        files.sort { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
        return DiffSummary(files: files)
    }

    /// Adesso, al secondo: in sessions.json le date sono ISO 8601 senza frazioni.
    static func wholeSecondsNow() -> Date {
        Date(timeIntervalSince1970: Date().timeIntervalSince1970.rounded(.down))
    }

    /// Righe di un file nuovo, `nil` se binario (o troppo grande per contarle).
    static func lineCount(of url: URL) -> Int? {
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe), data.count <= 8_000_000,
              !data.contains(0)
        else { return nil }
        let newlines = data.reduce(0) { $0 + ($1 == 0x0A ? 1 : 0) }
        return newlines + (data.last.map { $0 == 0x0A ? 0 : 1 } ?? 0)
    }

    /// «Approva e unisci»: merge `--no-ff` nel branch base del repository principale. Se il merge
    /// fallisce (conflitti compresi) lo si annulla e non si tocca nient'altro. Se riesce si
    /// rimuovono worktree e branch.
    /// - Returns: hash del commit di merge e un eventuale avviso sulla pulizia.
    static func merge(_ session: WorktreeSession) async throws -> (commit: String, warning: String?) {
        let repository = session.repositoryURL
        guard try await !isDirty(repository, includeUntracked: false) else { throw ServiceError.mainRepositoryDirty }
        let current = try await currentBranch(in: repository) ?? "HEAD staccato"
        guard current == session.baseBranch else {
            throw ServiceError.mainRepositoryOnOtherBranch(current: current, base: session.baseBranch)
        }
        let worktreeExists = FileManager.default.fileExists(atPath: session.worktreePath)
        if worktreeExists, try await isDirty(session.worktreeURL) { throw ServiceError.worktreeDirty }

        let message = "Unisce la sessione «\(session.title)» (\(session.branch))"
        let result = try await Git.run(["merge", "--no-ff", "--no-edit", "-m", message, session.branch], in: repository)
        guard result.succeeded else {
            // Merge iniziato e fermo sui conflitti: si torna esattamente a prima.
            if try await Git.run(["rev-parse", "-q", "--verify", "MERGE_HEAD"], in: repository).succeeded {
                _ = try await Git.run(["merge", "--abort"], in: repository)
            }
            throw ServiceError.mergeFailed(Git.message(of: result))
        }
        let commit = try await Git.check(["rev-parse", "HEAD"], in: repository).stdout.trimmingCharacters(in: .whitespacesAndNewlines)
        let warning = await removeWorktreeAndBranch(session, force: false, worktreeExists: worktreeExists)
        return (commit, warning)
    }

    /// «Scarta»: rimuove worktree (anche con modifiche) e branch.
    static func discard(_ session: WorktreeSession) async throws {
        let worktreeExists = FileManager.default.fileExists(atPath: session.worktreePath)
        if let warning = await removeWorktreeAndBranch(session, force: true, worktreeExists: worktreeExists) {
            throw GitError.failed(command: "worktree remove", message: warning)
        }
    }

    /// `nil` se tutto è stato rimosso, altrimenti cosa è rimasto e perché.
    private static func removeWorktreeAndBranch(_ session: WorktreeSession, force: Bool, worktreeExists: Bool) async -> String? {
        let repository = session.repositoryURL
        var problems: [String] = []
        do {
            if worktreeExists {
                try await Git.check(["worktree", "remove"] + (force ? ["--force"] : []) + [session.worktreePath], in: repository)
            } else {
                try await Git.check(["worktree", "prune"], in: repository)
            }
        } catch {
            problems.append(error.localizedDescription)
        }
        do {
            if try await branchExists(session.branch, in: repository) {
                try await Git.check(["branch", force ? "-D" : "-d", session.branch], in: repository)
            }
        } catch {
            problems.append(error.localizedDescription)
        }
        // Le cartelle contenitore rimaste vuote (…/.cortex-worktrees/<progetto>, …/.cortex-worktrees) non servono più.
        let fileManager = FileManager.default
        var folder = session.worktreeURL.deletingLastPathComponent()
        for _ in 0..<2 where (try? fileManager.contentsOfDirectory(atPath: folder.path))?.isEmpty == true {
            try? fileManager.removeItem(at: folder)
            folder = folder.deletingLastPathComponent()
        }
        return problems.isEmpty ? nil : problems.joined(separator: "\n")
    }
}
