//! Git life cycle of the Sessions (port of `WorktreeService.swift`): branch + worktree, diff,
//! merge `--no-ff`, discard, with the same checks (dirty repo, wrong branch, conflicts).

use super::git::Git;
use super::model::{whole_seconds_now, SessionStatus, WorktreeSession};
use std::path::{Path, PathBuf};

pub const BRANCH_PREFIX: &str = "cortex/";
pub const WORKTREES_FOLDER: &str = ".cortex-worktrees";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    NotARepository,
    DetachedHead,
    EmptyTitle,
    MainRepositoryDirty,
    MainRepositoryOnOtherBranch { current: String, base: String },
    WorktreeDirty,
    MergeFailed(String),
    Git(String),
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServiceError::NotARepository => write!(f, "The area is not a git repository."),
            ServiceError::DetachedHead => write!(f, "The repository is not on a branch (detached HEAD): switch to a branch before starting a session."),
            ServiceError::EmptyTitle => write!(f, "Write a title for the task."),
            ServiceError::MainRepositoryDirty => write!(f, "The main repository has uncommitted changes: commit or stash them before merging."),
            ServiceError::MainRepositoryOnOtherBranch { current, base } => write!(f, "The main repository is on “{current}”, not on the base branch “{base}”: switch to “{base}” before merging."),
            ServiceError::WorktreeDirty => write!(f, "The session worktree has uncommitted changes: commit them before merging (or discard the session)."),
            ServiceError::MergeFailed(m) => write!(f, "Merge failed, the base branch stayed as it was.\n{m}"),
            ServiceError::Git(m) => f.write_str(m),
        }
    }
}

impl From<String> for ServiceError {
    fn from(m: String) -> Self {
        ServiceError::Git(m)
    }
}

/* ---------- Names ---------- */

/// The ASCII letters an accented Latin letter folds to (`""`: none). T23b: also Cortex's name matching.
pub fn fold(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        _ => "",
    }
}

/// Lower-case ASCII slug from the title: «Review the Payments API!» → «review-the-payments-api».
/// Accented Latin characters lose the accent; non-Latin scripts (which Swift transliterates with
/// ICU) are dropped here: if nothing is left, `sessione` (the Swift app's fallback, kept).
pub fn slug(title: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.to_lowercase().chars() {
        let mapped: String = if c.is_ascii_alphanumeric() {
            c.to_string()
        } else {
            fold(c).to_string()
        };
        if mapped.is_empty() {
            dash = true;
            continue;
        }
        if dash && !out.is_empty() {
            out.push('-');
        }
        dash = false;
        out.push_str(&mapped);
    }
    if out.len() > max_len {
        out.truncate(max_len);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if out.is_empty() {
        "sessione".into()
    } else {
        out
    }
}

/// `base`, then `base-2`, `base-3`… until `taken` rejects it.
pub fn unique_slug(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.into();
    }
    let mut i = 2;
    while taken(&format!("{base}-{i}")) {
        i += 1;
    }
    format!("{base}-{i}")
}

/// `<repo>/../.cortex-worktrees/<progetto>/<slug>`.
pub fn worktree_path(repository: &Path, project_name: &str, slug: &str) -> PathBuf {
    repository
        .parent()
        .unwrap_or(repository)
        .join(WORKTREES_FOLDER)
        .join(project_name.replace('/', "-"))
        .join(slug)
}

pub fn standardized(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.trim_end_matches('/').to_string())
}

/* ---------- Repository ---------- */

pub fn repository_root(git: &Git, dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let r = git.run(&["rev-parse", "--show-toplevel"], dir).ok()?;
    let p = r.stdout.trim_end_matches('\n');
    (r.ok() && !p.is_empty()).then(|| PathBuf::from(p))
}

/// Current branch, `None` with a detached HEAD.
pub fn current_branch(git: &Git, dir: &Path) -> Result<Option<String>, String> {
    let r = git.run(&["symbolic-ref", "--quiet", "--short", "HEAD"], dir)?;
    let b = r.stdout.trim();
    Ok((r.ok() && !b.is_empty()).then(|| b.to_string()))
}

pub fn branch_exists(git: &Git, branch: &str, repo: &Path) -> Result<bool, String> {
    Ok(git
        .run(
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
            repo,
        )?
        .ok())
}

/// Uncommitted changes (`include_untracked: false` = tracked files only).
pub fn is_dirty(git: &Git, dir: &Path, include_untracked: bool) -> Result<bool, String> {
    let mut args = vec!["status", "--porcelain"];
    if !include_untracked {
        args.push("--untracked-files=no");
    }
    Ok(!git.check(&args, dir)?.stdout.trim().is_empty())
}

