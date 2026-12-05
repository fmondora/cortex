//! ⌘P e `@file`: ricerca fuzzy sui percorsi (e sui titoli delle note), come nel prototipo.
//! Sottosequenza con premi per lettere consecutive, inizi di parola e lettere nel nome del file.

use super::scanner::{FileEntry, FileKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub score: f64,
    /// Indici (in caratteri, non byte) del percorso che combaciano: per evidenziarli.
    pub indices: Vec<usize>,
}

fn is_sep(c: char) -> bool {
    matches!(c, '/' | '-' | '_' | '.' | ' ')
}

/// `None` se `query` non è una sottosequenza di `text` (maiuscole ignorate).
pub fn fuzzy(query: &str, text: &str) -> Option<(f64, Vec<usize>)> {
    let q: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if q.is_empty() {
        return Some((0.0, vec![]));
    }
    // Una minuscola per carattere: gli indici restano quelli del testo originale.
    let t: Vec<char> = text
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let mut idx: Vec<usize> = Vec::with_capacity(q.len());
    let mut score = 0.0;
    let mut ti = 0;
    for ch in q {
        let at = (ti..t.len()).find(|&i| t[i] == ch)?;
        score += 1.0;
        if idx.last().is_some_and(|&p| at == p + 1) {
            score += 5.0;
        }
        if at == 0 || is_sep(t[at - 1]) {
            score += 4.0;
        }
        idx.push(at);
        ti = at + 1;
    }
    let name_start = t.iter().rposition(|&c| c == '/').map_or(0, |i| i + 1);
    score += idx.iter().filter(|&&i| i >= name_start).count() as f64 * 2.0 - t.len() as f64 * 0.05;
    if idx.contains(&name_start) {
        score += 6.0;
    }
    Some((score, idx))
}

/// I migliori `max` file per `query` (per percorso o, per le note, per titolo). Query vuota: i
/// primi `max` in ordine di percorso.
pub fn rank(query: &str, entries: &[FileEntry], max: usize) -> Vec<Hit> {
    let hit = |e: &FileEntry, score: f64, indices: Vec<usize>| Hit {
        path: e.path.clone(),
        name: e.name.clone(),
        kind: e.kind,
        title: e.title.clone(),
        score,
        indices,
    };
    if query.trim().is_empty() {
        return entries
            .iter()
            .take(max)
            .map(|e| hit(e, 0.0, vec![]))
            .collect();
    }
    let mut out: Vec<Hit> = vec![];
    for e in entries {
        let by_path = fuzzy(query, &e.path);
        let by_title = e
            .title
            .as_deref()
            .filter(|_| e.kind == FileKind::Note)
            .and_then(|t| fuzzy(query, t));
        match (by_path, by_title) {
            (None, None) => {}
            (Some((ps, _)), Some((ts, _))) if ps < ts - 1.0 => out.push(hit(e, ts, vec![])),
            (Some((ps, pi)), _) => out.push(hit(e, ps, pi)),
            (None, Some((ts, _))) => out.push(hit(e, ts, vec![])),
        }
    }
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.path.cmp(&b.path))
    });
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, title: Option<&str>) -> FileEntry {
        FileEntry {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            kind: if title.is_some() {
                FileKind::Note
            } else {
                FileKind::File
            },
            size: 0,
            mtime: 0.0,
            title: title.map(String::from),
            tags: vec![],
        }
    }

    #[test]
    fn sottosequenza_con_indici_sul_percorso() {
        let (_, idx) = fuzzy("rdm", "docs/README.md").unwrap();
        assert_eq!(idx, vec![5, 8, 9]);
        assert!(fuzzy("zzz", "docs/README.md").is_none());
    }

    #[test]
    fn il_nome_del_file_vince_sulla_cartella() {
        let hits = rank(
            "piano",
            &[
                entry("piano/altro.md", Some("Altro")),
                entry("docs/piano.md", Some("Piano")),
            ],
            10,
        );
        assert_eq!(hits[0].path, "docs/piano.md");
    }

    #[test]
    fn le_note_si_trovano_anche_per_titolo() {
        let hits = rank(
            "riunione",
            &[
                entry("a/x1.md", Some("Riunione di lunedì")),
                entry("b.rs", None),
            ],
            10,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "a/x1.md");
        assert!(hits[0].indices.is_empty());
    }
}
