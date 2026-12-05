//! Lettura e scrittura dei file di un progetto (porta di `NoteFileService.swift` e della parte su
//! disco di `NoteDocument.swift`).
//!
//! - Lettura con codifica, BOM e a capo riconosciuti; impronta SHA-256 dei byte (un `touch` non è
//!   una modifica: conta il contenuto, non la data).
//! - Scrittura atomica (file temporaneo + `rename`) nella codifica originale (UTF-8 se il testo non
//!   ci sta), con controllo del conflitto: se il file su disco non è più quello letto non si
//!   scrive; se è sparito non si resuscita. Se su disco c'è già lo stesso testo non si scrive nulla.
//! - Un link simbolico a una nota del progetto si scrive sulla destinazione (il link resta).
//! - Nuove note con nome unico, mai sovrascrivendo; rinomina che mantiene l'estensione, anche solo
//!   di maiuscole su APFS.

use super::encoding::{self, Encoding, Newline};
use super::scanner;
use crate::error::{CortexError, CortexResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Oltre questa dimensione un file non si apre nel WebView: anteprima «troppo grande».
pub const TEXT_LIMIT: u64 = 10 * 1024 * 1024;
/// Byte guardati per decidere se un file è binario.
const SNIFF: usize = 8000;

pub fn hash(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Dispositivo + inode: sopravvive a rinomine e spostamenti, cambia con un salvataggio atomico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
}

impl FileIdentity {
    pub fn of(path: &Path) -> Option<FileIdentity> {
        let m = std::fs::metadata(path).ok()?;
        Some(FileIdentity {
            device: m.dev(),
            inode: m.ino(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    Text,
    Binary,
    TooLarge,
}

/// Un file aperto. `text` solo per `kind == text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub kind: ContentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub encoding: Encoding,
    pub newline: Newline,
    pub bom: bool,
    pub size: u64,
    pub mtime: f64,
    pub hash: String,
    /// Una nota (`.md`): si modifica. Gli altri file in v1 sono in sola lettura.
    pub note: bool,
}

/// Come riscrivere il testo: ciò che `read` ha riportato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextFormat {
    pub encoding: Encoding,
    pub bom: bool,
    pub newline: Newline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WriteStatus {
    /// Scritto.
    Saved,
    /// Su disco c'era già questo testo: nessuna scrittura (data di modifica invariata).
    Unchanged,
    /// Il file è cambiato su disco dall'ultima lettura: nulla è stato scritto.
    Conflict,
    /// Il file non c'è più: nulla è stato scritto (si ricrea solo su richiesta).
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteOutcome {
    pub status: WriteStatus,
    /// Impronta di ciò che ora è su disco (`None` se manca).
    pub hash: Option<String>,
    pub mtime: f64,
    /// Codifica usata davvero (UTF-8 se il testo non stava nell'originale).
    pub encoding: Encoding,
    pub bom: bool,
}

fn invalid_path() -> CortexError {
    CortexError::InvalidData("Percorso non valido.".into())
}

/// Percorso relativo pulito: niente assoluti, `..`, `.`, componenti vuote o caratteri nulli.
pub fn clean_relative(rel: &str) -> CortexResult<&str> {
    let rel = rel.trim_matches('/');
    if rel.is_empty() || rel.contains('\0') {
        return Err(invalid_path());
    }
    if rel
        .split('/')
        .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return Err(invalid_path());
    }
    if Path::new(rel)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid_path());
    }
    Ok(rel)
}

/// Il file (o la cartella) `rel` dentro `root`, senza uscire dal progetto: la cartella che lo
/// contiene, risolta, deve stare dentro la root risolta.
pub fn resolve(root: &Path, rel: &str) -> CortexResult<PathBuf> {
    let rel = clean_relative(rel)?;
    let root_real = std::fs::canonicalize(root).map_err(|_| {
        CortexError::NotFound(format!("La cartella {} non esiste.", root.display()))
    })?;
    let path = root.join(rel);
    let parent = path.parent().ok_or_else(invalid_path)?;
    let parent_real = std::fs::canonicalize(parent).map_err(|_| {
        CortexError::NotFound(format!(
            "«{}» non esiste più su disco.",
            parent.file_name().unwrap_or_default().to_string_lossy()
        ))
    })?;
    if !parent_real.starts_with(&root_real) {
        return Err(invalid_path());
    }
    Ok(path)
}

/// File reale su cui leggere e scrivere: per un link simbolico la destinazione, ma solo se è una
/// nota dentro il progetto; un link che porta fuori non si apre.
pub fn real_target(root: &Path, path: &Path) -> CortexResult<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(path.to_path_buf());
    };
    if !meta.file_type().is_symlink() {
        return Ok(path.to_path_buf());
    }
    let root_real = std::fs::canonicalize(root).map_err(|_| invalid_path())?;
    let target = scanner::contained_target(path, &root_real).ok_or_else(|| {
        CortexError::InvalidData("Il collegamento porta fuori dal progetto: non si apre.".into())
    })?;
    let name = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(scanner::is_markdown)
    };
    if name(path) == Some(true) && name(&target) != Some(true) {
        return Err(CortexError::InvalidData(
            "Il collegamento non porta a una nota: non si apre.".into(),
        ));
    }
    Ok(target)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn not_found(path: &Path) -> CortexError {
    CortexError::NotFound(format!("«{}» non esiste più su disco.", file_name(path)))
}

