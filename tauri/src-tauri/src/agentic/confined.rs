//! Reading **confined** to the project's (or bot's) folder: every file and every folder goes through
//! here, and here the real path is checked to be inside the real root. Symlinks are looked at first
//! **without following them** (`read_link`, comparison on the text): a link leading outside is neither
//! opened nor queried. Outside the project only Claude Code's plugin cache is read ([`Places`], T9),
//! confined the same way; never `~/.claude/projects` nor other user files.
//!
//! For the tests there is a log of every opened path (`opened`): T6 criterion 2 checks that it
//! contains only paths inside the root.

use crate::error::{CortexError, CortexResult};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A folder entry, already filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_file: bool,
    pub is_symlink: bool,
}

#[derive(Clone)]
pub struct Confined {
    /// The root as the user chose it.
    root: PathBuf,
    /// La root reale (`canonicalize`).
    real: PathBuf,
    opened: Option<Arc<Mutex<Vec<PathBuf>>>>,
}

/// Normalizes `.` and `..` on the text (without touching the disk).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

impl Confined {
    pub fn new(root: &Path) -> CortexResult<Self> {
        let real = std::fs::canonicalize(root).map_err(|_| {
            CortexError::NotFound(format!("The folder {} does not exist.", root.display()))
        })?;
        if !real.is_dir() {
            return Err(CortexError::NotFound(format!(
                "{} is not a folder.",
                root.display()
            )));
        }
        Ok(Confined {
            root: root.to_path_buf(),
            real,
            opened: None,
        })
    }

