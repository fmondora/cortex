//! `projects.json` dell'app Swift (`Cortex/Models/Project.swift`, `Cortex/Stores/ProjectStore.swift`).
//!
//! Su disco: `{ "projects": [ { "dateAdded", "id", "name", "rootPath", "themeID"? } ], "version": 1 }`,
//! date ISO 8601, UUID come li scrive Swift (maiuscoli). Un file illeggibile si sposta in
//! `projects.corrupt-<unix>.json` solo se la cartella è scrivibile; altrimenti resta dov'è.

use crate::json_io;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PROJECTS_FILE: &str = "projects.json";

/// Un progetto com'è scritto dall'app Swift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredProject {
    pub id: String,
    pub name: String,
    #[serde(rename = "rootPath")]
    pub root_path: String,
    #[serde(rename = "dateAdded")]
    pub date_added: String,
    #[serde(rename = "themeID", default, skip_serializing_if = "Option::is_none")]
    pub theme_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    pub version: i64,
    pub projects: Vec<StoredProject>,
}

/// Un progetto come lo vede il frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub date_added: String,
    pub theme_id: Option<String>,
    /// La cartella non esiste (o non è una cartella).
    pub missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsLoad {
    pub projects: Vec<Project>,
    pub warning: Option<String>,
}

pub fn projects_path(dir: &Path) -> PathBuf {
    dir.join(PROJECTS_FILE)
}

/// UUID nella forma 8-4-4-4-12 esadecimale (Swift ne accetta di entrambe le maiuscole).
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Data ISO 8601 come la legge `JSONDecoder.dateDecodingStrategy = .iso8601`
/// (`ISO8601DateFormatter` di default: niente frazioni di secondo).
pub fn is_iso8601(s: &str) -> bool {
    !s.contains('.') && chrono::DateTime::parse_from_rfc3339(s).is_ok()
}

/// Decodifica come `JSONDecoder` di Swift: stessa forma, UUID e date validi, altrimenti errore.
pub fn decode(bytes: &[u8]) -> Result<StoredFile, String> {
    let file: StoredFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    for p in &file.projects {
        if !is_uuid(&p.id) {
            return Err(format!("id non valido: {}", p.id));
        }
        if !is_iso8601(&p.date_added) {
            return Err(format!("data non valida: {}", p.date_added));
        }
    }
    Ok(file)
}

fn folder_exists(path: &str) -> bool {
    Path::new(path).is_dir()
}

impl From<StoredProject> for Project {
    fn from(p: StoredProject) -> Self {
        let missing = !folder_exists(&p.root_path);
        Project {
            id: p.id,
            name: p.name,
            root_path: p.root_path,
            date_added: p.date_added,
            theme_id: p.theme_id,
            missing,
        }
    }
}

/// Legge `projects.json`. Il file mancante è un elenco vuoto, senza avvisi.
pub fn load(dir: &Path, writable: bool) -> ProjectsLoad {
    if !dir.is_absolute() {
        return ProjectsLoad::default();
    }
    let path = projects_path(dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ProjectsLoad::default(),
        Err(e) => {
            return ProjectsLoad {
                projects: vec![],
                warning: Some(format!("projects.json non leggibile: {e}")),
            }
        }
    };
    match decode(&bytes) {
        Ok(file) => ProjectsLoad {
            projects: file.projects.into_iter().map(Project::from).collect(),
            warning: None,
        },
        Err(err) if writable => match json_io::move_to_backup(&path) {
            Ok(backup) => ProjectsLoad {
                projects: vec![],
                warning: Some(format!(
                    "projects.json illeggibile, spostato in {}: {err}",
                    backup.file_name().unwrap_or_default().to_string_lossy()
                )),
            },
            Err(_) => ProjectsLoad {
                projects: vec![],
                warning: Some(format!(
                    "projects.json illeggibile e non spostabile, lasciato dov'è: {err}"
                )),
            },
        },
        Err(err) => ProjectsLoad {
            projects: vec![],
            warning: Some(format!(
                "projects.json illeggibile, lasciato dov'è (sola lettura): {err}"
            )),
        },
    }
}

/* ---------- Modifiche (da T1) ---------- */

use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;

