//! Lettura **confinata** alla cartella del progetto (o del bot): ogni file e ogni cartella passa da
//! qui, e qui si controlla che il percorso reale stia dentro la root reale. I link simbolici si
//! guardano prima **senza seguirli** (`read_link`, confronto sul testo): un link che porta fuori non
//! si apre e nemmeno si interroga. Fuori dal progetto si legge solo la cache dei plugin di Claude Code
//! ([`Places`], T9), confinata allo stesso modo; mai `~/.claude/projects` né altri file dell'utente.
//!
//! Per i test c'è un registro di ogni percorso aperto (`opened`): il criterio 2 di T6 controlla che
//! contenga solo percorsi dentro la root.

use crate::error::{CortexError, CortexResult};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Una voce di cartella già filtrata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_file: bool,
    pub is_symlink: bool,
}

#[derive(Clone)]
pub struct Confined {
    /// La root come l'ha scelta l'utente.
    root: PathBuf,
    /// La root reale (`canonicalize`).
    real: PathBuf,
    opened: Option<Arc<Mutex<Vec<PathBuf>>>>,
}

/// Normalizza `.` e `..` sul testo (senza toccare il disco).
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

    /// Con il registro dei percorsi aperti (test).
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

    /// Il percorso reale di `rel`, solo se sta dentro la root. Ogni link lungo la strada si
    /// controlla prima sul testo: se punta fuori, ci si ferma senza seguirlo.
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
                // Dentro sul testo: ora si risolve (catene di link comprese) e si ricontrolla.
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

    /// Testo di `rel` (al massimo `limit` byte, UTF-8 con sostituzioni). `None` se fuori, assente o
    /// cartella.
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

    /// Dimensione del file (senza aprirlo).
    pub fn size(&self, rel: &str) -> Option<u64> {
        let p = self.resolve(rel)?;
        std::fs::metadata(p)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }

    /// Le voci di `rel`, in ordine di nome. I link che portano fuori non compaiono.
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

    /// I percorsi aperti finora (solo con `with_log`).
    pub fn opened(&self) -> Vec<PathBuf> {
        self.opened
            .as_ref()
            .map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_default()
    }
}

/// `a/b` + `c` → `a/b/c` (relativi alla root).
pub fn join(dir: &str, name: &str) -> String {
    let dir = dir.trim_matches('/');
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Il prefisso con cui la mappa mostra i file della cache dei plugin di Claude Code (T9): un
/// percorso che comincia così non è del progetto, si legge da [`Places::plugins`].
pub const PLUGINS_PREFIX: &str = "~/.claude/plugins/";

/// I due posti che la scansione può leggere: la cartella del progetto e, se c'è, **solo** la cache
/// dei plugin di Claude Code (`$HOME/.claude/plugins`). Ciascuno confinato per conto suo: un link o
/// un `..` che esce dall'uno non entra nell'altro (né in `~/.claude/projects`, né altrove).
#[derive(Clone)]
pub struct Places {
    pub project: Confined,
    pub plugins: Option<Confined>,
}

impl Places {
    pub fn new(project: Confined, plugins: Option<Confined>) -> Self {
        Places { project, plugins }
    }

    /// Solo il progetto (nessuna cache dei plugin).
    pub fn project(project: Confined) -> Self {
        Places {
            project,
            plugins: None,
        }
    }

    /// Il progetto più la cache dei plugin, se `plugins_dir` è una cartella.
    pub fn open(root: &Path, plugins_dir: Option<&Path>) -> CortexResult<Self> {
        Ok(Places {
            project: Confined::new(root)?,
            plugins: plugins_dir.and_then(|d| Confined::new(d).ok()),
        })
    }

    /// Il confinamento giusto per `rel` e il percorso dentro di esso. Un percorso del progetto non
    /// comincia mai con il componente `~`: così un `~/.claude/plugins/…` della mappa non si può
    /// reinterpretare come una cartella `~` del repo (né il contrario).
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

    /// Un percorso assoluto dentro la cache dei plugin → il suo percorso da mostrare
    /// (`~/.claude/plugins/…`), se ci sta dentro sul testo (senza `..`).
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
