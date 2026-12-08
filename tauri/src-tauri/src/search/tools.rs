//! T18d: `cortex_search` and `cortex_read`, the knowledge tools of Cortex's own MCP server.
//!
//! - **Backed natively**: `cortex_search` queries the T18c index; `cortex_read` reads the item with the
//!   same readers the index and the Knowledge tabs use (the scanner's rules for notes and files,
//!   `knowledge::read` for memories, chats and Sessions). No filesystem goes through MCP.
//! - **Scoped**: every call names the areas the caller may see (a bot: its enabled areas; an Ask chat:
//!   its area). An area outside them is refused with an English error; an item outside them is not
//!   found. MCP servers are live sources: never searchable or readable here.
//! - **Citations**: every hit and every read carries a stable reference with a line range, the `cite`
//!   string `cortex:<AREA-ID>/<item ref, percent-encoded>#L<from>-<to>`. An Ask answer links to it
//!   (`[1](cortex:…)`); the UI opens the item at those lines.
//! - **Logged** by the caller like other MCP calls, with only the query length and the result count
//!   ([`CallStat`]).

use super::sources::{self, Area, PathNow};
use super::{IndexState, KnowledgeIndex, SearchGroup, SearchQuery};
use crate::error::CortexError;
use serde_json::{json, Value};
use std::time::Duration;

pub const SEARCH: &str = "cortex_search";
pub const READ: &str = "cortex_read";
/// `limit` of `cortex_search`: default and maximum.
pub const DEFAULT_LIMIT: u32 = 10;
pub const MAX_LIMIT: u32 = 50;
/// A `cortex_read` returns at most this many lines and bytes (the rest with `fromLine`).
pub const READ_MAX_LINES: usize = 400;
pub const READ_MAX_BYTES: usize = 48 * 1024;
/// A query longer than this is refused.
const MAX_QUERY: usize = 500;
/// How long a search waits for queued index work (the caller's own chat, a just-saved note).
const INDEX_WAIT: Duration = Duration::from_secs(5);
pub const CITE_PREFIX: &str = "cortex:";

/// An area as the tools name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaName {
    /// Uppercase UUID.
    pub id: String,
    pub name: String,
}

/// Who may see what.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    /// Every area Cortex knows (to tell «unknown» from «outside your scope»).
    pub known: Vec<AreaName>,
    /// The areas the caller may see (uppercase ids).
    pub enabled: Vec<String>,
}

impl Scope {
    fn name(&self, id: &str) -> String {
        self.known
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case(id))
            .map(|a| a.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    fn allows(&self, id: &str) -> bool {
        self.enabled.iter().any(|e| e.eq_ignore_ascii_case(id))
    }

    /// An area named by the caller (id or name): `Err` if unknown or outside the scope.
    fn area(&self, wanted: &str) -> Result<String, String> {
        let a = self
            .known
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case(wanted))
            .or_else(|| {
                self.known
                    .iter()
                    .find(|a| a.name.eq_ignore_ascii_case(wanted))
            })
            .ok_or_else(|| format!("Unknown area: {wanted}."))?;
        if !self.allows(&a.id) {
            return Err(refused(&a.name));
        }
        Ok(a.id.to_uppercase())
    }
}

fn refused(name: &str) -> String {
    format!(
        "Refused: the area “{name}” is outside your scope. cortex_search and cortex_read see only the areas enabled for you."
    )
}

const LIVE_SOURCE: &str =
    "MCP servers are live sources: they cannot be searched or read through cortex_search and cortex_read.";

/// What the call log keeps of a knowledge call: never the query or the text, only sizes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallStat {
    pub tool: String,
    /// The area searched or read (`None`: several).
    pub area: Option<String>,
    pub query_length: Option<u32>,
    pub results: Option<u32>,
}

