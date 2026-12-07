//! The Swift app's `projects.json` (`Cortex/Models/Project.swift`, `Cortex/Stores/ProjectStore.swift`).
//!
//! On disk: `{ "projects": [ { "dateAdded", "id", "name", "rootPath", "themeID"? } ], "version": 1 }`,
//! ISO 8601 dates, UUIDs as Swift writes them (upper-case). An unreadable file is moved to
//! `projects.corrupt-<unix>.json` only if the folder is writable; otherwise it stays where it is.

use crate::json_io;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PROJECTS_FILE: &str = "projects.json";

/// A project as the Swift app writes it.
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

/// A project as the frontend sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub date_added: String,
    pub theme_id: Option<String>,
    /// The folder does not exist (or is not a folder).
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

/// UUID in the 8-4-4-4-12 hex form (Swift accepts both cases).
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// ISO 8601 date as `JSONDecoder.dateDecodingStrategy = .iso8601` reads it (default
/// `ISO8601DateFormatter`: no fractions of a second).
pub fn is_iso8601(s: &str) -> bool {
    !s.contains('.') && chrono::DateTime::parse_from_rfc3339(s).is_ok()
}

/// Decodes like Swift's `JSONDecoder`: same shape, valid UUIDs and dates, otherwise an error.
pub fn decode(bytes: &[u8]) -> Result<StoredFile, String> {
    let file: StoredFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    for p in &file.projects {
        if !is_uuid(&p.id) {
            return Err(format!("invalid id: {}", p.id));
        }
        if !is_iso8601(&p.date_added) {
            return Err(format!("invalid date: {}", p.date_added));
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

/// Reads `projects.json`. A missing file is an empty list, without warnings.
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
                warning: Some(format!("projects.json not readable: {e}")),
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
                    "projects.json unreadable, moved to {}: {err}",
                    backup.file_name().unwrap_or_default().to_string_lossy()
                )),
            },
            Err(_) => ProjectsLoad {
                projects: vec![],
                warning: Some(format!(
                    "projects.json unreadable and cannot be moved, left where it is: {err}"
                )),
            },
        },
        Err(err) => ProjectsLoad {
            projects: vec![],
            warning: Some(format!(
                "projects.json unreadable, left where it is (read-only): {err}"
            )),
        },
    }
}

/* ---------- Modifiche (da T1) ---------- */

use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;

/// The file to edit: missing = empty; unreadable = set aside (never overwritten) and empty.
fn read_for_write(dir: &Path) -> CortexResult<StoredFile> {
    let path = projects_path(dir);
    match std::fs::read(&path) {
        Ok(bytes) => match decode(&bytes) {
            Ok(f) if f.version > 1 => Err(CortexError::ReadOnly(
                "projects.json is from a newer version of Cortex: it is not modified.".into(),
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
        Err(e) => Err(CortexError::io("projects.json not readable", &e)),
    }
}

/// Writes like Swift's `ProjectStore`: `.prettyPrinted` + `.sortedKeys`, slashes `\/`, atomic.
fn write(dir: &Path, gate: &WriteGate, file: &StoredFile) -> CortexResult<()> {
    gate.check()?;
    std::fs::create_dir_all(dir).map_err(|e| CortexError::io("data folder", &e))?;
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
        .ok_or_else(|| CortexError::NotFound("Area not found.".into()))
}

/// Adds the folder as a project (name = the folder's name). Already present = the existing one.
pub fn add(dir: &Path, gate: &WriteGate, folder: &str) -> CortexResult<Project> {
    add_named(dir, gate, folder, None)
}

/// [`add`] with a name other than the folder's (T20a seed: one write instead of add + rename).
/// Already present = the existing one, not renamed.
pub fn add_named(
    dir: &Path,
    gate: &WriteGate,
    folder: &str,
    name: Option<&str>,
) -> CortexResult<Project> {
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    let root = crate::data_dir::expand_and_normalize(folder, None, None)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| CortexError::InvalidData("An absolute folder path is needed.".into()))?;
    if !root.is_dir() {
        return Err(CortexError::InvalidData(format!(
            "{} is not a folder.",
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
            name: name.map(String::from).unwrap_or_else(|| {
                root.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| root_path.clone())
            }),
            root_path: root_path.clone(),
            date_added: crate::chat::model::iso_secs::format(&chrono::Utc::now()),
            theme_id: None,
        };
        file.projects.push(p.clone());
        Ok((Project::from(p), true))
    })
}

/// Removes the project from the list. It touches neither the folder nor the chats on disk.
pub fn remove(dir: &Path, gate: &WriteGate, id: &str) -> CortexResult<()> {
    modify(dir, gate, |file| {
        let before = file.projects.len();
        file.projects.retain(|p| !p.id.eq_ignore_ascii_case(id));
        if file.projects.len() == before {
            return Err(CortexError::NotFound("Area not found.".into()));
        }
        Ok(((), true))
    })
}

pub fn rename(dir: &Path, gate: &WriteGate, id: &str, name: &str) -> CortexResult<Project> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(CortexError::InvalidData("The name cannot be empty.".into()));
    }
    modify(dir, gate, |file| {
        let p = find(file, id)?;
        let changed = p.name != name;
        p.name = name;
        Ok((Project::from(p.clone()), changed))
    })
}

/// The project's theme (`None` = the app's theme).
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
