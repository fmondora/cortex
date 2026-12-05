//! JSON come lo scrive l'app Swift (`JSONEncoder` con `.prettyPrinted` + `.sortedKeys`):
//! chiavi in ordine, rientro di due spazi, `" : "` fra chiave e valore, `/` scritto `\/`.
//! Scritture atomiche (file temporaneo + rename) e backup dei file illeggibili.

use crate::error::{CortexError, CortexResult};
use serde::Serialize;
use serde_json::ser::Formatter;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Formatter che imita l'output di `JSONEncoder` in modalità pretty (verificato byte per byte con
/// Swift 6.4, fixture in `tests/fixtures/swift/`): rientro di due spazi, `" : "`, nessun a capo
/// finale, array e oggetti vuoti come `[`, riga vuota, `]` rientrato, `/` scritto `\/` salvo
/// `.withoutEscapingSlashes`.
struct SwiftFormatter {
    indent: usize,
    /// Per ogni contenitore aperto: ha già un elemento?
    has_value: Vec<bool>,
    escape_slashes: bool,
}

impl SwiftFormatter {
    fn new(escape_slashes: bool) -> Self {
        SwiftFormatter {
            indent: 0,
            has_value: Vec::new(),
            escape_slashes,
        }
    }

    fn newline_indent<W: ?Sized + Write>(&self, w: &mut W) -> io::Result<()> {
        w.write_all(b"\n")?;
        for _ in 0..self.indent {
            w.write_all(b"  ")?;
        }
        Ok(())
    }

    fn open<W: ?Sized + Write>(&mut self, w: &mut W, c: &[u8]) -> io::Result<()> {
        self.indent += 1;
        self.has_value.push(false);
        w.write_all(c)
    }

    fn close<W: ?Sized + Write>(&mut self, w: &mut W, c: &[u8]) -> io::Result<()> {
        self.indent -= 1;
        if !self.has_value.pop().unwrap_or(false) {
            // Vuoto: Swift lascia una riga vuota.
            w.write_all(b"\n")?;
        }
        self.newline_indent(w)?;
        w.write_all(c)
    }

    fn item<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if !first {
            w.write_all(b",")?;
        }
        if let Some(h) = self.has_value.last_mut() {
            *h = true;
        }
        self.newline_indent(w)
    }
}

impl Formatter for SwiftFormatter {
    fn begin_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.open(w, b"[")
    }
    fn end_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w, b"]")
    }
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.item(w, first)
    }
    fn end_array_value<W: ?Sized + Write>(&mut self, _w: &mut W) -> io::Result<()> {
        Ok(())
    }
    fn begin_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.open(w, b"{")
    }
    fn end_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w, b"}")
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.item(w, first)
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b" : ")
    }
    fn end_object_value<W: ?Sized + Write>(&mut self, _w: &mut W) -> io::Result<()> {
        Ok(())
    }
    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        w: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        if !self.escape_slashes {
            return w.write_all(fragment.as_bytes());
        }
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

/// Serializza come Swift con `.sortedKeys` + `.prettyPrinted` (barre scritte `\/`): passa da
/// `serde_json::Value`, le cui mappe sono ordinate per byte come `.sortedKeys`.
pub fn to_swift_json<T: Serialize>(value: &T) -> CortexResult<Vec<u8>> {
    to_swift_json_with(value, true)
}

/// Come `to_swift_json`, con `.withoutEscapingSlashes` (chat, indice, `chat-permissions.json`).
pub fn to_swift_json_unescaped<T: Serialize>(value: &T) -> CortexResult<Vec<u8>> {
    to_swift_json_with(value, false)
}

fn to_swift_json_with<T: Serialize>(value: &T, escape_slashes: bool) -> CortexResult<Vec<u8>> {
    let sorted = serde_json::to_value(value)
        .map_err(|e| CortexError::InvalidData(format!("serializzazione non riuscita: {e}")))?;
    let mut out = Vec::new();
    let mut ser =
        serde_json::Serializer::with_formatter(&mut out, SwiftFormatter::new(escape_slashes));
    sorted
        .serialize(&mut ser)
        .map_err(|e| CortexError::InvalidData(format!("serializzazione non riuscita: {e}")))?;
    Ok(out)
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Scrive `bytes` in `path` in modo atomico: file temporaneo nella stessa cartella, fsync, rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> CortexResult<()> {
    let dir = path
        .parent()
        .ok_or_else(|| CortexError::Io(format!("percorso senza cartella: {}", path.display())))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Pid + contatore: due thread che scrivono lo stesso file non si pestano il temporaneo.
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.tmp-{}-{n}", std::process::id()));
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

/// Come `write_json_atomic`, con `.withoutEscapingSlashes`.
pub fn write_json_atomic_unescaped<T: Serialize>(path: &Path, value: &T) -> CortexResult<()> {
    write_atomic(path, &to_swift_json_unescaped(value)?)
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
    fn vuoti_e_barre_come_swift() {
        let v = json!({ "a": [], "b": {}, "c": { "d": [] }, "p": "/x" });
        let s = String::from_utf8(to_swift_json_unescaped(&v).unwrap()).unwrap();
        assert_eq!(
            s,
            "{\n  \"a\" : [\n\n  ],\n  \"b\" : {\n\n  },\n  \"c\" : {\n    \"d\" : [\n\n    ]\n  },\n  \"p\" : \"/x\"\n}"
        );
        assert_eq!(
            String::from_utf8(to_swift_json(&json!([])).unwrap()).unwrap(),
            "[\n\n]"
        );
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