/// The two tools as `tools/list` shows them.
pub fn tool_defs() -> Vec<Value> {
    let str_ = |d: &str| json!({ "type": "string", "description": d });
    let int_ = |d: &str| json!({ "type": "integer", "description": d });
    vec![
        json!({
            "name": SEARCH,
            "description": "Full-text search over the knowledge of your areas: notes and files, bot memories, chat and Session history. Returns items with a snippet, the matching line and a `cite` reference. Only your enabled areas; MCP servers are not searchable here.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": str_("words to look for"),
                    "group": str_("optional: notes, memories or history"),
                    "limit": int_("at most this many results (1-50, default 10)"),
                    "projectID": str_("optional: one area id (default: all your areas)")
                },
                "required": ["query"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": READ,
            "description": "Reads one knowledge item of your areas, with numbered lines and a `cite` reference for the lines returned. Pass `ref` (a `cite` or an item ref from cortex_search) or `group` with `id`/`path`; optional `fromLine`/`toLine`. Long items come in parts (at most 400 lines).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ref": str_("a cite (cortex:…) or an item ref (file:…, memory:…, chat:…, session:…)"),
                    "group": str_("with id/path: notes, memories or history"),
                    "id": str_("with group: a memory, chat or Session id"),
                    "path": str_("a note or file path inside the area"),
                    "projectID": str_("the area id (needed only for a plain ref in more than one area)"),
                    "fromLine": int_("first line, 1-based"),
                    "toLine": int_("last line, inclusive")
                }
            },
            "annotations": { "readOnlyHint": true }
        }),
    ]
}

/* ---------- Citations ---------- */

/// A parsed `cite`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cite {
    pub area: String,
    pub item_ref: String,
    pub lines: Option<(u32, u32)>,
}