/// T10a: how many files have uncommitted changes (untracked included).
pub fn dirty_count(git: &Git, dir: &Path) -> Result<usize, String> {
    Ok(git
        .check(&["status", "--porcelain"], dir)?
        .stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count())
}

pub fn parse_worktree_list(output: &str) -> std::collections::HashSet<String> {
    output
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .map(standardized)
        .collect()
}

pub fn worktree_paths(git: &Git, repo: &Path) -> Result<std::collections::HashSet<String>, String> {
    Ok(parse_worktree_list(
        &git.check(&["worktree", "list", "--porcelain"], repo)?
            .stdout,
    ))
}

/* ---------- Life cycle ---------- */

/// Creates `cortex/<slug>` from the current branch and the worktree next to the repository.
pub fn create_session(
    git: &Git,
    title: &str,
    project_id: &str,
    project_name: &str,
    dir: &Path,
    slug_taken: impl Fn(&str) -> bool,
) -> Result<WorktreeSession, ServiceError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(ServiceError::EmptyTitle);
    }
    let repo = repository_root(git, dir).ok_or(ServiceError::NotARepository)?;
    let base = current_branch(git, &repo)?.ok_or(ServiceError::DetachedHead)?;
    let branches: std::collections::HashSet<String> = git
        .check(
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                &format!("refs/heads/{BRANCH_PREFIX}"),
            ],
            &repo,
        )?
        .stdout
        .lines()
        .map(String::from)
        .collect();
    let slug = unique_slug(&slug(title, 48), |c| {
        slug_taken(c)
            || branches.contains(&format!("{BRANCH_PREFIX}{c}"))
            || worktree_path(&repo, project_name, c).exists()
    });
    let branch = format!("{BRANCH_PREFIX}{slug}");
    let wt = worktree_path(&repo, project_name, &slug);
    if let Some(parent) = wt.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ServiceError::Git(e.to_string()))?;
    }
    let wt_str = wt.to_string_lossy().into_owned();
    git.check(&["worktree", "add", "-b", &branch, &wt_str, &base], &repo)?;
    Ok(WorktreeSession {
        id: crate::chat::model::new_id(),
        project_id: project_id.to_uppercase(),
        title: title.into(),
        slug,
        branch,
        base_branch: base,
        repository_path: repo.to_string_lossy().into_owned(),
        worktree_path: standardized(&wt_str),
        created_at: whole_seconds_now(),
        status: SessionStatus::Running,
        completed_at: None,
        merge_commit: None,
        agent: None,
    })
}

/// T14 (R-8): before a merge or a removal, the values read from `sessions.json` must be those of a
/// Cortex Session: branch `cortex/…` (never an option or another branch), worktree inside
/// `<repo>/../.cortex-worktrees/`.
fn check_session_values(s: &WorktreeSession) -> Result<(), ServiceError> {
    let b = &s.branch;
    let branch_ok = b.starts_with(BRANCH_PREFIX)
        && b.len() > BRANCH_PREFIX.len()
        && !b.contains("..")
        && !b.chars().any(|c| c.is_whitespace() || c.is_control());
    if !branch_ok {
        return Err(ServiceError::Git(format!(
            "The Session's branch “{b}” is not a Cortex branch ({BRANCH_PREFIX}…): nothing was touched."
        )));
    }
    let repo = Path::new(&s.repository_path);
    let folder = repo.parent().unwrap_or(repo).join(WORKTREES_FOLDER);
    let wt = Path::new(&s.worktree_path);
    let inside = |w: &Path, f: &Path| {
        w.starts_with(f) && w != f && !w.components().any(|c| c.as_os_str() == "..")
    };
    let ok = inside(wt, &folder)
        || match (wt.canonicalize(), folder.canonicalize()) {
            (Ok(w), Ok(f)) => inside(&w, &f),
            _ => false,
        };
    if !ok && wt.exists() {
        return Err(ServiceError::Git(format!(
            "The Session's worktree {} is not inside {}: nothing was touched.",
            s.worktree_path,
            folder.display()
        )));
    }
    Ok(())
}

