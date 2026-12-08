//! T21d (I15 B5): a search snippet as plain text, for the search panel and the Ask tools alike.
//!
//! FTS5 gives the snippet of the indexed text as it is (raw markdown, frontmatter included), the words
//! found between [`MARK_OPEN`] and [`MARK_CLOSE`], and `…` where it cut. Here: the frontmatter, code
//! fences, rules, block markers (`#`, `>`, list and task markers), emphasis and code markers, link and
//! wikilink syntax and HTML tags go; a cut side starts or ends on a whole word, with `…`; the marks
//! stay. If cleaning would lose the match (it was in a link target or the frontmatter), a lighter
//! cleaning that keeps it is used instead. The indexed text, its line numbers and the index file are
//! unchanged.

use super::db::{MARK_CLOSE, MARK_OPEN};

const ELLIPSIS: char = '…';

fn unmarked(s: &str) -> String {
    s.chars()
        .filter(|c| *c != MARK_OPEN && *c != MARK_CLOSE)
        .collect()
}

/// `key: value`, `- item`, or empty: a line of YAML frontmatter.
fn yamlish(line: &str) -> bool {
    let t = unmarked(line);
    let t = t.trim();
    if t.is_empty() || t.starts_with("- ") || t == "-" {
        return true;
    }
    match t.split_once(':') {
        Some((k, _)) => {
            !k.is_empty()
                && k.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ')
        }
        None => false,
    }
}

/// A thematic break or a table's separator row (`---`, `***`, `|---|:--|`).
fn is_rule(t: &str) -> bool {
    let t = t.trim();
    if t.len() < 3 {
        return false;
    }
    let only = |set: &[char]| t.chars().all(|c| set.contains(&c) || c == ' ');
    only(&['-']) || only(&['*']) || only(&['_']) || (t.contains('-') && only(&['|', '-', ':']))
}

/// Removes the block markers at the start of a line (repeated: `> - [ ] text`).
fn block(line: &str) -> &str {
    let mut s = line.trim_start();
    loop {
        let before = s;
        let hashes = s.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && s[hashes..].starts_with(' ') {
            s = s[hashes..].trim_start();
        }
        if let Some(r) = s.strip_prefix('>') {
            s = r.trim_start();
        }
        for m in ["- ", "* ", "+ "] {
            if let Some(r) = s.strip_prefix(m) {
                s = r.trim_start();
            }
        }
        let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && digits < 10 {
            let rest = &s[digits..];
            if rest.starts_with(". ") || rest.starts_with(") ") {
                s = rest[2..].trim_start();
            }
        }
        for m in ["[ ] ", "[x] ", "[X] "] {
            if let Some(r) = s.strip_prefix(m) {
                s = r.trim_start();
            }
        }
        if s == before {
            return s;
        }
    }
}

fn find_from(chars: &[char], from: usize, pat: &[char]) -> Option<usize> {
    (from..chars.len().saturating_sub(pat.len() - 1)).find(|&i| chars[i..i + pat.len()] == *pat)
}

