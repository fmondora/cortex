//! A note's title and `#tag`s (port of `NoteParser.swift`, the part the tree needs): `title:` in the
//! frontmatter, then the first H1 without the tags, finally the file name. Obsidian-style tags from the
//! frontmatter (`tags: [a, b]`, `tags: a, b`, list with `- a`) and from the body, with code (fences and
//! inline) ignored. Wikilinks are not needed in T4 (no graph).

/// Splits the YAML frontmatter (between `---`) from the body. `\r\n` line endings become `\n`.
pub fn split_frontmatter(content: &str) -> (Option<String>, String) {
    let text = content.replace("\r\n", "\n");
    if !text.starts_with("---\n") {
        return (None, text);
    }
    let lines: Vec<&str> = text.split('\n').collect();
    for index in 1..lines.len() {
        let trimmed = lines[index].trim_matches([' ', '\t']);
        if trimmed == "---" || trimmed == "..." {
            let fm = lines[1..index].join("\n");
            let body = if index + 1 < lines.len() {
                lines[index + 1..].join("\n")
            } else {
                String::new()
            };
            return (Some(fm), body);
        }
    }
    (None, text)
}

fn unquote(v: &str) -> String {
    v.trim_matches(['"', '\'']).to_string()
}

/// Scalar value of a top-level frontmatter key (e.g. `title`).
pub fn frontmatter_value(key: &str, fm: &str) -> Option<String> {
    for line in fm.split('\n').filter(|l| !l.is_empty()) {
        let Some(first) = line.chars().next() else {
            continue;
        };
        if first.is_whitespace() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        if !k.trim_matches([' ', '\t']).eq_ignore_ascii_case(key) {
            continue;
        }
        let value = unquote(v.trim_matches([' ', '\t']));
        return (!value.is_empty()).then_some(value);
    }
    None
}

pub fn frontmatter_tags(fm: &str) -> Vec<String> {
    let lines: Vec<&str> = fm.split('\n').collect();
    let Some(start) = lines.iter().position(|l| {
        let key = l
            .split(':')
            .next()
            .map(|k| k.trim_matches([' ', '\t']).to_lowercase());
        matches!(key.as_deref(), Some("tags") | Some("tag"))
            && !l.starts_with(' ')
            && l.contains(':')
    }) else {
        return vec![];
    };
    let inline = lines[start]
        .split_once(':')
        .map(|(_, v)| v.trim_matches([' ', '\t']))
        .unwrap_or("");
    let mut raw: Vec<String> = vec![];
    if !inline.is_empty() {
        let list = inline.trim_matches(['[', ']']);
        raw = list
            .split([',', ' '])
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
    } else {
        for line in &lines[start + 1..] {
            let t = line.trim_matches([' ', '\t']);
            let Some(rest) = t.strip_prefix('-') else {
                break;
            };
            raw.push(rest.to_string());
        }
    }
    raw.into_iter()
        .map(|t| unquote(t.trim_matches([' ', '\t'])))
        .map(|t| t.strip_prefix('#').map(String::from).unwrap_or(t))
        .filter(|t| !t.is_empty())
        .collect()
}

/// Empties the lines of fenced blocks. A fence closes only with the same marker.
pub fn strip_fences(text: &str) -> String {
    let mut kept: Vec<&str> = vec![];
    let mut open: Option<&str> = None;
    for line in text.split('\n') {
        let t = line.trim_matches([' ', '\t']);
        let fence = if t.starts_with("```") {
            Some("```")
        } else if t.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(f) = fence {
            if open.is_none() || open == Some(f) {
                open = if open.is_none() { Some(f) } else { None };
                kept.push("");
                continue;
            }
        }
        kept.push(if open.is_none() { line } else { "" });
    }
    kept.join("\n")
}

/// Ranges (in `char` indexes) of inline code: `` `+[^`\n]*`+ ``.
fn inline_code_ranges(chars: &[char]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '`' {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j] == '`' {
            j += 1;
        }
        let mut k = j;
        while k < chars.len() && chars[k] != '`' && chars[k] != '\n' {
            k += 1;
        }
        if k < chars.len() && chars[k] == '`' {
            let mut end = k;
            while end < chars.len() && chars[end] == '`' {
                end += 1;
            }
            out.push((i, end));
            i = end;
        } else if j - i >= 2 {
            // Like the regex: two backticks in a row match each other.
            out.push((i, j));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

pub fn strip_code(text: &str) -> String {
    let joined = strip_fences(text);
    let chars: Vec<char> = joined.chars().collect();
    let ranges = inline_code_ranges(&chars);
    if ranges.is_empty() {
        return joined;
    }
    let mut out = String::with_capacity(joined.len());
    let mut last = 0;
    for (a, b) in ranges {
        out.extend(&chars[last..a]);
        out.push(' ');
        last = b;
    }
    out.extend(&chars[last..]);
    out
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '/'
}

/// A `#` preceded by these does not open a tag (URLs, anchors, `[[#heading]]`, HTML attributes, headings).
fn blocks_tag(c: char) -> bool {
    c.is_alphanumeric() || "_#/&([]\"'=".contains(c)
}

/// Valid tags: `(start, end, tag)` in `char` indexes, `#` included.
fn tag_matches(chars: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '#' || (i > 0 && blocks_tag(chars[i - 1])) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && is_tag_char(chars[j]) {
            j += 1;
        }
        if j == i + 1 {
            i += 1;
            continue;
        }
        let mut tag: String = chars[i + 1..j].iter().collect();
        while tag.ends_with('/') {
            tag.pop();
        }
        if tag.chars().any(|c| !c.is_numeric()) {
            out.push((i, j, tag));
        }
        i = j;
    }
    out
}

/// Removes the `#tag`s (with the space before); `C# guide` and `Issue #12` stay, inline code too.
pub fn removing_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let code = inline_code_ranges(&chars);
    let ranges: Vec<(usize, usize)> = tag_matches(&chars)
        .into_iter()
        .map(|(a, b, _)| (a, b))
        .filter(|(a, b)| !code.iter().any(|(c, d)| a < d && c < b))
        .collect();
    if ranges.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut last = 0;
    for (mut a, b) in ranges {
        if a > 0 && (chars[a - 1] == ' ' || chars[a - 1] == '\t') && a > last {
            a -= 1;
        }
        out.extend(&chars[last..a]);
        last = b;
    }
    out.extend(&chars[last..]);
    out.trim_matches([' ', '\t']).to_string()
}

