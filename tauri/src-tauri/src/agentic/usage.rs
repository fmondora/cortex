//! «Usato da»: chi cita un agente. Le fonti (chat, bot, Sessioni, pipeline, altri agenti) le
//! raccoglie chi chiama, dai dati veri di T1/T2/T5; qui c'è solo la regola: il nome dell'agente
//! (o `@nome`, o il suo percorso) compare come **parola intera**, senza badare alle maiuscole.
//! I nomi di meno di 3 caratteri non si cercano (troppi falsi positivi).

use super::{UsedBy, UsedByKind};

/// Un testo da guardare, con chi lo possiede.
#[derive(Debug, Clone)]
pub struct Source {
    pub kind: UsedByKind,
    pub id: String,
    pub title: String,
    /// (dove, testo): es. `("SOUL.md", "…")`.
    pub texts: Vec<(Option<String>, String)>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// `needle` (già minuscolo) compare in `hay` come parola intera?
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

/// Le fonti che citano l'agente `name` (o il suo file `path`). Esclude l'agente stesso.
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