/// «Approve»: merge `--no-ff` into the main repository's base branch. If it fails (conflicts
/// included) it is aborted and nothing else is touched; if it succeeds worktree and branch are
/// removed. Returns the merge commit and a possible warning about the cleanup.
pub fn merge(git: &Git, s: &WorktreeSession) -> Result<(String, Option<String>), ServiceError> {
    check_session_values(s)?;
    let repo = Path::new(&s.repository_path);
    if is_dirty(git, repo, false)? {
        return Err(ServiceError::MainRepositoryDirty);
    }
    let current = current_branch(git, repo)?.unwrap_or_else(|| "HEAD staccato".into());
    if current != s.base_branch {
        return Err(ServiceError::MainRepositoryOnOtherBranch {
            current,
            base: s.base_branch.clone(),
        });
    }
    let wt_exists = Path::new(&s.worktree_path).exists();
    if wt_exists && is_dirty(git, Path::new(&s.worktree_path), true)? {
        return Err(ServiceError::WorktreeDirty);
    }
    let message = format!("Merge session “{}” ({})", s.title, s.branch);
    let r = git.run(
        &["merge", "--no-ff", "--no-edit", "-m", &message, &s.branch],
        repo,
    )?;
    if !r.ok() {
        // Merge stopped on conflicts: back exactly to before.
        if git
            .run(&["rev-parse", "-q", "--verify", "MERGE_HEAD"], repo)?
            .ok()
        {
            let _ = git.run(&["merge", "--abort"], repo);
        }
        return Err(ServiceError::MergeFailed(r.message()));
    }
    let commit = git
        .check(&["rev-parse", "HEAD"], repo)?
        .stdout
        .trim()
        .to_string();
    let warning = remove_worktree_and_branch(git, s, false, wt_exists);
    Ok((commit, warning))
}

/// «Discard»: removes worktree (even with changes) and branch.
pub fn discard(git: &Git, s: &WorktreeSession) -> Result<(), ServiceError> {
    check_session_values(s)?;
    let wt_exists = Path::new(&s.worktree_path).exists();
    match remove_worktree_and_branch(git, s, true, wt_exists) {
        None => Ok(()),
        Some(w) => Err(ServiceError::Git(w)),
    }
}

/// `None` if everything was removed, otherwise what is left and why.
fn remove_worktree_and_branch(
    git: &Git,
    s: &WorktreeSession,
    force: bool,
    wt_exists: bool,
) -> Option<String> {
    let repo = Path::new(&s.repository_path);
    let mut problems = vec![];
    let r = if wt_exists {
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&s.worktree_path);
        git.check(&args, repo)
    } else {
        git.check(&["worktree", "prune"], repo)
    };
    if let Err(e) = r {
        problems.push(e);
    }
    match branch_exists(git, &s.branch, repo) {
        Ok(true) => {
            if let Err(e) = git.check(
                &["branch", if force { "-D" } else { "-d" }, &s.branch],
                repo,
            ) {
                problems.push(e);
            }
        }
        Ok(false) => {}
        Err(e) => problems.push(e),
    }
    // The container folders left empty are no longer needed.
    let mut folder = Path::new(&s.worktree_path).parent().map(Path::to_path_buf);
    for _ in 0..2 {
        let Some(f) = folder else { break };
        let empty = std::fs::read_dir(&f)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if !empty {
            break;
        }
        let _ = std::fs::remove_dir(&f);
        folder = f.parent().map(Path::to_path_buf);
    }
    (!problems.is_empty()).then(|| problems.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_ascii_minuscolo() {
        assert_eq!(
            slug("Rivedi l'API dei Pagamenti!", 48),
            "rivedi-l-api-dei-pagamenti"
        );
        assert_eq!(slug("Perché è così? Ça va", 48), "perche-e-cosi-ca-va");
        assert_eq!(slug("  --Fix   #42 / login--  ", 48), "fix-42-login");
        assert_eq!(slug("🚀", 48), "sessione");
        assert_eq!(slug("", 48), "sessione");
        let long = slug(&"parola ".repeat(20), 48);
        assert!(long.len() <= 48 && !long.ends_with('-'));
    }

    #[test]
    fn unique_slug_with_suffix() {
        assert_eq!(unique_slug("task", |_| false), "task");
        assert_eq!(unique_slug("task", |c| c == "task"), "task-2");
        assert_eq!(
            unique_slug("task", |c| ["task", "task-2", "task-3"].contains(&c)),
            "task-4"
        );
    }

    #[test]
    fn worktree_list() {
        let list =
            "worktree /tmp\nHEAD abc\nbranch refs/heads/main\n\nworktree /nonesiste/x\nHEAD def\n";
        let set = parse_worktree_list(list);
        assert!(set.contains(&standardized("/tmp")));
        assert!(set.contains("/nonesiste/x"));
    }
}
