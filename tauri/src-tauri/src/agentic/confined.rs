//! Lettura **confinata** alla cartella del progetto (o del bot): ogni file e ogni cartella passa da
//! qui, e qui si controlla che il percorso reale stia dentro la root reale. I link simbolici si
//! guardano prima **senza seguirli** (`read_link`, confronto sul testo): un link che porta fuori non
//! si apre e nemmeno si interroga. Mai `~/.claude/` né altri file dell'utente (*default* di v1).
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
            CortexError::NotFound(format!("La cartella {} non esiste.", root.display()))
        })?;
        if !real.is_dir() {
            return Err(CortexError::NotFound(format!(
                "{} non è una cartella.",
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
