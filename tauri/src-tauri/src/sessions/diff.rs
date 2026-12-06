//! Diff strutturato di una Sessione rispetto al punto in cui si è staccata dal branch base: commit
//! del branch più modifiche non committate (tracciate e nuove) nel worktree, a blocchi per file.
//! Il riepilogo (file, +, −) è quello di `DiffSummary` Swift.

use super::git::Git;
use super::model::WorktreeSession;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Righe al massimo per file nel payload (i conteggi restano esatti).
pub const MAX_LINES_PER_FILE: usize = 4000;
/// File nuovi più grandi di così non si leggono riga per riga.
pub const MAX_NEW_FILE_BYTES: u64 = 8_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Ctx,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub header: String,
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileChange {
    Modified,
    Added,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    pub path: String,
    pub change: FileChange,
    /// `None` per i file binari.
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub binary: bool,
    pub hunks: Vec<Hunk>,
    /// Righe tagliate dal payload (file molto lunghi).
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDiff {
    pub files: Vec<DiffFile>,
    pub added: u32,
    pub removed: u32,
    /// «3 file · +12 −4», «Nessuna modifica».
    pub text: String,
}

impl SessionDiff {
    pub fn new(mut files: Vec<DiffFile>) -> Self {
        files.sort_by_key(|f| natural_key(&f.path));
        let added = files.iter().map(|f| f.added.unwrap_or(0)).sum();
        let removed = files.iter().map(|f| f.removed.unwrap_or(0)).sum();
        let text = if files.is_empty() {
            "No changes".into()
        } else {
            let n = files.len();
            format!(
                "{n} {} · +{added} −{removed}",
                if n == 1 { "file" } else { "files" }
            )
        };
        SessionDiff {
            files,
            added,
            removed,
            text,
        }
    }
}

/// Come `localizedStandardCompare` per i nomi di file: senza maiuscole, numeri per valore.
fn natural_key(s: &str) -> Vec<(String, u64)> {
    let mut out = vec![];
    let mut text = String::new();
    let mut num = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push((std::mem::take(&mut text), num.parse().unwrap_or(0)));
                num.clear();
            }
            text.push(c);
        }
    }
    out.push((text, num.parse().unwrap_or(0)));
    out
}

/// Righe di `git diff --numstat` (riepilogo Swift): «aggiunte<TAB>rimosse<TAB>percorso».
pub fn parse_numstat(output: &str) -> Vec<(String, Option<u32>, Option<u32>)> {
    output
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (a, r, path) = (p.next()?, p.next()?, p.next()?);
            (!path.is_empty()).then(|| (path.to_string(), a.parse().ok(), r.parse().ok()))
        })
        .collect()
}

fn unquote_path(p: &str) -> String {
    // git cita i percorsi con caratteri speciali tra virgolette (core.quotePath): qui non serve
    // decodificare tutto, basta togliere le virgolette e le sequenze più comuni.
    let p = p.trim();
    if p.len() >= 2 && p.starts_with('"') && p.ends_with('"') {
        p[1..p.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        p.to_string()
    }
}

fn hunk_starts(header: &str) -> (u32, u32) {
    // @@ -a,b +c,d @@
    let mut old = 0;
    let mut new = 0;
    for part in header.split_whitespace() {
        if let Some(r) = part.strip_prefix('-') {
            old = r
                .split(',')
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if let Some(r) = part.strip_prefix('+') {
            new = r
                .split(',')
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        }
    }
    (old, new)
}

/// Il percorso da «a/x b/x» (senza rinomine i due sono uguali: si divide a metà, così un nome che
/// contiene « b/» non inganna); per i binari non c'è una riga `+++` che lo corregga.
fn git_header_path(rest: &str) -> String {
    let n = rest.len().saturating_sub(5) / 2;
    if rest.len() == 2 * n + 5
        && rest.starts_with("a/")
        && rest.is_char_boundary(2 + n)
        && rest[2 + n..].starts_with(" b/")
        && rest[2..2 + n] == rest[n + 5..]
    {
        return rest[2..2 + n].to_string();
    }
    rest.rfind(" b/")
        .map(|i| unquote_path(&rest[i + 3..]))
        .unwrap_or_else(|| unquote_path(rest))
}

/// Analizza l'uscita di `git diff` (unificato, `--no-renames`, `-c core.quotePath=false`).
pub fn parse_unified(text: &str) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = vec![];
    let mut lines_in_file = 0usize;
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let path = git_header_path(rest);
            files.push(DiffFile {
                path,
                change: FileChange::Modified,
                added: Some(0),
                removed: Some(0),
                binary: false,
                hunks: vec![],
                truncated: false,
            });
            lines_in_file = 0;
            continue;
        }
        let Some(f) = files.last_mut() else { continue };
        if f.hunks.is_empty() {
            if line.starts_with("new file mode") {
                f.change = FileChange::Added;
            } else if line.starts_with("deleted file mode") {
                f.change = FileChange::Deleted;
            } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
                f.binary = true;
                f.added = None;
                f.removed = None;
            } else if let Some(p) = line.strip_prefix("+++ b/") {
                f.path = unquote_path(p);
            }
        }
        if line.starts_with("@@") {
            let (o, n) = hunk_starts(line);
            f.hunks.push(Hunk {
                header: line.to_string(),
                old_start: o,
                new_start: n,
                lines: vec![],
            });
            continue;
        }
        let Some(h) = f.hunks.last_mut() else {
            continue;
        };
        let (kind, body) = match line.as_bytes().first() {
            Some(b'+') => (LineKind::Add, &line[1..]),
            Some(b'-') => (LineKind::Del, &line[1..]),
            Some(b' ') => (LineKind::Ctx, &line[1..]),
            _ => continue, // «\ No newline at end of file», righe vuote finali
        };
        match kind {
            LineKind::Add => f.added = f.added.map(|n| n + 1),
            LineKind::Del => f.removed = f.removed.map(|n| n + 1),
            LineKind::Ctx => {}
        }
        lines_in_file += 1;
        if lines_in_file > MAX_LINES_PER_FILE {
            f.truncated = true;
            continue;
        }
        h.lines.push(DiffLine {
            kind,
            text: body.to_string(),
        });
    }
    files
}

