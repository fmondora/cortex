//! T18c: the index store, SQLite with FTS5 (bundled SQLite, so FTS5 is always there).
//!
//! Two tables: `items` (one row per indexed item: area, reference, source group, kind, title and the
//! stamp that tells whether it changed) and `fts` (the FTS5 table, `rowid` = `items.id`, columns
//! `title` and `body`). Files that are not indexed (binary) keep an `items` row of kind `skip` without
//! text, so they are not reread at every sync. The schema version is SQLite's `user_version`: any
//! other version, or a file SQLite cannot read, is deleted and built again (it is a cache: deleting it
//! only costs a rebuild).

use crate::error::{CortexError, CortexResult};
use rusqlite::{params_from_iter, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Bump on any change of the tables or of what goes in them: the next start rebuilds.
pub const SCHEMA_VERSION: i64 = 1;
/// The kind of a row kept only for its stamp (a binary file): never in `fts`.
pub const SKIP_KIND: &str = "skip";
/// Snippet markers around a match (stripped from the indexed text beforehand).
pub const MARK_OPEN: char = '\u{1}';
pub const MARK_CLOSE: char = '\u{2}';

const SCHEMA: &str = r#"
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    area TEXT NOT NULL,
    ref TEXT NOT NULL,
    grp TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    stamp TEXT NOT NULL,
    UNIQUE (area, ref)
);
CREATE INDEX items_area_grp ON items (area, grp);
CREATE VIRTUAL TABLE fts USING fts5(title, body, tokenize = "unicode61 remove_diacritics 2");
"#;

fn db_err(e: rusqlite::Error) -> CortexError {
    CortexError::Io(format!("Search index: {e}"))
}

/// One item to write. `body: None` = a `skip` row (stamp only, no text).
#[derive(Debug, Clone)]
pub struct NewItem {
    pub area: String,
    pub item_ref: String,
    pub grp: &'static str,
    pub kind: &'static str,
    pub title: String,
    pub stamp: String,
    pub body: Option<String>,
}

/// A row found by a query, before it becomes a `SearchHit`.
#[derive(Debug, Clone)]
pub struct RawHit {
    pub area: String,
    pub grp: String,
    pub kind: String,
    pub item_ref: String,
    pub title: String,
    pub snippet: String,
    pub line: Option<u32>,
    pub term: Option<String>,
}

pub struct Db {
    conn: Connection,
    /// `None` in memory.
    path: Option<PathBuf>,
}

/// The side files SQLite may leave next to the database.
fn side_files(path: &Path) -> Vec<PathBuf> {
    ["-journal", "-wal", "-shm"]
        .iter()
        .map(|s| {
            let mut p = path.as_os_str().to_owned();
            p.push(s);
            PathBuf::from(p)
        })
        .collect()
}

fn remove_db_files(path: &Path) {
    let _ = std::fs::remove_file(path);
    for p in side_files(path) {
        let _ = std::fs::remove_file(p);
    }
}

fn schema_ok(conn: &Connection) -> bool {
    let version: Option<i64> = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).ok();
    version == Some(SCHEMA_VERSION)
        && conn
            .query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i64>(0))
            .is_ok()
        && conn
            .query_row("SELECT count(*) FROM fts", [], |r| r.get::<_, i64>(0))
            .is_ok()
}

fn create_schema(conn: &Connection) -> CortexResult<()> {
    conn.execute_batch(&format!(
        "BEGIN; {SCHEMA} PRAGMA user_version = {SCHEMA_VERSION}; COMMIT;"
    ))
    .map_err(db_err)
}

fn tune(conn: &Connection) {
    // A rebuildable cache: no fsync per transaction is needed to stay consistent.
    let _ = conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY;");
}

impl Db {
    /// Opens (or creates) the index file. `true` = it was created empty (first build, deleted file,
    /// unreadable file or schema mismatch): everything must be indexed again.
    pub fn open_file(path: &Path) -> CortexResult<(Db, bool)> {
        if path.exists() {
            if let Ok(conn) = Connection::open(path) {
                if schema_ok(&conn) {
                    tune(&conn);
                    return Ok((
                        Db {
                            conn,
                            path: Some(path.to_path_buf()),
                        },
                        false,
                    ));
                }
            }
            // Another version or not a database: it is only a cache.
            remove_db_files(path);
        }
        let conn = Connection::open(path).map_err(db_err)?;
        tune(&conn);
        create_schema(&conn)?;
        Ok((
            Db {
                conn,
                path: Some(path.to_path_buf()),
            },
            true,
        ))
    }