/// A heading's text without the optional closing (` ##`): `C#` stays `C#`.
pub fn heading_text(raw: &str) -> String {
    let text = raw.trim_matches([' ', '\t']);
    let trimmed_hashes = text.trim_end_matches('#');
    if trimmed_hashes.len() != text.len() {
        if trimmed_hashes.is_empty() {
            return String::new();
        }
        if trimmed_hashes.ends_with(char::is_whitespace) {
            return trimmed_hashes.trim_matches([' ', '\t']).to_string();
        }
    }
    text.to_string()
}

/// Title: `title:` in the frontmatter, then the first `# `, finally `fallback`.
pub fn title(content: &str, fallback: &str) -> String {
    let (fm, body) = split_frontmatter(content);
    if let Some(t) = fm.as_deref().and_then(|f| frontmatter_value("title", f)) {
        return t;
    }
    for line in strip_fences(&body).split('\n') {
        if let Some(rest) = line.strip_prefix("# ") {
            let t = removing_tags(&heading_text(rest));
            if !t.is_empty() {
                return t;
            }
        }
    }
    fallback.to_string()
}

/// Unique tags (frontmatter + body), without `#`, deduplicated ignoring case.
pub fn tags(content: &str) -> Vec<String> {
    let (fm, body) = split_frontmatter(content);
    let mut found = fm.as_deref().map(frontmatter_tags).unwrap_or_default();
    let stripped: Vec<char> = strip_code(&body).chars().collect();
    found.extend(tag_matches(&stripped).into_iter().map(|(_, _, t)| t));
    let mut seen = std::collections::HashSet::new();
    found.retain(|t| seen.insert(t.to_lowercase()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of KnowledgeScannerTests: tagRulesFollowObsidian, headingEdgeCases, …
    #[test]
    fn tag_rules_like_obsidian() {
        let t = tags("#uno #nested/tag #con-trattini_e #12 #1a url http://x.y/#ancora a#b (#no) [[#heading]] =#no");
        assert_eq!(t, vec!["uno", "nested/tag", "con-trattini_e", "1a"]);
    }

    #[test]
    fn codice_ignorato() {
        let t = tags(
            "```\n#dentro\n```\n`#inline` fuori #fuori\n~~~\n#tilde\n```\n#ancora\n~~~\n#dopo",
        );
        assert_eq!(t, vec!["fuori", "dopo"]);
    }

    #[test]
    fn fence_closes_only_with_the_same_marker() {
        assert_eq!(strip_fences("```\na\n~~~\nb\n```\nc"), "\n\n\n\n\nc");
    }

    #[test]
    fn title_from_frontmatter_first_h1_or_name() {
        assert_eq!(
            title("---\ntitle: \"Dal frontmatter\"\n---\n# H1", "f"),
            "Dal frontmatter"
        );
        assert_eq!(title("testo\n# Il titolo #wip\n# Altro", "f"), "Il titolo");
        assert_eq!(title("## solo H2", "nome-file"), "nome-file");
        assert_eq!(title("```\n# nel codice\n```\n", "nome"), "nome");
        assert_eq!(title("# `tool` e altro", "x"), "`tool` e altro");
    }

    #[test]
    fn heading_edge_cases() {
        assert_eq!(heading_text("Titolo ##"), "Titolo");
        assert_eq!(heading_text("C#"), "C#");
        assert_eq!(removing_tags("C# guide"), "C# guide");
        assert_eq!(removing_tags("Issue #12"), "Issue #12");
        assert_eq!(removing_tags("Piano #wip di"), "Piano di");
        assert_eq!(title("# #solo-tag", "nome"), "nome");
    }

    #[test]
    fn frontmatter_tags_in_every_form() {
        assert_eq!(tags("---\ntags: [a, b]\n---\n"), vec!["a", "b"]);
        assert_eq!(tags("---\ntags: a, #b\n---\n"), vec!["a", "b"]);
        assert_eq!(
            tags("---\ntags:\n  - uno\n  - \"due\"\nalt: x\n---\n#Uno #tre"),
            vec!["uno", "due", "tre"]
        );
    }

    #[test]
    fn no_spurious_tags_from_links_and_html() {
        assert!(tags("[x](#ancora) <a href=\"#id\"> &#123; [[Nota#Sezione]]").is_empty());
    }
}