/// Legge `rel`: contenuto, formato, impronta e identità (per seguirlo se viene rinominato).
pub fn read(root: &Path, rel: &str) -> CortexResult<(FileContent, Option<FileIdentity>)> {
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    let meta = std::fs::metadata(&target).map_err(|_| not_found(&path))?;
    if !meta.is_file() {
        return Err(CortexError::InvalidData(format!(
            "«{}» non è un file.",
            file_name(&path)
        )));
    }
    let name = file_name(&path);
    let note = scanner::is_markdown(&name);
    let identity = FileIdentity::of(&target);
    let base = |kind, text, enc, nl, bom, hash: String| FileContent {
        path: clean_relative(rel).unwrap_or(rel).to_string(),
        kind,
        text,
        encoding: enc,
        newline: nl,
        bom,
        size: meta.len(),
        mtime: scanner::mtime_of(&meta),
        hash,
        note,
    };
    if meta.len() > TEXT_LIMIT {
        return Ok((
            base(
                ContentKind::TooLarge,
                None,
                Encoding::Utf8,
                Newline::Lf,
                false,
                String::new(),
            ),
            identity,
        ));
    }
    let bytes = std::fs::read(&target).map_err(|e| CortexError::io("Lettura non riuscita", &e))?;
    let digest = hash(&bytes);
    let binary = scanner::kind_of(&name) == scanner::FileKind::Image
        || bytes[..bytes.len().min(SNIFF)].contains(&0);
    if binary {
        return Ok((
            base(
                ContentKind::Binary,
                None,
                Encoding::Utf8,
                Newline::Lf,
                false,
                digest,
            ),
            identity,
        ));
    }
    let (text, enc, bom) = encoding::decode(&bytes);
    let nl = encoding::detect_newline(&text);
    Ok((
        base(ContentKind::Text, Some(text), enc, nl, bom, digest),
        identity,
    ))
}

/// Impronta del file adesso (`None` se manca o non si legge).
pub fn disk_hash(root: &Path, rel: &str) -> CortexResult<Option<String>> {
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    Ok(std::fs::read(target).ok().map(|b| hash(&b)))
}

/// Crea (se mancano) le cartelle di `dir`, una alla volta, senza mai uscire dal progetto (un link
/// simbolico a una cartella esterna si rifiuta).
pub fn ensure_dir(root: &Path, dir: &str) -> CortexResult<PathBuf> {
    let dir = clean_relative(dir)?;
    let root_real = std::fs::canonicalize(root).map_err(|_| {
        CortexError::NotFound(format!("La cartella {} non esiste.", root.display()))
    })?;
    let mut cur = root.to_path_buf();
    for comp in dir.split('/') {
        cur.push(comp);
        if std::fs::symlink_metadata(&cur).is_err() {
            std::fs::create_dir(&cur).map_err(|e| CortexError::io("Cartella non creata", &e))?;
        }
        let real = std::fs::canonicalize(&cur).map_err(|_| invalid_path())?;
        if !real.starts_with(&root_real) || !real.is_dir() {
            return Err(invalid_path());
        }
    }
    Ok(cur)
}