    /// An index that lives only in memory (read-only data folder): nothing is written.
    pub fn open_memory() -> CortexResult<Db> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        create_schema(&conn)?;
        Ok(Db { conn, path: None })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn in_memory(&self) -> bool {
        self.path.is_none()
    }

    /// The file was deleted under the open connection.
    pub fn file_gone(&self) -> bool {
        self.path.as_ref().is_some_and(|p| !p.exists())
    }

    pub fn begin(&self) -> CortexResult<()> {
        self.conn.execute_batch("BEGIN").map_err(db_err)
    }

    pub fn commit(&self) -> CortexResult<()> {
        self.conn.execute_batch("COMMIT").map_err(db_err)
    }

    pub fn rollback(&self) {
        let _ = self.conn.execute_batch("ROLLBACK");
    }

    /// The stamps of an area's group, by reference.
    pub fn stamps(&self, area: &str, grp: &str) -> CortexResult<HashMap<String, String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT ref, stamp FROM items WHERE area = ?1 AND grp = ?2")
            .map_err(db_err)?;
        let rows = st
            .query_map([area, grp], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?;
        rows.collect::<Result<HashMap<_, _>, _>>().map_err(db_err)
    }

    /// T21b: the stamp of one item (a watcher path: not the whole area's stamps).
    pub fn stamp(&self, area: &str, grp: &str, item_ref: &str) -> CortexResult<Option<String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT stamp FROM items WHERE area = ?1 AND grp = ?2 AND ref = ?3")
            .map_err(db_err)?;
        let mut rows = st.query([area, grp, item_ref]).map_err(db_err)?;
        match rows.next().map_err(db_err)? {
            Some(r) => Ok(Some(r.get(0).map_err(db_err)?)),
            None => Ok(None),
        }
    }

    /// The titles of an area's group, by reference (notes: the scanner's title, kept for the next scan).
    pub fn titles(&self, area: &str, grp: &str) -> CortexResult<HashMap<String, String>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT ref, title FROM items WHERE area = ?1 AND grp = ?2")
            .map_err(db_err)?;
        let rows = st
            .query_map([area, grp], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?;
        rows.collect::<Result<HashMap<_, _>, _>>().map_err(db_err)
    }

    /// Writes an item (replacing what it had). Call inside `begin`/`commit`.
    pub fn upsert(&self, it: &NewItem) -> CortexResult<()> {
        let old: Option<i64> = self
            .conn
            .prepare_cached("SELECT id FROM items WHERE area = ?1 AND ref = ?2")
            .map_err(db_err)?
            .query_row([&it.area, &it.item_ref], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        let kind = if it.body.is_some() {
            it.kind
        } else {
            SKIP_KIND
        };
        let id = match old {
            Some(id) => {
                self.conn
                    .prepare_cached("DELETE FROM fts WHERE rowid = ?1")
                    .map_err(db_err)?
                    .execute([id])
                    .map_err(db_err)?;
                self.conn
                    .prepare_cached(
                        "UPDATE items SET grp = ?2, kind = ?3, title = ?4, stamp = ?5 WHERE id = ?1",
                    )
                    .map_err(db_err)?
                    .execute(rusqlite::params![id, it.grp, kind, it.title, it.stamp])
                    .map_err(db_err)?;
                id
            }
            None => {
                self.conn
                    .prepare_cached(
                        "INSERT INTO items (area, ref, grp, kind, title, stamp) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(db_err)?
                    .execute(rusqlite::params![
                        it.area,
                        it.item_ref,
                        it.grp,
                        kind,
                        it.title,
                        it.stamp
                    ])
                    .map_err(db_err)?;
                self.conn.last_insert_rowid()
            }
        };
        if let Some(body) = &it.body {
            self.conn
                .prepare_cached("INSERT INTO fts (rowid, title, body) VALUES (?1, ?2, ?3)")
                .map_err(db_err)?
                .execute(rusqlite::params![id, clean(&it.title), clean(body)])
                .map_err(db_err)?;
        }
        Ok(())
    }

    /// Removes an item (and, with `prefix`, every reference starting with `<ref>/`: a folder).
    pub fn delete(&self, area: &str, item_ref: &str, prefix: bool) -> CortexResult<usize> {
        let ids: Vec<i64> = {
            let mut st = self
                .conn
                .prepare_cached(
                    "SELECT id FROM items WHERE area = ?1 AND (ref = ?2 OR (?3 AND substr(ref, 1, length(?2) + 1) = ?2 || '/'))",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map(rusqlite::params![area, item_ref, prefix], |r| r.get(0))
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)?
        };
        for id in &ids {
            self.delete_id(*id)?;
        }
        Ok(ids.len())
    }

    fn delete_id(&self, id: i64) -> CortexResult<()> {
        self.conn
            .prepare_cached("DELETE FROM fts WHERE rowid = ?1")
            .map_err(db_err)?
            .execute([id])
            .map_err(db_err)?;
        self.conn
            .prepare_cached("DELETE FROM items WHERE id = ?1")
            .map_err(db_err)?
            .execute([id])
            .map_err(db_err)?;
        Ok(())
    }

    /// Every area that has rows.
    pub fn areas(&self) -> CortexResult<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT DISTINCT area FROM items")
            .map_err(db_err)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    }

    /// Removes everything of an area (removed from Cortex).
    pub fn delete_area(&self, area: &str) -> CortexResult<()> {
        self.conn
            .execute(
                "DELETE FROM fts WHERE rowid IN (SELECT id FROM items WHERE area = ?1)",
                [area],
            )
            .map_err(db_err)?;
        self.conn
            .execute("DELETE FROM items WHERE area = ?1", [area])
            .map_err(db_err)?;
        Ok(())
    }

    /// Items with text (searchable).
    pub fn count(&self) -> u64 {
        self.conn
            .query_row(
                "SELECT count(*) FROM items WHERE kind != ?1",
                [SKIP_KIND],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n.max(0) as u64)
            .unwrap_or(0)
    }

    /// The best `limit` items for an FTS5 expression (see `fts_query`), filtered by area and group.
    pub fn search(
        &self,
        expr: &str,
        areas: Option<&[String]>,
        groups: Option<&[&str]>,
        limit: usize,
    ) -> CortexResult<Vec<RawHit>> {
        let mut sql = format!(
            "SELECT i.id, i.area, i.grp, i.kind, i.ref, i.title, \
             snippet(fts, -1, char({}), char({}), '…', 16) \
             FROM fts JOIN items i ON i.id = fts.rowid WHERE fts MATCH ?",
            MARK_OPEN as u32, MARK_CLOSE as u32
        );
        let mut args: Vec<String> = vec![expr.to_string()];
        if let Some(a) = areas {
            if a.is_empty() {
                return Ok(vec![]);
            }
            sql.push_str(&format!(
                " AND i.area IN ({})",
                vec!["?"; a.len()].join(",")
            ));
            args.extend(a.iter().cloned());
        }
        if let Some(g) = groups {
            if g.is_empty() {
                return Ok(vec![]);
            }
            sql.push_str(&format!(" AND i.grp IN ({})", vec!["?"; g.len()].join(",")));
            args.extend(g.iter().map(|s| s.to_string()));
        }
        sql.push_str(&format!(
            " ORDER BY bm25(fts, 4.0, 1.0), i.ref LIMIT {}",
            limit.max(1)
        ));
        let mut st = self.conn.prepare(&sql).map_err(db_err)?;
        let rows = st
            .query_map(params_from_iter(args.iter()), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    RawHit {
                        area: r.get(1)?,
                        grp: r.get(2)?,
                        kind: r.get(3)?,
                        item_ref: r.get(4)?,
                        title: r.get(5)?,
                        snippet: r.get(6)?,
                        line: None,
                        term: None,
                    },
                ))
            })
            .map_err(|e| CortexError::InvalidData(format!("Search: {e}")))?;
        let mut out = vec![];
        for row in rows {
            let (id, mut hit) = row.map_err(db_err)?;
            hit.term = first_mark(&hit.snippet);
            if let Some(t) = &hit.term {
                hit.line = self.line_of(id, t);
            }
            out.push(hit);
        }
        Ok(out)
    }

    /// The 1-based line of the first `term` in the item's body (`None`: only in the title).
    fn line_of(&self, id: i64, term: &str) -> Option<u32> {
        self.conn
            .prepare_cached(
                "SELECT CASE WHEN p > 0 THEN length(substr(body, 1, p)) - length(replace(substr(body, 1, p), char(10), '')) + 1 END \
                 FROM (SELECT body, instr(body, ?1) AS p FROM fts WHERE rowid = ?2)",
            )
            .ok()?
            .query_row(rusqlite::params![term, id], |r| r.get::<_, Option<i64>>(0))
            .ok()
            .flatten()
            .and_then(|n| u32::try_from(n).ok())
    }
}

