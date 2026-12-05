//! Albero dei file (porta di `KnowledgeTree.swift`): cartelle prima, poi file, ordine naturale
//! («nota 2» prima di «nota 10»), conteggi ricorsivi. Compaiono le cartelle che contengono file e
//! quelle lette dal disco anche vuote. Il filtro sta nel WebView (`src/files/tree.ts`): scrivendo
//! nel campo non si fa un giro fino a Rust a ogni tasto.

use super::scanner::{FileEntry, FileKind};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Un nodo: cartella (`dir`, con figli e conteggio) o file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeNode {
    pub path: String,
    pub name: String,
    pub dir: bool,
    /// File contenuti, sottocartelle comprese (per un file: 1).
    pub count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TreeNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<FileKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Confronto «naturale» come `localizedStandardCompare`: maiuscole ignorate, cifre come numeri.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (nt, mt) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = nt.len().cmp(&mt.len()).then_with(|| nt.cmp(mt));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
    a.cmp(b)
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<FileEntry>,
}

impl Folder {
    fn at(&mut self, comps: &[&str]) -> &mut Folder {
        let mut cur = self;
        for c in comps {
            cur = cur.folders.entry((*c).to_string()).or_default();
        }
        cur
    }

    fn nodes(self, prefix: &str) -> Vec<TreeNode> {
        let mut names: Vec<(String, Folder)> = self.folders.into_iter().collect();
        names.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let mut out: Vec<TreeNode> = names
            .into_iter()
            .map(|(name, f)| {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let children = f.nodes(&path);
                let count = children.iter().map(|c| c.count).sum();
                TreeNode {
                    path,
                    name,
                    dir: true,
                    count,
                    children,
                    kind: None,
                    size: None,
                    mtime: None,
                    title: None,
                    tags: vec![],
                }
            })
            .collect();
        let mut files = self.files;
        files.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        out.extend(files.into_iter().map(|e| TreeNode {
            path: e.path,
            name: e.name,
            dir: false,
            count: 1,
            children: vec![],
            kind: Some(e.kind),
            size: Some(e.size),
            mtime: Some(e.mtime),
            title: e.title,
            tags: e.tags,
        }));
        out
    }
}

/// Albero dai file (i loro percorsi) più le cartelle lette dal disco.
pub fn build(entries: &[FileEntry], folders: &BTreeSet<String>) -> Vec<TreeNode> {
    let mut root = Folder::default();
    for e in entries {
        let comps: Vec<&str> = e.path.split('/').collect();
        root.at(&comps[..comps.len() - 1]).files.push(e.clone());
    }
    for f in folders.iter().filter(|f| !f.is_empty()) {
        let comps: Vec<&str> = f.split('/').collect();
        root.at(&comps);
    }
    root.nodes("")
}

/// Percorsi di tutte le cartelle dell'albero.
pub fn folder_paths(nodes: &[TreeNode]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for n in nodes.iter().filter(|n| n.dir) {
        out.insert(n.path.clone());
        out.extend(folder_paths(&n.children));
    }
    out
}

/// Cartelle antenate: «a/b/c.md» → ["a", "a/b"].
pub fn ancestors(path: &str) -> Vec<String> {
    let comps: Vec<&str> = path.split('/').collect();
    (1..comps.len()).map(|i| comps[..i].join("/")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str, title: &str) -> FileEntry {
        FileEntry {
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            kind: FileKind::Note,
            size: 1,
            mtime: 0.0,
            title: Some(title.into()),
            tags: vec![],
        }
    }

    // KnowledgeTreeTests.buildsFoldersFirstWithRecursiveCountsAndNaturalOrder
    #[test]
    fn cartelle_prima_conteggi_ricorsivi_e_ordine_naturale() {
        let tree = build(
            &[
                note("nota 10.md", "nota 10"),
                note("nota 2.md", "nota 2"),
                note("b/x.md", "x"),
                note("a/c/y.md", "y"),
                note("a/z.md", "z"),
            ],
            &BTreeSet::new(),
        );
        let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "nota 2.md", "nota 10.md"]);
        assert_eq!(tree[0].count, 2);
        assert_eq!(tree[0].children[0].name, "c");
        assert_eq!(tree[0].children[1].name, "z.md");
    }

    // KnowledgeTreeTests.emptyFoldersOnlyWhenCreatedByUser / EmptyFolderTests
    #[test]
    fn cartelle_vuote_dal_disco() {
        let folders: BTreeSet<String> = ["vuota", "annidata/solo-sotto"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let tree = build(&[note("Idee.md", "Idee")], &folders);
        assert_eq!(
            folder_paths(&tree),
            ["annidata", "annidata/solo-sotto", "vuota"]
                .iter()
                .map(|s| s.to_string())
                .collect()
        );
        assert_eq!(tree.iter().find(|n| n.path == "vuota").unwrap().count, 0);
    }

    #[test]
    fn antenati() {
        assert_eq!(ancestors("a/b/c.md"), ["a", "a/b"]);
        assert!(ancestors("c.md").is_empty());
    }

    #[test]
    fn confronto_naturale() {
        assert_eq!(natural_cmp("nota 2", "nota 10"), Ordering::Less);
        assert_eq!(natural_cmp("Beta", "alfa"), Ordering::Greater);
        assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("x02", "x2"), Ordering::Less);
    }
}