/// Scrittura atomica: temporaneo nella stessa cartella, permessi dell'originale, `rename`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".cortex-tmp-{}", uuid::Uuid::new_v4().simple()));
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Scrive `text` (con `\n`) in `rel`.
///
/// - `expected`: impronta dell'ultima lettura o scrittura. File diverso → `Conflict`, sparito →
///   `Missing`, senza scrivere. `None` = scrivi comunque (scelta dell'utente: «Mantieni la mia
///   versione», «Ricrea il file»; la cartella si ricrea se manca).
/// - Se su disco c'è già lo stesso testo (a capo a parte) non scrive nulla: aprire, salvare o
///   chiudere una nota non modificata non tocca mai il file.
pub fn write(
    root: &Path,
    rel: &str,
    text: &str,
    expected: Option<&str>,
    format: TextFormat,
) -> CortexResult<WriteOutcome> {
    if expected.is_none() {
        // «Ricrea il file»: anche la cartella, se è stata cancellata (ma dentro il progetto).
        if let Some((dir, _)) = clean_relative(rel)?.rsplit_once('/') {
            ensure_dir(root, dir)?;
        }
    }
    let path = resolve(root, rel)?;
    let target = real_target(root, &path)?;
    let current = std::fs::read(&target).ok();
    let outcome = |status, bytes: Option<&[u8]>, enc, bom| WriteOutcome {
        status,
        hash: bytes.map(hash),
        mtime: std::fs::metadata(&target)
            .map(|m| scanner::mtime_of(&m))
            .unwrap_or(0.0),
        encoding: enc,
        bom,
    };
    if let Some(expected) = expected {
        match &current {
            None if target.exists() => {
                return Err(CortexError::Io(format!(
                    "«{}» non si legge (permessi?).",
                    file_name(&path)
                )))
            }
            None => {
                return Ok(outcome(
                    WriteStatus::Missing,
                    None,
                    format.encoding,
                    format.bom,
                ))
            }
            Some(cur) if hash(cur) != expected => {
                return Ok(outcome(
                    WriteStatus::Conflict,
                    Some(cur),
                    format.encoding,
                    format.bom,
                ))
            }
            Some(_) => {}
        }
    }
    if let Some(cur) = &current {
        let (disk_text, enc, bom) = encoding::decode(cur);
        if encoding::normalize_newlines(&disk_text) == encoding::normalize_newlines(text) {
            return Ok(outcome(WriteStatus::Unchanged, Some(cur), enc, bom));
        }
    }
    let with_newlines = encoding::apply_newline(text, format.newline);
    let (bytes, enc, bom) = encoding::encode(&with_newlines, format.encoding, format.bom);
    write_atomic(&target, &bytes).map_err(|e| CortexError::io("Salvataggio non riuscito", &e))?;
    Ok(outcome(WriteStatus::Saved, Some(&bytes), enc, bom))
}

/* ---------- Nomi ---------- */

pub const UNTITLED: &str = "Senza titolo";

/// Nome di file da un titolo: niente separatori, niente punto iniziale, al massimo 120 caratteri.
pub fn file_stem_from_title(title: &str) -> String {
    let mut stem: String = title
        .replace(['/', ':'], "-")
        .split(['\n', '\r'])
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    while stem.starts_with('.') {
        stem.remove(0);
    }
    let stem = stem.trim().to_string();
    if stem.chars().count() > 120 {
        stem.chars()
            .take(120)
            .collect::<String>()
            .trim()
            .to_string()
    } else {
        stem
    }
}

/// «nota.md» → «nota»: chi rinomina può scrivere anche l'estensione.
pub fn removing_markdown_extension(name: &str) -> String {
    let t = name.trim();
    if scanner::is_markdown(t) {
        t.rsplit_once('.')
            .map(|(s, _)| s.to_string())
            .unwrap_or_default()
    } else {
        t.to_string()
    }
}

fn candidate(dir: &Path, stem: &str, ext: &str, i: usize) -> PathBuf {
    let name = if i == 1 {
        stem.to_string()
    } else {
        format!("{stem} {i}")
    };
    if ext.is_empty() {
        dir.join(name)
    } else {
        dir.join(format!("{name}.{ext}"))
    }
}

/// Primo nome libero: «Nome.md», poi «Nome 2.md»…
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut i = 1;
    while std::fs::symlink_metadata(candidate(dir, stem, ext, i)).is_ok() {
        i += 1;
    }
    candidate(dir, stem, ext, i)
}