fn keep(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/' | b':')
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if keep(b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `cortex:<AREA>/<ref>#L<from>-<to>`: no spaces, quotes or parentheses, so it fits a Markdown link.
pub fn cite(area: &str, item_ref: &str, from: u32, to: u32) -> String {
    format!(
        "{CITE_PREFIX}{}/{}#L{from}-{}",
        area.to_uppercase(),
        encode(item_ref),
        to.max(from)
    )
}

pub fn parse_cite(s: &str) -> Option<Cite> {
    let rest = s.trim().strip_prefix(CITE_PREFIX)?;
    let (main, frag) = match rest.split_once('#') {
        Some((m, f)) => (m, Some(f)),
        None => (rest, None),
    };
    let (area, enc) = main.split_once('/')?;
    if !crate::chat::model::is_uuid(area) {
        return None;
    }
    let item_ref = decode(enc)?;
    if item_ref.is_empty() {
        return None;
    }
    let lines = frag.and_then(|f| {
        let f = f.strip_prefix('L')?;
        let (a, b) = f.split_once('-').unwrap_or((f, f));
        let a: u32 = a.parse().ok()?;
        let b: u32 = b.trim_start_matches('L').parse().ok()?;
        (a >= 1).then_some((a, b.max(a)))
    });
    Some(Cite {
        area: area.to_uppercase(),
        item_ref,
        lines,
    })
}

/* ---------- Arguments ---------- */

fn arg<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| args.get(*n).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn num(args: &Value, names: &[&str]) -> Result<Option<u64>, String> {
    for n in names {
        match args.get(*n) {
            None | Some(Value::Null) => continue,
            Some(Value::Number(x)) => {
                return x
                    .as_u64()
                    .or_else(|| x.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
                    .map(Some)
                    .ok_or_else(|| format!("“{}” must be a positive number.", names[0]));
            }
            Some(Value::String(s)) if s.trim().is_empty() => continue,
            Some(Value::String(s)) => {
                return s
                    .trim()
                    .parse()
                    .map(Some)
                    .map_err(|_| format!("“{}” must be a positive number.", names[0]))
            }
            Some(_) => return Err(format!("“{}” must be a positive number.", names[0])),
        }
    }
    Ok(None)
}

const AREA_ARG: [&str; 5] = ["projectID", "projectId", "project_id", "areaID", "area"];

fn group_of(s: &str) -> Result<SearchGroup, String> {
    match s.trim().to_lowercase().as_str() {
        "notes" | "note" | "files" | "file" | "notes & files" | "notes and files" => {
            Ok(SearchGroup::Notes)
        }
        "memories" | "memory" | "bot memories" => Ok(SearchGroup::Memories),
        "history" | "chats" | "chat" | "sessions" | "session" => Ok(SearchGroup::History),
        "mcp" | "mcp servers" | "mcp_servers" => Err(LIVE_SOURCE.into()),
        other => Err(format!(
            "Unknown group “{other}”: use notes, memories or history."
        )),
    }
}

fn group_name(g: SearchGroup) -> &'static str {
    match g {
        SearchGroup::Notes => "notes",
        SearchGroup::Memories => "memories",
        SearchGroup::History => "history",
    }
}

/* ---------- The call ---------- */

/// Runs `cortex_search` or `cortex_read`. The text result (JSON) or an English error, and what the
/// call log keeps.
pub fn call(
    index: &KnowledgeIndex,
    scope: &Scope,
    tool: &str,
    args: &Value,
) -> (Result<String, String>, CallStat) {
    let mut stat = CallStat {
        tool: tool.to_string(),
        ..Default::default()
    };
    let out = match tool {
        SEARCH => search(index, scope, args, &mut stat),
        READ => read(index, scope, args, &mut stat),
        _ => Err(format!("Unknown tool: {tool}")),
    };
    (out, stat)
}

fn ensure_ready(index: &KnowledgeIndex) {
    if !index.started() {
        index.start(Duration::ZERO);
    }
    // Bot memories have no watcher: their stamps are compared before a search (as the search UI does).
    index.touch_memories();
    index.wait_idle(INDEX_WAIT);
}

fn search(
    index: &KnowledgeIndex,
    scope: &Scope,
    args: &Value,
    stat: &mut CallStat,
) -> Result<String, String> {
    let query = arg(args, &["query", "q"]).ok_or("The argument “query” is missing.")?;
    stat.query_length = Some(query.chars().count() as u32);
    if query.chars().count() > MAX_QUERY {
        return Err(format!(
            "The query is too long: at most {MAX_QUERY} characters."
        ));
    }
    let group = arg(args, &["group"]).map(group_of).transpose()?;
    let limit = num(args, &["limit"])?
        .unwrap_or(DEFAULT_LIMIT as u64)
        .clamp(1, MAX_LIMIT as u64) as u32;
    let areas: Vec<String> = match arg(args, &AREA_ARG) {
        Some(a) => {
            let id = scope.area(a)?;
            stat.area = Some(id.clone());
            vec![id]
        }
        None => {
            if scope.enabled.is_empty() {
                return Err("No area is enabled for you: there is no knowledge to search.".into());
            }
            if scope.enabled.len() == 1 {
                stat.area = Some(scope.enabled[0].to_uppercase());
            }
            scope.enabled.iter().map(|a| a.to_uppercase()).collect()
        }
    };
    ensure_ready(index);
    let res = index
        .search(&SearchQuery {
            query: query.to_string(),
            areas: Some(areas.clone()),
            groups: group.map(|g| vec![g]),
            limit: Some(limit),
        })
        .map_err(|e| e.message().to_string())?;
    // Belt and braces: nothing outside the scope, whatever the index returns.
    let hits: Vec<Value> = res
        .hits
        .iter()
        .filter(|h| scope.allows(&h.area_id))
        .map(|h| {
            let line = h.line.unwrap_or(1);
            let snippet: String = h
                .snippet
                .iter()
                .map(|p| {
                    if p.is_match {
                        format!("«{}»", p.text)
                    } else {
                        p.text.clone()
                    }
                })
                .collect();
            json!({
                "areaID": h.area_id,
                "area": scope.name(&h.area_id),
                "group": group_name(h.group),
                "kind": h.kind,
                "ref": h.item_ref,
                "title": h.title,
                // T21d: a note's title is its own; where it is goes alongside.
                "path": h.item_ref.strip_prefix("file:"),
                "line": h.line,
                "snippet": snippet.trim(),
                "cite": cite(&h.area_id, &h.item_ref, line, line),
            })
        })
        .collect();
    stat.results = Some(hits.len() as u32);
    let mut out = json!({
        "query": query,
        "areas": areas.iter().map(|a| json!({ "id": a, "name": scope.name(a) })).collect::<Vec<_>>(),
        "hits": hits,
        "truncated": res.truncated,
    });
    match hits_note(res.status.state) {
        Some(n) => out["note"] = json!(n),
        None if out["hits"].as_array().is_some_and(|h| h.is_empty()) => {
            out["note"] = json!("Nothing found: try other words, or fewer of them.")
        }
        None => {}
    }
    Ok(serde_json::to_string_pretty(&out).unwrap_or_default())
}

fn hits_note(state: IndexState) -> Option<&'static str> {
    match state {
        IndexState::Waiting | IndexState::Indexing => {
            Some("The index is still being built: results may be incomplete.")
        }
        IndexState::Cancelled => Some("The index build was stopped: results may be incomplete."),
        IndexState::Failed => Some("The index could not be built: results may be incomplete."),
        IndexState::Ready => None,
    }
}

/// What `cortex_read` was asked to read.
struct Target {
    area: Option<String>,
    item_ref: String,
    lines: Option<(u32, u32)>,
}

fn target(args: &Value) -> Result<Target, String> {
    let area = arg(args, &AREA_ARG).map(str::to_string);
    if let Some(r) = arg(args, &["ref", "cite", "itemRef"]) {
        if r.starts_with(CITE_PREFIX) {
            let c = parse_cite(r).ok_or("Invalid cite reference.")?;
            return Ok(Target {
                area: Some(c.area),
                item_ref: c.item_ref,
                lines: c.lines,
            });
        }
        return Ok(Target {
            area,
            item_ref: r.to_string(),
            lines: None,
        });
    }
    if let Some(p) = arg(args, &["path"]) {
        return Ok(Target {
            area,
            item_ref: sources::file_ref(p.trim_start_matches("./")),
            lines: None,
        });
    }
    let id = arg(args, &["id"]).ok_or("Pass “ref”, or “group” with “id” or “path”.")?;
    let item_ref = if id.contains(':') {
        id.to_string()
    } else {
        match arg(args, &["group"]).map(group_of).transpose()? {
            Some(SearchGroup::Notes) => sources::file_ref(id),
            Some(SearchGroup::Memories) => {
                return Err(
                    "A memory id is “<bot id>:<file>” (e.g. memory:<bot id>:SOUL.md).".into(),
                )
            }
            // A history id is a chat or a Session: both are tried.
            Some(SearchGroup::History) => format!("history:{id}"),
            None => return Err("Pass “group” with “id”.".into()),
        }
    };
    Ok(Target {
        area,
        item_ref,
        lines: None,
    })
}

/// An item's text and title.
struct Item {
    title: String,
    kind: &'static str,
    text: String,
}

enum Miss {
    /// Not in this area: try the next one.
    NotHere,
    Fail(String),
}

fn read_in(index: &KnowledgeIndex, area: &str, item_ref: &str) -> Result<(String, Item), Miss> {
    if let Some(id) = item_ref.strip_prefix("history:") {
        return read_in(index, area, &format!("chat:{id}"))
            .or_else(|_| read_in(index, area, &format!("session:{id}")));
    }
    let host = index.host();
    if let Some(rel) = item_ref.strip_prefix("file:") {
        let a: Area = host
            .areas()
            .into_iter()
            .find(|a| a.id.eq_ignore_ascii_case(area))
            .ok_or(Miss::NotHere)?;
        if a.missing {
            return Err(Miss::NotHere);
        }
        return match sources::file_candidate(&a, rel, index.excluded()) {
            PathNow::File(c) => {
                let sources::Source::File(path) = &c.source else {
                    return Err(Miss::NotHere);
                };
                let text = sources::read_text_file(path).ok_or_else(|| {
                    Miss::Fail(format!(
                        "{rel} cannot be read as text (binary, or larger than 2 MB)."
                    ))
                })?;
                Ok((
                    item_ref.to_string(),
                    Item {
                        title: c.title.clone(),
                        kind: c.kind,
                        text,
                    },
                ))
            }
            PathNow::Gone | PathNow::Folder => Err(Miss::NotHere),
        };
    }
    match crate::knowledge::read(host.knowledge(), area, item_ref) {
        Ok(doc) => Ok((
            doc.item_ref.clone(),
            Item {
                title: doc.title,
                kind: match doc.kind {
                    crate::knowledge::ItemKind::Memory => "memory",
                    crate::knowledge::ItemKind::Chat => "chat",
                    crate::knowledge::ItemKind::Session => "session",
                },
                text: doc.text,
            },
        )),
        Err(CortexError::NotFound(_)) => Err(Miss::NotHere),
        Err(e) => Err(Miss::Fail(e.message().to_string())),
    }
}

fn read(
    index: &KnowledgeIndex,
    scope: &Scope,
    args: &Value,
    stat: &mut CallStat,
) -> Result<String, String> {
    let t = target(args)?;
    if t.item_ref.len() > 1024 || t.item_ref.contains('\0') {
        return Err("Invalid knowledge reference.".into());
    }
    let kind = t.item_ref.split(':').next().unwrap_or("");
    match kind {
        "file" | "memory" | "chat" | "session" | "history" => {}
        "mcp" => return Err(LIVE_SOURCE.into()),
        _ => {
            return Err(
                "Invalid knowledge reference: use a cite, or file:, memory:, chat: or session:."
                    .into(),
            )
        }
    }
    let areas: Vec<String> = match &t.area {
        Some(a) => vec![scope.area(a)?],
        None if scope.enabled.is_empty() => {
            return Err("No area is enabled for you: there is no knowledge to read.".into())
        }
        None => scope.enabled.iter().map(|a| a.to_uppercase()).collect(),
    };
    let mut found = None;
    for a in &areas {
        match read_in(index, a, &t.item_ref) {
            Ok(x) => {
                found = Some((a.clone(), x));
                break;
            }
            Err(Miss::NotHere) => continue,
            Err(Miss::Fail(e)) => return Err(e),
        }
    }
    let Some((area, (item_ref, item))) = found else {
        return Err(format!(
            "Not found in the knowledge of your areas: {}.",
            t.item_ref
        ));
    };
    stat.area = Some(area.clone());
    let lines: Vec<&str> = item.text.split('\n').collect();
    let total = if item.text.ends_with('\n') {
        lines.len() - 1
    } else {
        lines.len()
    }
    .max(1);
    let want_from = num(args, &["fromLine", "from", "startLine"])?
        .map(|n| n as u32)
        .or(t.lines.map(|l| l.0))
        .unwrap_or(1)
        .max(1);
    let want_to = num(args, &["toLine", "to", "endLine"])?
        .map(|n| n as u32)
        .or(t.lines.map(|l| l.1));
    if want_from as usize > total {
        return Err(format!(
            "{} has only {total} lines.",
            if item.title.is_empty() {
                &item_ref
            } else {
                &item.title
            }
        ));
    }
    let last = want_to
        .map(|t| (t.max(want_from) as usize).min(total))
        .unwrap_or(total);
    let mut text = String::new();
    let mut to = want_from as usize - 1;
    for (i, l) in lines
        .iter()
        .enumerate()
        .take(last)
        .skip(want_from as usize - 1)
    {
        let row = format!("{:>5}\t{l}\n", i + 1);
        if to + 1 - want_from as usize >= READ_MAX_LINES
            || (text.len() + row.len() > READ_MAX_BYTES && to >= want_from as usize)
        {
            break;
        }
        text.push_str(&row);
        to = i + 1;
    }
    let to = to.max(want_from as usize) as u32;
    let truncated = (to as usize) < last;
    stat.results = Some(1);
    let mut out = json!({
        "areaID": area,
        "area": scope.name(&area),
        "ref": item_ref,
        "kind": item.kind,
        "title": item.title,
        "fromLine": want_from,
        "toLine": to,
        "totalLines": total,
        "truncated": truncated,
        "cite": cite(&area, &item_ref, want_from, to),
        "text": text,
    });
    if truncated {
        out["nextFromLine"] = json!(to + 1);
    }
    Ok(serde_json::to_string_pretty(&out).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cites_round_trip() {
        let area = "AAAAAAAA-0000-4000-8000-0000000000A1";
        let c = cite(area, "file:notes/My plan (v2).md", 3, 8);
        assert!(!c.contains(' ') && !c.contains('(') && !c.contains(')'));
        assert_eq!(
            parse_cite(&c),
            Some(Cite {
                area: area.into(),
                item_ref: "file:notes/My plan (v2).md".into(),
                lines: Some((3, 8)),
            })
        );
        let u = cite(area, "file:città/è.md", 1, 1);
        assert_eq!(parse_cite(&u).unwrap().item_ref, "file:città/è.md");
        assert_eq!(
            parse_cite(&format!("cortex:{area}/memory:B:SOUL.md"))
                .unwrap()
                .lines,
            None
        );
        assert!(parse_cite("cortex:not-a-uuid/file:a.md").is_none());
        assert!(parse_cite("https://x/y").is_none());
    }

    #[test]
    fn groups() {
        assert_eq!(group_of("Notes"), Ok(SearchGroup::Notes));
        assert_eq!(group_of("chats"), Ok(SearchGroup::History));
        assert_eq!(group_of("mcp"), Err(LIVE_SOURCE.into()));
        assert!(group_of("web").is_err());
    }
}
