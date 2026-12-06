//! Frontmatter YAML degli agenti, dei comandi e delle skill, letto in modo **tollerante** (niente
//! crate YAML: serve solo il primo livello). Chiavi `chiave: valore`, liste inline (`[a, b]`) o a
//! trattini, blocchi `|` / `>`. Ciò che non si capisce non blocca: diventa un avviso.

/// Un campo di primo livello: valore scalare o lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FmValue {
    Scalar(String),
    List(Vec<String>),
}

impl FmValue {
    /// Il valore come testo (una lista diventa `a, b`).
    pub fn text(&self) -> String {
        match self {
            FmValue::Scalar(s) => s.clone(),
            FmValue::List(l) => l.join(", "),
        }
    }

    /// Il valore come lista (uno scalare `a, b` si divide sulle virgole).
    pub fn list(&self) -> Vec<String> {
        match self {
            FmValue::List(l) => l.clone(),
            FmValue::Scalar(s) => s
                .split(',')
                .map(|x| unquote(x.trim()))
                .filter(|x| !x.is_empty())
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    /// Nell'ordine del file.
    pub fields: Vec<(String, FmValue)>,
    /// C'era un blocco `---` in testa.
    pub present: bool,
    /// Righe non capite, blocco non chiuso…
    pub warnings: Vec<String>,
}

impl Frontmatter {
    pub fn get(&self, key: &str) -> Option<&FmValue> {
        self.fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    /// Valore scalare non vuoto.
    pub fn text(&self, key: &str) -> Option<String> {
        self.get(key)
            .map(FmValue::text)
            .filter(|s| !s.trim().is_empty())
    }
}

pub fn unquote(v: &str) -> String {
    let v = v.trim();
    let quoted = v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')));
    if quoted {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

fn inline_list(v: &str) -> Option<Vec<String>> {
    let inner = v.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .map(|x| unquote(x.trim()))
            .filter(|x| !x.is_empty())
            .collect(),
    )
}

fn is_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
}

/// Separa il frontmatter dal corpo e lo legge. Il corpo torna con `\n`.
pub fn parse(content: &str) -> (Frontmatter, String) {
    let text = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut fm = Frontmatter::default();
    if !(text.starts_with("---\n") || text == "---") {
        return (fm, text);
    }
    fm.present = true;
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(end) = lines
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, l)| matches!(l.trim_end(), "---" | "..."))
        .map(|(i, _)| i)
    else {
        fm.warnings
            .push("Il frontmatter non è chiuso da «---»: letto come testo.".into());
        return (fm, text);
    };
    let body = lines[end + 1..].join("\n");
    let mut i = 1;
    while i < end {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if line.starts_with([' ', '\t']) || trimmed.starts_with("- ") {
            fm.warnings.push(format!(
                "Riga {} del frontmatter non letta: «{}».",
                i + 1,
                short(trimmed)
            ));
            i += 1;
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            fm.warnings.push(format!(
                "Riga {} del frontmatter non letta: «{}».",
                i + 1,
                short(trimmed)
            ));
            i += 1;
            continue;
        };
        let key = k.trim();
        if !is_key(key) {
            fm.warnings.push(format!(
                "Riga {} del frontmatter non letta: «{}».",
                i + 1,
                short(trimmed)
            ));
            i += 1;
            continue;
        }
        let v = v.trim();
        i += 1;
        // Righe rientrate che seguono: lista a trattini, blocco `|`/`>` o valore su più righe.
        let mut cont: Vec<&str> = vec![];
        while i < end {
            let l = lines[i];
            if l.trim().is_empty() {
                cont.push("");
                i += 1;
                continue;
            }
            if l.starts_with([' ', '\t']) || (v.is_empty() && l.starts_with("- ")) {
                cont.push(l);
                i += 1;
                continue;
            }
            break;
        }
        while cont.last() == Some(&"") {
            cont.pop();
        }
        let value = if v.starts_with('|') || v.starts_with('>') {
            let sep = if v.starts_with('|') { "\n" } else { " " };
            FmValue::Scalar(
                cont.iter()
                    .map(|l| l.trim())
                    .collect::<Vec<_>>()
                    .join(sep)
                    .trim()
                    .to_string(),
            )
        } else if v.is_empty() && cont.iter().any(|l| l.trim_start().starts_with("- ")) {
            FmValue::List(
                cont.iter()
                    .filter_map(|l| l.trim_start().strip_prefix("- "))
                    .map(|x| unquote(x.trim()))
                    .filter(|x| !x.is_empty())
                    .collect(),
            )
        } else if let Some(l) = inline_list(v) {
            FmValue::List(l)
        } else if cont.is_empty() {
            FmValue::Scalar(unquote(v))
        } else {
            // Scalare su più righe (YAML piega gli a capo in spazi).
            let mut parts = vec![v.to_string()];
            parts.extend(cont.iter().map(|l| l.trim().to_string()));
            FmValue::Scalar(unquote(parts.join(" ").trim()))
        };
        fm.fields.push((key.to_string(), value));
    }
    (fm, body)
}

fn short(s: &str) -> String {
    let mut out: String = s.chars().take(60).collect();
    if s.chars().count() > 60 {
        out.push('…');
    }
    out
}

/// Prima riga di testo vera del corpo (niente titoli vuoti, niente recinti): il riassunto.
pub fn summary(body: &str) -> String {
    let mut in_fence = false;
    for l in body.lines() {
        let t = l.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || t.is_empty() || t == "---" {
            continue;
        }
        let t = t.trim_start_matches('#').trim();
        if t.is_empty() {
            continue;
        }
        return short_n(t, 140);
    }
    String::new()
}

pub fn short_n(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campi_liste_e_blocchi() {
        let (fm, body) = parse(
            "---\nname: revisore\ndescription: \"Rivede il codice\"\ntools: Read, Grep\nmodel: sonnet\nskills:\n  - a\n  - b\nnote: |\n  uno\n  due\nlista: [x, 'y']\n---\n# Corpo\n",
        );
        assert!(fm.present);
        assert!(fm.warnings.is_empty(), "{:?}", fm.warnings);
        assert_eq!(fm.text("name").as_deref(), Some("revisore"));
        assert_eq!(fm.text("description").as_deref(), Some("Rivede il codice"));
        assert_eq!(fm.get("tools").unwrap().list(), vec!["Read", "Grep"]);
        assert_eq!(
            fm.get("skills").unwrap(),
            &FmValue::List(vec!["a".into(), "b".into()])
        );
        assert_eq!(fm.text("note").as_deref(), Some("uno\ndue"));
        assert_eq!(fm.get("lista").unwrap().list(), vec!["x", "y"]);
        assert_eq!(body, "# Corpo\n");
    }

    #[test]
    fn malformato_da_avvisi_non_panico() {
        let (fm, _) = parse("---\nname: x\n  rientrata: sola\n: senza chiave\n");
        assert!(!fm.warnings.is_empty());
        let (fm, _) = parse("---\nname: x\n:::\n{ non yaml\n---\ncorpo");
        assert_eq!(fm.text("name").as_deref(), Some("x"));
        assert_eq!(fm.warnings.len(), 2, "{:?}", fm.warnings);
        let (fm, body) = parse("niente frontmatter");
        assert!(!fm.present);
        assert_eq!(body, "niente frontmatter");
        // Byte strani, righe lunghissime: nessun panico.
        let long = format!("---\n{}\n---\n", "é".repeat(10_000));
        let (fm, _) = parse(&long);
        assert_eq!(fm.warnings.len(), 1);
    }

    #[test]
    fn riassunto() {
        assert_eq!(summary("\n```\ncodice\n```\n# Titolo\n"), "Titolo");
        assert_eq!(summary(""), "");
    }
}