/// Nuova nota UTF-8 in `dir` (relativa, `""` = la root) con `body`. Non sovrascrive mai: nome unico
/// e creazione esclusiva. Restituisce il percorso relativo.
pub fn create_note(root: &Path, dir: &str, title: &str, body: &str) -> CortexResult<String> {
    let stem = match file_stem_from_title(title) {
        s if s.is_empty() => UNTITLED.to_string(),
        s => s,
    };
    let dir_path = if dir.trim_matches('/').is_empty() {
        if !root.is_dir() {
            return Err(CortexError::NotFound(format!(
                "La cartella {} non esiste.",
                root.display()
            )));
        }
        root.to_path_buf()
    } else {
        ensure_dir(root, dir)?
    };
    for _ in 0..1000 {
        let path = unique_path(&dir_path, &stem, "md");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(body.as_bytes())
                    .map_err(|e| CortexError::io("Nota non scritta", &e))?;
                let name = file_name(&path);
                let d = dir.trim_matches('/');
                return Ok(if d.is_empty() {
                    name
                } else {
                    format!("{d}/{name}")
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(CortexError::io("Nota non creata", &e)),
        }
    }
    Err(CortexError::Io("Nessun nome libero per la nota.".into()))
}

/// Rinomina file o cartella restando nella stessa cartella; un file mantiene l'estensione. Solo
/// le maiuscole diverse: passa da un nome temporaneo (APFS). Restituisce il nuovo percorso relativo.
pub fn rename(root: &Path, rel: &str, new_name: &str) -> CortexResult<String> {
    let rel = clean_relative(rel)?;
    let path = resolve(root, rel)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|_| not_found(&path))?;
    let is_dir = meta.is_dir();
    let stem = file_stem_from_title(&if is_dir {
        new_name.trim().to_string()
    } else {
        removing_markdown_extension(new_name)
    });
    if stem.is_empty() {
        return Err(CortexError::InvalidData("Il nome non è valido.".into()));
    }
    let old_name = file_name(&path);
    let new_file = if is_dir {
        stem
    } else {
        let ext = scanner::extension(&old_name);
        if ext.is_empty() {
            stem
        } else {
            format!("{stem}.{ext}")
        }
    };
    let parent = path.parent().ok_or_else(invalid_path)?;
    let dest = parent.join(&new_file);
    let new_rel = match rel.rsplit_once('/') {
        Some((d, _)) => format!("{d}/{new_file}"),
        None => new_file.clone(),
    };
    if new_file == old_name {
        return Ok(new_rel);
    }
    if new_file.to_lowercase() == old_name.to_lowercase() {
        // Su un volume che distingue le maiuscole `dest` può essere un altro file: mai sostituirlo.
        use std::os::unix::fs::MetadataExt;
        if let Ok(d) = std::fs::symlink_metadata(&dest) {
            if (d.dev(), d.ino()) != (meta.dev(), meta.ino()) {
                return Err(CortexError::InvalidData(format!(
                    "Esiste già un elemento chiamato «{new_file}»."
                )));
            }
        }
        let tmp = parent.join(format!(".cortex-rename-{}", uuid::Uuid::new_v4().simple()));
        std::fs::rename(&path, &tmp).map_err(|e| CortexError::io("Rinomina non riuscita", &e))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            // Il nome di prima torna al suo posto: niente file nascosto col nome temporaneo.
            let _ = std::fs::rename(&tmp, &path);
            return Err(CortexError::io("Rinomina non riuscita", &e));
        }
        return Ok(new_rel);
    }
    if std::fs::symlink_metadata(&dest).is_ok() {
        return Err(CortexError::InvalidData(format!(
            "Esiste già un elemento chiamato «{new_file}»."
        )));
    }
    std::fs::rename(&path, &dest).map_err(|e| CortexError::io("Rinomina non riuscita", &e))?;
    Ok(new_rel)
}

/* ---------- Dove è finita una nota aperta (decisione pura) ---------- */

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub path: String,
    /// `None` se il candidato non esiste (o non con queste maiuscole).
    pub identity: Option<FileIdentity>,
    /// Calcolata solo se serve (ripiego per contenuto).
    pub hash: Option<String>,
    /// Arrivato con una rinomina in questo stesso gruppo di eventi.
    pub renamed_in_batch: bool,
}

/// Porta di `NoteRelocation.newLocation`. Se il percorso esiste ancora non ci si sposta (un file
/// ricreato allo stesso percorso è un salvataggio atomico). Poi: stesso inode; altrimenti stesso
/// contenuto, solo fra i file rinominati nello stesso gruppo e solo se il candidato è unico.
pub fn new_location(
    recorded: Option<FileIdentity>,
    fingerprint: Option<&str>,
    exists_at_path: bool,
    renamed_at_path: bool,
    candidates: &[Candidate],
) -> Option<String> {
    if exists_at_path {
        return None;
    }
    if let Some(rec) = recorded {
        if let Some(c) = candidates.iter().find(|c| c.identity == Some(rec)) {
            return Some(c.path.clone());
        }
    }
    let fp = fingerprint?;
    if !renamed_at_path {
        return None;
    }
    let matches: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.renamed_in_batch && c.identity.is_some() && c.hash.as_deref() == Some(fp))
        .collect();
    (matches.len() == 1).then(|| matches[0].path.clone())
}
