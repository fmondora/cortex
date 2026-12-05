//! Temi: i tre incorporati (`system` = Chiaro/Scuro/come il sistema, `teamsystem`, `sacredspace`)
//! più i JSON in `<data>/Themes/` (in T0 solo id e nome: si applicano da T3).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMeta {
    pub id: String,
    pub name: String,
    /// Tema personalizzato da `<data>/Themes/`.
    pub custom: bool,
}

pub const BUILT_IN: [(&str, &str); 3] = [
    ("system", "Chiaro e Scuro"),
    ("teamsystem", "TeamSystem"),
    ("sacredspace", "SacredSpace"),
];

#[derive(Deserialize)]
struct CustomHeader {
    id: String,
    name: String,
}

/// Incorporati per primi, poi i personalizzati in ordine di nome file. Id doppi o file illeggibili: saltati.
pub fn list(data_dir: &Path) -> Vec<ThemeMeta> {
    let mut out: Vec<ThemeMeta> = BUILT_IN
        .iter()
        .map(|(id, name)| ThemeMeta {
            id: (*id).into(),
            name: (*name).into(),
            custom: false,
        })
        .collect();
    if !data_dir.is_absolute() {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(data_dir.join("Themes")) else {
        return out;
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    for file in files {
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let Ok(h) = serde_json::from_slice::<CustomHeader>(&bytes) else {
            continue;
        };
        if out.iter().any(|t| t.id == h.id) {
            continue;
        }
        out.push(ThemeMeta {
            id: h.id,
            name: h.name,
            custom: true,
        });
    }
    out
}