/// The indexed text never carries the snippet markers.
fn clean(s: &str) -> String {
    if s.contains([MARK_OPEN, MARK_CLOSE]) {
        s.replace([MARK_OPEN, MARK_CLOSE], " ")
    } else {
        s.to_string()
    }
}

fn first_mark(snippet: &str) -> Option<String> {
    let start = snippet.find(MARK_OPEN)? + MARK_OPEN.len_utf8();
    let end = snippet[start..].find(MARK_CLOSE)? + start;
    let t = &snippet[start..end];
    (!t.is_empty()).then(|| t.to_string())
}

/// The user's words as an FTS5 expression: every word must be there, the words of two characters or
/// more also as a prefix. Only letters and digits reach SQLite (no operators, no syntax errors).
pub fn fts_query(q: &str) -> Option<String> {
    let words: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(16)
        .map(|w| {
            if w.chars().count() >= 2 {
                format!("\"{w}\"*")
            } else {
                format!("\"{w}\"")
            }
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(area: &str, r: &str, body: &str) -> NewItem {
        NewItem {
            area: area.into(),
            item_ref: r.into(),
            grp: "notes",
            kind: "note",
            title: r.into(),
            stamp: "1".into(),
            body: Some(body.into()),
        }
    }

    #[test]
    fn query_words_only() {
        assert_eq!(fts_query("  "), None);
        assert_eq!(fts_query("a"), Some("\"a\"".into()));
        assert_eq!(
            fts_query("parser OR \"x\" NEAR(y)*"),
            Some("\"parser\"* \"OR\"* \"x\" \"NEAR\"* \"y\"".into())
        );
        assert_eq!(fts_query("città"), Some("\"città\"*".into()));
    }

    #[test]
    fn snippet_line_and_filters() {
        let db = Db::open_memory().unwrap();
        db.begin().unwrap();
        db.upsert(&item("A", "file:a.md", "one\ntwo\nthe Parser is here\n"))
            .unwrap();
        db.upsert(&item("B", "file:b.md", "parser elsewhere"))
            .unwrap();
        db.commit().unwrap();
        let q = fts_query("pars").unwrap();
        let hits = db.search(&q, Some(&["A".into()]), None, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term.as_deref(), Some("Parser"));
        assert_eq!(hits[0].line, Some(3));
        assert!(hits[0].snippet.contains('\u{1}'));
        assert_eq!(db.search(&q, None, None, 10).unwrap().len(), 2);
        assert!(db
            .search(&q, None, Some(&["memories"]), 10)
            .unwrap()
            .is_empty());
        // Diacritics and case do not matter.
        db.begin().unwrap();
        db.upsert(&item("A", "file:c.md", "La Città è grande"))
            .unwrap();
        db.commit().unwrap();
        assert_eq!(
            db.search(&fts_query("citta").unwrap(), None, None, 10)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn replace_delete_and_skip() {
        let db = Db::open_memory().unwrap();
        db.begin().unwrap();
        db.upsert(&item("A", "file:d/x.md", "alpha")).unwrap();
        db.upsert(&item("A", "file:d/y.md", "alpha")).unwrap();
        db.upsert(&item("A", "file:dz.md", "alpha")).unwrap();
        let mut bin = item("A", "file:img.bin", "");
        bin.body = None;
        db.upsert(&bin).unwrap();
        db.commit().unwrap();
        assert_eq!(db.count(), 3);
        assert_eq!(db.stamps("A", "notes").unwrap().len(), 4);
        db.begin().unwrap();
        db.upsert(&item("A", "file:dz.md", "beta")).unwrap();
        assert_eq!(db.delete("A", "file:d", true).unwrap(), 2);
        db.commit().unwrap();
        let q = fts_query("alpha").unwrap();
        assert!(db.search(&q, None, None, 10).unwrap().is_empty());
        assert_eq!(db.count(), 1);
    }
}
