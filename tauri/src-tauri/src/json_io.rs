//! JSON come lo scrive l'app Swift (`JSONEncoder` con `.prettyPrinted` + `.sortedKeys`):
//! chiavi in ordine, rientro di due spazi, `" : "` fra chiave e valore, `/` scritto `\/`.
//! Scritture atomiche (file temporaneo + rename) e backup dei file illeggibili.

use crate::error::{CortexError, CortexResult};
use serde::Serialize;
use serde_json::ser::{Formatter, PrettyFormatter};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Formatter che imita l'output di `JSONEncoder` in modalità pretty.
struct SwiftFormatter<'a> {
    inner: PrettyFormatter<'a>,
}

impl<'a> SwiftFormatter<'a> {
    fn new() -> Self {
        SwiftFormatter {
            inner: PrettyFormatter::with_indent(b"  "),
        }
    }
}

impl Formatter for SwiftFormatter<'_> {
    fn begin_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.begin_array(w)
    }
    fn end_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.end_array(w)
    }
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.inner.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.end_array_value(w)
    }
    fn begin_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.begin_object(w)
    }
    fn end_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.end_object(w)
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.inner.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b" : ")
    }
    fn end_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.inner.end_object_value(w)
    }
    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        w: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        // Swift, senza `.withoutEscapingSlashes`, scrive la barra come `\/`.
        for (i, part) in fragment.split('/').enumerate() {
            if i > 0 {
                w.write_all(b"\\/")?;
            }
            w.write_all(part.as_bytes())?;
        }
        Ok(())
    }
}

/// Serializza come Swift: passa da `serde_json::Value` (mappe ordinate per chiave) e poi pretty.
pub fn to_swift_json<T: Serialize>(value: &T) -> CortexResult<Vec<u8>> {
    let sorted = serde_json::to_value(value)
        .map_err(|e| CortexError::InvalidData(format!("serializzazione non riuscita: {e}")))?;
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, SwiftFormatter::new());
    sorted
        .serialize(&mut ser)
        .map_err(|e| CortexError::InvalidData(format!("serializzazione non riuscita: {e}")))?;
    Ok(out)
}

/// Scrive `bytes` in `path` in modo atomico: file temporaneo nella stessa cartella, fsync, rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> CortexResult<()> {
    let dir = path
        .parent()
        .ok_or_else(|| CortexError::Io(format!("percorso senza cartella: {}", path.display())))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(CortexError::io(
            &format!("scrittura di {name} non riuscita"),
            &e,
        ));
    }
    Ok(())
}

/// Scrive un valore come JSON Swift, in modo atomico.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> CortexResult<()> {
    write_atomic(path, &to_swift_json(value)?)
}

/// Il nome di backup di un file illeggibile, come Swift: `projects.corrupt-<unix>.json`.
pub fn backup_path(path: &Path, unix_seconds: i64) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{stem}.corrupt-{unix_seconds}.json"))
}

/// Sposta un file illeggibile accanto, senza cancellarlo. Restituisce il nuovo percorso.
pub fn move_to_backup(path: &Path) -> CortexResult<PathBuf> {
    let first = backup_path(path, chrono::Utc::now().timestamp());
    // Mai sopra un backup esistente (stesso secondo): `-1`, `-2`, …
    let mut backup = first.clone();
    let mut n = 1;
    while backup.exists() {
        let stem = first
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        backup = first.with_file_name(format!("{stem}-{n}.json"));
        n += 1;
    }
    fs::rename(path, &backup).map_err(|e| CortexError::io("backup non riuscito", &e))?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scrive_come_swift() {
        let v = json!({ "version": 1, "rootPath": "/tmp/a", "list": [1, 2], "b": null });
        let s = String::from_utf8(to_swift_json(&v).unwrap()).unwrap();
        assert_eq!(
            s,
            "{\n  \"b\" : null,\n  \"list\" : [\n    1,\n    2\n  ],\n  \"rootPath\" : \"\\/tmp\\/a\",\n  \"version\" : 1\n}"
        );
        // E si rilegge uguale.
        let back: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn nome_di_backup() {
        let p = Path::new("/x/projects.json");
        assert_eq!(
            backup_path(p, 42),
            PathBuf::from("/x/projects.corrupt-42.json")
        );
    }
}