/// Inline markdown to plain text: links and images keep their text, wikilinks their alias or target,
/// emphasis, code and highlight markers and HTML tags go.
fn inline(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let alnum = |i: Option<&char>| i.is_some_and(|c| c.is_alphanumeric());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        // [[target|alias]]
        if ch == '[' && c.get(i + 1) == Some(&'[') {
            if let Some(end) = find_from(&c, i + 2, &[']', ']']) {
                let inner: String = c[i + 2..end].iter().collect();
                let shown = inner.rsplit('|').next().unwrap_or(&inner);
                out.push_str(&inline(shown));
                i = end + 2;
                continue;
            }
        }
        // [text](url), ![alt](url), [text][ref]
        let image = ch == '!' && c.get(i + 1) == Some(&'[');
        if ch == '[' || image {
            let open = if image { i + 1 } else { i };
            if let Some(close) = find_from(&c, open + 1, &[']']) {
                let after = c.get(close + 1);
                let target_end = match after {
                    Some('(') => find_from(&c, close + 2, &[')']),
                    Some('[') => find_from(&c, close + 2, &[']']),
                    _ => None,
                };
                if let Some(te) = target_end {
                    let text: String = c[open + 1..close].iter().collect();
                    out.push_str(&inline(&text));
                    i = te + 1;
                    continue;
                }
            }
        }
        // <tag ...> and </tag>
        if ch == '<'
            && c.get(i + 1)
                .is_some_and(|n| n.is_ascii_alphabetic() || *n == '/')
        {
            if let Some(end) = find_from(&c, i + 1, &['>']) {
                let tag: String = c[i + 1..end].iter().collect();
                let name = tag.split(' ').next().unwrap_or("");
                if name.chars().all(|x| x.is_ascii_alphanumeric() || x == '/')
                    && !tag.contains("://")
                {
                    out.push(' ');
                    i = end + 1;
                    continue;
                }
            }
        }
        match ch {
            '`' | '*' => {}
            '~' | '=' if c.get(i + 1) == Some(&ch) => {
                i += 2;
                continue;
            }
            // `_` only around words (`_italic_`, `__bold__`), never inside one (`snake_case`).
            '_' if !(alnum(i.checked_sub(1).and_then(|p| c.get(p))) && alnum(c.get(i + 1))) => {}
            _ => out.push(ch),
        }
        i += 1;
    }
    out
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The snippet's lines as plain text, the frontmatter dropped (or not); `true` if the text now starts
/// at the start of a line (a cut frontmatter went), so its first word is whole.
fn strip(body: &str, cut_start: bool, drop_frontmatter: bool) -> (String, bool) {
    let lines: Vec<&str> = body.split('\n').collect();
    let fence = |l: &str| unmarked(l).trim() == "---";
    let mut from = 0;
    if drop_frontmatter && !lines.is_empty() {
        if !cut_start && fence(lines[0]) {
            // The snippet starts with the note: its frontmatter, up to the closing `---`.
            from = lines[1..]
                .iter()
                .position(|l| fence(l) || unmarked(l).trim() == "...")
                .map(|p| p + 2)
                .unwrap_or(lines.len());
        } else if cut_start {
            // The snippet starts inside the frontmatter: `key: value` lines, then `---`. The first line
            // may be a cut value; a single line before `---` is a heading underline, not frontmatter.
            if let Some(c) = lines.iter().position(|l| fence(l)) {
                let yaml = (1..c).all(|k| yamlish(lines[k]));
                if c >= 2 && yaml || c == 1 && yamlish(lines[0]) && unmarked(lines[0]).contains(':')
                {
                    from = c + 1;
                }
            }
        }
    }
    let mut out = String::new();
    for l in &lines[from.min(lines.len())..] {
        let u = unmarked(l);
        let t = u.trim();
        if t.starts_with("```") || t.starts_with("~~~") || is_rule(t) {
            continue;
        }
        let row = if t.starts_with('|') {
            l.replace('|', " ")
        } else {
            l.to_string()
        };
        out.push_str(&inline(block(&row)));
        out.push(' ');
    }
    (collapse(&out), from > 0)
}

const LEAD: &[char] = &[',', ';', ':', '.', ')', ']', '-', '–', '—', '|', '/'];
const TRAIL: &[char] = &[',', ';', ':', '(', '[', '-', '–', '—', '|', '/'];

/// Starts and ends on whole words where FTS cut (the first and last word may be pieces of a longer
/// one: `l'area`, `snake_case`, a URL), unless that word holds the match.
fn word_cut(text: &str, cut_start: bool, whole_start: bool, cut_end: bool) -> String {
    let mut s = text.trim();
    if cut_start && !whole_start {
        if let Some(sp) = s.find(' ') {
            if !s[..sp].contains(MARK_OPEN) && !s[..sp].contains(MARK_CLOSE) {
                s = s[sp..].trim_start();
            }
        }
        s = s.trim_start_matches(|c: char| LEAD.contains(&c) || c == ' ');
    }
    if cut_end {
        if let Some(sp) = s.rfind(' ') {
            if !s[sp..].contains(MARK_CLOSE) && !s[sp..].contains(MARK_OPEN) {
                s = s[..sp].trim_end();
            }
        }
        s = s.trim_end_matches(|c: char| TRAIL.contains(&c) || c == ' ');
    }
    if s.is_empty() {
        return String::new();
    }
    format!(
        "{}{s}{}",
        if cut_start { "…" } else { "" },
        if cut_end { "…" } else { "" }
    )
}