/// Un file nuovo non tracciato come diff tutto aggiunto (`None` righe se binario o enorme).
pub fn untracked_file(root: &Path, path: &str) -> DiffFile {
    let full = root.join(path);
    let data = std::fs::metadata(&full)
        .ok()
        .filter(|m| m.len() <= MAX_NEW_FILE_BYTES)
        .and_then(|_| std::fs::read(&full).ok())
        .filter(|d| !d.contains(&0));
    let mut f = DiffFile {
        path: path.into(),
        change: FileChange::Added,
        added: None,
        removed: Some(0),
        binary: data.is_none(),
        hunks: vec![],
        truncated: false,
    };
    if let Some(d) = data {
        let text = String::from_utf8_lossy(&d);
        let lines: Vec<&str> = if text.is_empty() {
            vec![]
        } else {
            text.strip_suffix('\n')
                .unwrap_or(&text)
                .split('\n')
                .collect()
        };
        f.added = Some(lines.len() as u32);
        f.truncated = lines.len() > MAX_LINES_PER_FILE;
        if !lines.is_empty() {
            f.hunks.push(Hunk {
                header: format!("@@ -0,0 +1,{} @@", lines.len()),
                old_start: 0,
                new_start: 1,
                lines: lines
                    .into_iter()
                    .take(MAX_LINES_PER_FILE)
                    .map(|l| DiffLine {
                        kind: LineKind::Add,
                        text: l.to_string(),
                    })
                    .collect(),
            });
        }
    }
    f
}

/// Il diff della Sessione. Worktree sparito: resta il branch, se c'è (`base...branch`).
pub fn session_diff(git: &Git, s: &WorktreeSession) -> Result<SessionDiff, String> {
    let wt = Path::new(&s.worktree_path);
    let base_args = [
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-renames",
        "-U3",
    ];
    if !wt.exists() {
        let mut args = base_args.to_vec();
        let range = format!("{}...{}", s.base_branch, s.branch);
        args.push(&range);
        let out = git.check(&args, Path::new(&s.repository_path))?.stdout;
        return Ok(SessionDiff::new(parse_unified(&out)));
    }
    let merge_base = git
        .check(&["merge-base", &s.base_branch, "HEAD"], wt)?
        .stdout
        .trim()
        .to_string();
    let mut args = base_args.to_vec();
    args.push(&merge_base);
    let mut files = parse_unified(&git.check(&args, wt)?.stdout);
    let untracked = git
        .check(&["ls-files", "--others", "--exclude-standard", "-z"], wt)?
        .stdout;
    for p in untracked.split('\0').filter(|p| !p.is_empty()) {
        files.push(untracked_file(wt, p));
    }
    Ok(SessionDiff::new(files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numstat_come_swift() {
        let f = parse_numstat("3\t1\tREADME.md\n-\t-\tlogo.png\n10\t0\tdir/nuovo file.md\n");
        assert_eq!(f[0], ("README.md".into(), Some(3), Some(1)));
        assert_eq!(f[1], ("logo.png".into(), None, None));
        assert_eq!(f[2], ("dir/nuovo file.md".into(), Some(10), Some(0)));
    }

    #[test]
    fn diff_unificato_a_blocchi() {
        let t = "diff --git a/README.md b/README.md\nindex 1..2 100644\n--- a/README.md\n+++ b/README.md\n@@ -1,3 +1,4 @@\n # Progetto\n-prima\n+prima cambiata\n seconda\n+terza\ndiff --git a/x.png b/x.png\nnew file mode 100644\nBinary files /dev/null and b/x.png differ\n";
        let f = parse_unified(t);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].path, "README.md");
        assert_eq!((f[0].added, f[0].removed), (Some(2), Some(1)));
        assert_eq!(f[0].hunks[0].old_start, 1);
        assert_eq!(f[0].hunks[0].lines.len(), 5);
        assert_eq!(f[0].hunks[0].lines[1].kind, LineKind::Del);
        assert!(f[1].binary && f[1].added.is_none() && f[1].change == FileChange::Added);
        let b = parse_unified(
            "diff --git a/x b/y.png b/x b/y.png\nnew file mode 100644\nBinary files /dev/null and b/x b/y.png differ\n",
        );
        assert_eq!(b[0].path, "x b/y.png");
        let d = SessionDiff::new(f);
        assert_eq!(d.text, "2 files · +2 −1");
        assert_eq!(SessionDiff::new(vec![]).text, "No changes");
    }
}