/// Il file da modificare: mancante = vuoto; illeggibile = messo da parte (mai sovrascritto) e vuoto.
fn read_for_write(dir: &Path) -> CortexResult<StoredFile> {
    let path = projects_path(dir);
    match std::fs::read(&path) {
        Ok(bytes) => match decode(&bytes) {
            Ok(f) if f.version > 1 => Err(CortexError::ReadOnly(
                "projects.json è di una versione più recente di Cortex: non si modifica.".into(),
            )),
            Ok(f) => Ok(f),
            Err(_) => {
                json_io::move_to_backup(&path)?;
                Ok(StoredFile {
                    version: 1,
                    projects: vec![],
                })
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StoredFile {
            version: 1,
            projects: vec![],
        }),
        Err(e) => Err(CortexError::io("projects.json non leggibile", &e)),
    }
}

/// Scrive come `ProjectStore` Swift: `.prettyPrinted` + `.sortedKeys`, barre `\/`, atomico.
fn write(dir: &Path, gate: &WriteGate, file: &StoredFile) -> CortexResult<()> {
    gate.check()?;
    std::fs::create_dir_all(dir).map_err(|e| CortexError::io("cartella dei dati", &e))?;
    json_io::write_json_atomic(&projects_path(dir), file)
}

fn modify<R>(
    dir: &Path,
    gate: &WriteGate,
    f: impl FnOnce(&mut StoredFile) -> CortexResult<(R, bool)>,
) -> CortexResult<R> {
    gate.check()?;
    let mut file = read_for_write(dir)?;
    let (r, changed) = f(&mut file)?;
    if changed {
        write(dir, gate, &file)?;
    }
    Ok(r)
}

fn find<'a>(file: &'a mut StoredFile, id: &str) -> CortexResult<&'a mut StoredProject> {
    file.projects
        .iter_mut()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| CortexError::NotFound("Progetto non trovato.".into()))
}

/// Aggiunge la cartella come progetto (nome = nome della cartella). Già presente = quello esistente.
pub fn add(dir: &Path, gate: &WriteGate, folder: &str) -> CortexResult<Project> {
    let root = crate::data_dir::expand_and_normalize(folder, None, None)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| {
            CortexError::InvalidData("Serve il percorso assoluto di una cartella.".into())
        })?;
    if !root.is_dir() {
        return Err(CortexError::InvalidData(format!(
            "{} non è una cartella.",
            root.display()
        )));
    }
    let root_path = root.to_string_lossy().into_owned();
    modify(dir, gate, |file| {
        if let Some(p) = file.projects.iter().find(|p| p.root_path == root_path) {
            return Ok((Project::from(p.clone()), false));
        }
        let p = StoredProject {
            id: crate::chat::model::new_id(),
            name: root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root_path.clone()),
            root_path: root_path.clone(),
            date_added: crate::chat::model::iso_secs::format(&chrono::Utc::now()),
            theme_id: None,
        };
        file.projects.push(p.clone());
        Ok((Project::from(p), true))
    })
}

/// Toglie il progetto dall'elenco. Non tocca la cartella né le chat su disco.
pub fn remove(dir: &Path, gate: &WriteGate, id: &str) -> CortexResult<()> {
    modify(dir, gate, |file| {
        let before = file.projects.len();
        file.projects.retain(|p| !p.id.eq_ignore_ascii_case(id));
        if file.projects.len() == before {
            return Err(CortexError::NotFound("Progetto non trovato.".into()));
        }
        Ok(((), true))
    })
}

pub fn rename(dir: &Path, gate: &WriteGate, id: &str, name: &str) -> CortexResult<Project> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(CortexError::InvalidData(
            "Il nome non può essere vuoto.".into(),
        ));
    }
    modify(dir, gate, |file| {
        let p = find(file, id)?;
        let changed = p.name != name;
        p.name = name;
        Ok((Project::from(p.clone()), changed))
    })
}

/// Tema del progetto (`None` = tema dell'app).
pub fn set_theme(
    dir: &Path,
    gate: &WriteGate,
    id: &str,
    theme_id: Option<String>,
) -> CortexResult<Project> {
    modify(dir, gate, |file| {
        let p = find(file, id)?;
        let changed = p.theme_id != theme_id;
        p.theme_id = theme_id;
        Ok((Project::from(p.clone()), changed))
    })
}