    /// With the log of opened paths (tests).
    pub fn with_log(root: &Path) -> CortexResult<(Self, Arc<Mutex<Vec<PathBuf>>>)> {
        let mut c = Self::new(root)?;
        let log = Arc::new(Mutex::new(vec![]));
        c.opened = Some(Arc::clone(&log));
        Ok((c, log))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn real_root(&self) -> &Path {
        &self.real
    }

    fn log(&self, p: &Path) {
        if let Some(l) = &self.opened {
            l.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(p.to_path_buf());
        }
    }

    /// The real path of `rel`, only if it is inside the root. Every link along the way is checked
    /// first on the text: if it points outside, stop without following it.
    pub fn resolve(&self, rel: &str) -> Option<PathBuf> {
        let rel = rel.trim_matches('/');
        let mut cur = self.real.clone();
        if rel.is_empty() {
            return Some(cur);
        }
        for comp in rel.split('/') {
            if comp.is_empty() || comp == "." || comp == ".." || comp.contains('\0') {
                return None;
            }
            let next = cur.join(comp);
            let meta = std::fs::symlink_metadata(&next).ok()?;
            if meta.file_type().is_symlink() {
                let target = std::fs::read_link(&next).ok()?;
                let joined = if target.is_absolute() {
                    target
                } else {
                    cur.join(target)
                };
                let lex = lexical(&joined);
                if !(lex.starts_with(&self.real) || lex.starts_with(&self.root)) {
                    return None;
                }
                // Inside on the text: now resolve it (link chains included) and check again.
                let real = std::fs::canonicalize(&joined).ok()?;
                if !real.starts_with(&self.real) {
                    return None;
                }
                cur = real;
            } else {
                cur = next;
            }
        }
        Some(cur)
    }

    pub fn is_dir(&self, rel: &str) -> bool {
        self.resolve(rel).is_some_and(|p| p.is_dir())
    }

    pub fn is_file(&self, rel: &str) -> bool {
        self.resolve(rel).is_some_and(|p| p.is_file())
    }

    /// Text of `rel` (at most `limit` bytes, UTF-8 with replacements). `None` if outside, absent or a
    /// folder.
    pub fn read_text(&self, rel: &str, limit: usize) -> Option<String> {
        let p = self.resolve(rel)?;
        let meta = std::fs::metadata(&p).ok()?;
        if !meta.is_file() {
            return None;
        }
        self.log(&p);
        use std::io::Read;
        let f = std::fs::File::open(&p).ok()?;
        let mut buf = Vec::with_capacity((meta.len() as usize).min(limit));
        f.take(limit as u64).read_to_end(&mut buf).ok()?;
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    /// File size (without opening it).
    pub fn size(&self, rel: &str) -> Option<u64> {
        let p = self.resolve(rel)?;
        std::fs::metadata(p)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }

    /// The entries of `rel`, by name. Links leading outside do not appear.
    pub fn read_dir(&self, rel: &str) -> Vec<DirEntry> {
        let Some(dir) = self.resolve(rel) else {
            return vec![];
        };
        if !dir.is_dir() {
            return vec![];
        }
        self.log(&dir);
        let Ok(read) = std::fs::read_dir(&dir) else {
            return vec![];
        };
        let mut out: Vec<DirEntry> = read
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let ft = e.file_type().ok()?;
                if ft.is_symlink() {
                    let child = if rel.trim_matches('/').is_empty() {
                        name.clone()
                    } else {
                        format!("{}/{name}", rel.trim_matches('/'))
                    };
                    let real = self.resolve(&child)?;
                    let meta = std::fs::metadata(real).ok()?;
                    return Some(DirEntry {
                        name,
                        is_dir: meta.is_dir(),
                        is_file: meta.is_file(),
                        is_symlink: true,
                    });
                }
                Some(DirEntry {
                    name,
                    is_dir: ft.is_dir(),
                    is_file: ft.is_file(),
                    is_symlink: false,
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// The paths opened so far (only with `with_log`).
    pub fn opened(&self) -> Vec<PathBuf> {
        self.opened
            .as_ref()
            .map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_default()
    }
}

/// `a/b` + `c` → `a/b/c` (relative to the root).
pub fn join(dir: &str, name: &str) -> String {
    let dir = dir.trim_matches('/');
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The prefix with which the map shows the files of Claude Code's plugin cache (T9): a path starting
/// like this is not the project's, it is read from [`Places::plugins`].
pub const PLUGINS_PREFIX: &str = "~/.claude/plugins/";

/// The two places the scan may read: the project folder and, if present, **only** Claude Code's plugin
/// cache (`$HOME/.claude/plugins`). Each one confined on its own: a link or a `..` leaving one does not
/// enter the other (nor `~/.claude/projects`, nor anywhere else).
#[derive(Clone)]
pub struct Places {
    pub project: Confined,
    pub plugins: Option<Confined>,
}

impl Places {
    pub fn new(project: Confined, plugins: Option<Confined>) -> Self {
        Places { project, plugins }
    }

    /// Only the project (no plugin cache).
    pub fn project(project: Confined) -> Self {
        Places {
            project,
            plugins: None,
        }
    }

    /// The project plus the plugin cache, if `plugins_dir` is a folder.
    pub fn open(root: &Path, plugins_dir: Option<&Path>) -> CortexResult<Self> {
        Ok(Places {
            project: Confined::new(root)?,
            plugins: plugins_dir.and_then(|d| Confined::new(d).ok()),
        })
    }

    /// The right confinement for `rel` and the path inside it. A project path never starts with the
    /// `~` component: so a `~/.claude/plugins/…` of the map cannot be reinterpreted as a `~` folder of
    /// the repo (nor the other way round).
    fn pick<'a>(&self, rel: &'a str) -> Option<(&Confined, &'a str)> {
        match rel.strip_prefix(PLUGINS_PREFIX) {
            Some(inner) => self.plugins.as_ref().map(|c| (c, inner)),
            None if rel == PLUGINS_PREFIX.trim_end_matches('/') => {
                self.plugins.as_ref().map(|c| (c, ""))
            }
            None if rel.trim_start_matches('/').split('/').next() == Some("~") => None,
            None => Some((&self.project, rel)),
        }
    }

    pub fn root(&self) -> &Path {
        self.project.root()
    }

    pub fn resolve(&self, rel: &str) -> Option<PathBuf> {
        let (c, r) = self.pick(rel)?;
        c.resolve(r)
    }

    pub fn is_dir(&self, rel: &str) -> bool {
        self.pick(rel).is_some_and(|(c, r)| c.is_dir(r))
    }

    pub fn is_file(&self, rel: &str) -> bool {
        self.pick(rel).is_some_and(|(c, r)| c.is_file(r))
    }

    pub fn read_text(&self, rel: &str, limit: usize) -> Option<String> {
        let (c, r) = self.pick(rel)?;
        c.read_text(r, limit)
    }

    pub fn size(&self, rel: &str) -> Option<u64> {
        let (c, r) = self.pick(rel)?;
        c.size(r)
    }

    pub fn read_dir(&self, rel: &str) -> Vec<DirEntry> {
        match self.pick(rel) {
            Some((c, r)) => c.read_dir(r),
            None => vec![],
        }
    }

    /// An absolute path inside the plugin cache → its display path (`~/.claude/plugins/…`), if it is
    /// inside on the text (no `..`).
    pub fn plugins_rel(&self, abs: &Path) -> Option<String> {
        let c = self.plugins.as_ref()?;
        if abs.components().any(|x| matches!(x, Component::ParentDir)) {
            return None;
        }
        let inner = abs
            .strip_prefix(c.root())
            .or_else(|_| abs.strip_prefix(c.real_root()))
            .ok()?;
        let parts: Vec<String> = inner
            .components()
            .map(|x| match x {
                Component::Normal(s) => s.to_str().map(str::to_string),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(format!("{PLUGINS_PREFIX}{}", parts.join("/")))
    }
}