/// FTS5's snippet as plain text (the marks kept).
pub fn plain(raw: &str) -> String {
    let cut_start = raw.starts_with(ELLIPSIS);
    let cut_end = raw.len() > ELLIPSIS.len_utf8() && raw.ends_with(ELLIPSIS);
    let mut body = raw.strip_prefix(ELLIPSIS).unwrap_or(raw);
    if cut_end {
        body = body.strip_suffix(ELLIPSIS).unwrap_or(body);
    }
    let body = body.replace("\r\n", "\n").replace(['\r', '\t'], " ");
    let had_mark = body.contains(MARK_OPEN);
    let keeps = |s: &(String, bool)| !s.0.is_empty() && (!had_mark || s.0.contains(MARK_OPEN));
    let full = strip(&body, cut_start, true);
    let (text, whole_start) = if keeps(&full) {
        full
    } else {
        let light = strip(&body, cut_start, false);
        if keeps(&light) {
            light
        } else {
            (collapse(&body.replace(['*', '`'], "")), false)
        }
    };
    word_cut(&text, cut_start, whole_start, cut_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `{x}` → x between the marks.
    fn m(s: &str) -> String {
        s.replace('{', &MARK_OPEN.to_string())
            .replace('}', &MARK_CLOSE.to_string())
    }
    fn shown(s: &str) -> String {
        s.replace(MARK_OPEN, "{").replace(MARK_CLOSE, "}")
    }

    #[test]
    fn markdown_markers_and_links_go() {
        let raw = m("# Roadmap\n\nThe **{quasar}** parser comes next: see [the plan](https://example.com/plan) and [[notes/lexer|the lexer]]. Use `cargo` ~~not~~ here.");
        assert_eq!(
            shown(&plain(&raw)),
            "Roadmap The {quasar} parser comes next: see the plan and the lexer. Use cargo not here."
        );
    }

    #[test]
    fn frontmatter_and_fences_go() {
        let raw = m("---\ntitle: Roadmap\ntags: [plan]\n---\n# Roadmap\n```rust\nlet {quasar} = 1;\n```\nDone.");
        assert_eq!(shown(&plain(&raw)), "Roadmap let {quasar} = 1; Done.");
        // Starting inside the frontmatter: its tail goes too.
        let raw = m("…2026-12-01\ntags: [plan]\n---\nThe {quasar} parser.");
        assert_eq!(shown(&plain(&raw)), "…The {quasar} parser.");
        // A heading underline is not frontmatter.
        let raw = m("…Roadmap\n---\nThe {quasar} parser.");
        assert_eq!(shown(&plain(&raw)), "…The {quasar} parser.");
    }

    #[test]
    fn word_boundaries_with_ellipsis() {
        let raw = m("…area's notes: the {quasar} parser comes next and then the lexi…");
        assert_eq!(
            shown(&plain(&raw)),
            "…notes: the {quasar} parser comes next and then the…"
        );
        // A cut word that holds the match stays.
        let raw = m("…{quasar}-parser and more…");
        assert_eq!(shown(&plain(&raw)), "…{quasar}-parser and…");
    }

    #[test]
    fn the_match_is_never_lost() {
        // In a link target: the light cleaning keeps it.
        let raw = m("See [the docs](https://{quasar}.dev/x) now.");
        assert!(plain(&raw).contains(MARK_OPEN), "{}", shown(&plain(&raw)));
        // In the frontmatter only.
        let raw = m("---\ntags: [{quasar}]\n---\n# Roadmap");
        assert!(plain(&raw).contains(MARK_OPEN), "{}", shown(&plain(&raw)));
    }

    #[test]
    fn plain_text_is_unchanged_and_snake_case_kept() {
        assert_eq!(shown(&plain(&m("a {b} c"))), "a {b} c");
        assert_eq!(
            plain("use snake_case and _italic_ here"),
            "use snake_case and italic here"
        );
        assert_eq!(
            plain("- [ ] buy milk\n1. first\n> quoted"),
            "buy milk first quoted"
        );
        assert_eq!(plain("| a | b |\n|---|---|\n| c | d |"), "a b c d");
        assert_eq!(plain("a <br> b <span class=\"x\">c</span>"), "a b c");
    }
}
