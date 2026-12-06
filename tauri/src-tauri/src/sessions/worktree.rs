//! Ciclo di vita git delle Sessioni (porta di `WorktreeService.swift`): branch + worktree, diff,
//! merge `--no-ff`, scarto, con gli stessi controlli (repo sporco, branch sbagliato, conflitti).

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
            ServiceError::NotARepository => write!(f, "Il progetto non è un repository git."),
            ServiceError::DetachedHead => write!(f, "Il repository non è su un branch (HEAD staccato): passa a un branch prima di avviare una sessione."),
            ServiceError::EmptyTitle => write!(f, "Scrivi un titolo per il task."),
            ServiceError::MainRepositoryDirty => write!(f, "Il repository principale ha modifiche non committate: committale o mettile da parte prima di unire."),
            ServiceError::MainRepositoryOnOtherBranch { current, base } => write!(f, "Il repository principale è su «{current}», non sul branch base «{base}»: passa a «{base}» prima di unire."),
            ServiceError::WorktreeDirty => write!(f, "Il worktree della sessione ha modifiche non committate: committale prima di unire (o scarta la sessione)."),
            ServiceError::MergeFailed(m) => write!(f, "Unione non riuscita, il branch base è rimasto com'era.\n{m}"),
            ServiceError::Git(m) => f.write_str(m),
        }
    }
}

impl From<String> for ServiceError {
    fn from(m: String) -> Self {
        ServiceError::Git(m)
    }
}

/* ---------- Nomi ---------- */

fn fold(c: char) -> &'static str {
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

/// Slug ASCII minuscolo dal titolo: «Rivedi l'API dei Pagamenti!» → «rivedi-l-api-dei-pagamenti».
/// I caratteri latini accentati perdono l'accento; le scritture non latine (che Swift traslittera
/// con ICU) qui cadono: se non resta nulla, «sessione».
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

/// `base`, poi `base-2`, `base-3`… finché `taken` lo rifiuta.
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

/// Branch corrente, `None` con HEAD staccato.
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

/// Modifiche non committate (`include_untracked: false` = solo file tracciati).
pub fn is_dirty(git: &Git, dir: &Path, include_untracked: bool) -> Result<bool, String> {
    let mut args = vec!["status", "--porcelain"];
    if !include_untracked {
        args.push("--untracked-files=no");
    }
    Ok(!git.check(&args, dir)?.stdout.trim().is_empty())
}

/// T10a: quanti file hanno modifiche non committate (non tracciati compresi).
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

/* ---------- Ciclo di vita ---------- */

/// Crea `cortex/<slug>` dal branch corrente e il worktree accanto al repository.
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

/// «Approva»: merge `--no-ff` nel branch base del repository principale. Se fallisce (conflitti
/// compresi) lo si annulla e non si tocca altro; se riesce si rimuovono worktree e branch.
/// Restituisce il commit di merge e un eventuale avviso sulla pulizia.
pub fn merge(git: &Git, s: &WorktreeSession) -> Result<(String, Option<String>), ServiceError> {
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
    let message = format!("Unisce la sessione «{}» ({})", s.title, s.branch);
    let r = git.run(
        &["merge", "--no-ff", "--no-edit", "-m", &message, &s.branch],
        repo,
    )?;
    if !r.ok() {
        // Merge fermo sui conflitti: si torna esattamente a prima.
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

/// «Scarta»: rimuove worktree (anche con modifiche) e branch.
pub fn discard(git: &Git, s: &WorktreeSession) -> Result<(), ServiceError> {
    let wt_exists = Path::new(&s.worktree_path).exists();
    match remove_worktree_and_branch(git, s, true, wt_exists) {
        None => Ok(()),
        Some(w) => Err(ServiceError::Git(w)),
    }
}

/// `None` se tutto è stato rimosso, altrimenti cosa è rimasto e perché.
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
    // Le cartelle contenitore rimaste vuote non servono più.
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
    fn slug_univoco_con_suffisso() {
        assert_eq!(unique_slug("task", |_| false), "task");
        assert_eq!(unique_slug("task", |c| c == "task"), "task-2");
        assert_eq!(
            unique_slug("task", |c| ["task", "task-2", "task-3"].contains(&c)),
            "task-4"
        );
    }

    #[test]
    fn elenco_dei_worktree() {
        let list =
            "worktree /tmp\nHEAD abc\nbranch refs/heads/main\n\nworktree /nonesiste/x\nHEAD def\n";
        let set = parse_worktree_list(list);
        assert!(set.contains(&standardized("/tmp")));
        assert!(set.contains("/nonesiste/x"));
    }
}
