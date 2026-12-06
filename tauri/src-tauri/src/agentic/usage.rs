//! «Used by»: who mentions an agent. The sources (chats, bots, Sessions, pipelines, other agents) are
//! gathered by the caller, from the real T1/T2/T5 data; here there is only the rule: the agent's name
//! (or `@name`, or its path) appears as a **whole word**, case-insensitive.
//! Names shorter than 3 characters are not searched (too many false positives).

use super::{UsedBy, UsedByKind};

/// A text to look at, with its owner.
#[derive(Debug, Clone)]
pub struct Source {
    pub kind: UsedByKind,
    pub id: String,
    pub title: String,
    /// (where, text): e.g. `("SOUL.md", "…")`.
    pub texts: Vec<(Option<String>, String)>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// Does `needle` (already lowercase) appear in `hay` as a whole word?
pub fn mentions(hay: &str, needle: &str) -> bool {
    if needle.chars().count() < 3 {
        return false;
    }
    let hay = hay.to_lowercase();
    let mut from = 0;
    while let Some(pos) = hay[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        let before = hay[..start].chars().next_back();
        let after = hay[end..].chars().next();
        if !before.is_some_and(is_word) && !after.is_some_and(is_word) {
            return true;
        }
        from = start + hay[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// The sources that mention the agent `name` (or its file `path`). Excludes the agent itself.
pub fn used_by(name: &str, path: &str, sources: &[Source]) -> Vec<UsedBy> {
    let name = name.trim().to_lowercase();
    let file = path.to_lowercase();
    let mut out = vec![];
    for s in sources {
        if s.kind == UsedByKind::Agent && s.id == path {
            continue;
        }
        if let Some((w, _)) = s.texts.iter().find(|(_, t)| {
            mentions(t, &name) || (!file.is_empty() && t.to_lowercase().contains(&file))
        }) {
            out.push(UsedBy {
                kind: s.kind,
                id: s.id.clone(),
                title: s.title.clone(),
                r#where: w.clone(),
            });
        }
    }
    out.sort_by(|a, b| (a.kind, &a.title).cmp(&(b.kind, &b.title)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parola_intera() {
        assert!(mentions("Chiedi al @revisore di guardare", "revisore"));
        assert!(mentions("REVISORE: ok", "revisore"));
        assert!(!mentions("revisore-capo", "revisore"));
        assert!(!mentions("prerevisore", "revisore"));
        assert!(mentions("usa code-reviewer.", "code-reviewer"));
        assert!(!mentions("aa", "aa"));
        assert!(mentions("è il revisore", "revisore"));
    }

    #[test]
    fn fonti() {
        let s = vec![
            Source {
                kind: UsedByKind::Bot,
                id: "B".into(),
                title: "Tester".into(),
                texts: vec![(Some("SOUL.md".into()), "Lavora con il revisore.".into())],
            },
            Source {
                kind: UsedByKind::Chat,
                id: "C".into(),
                title: "Altro".into(),
                texts: vec![(None, "niente".into())],
            },
            Source {
                kind: UsedByKind::Agent,
                id: ".claude/agents/revisore.md".into(),
                title: "revisore".into(),
                texts: vec![(None, "sono il revisore".into())],
            },
        ];
        let u = used_by("revisore", ".claude/agents/revisore.md", &s);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].r#where.as_deref(), Some("SOUL.md"));
    }
}
