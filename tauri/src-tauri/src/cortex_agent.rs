//! T23b: talk to Cortex (`docs/impl/T23-talk-to-cortex.md` §3, improvement I23 second half, the first
//! page of I13 step 5 «Cortex brain»).
//!
//! **Where.** A message whose first word is `@cortex` in an area or bot chat (never Ask) is routed here
//! instead of to the chat's agent ([`is_cortex_message`]); the «Cortex» chat (`<data>/cortex/chats/`)
//! sends every message here. The chat store runs the turn on its usual stream path (see
//! `ChatStore::send_by`): a one-shot turn for `@cortex` (a new Claude session each time, the chat
//! agent's session untouched), a continuing one for the Cortex chat.
//!
//! **Who.** Claude headless with no built-in tool (`--tools ""`), only the `cortex` MCP server
//! (`--mcp-config`, `--strict-mcp-config`, `--allowedTools mcp__cortex`), in `<data>/cortex/` (`0700`),
//! with a fixed English system prompt ([`system_prompt`]) and a context line.
//!
//! **What.** [`CortexServer`] is the turn's `McpHandler`: it serves only [`TOOLS`] (pin, unpin, open,
//! create a note, plus the status and knowledge tools to resolve names), scoped to the areas where
//! «Cortex may act here» is on and the folder exists. Names are resolved here, in Rust
//! ([`resolve_note`], [`resolve_named`]): one match acts, several return `{"ambiguous": […]}` and act on
//! nothing, none says so. The actions go through the UI's own backend ([`CortexHost`]: T23a's pin
//! store, `create_note`, the `cortex-open` event), every action and undo is appended to
//! `<data>/cortex/actions.jsonl` ([`ActionLog`]) and can be undone ([`Cortex::undo`]).

use crate::bots::mcp::{self, HostProject, McpHandler, TurnServer};
use crate::chat::model::ChatMode;
use crate::chat::runner::{safe_prompt, USER_SETTING_SOURCES};
use crate::chat::store::{ProjectRef, TurnPlan, TurnPlanRequest, TurnPlanner};
use crate::error::{CortexError, CortexResult};
use crate::platform::fs_safety;
use crate::search::tools::{self as knowledge_tools, AreaName, Scope};
use crate::search::KnowledgeIndex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The UI's place id of the Cortex chat (like `bot:<UUID>` for a bot).
pub const PLACE: &str = "cortex";
/// The owner id of the Cortex chat's conversations (a fixed UUID, as chat files expect one).
pub const OWNER: &str = "C0C7E400-0000-4000-8000-00000000C07E";
/// `<data>/cortex/`: Cortex's working folder, its chats and its action log.
pub const HOME_DIR: &str = "cortex";
pub const CHATS_DIR: &str = "chats";
pub const ACTIONS_FILE: &str = "actions.jsonl";
/// `Message.via` of what Cortex said or was told in a chat (Swift ignores the field).
pub const VIA: &str = "cortex";
/// The only `--allowedTools` entry of a Cortex turn: the tools of the `cortex` server.
pub const ALLOWED: &str = "mcp__cortex";

pub const PIN: &str = "cortex_pin_note";
pub const UNPIN: &str = "cortex_unpin_note";
pub const OPEN: &str = "cortex_open";
pub const CREATE: &str = "cortex_create_note";
pub const LIST: &str = "cortex_list_projects";
pub const STATUS: &str = "cortex_project_status";
/// Every tool Cortex's handler serves, and nothing else.
pub const TOOLS: [&str; 8] = [
    PIN,
    UNPIN,
    OPEN,
    CREATE,
    LIST,
    STATUS,
    knowledge_tools::SEARCH,
    knowledge_tools::READ,
];
/// File names the engines load as instructions (Claude Code, Codex, Gemini, Qwen): Cortex never
/// creates a note with one of them.
pub const AGENT_INSTRUCTION_FILES: [&str; 6] = [
    "CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
    "AGENTS.override.md",
    "GEMINI.md",
    "QWEN.md",
];

/// `name` is one the engines load as instructions ([`AGENT_INSTRUCTION_FILES`]), compared as a
/// case-insensitive file system does.
pub fn is_agent_instruction_file(name: &str) -> bool {
    let folded = fold_name(name);
    AGENT_INSTRUCTION_FILES
        .iter()
        .any(|n| fold_name(n) == folded)
}

/// A name as a case-insensitive file system compares it (APFS folds `ſ` to `s` and the Kelvin sign
/// to `k`, beyond the usual lower case).
fn fold_name(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{17F}' => 's',
            '\u{212A}' => 'k',
            c => c,
        })
        .collect()
}

/// The first hidden segment of `folder` once its deepest existing part is resolved (symlinks
/// followed) relative to the resolved `root`. `None`: none, or the folder does not resolve inside the
/// root (`ensure_dir` refuses that one).
fn resolved_hidden_segment(root: &Path, folder: &str) -> Option<String> {
    if folder.is_empty() {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let mut probe = root.join(folder);
    while std::fs::symlink_metadata(&probe).is_err() {
        if !probe.pop() || probe == root {
            return None;
        }
    }
    let real = probe.canonicalize().ok()?;
    let rel = real.strip_prefix(&root).ok()?;
    rel.components()
        .filter_map(|c| c.as_os_str().to_str())
        .find(|s| s.starts_with('.'))
        .map(String::from)
}
/// At most this many choices in an `ambiguous` answer.
pub const MAX_CHOICES: usize = 8;
/// The area panes `cortex_open` can show: the UI's pane id and its name.
pub const PANES: [(&str, &str); 4] = [
    ("chat", "Chat"),
    ("terminal", "Terminal"),
    ("files", "Knowledge"),
    ("agents", "Agents"),
];

/* ---------- Routing ---------- */

/// The message's first word is `@cortex` (any case; a trailing `,` `:` or `;` allowed). An address
/// like `email@cortex.it` or an `@cortex` later in the text is not.
pub fn is_cortex_message(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or("");
    first
        .trim_end_matches([',', ':', ';'])
        .eq_ignore_ascii_case("@cortex")
}

/// The request without its leading `@cortex`.
pub fn without_mention(text: &str) -> String {
    if !is_cortex_message(text) {
        return text.trim().to_string();
    }
    let t = text.trim_start();
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    t[end..].trim().to_string()
}

/// `<data>/cortex/`.
pub fn home(data_dir: &Path) -> PathBuf {
    data_dir.join(HOME_DIR)
}

/// `<data>/cortex/` if it is a real folder (not a symbolic link, review L2), else `None`.
fn real_home(data_dir: &Path) -> Option<PathBuf> {
    let d = home(data_dir);
    crate::chat::attachments::real_folders(data_dir, &d).then_some(d)
}

fn linked_home() -> CortexError {
    CortexError::Conflict(
        "The Cortex folder in the data folder is a symbolic link: Cortex does not read or write through it.".into(),
    )
}

/// `<data>/cortex/`, created `0700` if missing. A symbolic link there is refused, never followed
/// (no `chmod` of its target).
pub fn ensure_home(data_dir: &Path) -> CortexResult<PathBuf> {
    let d = home(data_dir);
    if crate::chat::attachments::is_symlink(&d) {
        return Err(linked_home());
    }
    std::fs::create_dir_all(&d).map_err(|e| CortexError::io("Cortex folder", &e))?;
    let d = real_home(data_dir).ok_or_else(linked_home)?;
    fs_safety::make_private_dir(&d).map_err(|e| CortexError::io("Cortex folder", &e))?;
    Ok(d)
}

/* ---------- Note templates (one source with the UI) ---------- */

/// A note template as `src/themes/note-templates.json` defines it (the UI imports the same file).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub hint: String,
    pub look: String,
    pub title: String,
    pub body: String,
}

const TEMPLATES_JSON: &str = include_str!("../../src/themes/note-templates.json");

pub fn templates() -> Vec<Template> {
    serde_json::from_str(TEMPLATES_JSON).unwrap_or_default()
}

/// A template's body with `{{space}}` (the area's name) and `{{today}}` filled, as the UI does.
pub fn render(body: &str, space: &str, today: &str) -> String {
    // One pass, like the UI: a value that contains a placeholder is taken literally.
    let mut out = String::with_capacity(body.len() + space.len() + today.len());
    let mut rest = body;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(t) = tail.strip_prefix("{{space}}") {
            out.push_str(space);
            rest = t;
        } else if let Some(t) = tail.strip_prefix("{{today}}") {
            out.push_str(today);
            rest = t;
        } else {
            out.push_str("{{");
            rest = &tail[2..];
        }
    }
    out.push_str(rest);
    out
}

/// «8 December 2026», as the UI's `todayLabel` writes it.
pub fn today_label(d: chrono::NaiveDate) -> String {
    d.format("%-d %B %Y").to_string()
}

/// The body of a note Cortex creates: the template's with its first heading set to the title, or
/// just the title.
pub fn note_body(template: Option<&Template>, title: &str, space: &str, today: &str) -> String {
    let Some(t) = template else {
        return format!("# {title}\n");
    };
    let body = render(&t.body, space, today);
    let mut done = false;
    let lines: Vec<String> = body
        .split('\n')
        .map(|l| {
            if !done && l.starts_with("# ") {
                done = true;
                format!("# {title}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if done {
        lines.join("\n")
    } else {
        format!("# {title}\n\n{body}")
    }
}

/* ---------- Names ---------- */

/// A name as matched: lower case, accents folded, `-`, `_`, `.` and spaces alike.
pub fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            let f = crate::sessions::worktree::fold(c);
            if !f.is_empty() {
                out.push_str(f);
            } else if c.is_alphanumeric() {
                out.push(c);
            } else {
                out.push(' ');
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One of the matches offered when a name is ambiguous.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub path: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved<T> {
    One(T),
    Many(Vec<T>),
    None,
}

/// A file of an area: its relative path and the note's title, if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaFile {
    pub path: String,
    pub title: Option<String>,
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

fn choice(f: &AreaFile) -> Choice {
    Choice {
        path: f.path.clone(),
        title: f
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| stem(&f.path).to_string()),
    }
}

fn settle(mut found: Vec<Choice>) -> Resolved<Choice> {
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(c.path.clone()));
    match found.len() {
        0 => Resolved::None,
        1 => Resolved::One(found.remove(0)),
        _ => {
            found.truncate(MAX_CHOICES);
            Resolved::Many(found)
        }
    }
}

/// A note by the name the user gave, in order: the exact relative path (with or without `.md`); else
/// the file name without extension or the title, case- and accent-insensitive; else the search
/// index's title hits (`(path, title)`, already of this area). The first step with a match decides.
pub fn resolve_note(files: &[AreaFile], title_hits: &[Choice], query: &str) -> Resolved<Choice> {
    let q = query.trim();
    if q.is_empty() {
        return Resolved::None;
    }
    if let Some(p) = crate::areas_file::clean_pin_path(q) {
        let md = format!("{p}.md");
        let exact: Vec<Choice> = files
            .iter()
            .filter(|f| f.path == p || f.path == md)
            .map(choice)
            .collect();
        if !exact.is_empty() {
            return settle(exact);
        }
    }
    let fq = fold(q);
    if fq.is_empty() {
        return Resolved::None;
    }
    let named: Vec<Choice> = files
        .iter()
        .filter(|f| fold(stem(&f.path)) == fq || f.title.as_deref().is_some_and(|t| fold(t) == fq))
        .map(choice)
        .collect();
    if !named.is_empty() {
        return settle(named);
    }
    settle(title_hits.to_vec())
}

/// An area, bot or pipeline by id (any case) or by name (case- and accent-insensitive).
pub fn resolve_named<'a, T>(
    items: &'a [T],
    query: &str,
    id: impl Fn(&T) -> &str,
    name: impl Fn(&T) -> &str,
) -> Resolved<&'a T> {
    let q = query.trim();
    if q.is_empty() {
        return Resolved::None;
    }
    if let Some(x) = items.iter().find(|x| id(x).eq_ignore_ascii_case(q)) {
        return Resolved::One(x);
    }
    let fq = fold(q);
    let mut found: Vec<&T> = items.iter().filter(|x| fold(name(x)) == fq).collect();
    match found.len() {
        0 => Resolved::None,
        1 => Resolved::One(found.remove(0)),
        _ => {
            found.truncate(MAX_CHOICES);
            Resolved::Many(found)
        }
    }
}

/* ---------- The action log ---------- */

/// One line of `<data>/cortex/actions.jsonl`. An action is appended when done (or proposed, for a
/// note waiting for its confirmation), and again, whole, when it changes: confirmed, cancelled or
/// undone (`undoneAt`). The last line of an id is its state. Never rewritten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionLine {
    pub id: String,
    pub at: String,
    pub chat_id: String,
    pub tool: String,
    pub args: Value,
    /// `status` (`done`, `pending`, `cancelled`), `text`, `projectId`, and what Undo needs (`path`,
    /// `index`, `hash`, `open`).
    pub result: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<String>,
}

/// An action as the UI shows it (the transcript line and the toast).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    pub id: String,
    pub chat_id: String,
    pub tool: String,
    pub at: String,
    /// `done`, `undone`, `pending` (a note waiting for Create or Cancel) or `cancelled`.
    pub state: String,
    pub text: String,
    pub undoable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<CortexOpen>,
}

/// The `cortex-open` event: where the UI goes (its quick switcher's code does the navigation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CortexOpen {
    pub action_id: String,
    /// `area`, `note`, `pane`, `pipeline` or `bot`.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<String>,
}

pub fn now_ms() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn rstr<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(|x| x.as_str())
}

impl ActionLine {
    pub fn status(&self) -> &str {
        rstr(&self.result, "status").unwrap_or("done")
    }

    pub fn view(&self) -> ActionView {
        let state = if self.undone_at.is_some() {
            "undone"
        } else {
            self.status()
        };
        ActionView {
            id: self.id.clone(),
            chat_id: self.chat_id.clone(),
            tool: self.tool.clone(),
            at: self.at.clone(),
            state: state.to_string(),
            text: rstr(&self.result, "text").unwrap_or("").to_string(),
            undoable: state == "done",
            project_id: rstr(&self.result, "projectId").map(String::from),
            path: rstr(&self.result, "path").map(String::from),
            open: self
                .result
                .get("open")
                .and_then(|o| serde_json::from_value(o.clone()).ok()),
        }
    }
}

/// `<data>/cortex/actions.jsonl`: append-only, one JSON object per line. With a read-only data
/// folder (the write gate closed) the lines are kept in memory for this launch, never written.
pub struct ActionLog {
    data_dir: PathBuf,
    lock: Mutex<()>,
    memory: Mutex<Vec<ActionLine>>,
}

impl ActionLog {
    pub fn new(data_dir: &Path) -> Self {
        ActionLog {
            data_dir: data_dir.to_path_buf(),
            lock: Mutex::new(()),
            memory: Mutex::new(vec![]),
        }
    }

    pub fn path(&self) -> PathBuf {
        home(&self.data_dir).join(ACTIONS_FILE)
    }

    /// `persist`: the data folder may be written (else the line stays in memory).
    pub fn append(&self, line: &ActionLine, persist: bool) -> CortexResult<()> {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if !persist {
            self.memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(line.clone());
            return Ok(());
        }
        ensure_home(&self.data_dir)?;
        let mut text = serde_json::to_string(line)
            .map_err(|e| CortexError::InvalidData(format!("Action not written: {e}")))?;
        text.push('\n');
        // Never through a symbolic link at `actions.jsonl` (review L2).
        fs_safety::open_private(
            &self.path(),
            fs_safety::PrivateOpen {
                append: true,
                no_follow: true,
                ..Default::default()
            },
        )
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| CortexError::io(ACTIONS_FILE, &e))
    }

    /// Every readable line, in order (a broken line is skipped), then the ones kept in memory.
    pub fn lines(&self) -> Vec<ActionLine> {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        // Only a real folder and a real file (review L2): a symbolic link is not read.
        let text = real_home(&self.data_dir)
            .map(|h| h.join(ACTIONS_FILE))
            .filter(|p| !crate::chat::attachments::is_symlink(p))
            .and_then(|p| std::fs::read_to_string(p).ok());
        let mut out: Vec<ActionLine> = text
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        out.extend(
            self.memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .cloned(),
        );
        out
    }

    /// The current state of an action: its last line.
    pub fn current(&self, id: &str) -> Option<ActionLine> {
        self.lines()
            .into_iter()
            .rev()
            .find(|l| l.id.eq_ignore_ascii_case(id))
    }

    /// The actions of a chat, oldest first, each in its current state.
    pub fn for_chat(&self, chat_id: &str) -> Vec<ActionLine> {
        let mut order: Vec<String> = vec![];
        let mut last: std::collections::HashMap<String, ActionLine> = Default::default();
        for l in self.lines() {
            if !l.chat_id.eq_ignore_ascii_case(chat_id) {
                continue;
            }
            if !last.contains_key(&l.id) {
                order.push(l.id.clone());
            }
            last.insert(l.id.clone(), l);
        }
        order
            .into_iter()
            .filter_map(|id| last.remove(&id))
            .collect()
    }
}

/* ---------- What the app does for Cortex ---------- */

/// A bot, for `cortex_open` and for the area of a bot's chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotRef {
    pub id: String,
    pub name: String,
    pub enabled_projects: Vec<String>,
}

/// A pipeline of an area (`cortex_open`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineRef {
    pub id: String,
    pub name: String,
}

/// Where the user is (from the UI's saved state): the area open and its open note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiContext {
    pub area_id: Option<String>,
    pub note: Option<String>,
}

/// The app's side: the same backend the UI uses. The tests use a fake one.
pub trait CortexHost: Send + Sync {
    fn data_dir(&self) -> PathBuf;
    fn areas(&self) -> Vec<HostProject>;
    /// The areas where «Cortex may act here» is off (`tauri-areas.json` `cortexOff`).
    fn cortex_off(&self) -> Vec<String>;
    /// The data folder can be written.
    fn writable(&self) -> bool;
    fn files(&self, area: &ProjectRef) -> Vec<AreaFile>;
    /// The search index's hits whose title matches `query`, in this area (notes and files).
    fn title_hits(&self, _area_id: &str, _query: &str) -> Vec<Choice> {
        vec![]
    }
    fn pins(&self, area_id: &str) -> Vec<String>;
    fn pin(&self, area: &ProjectRef, path: &str, index: Option<usize>) -> CortexResult<()>;
    fn unpin(&self, area_id: &str, path: &str) -> CortexResult<()>;
    fn create_note(
        &self,
        area: &ProjectRef,
        dir: &str,
        title: &str,
        body: &str,
    ) -> CortexResult<String>;
    /// Emits `cortex-open`.
    fn open(&self, ev: &CortexOpen);
    /// Emits `cortex-action` (the toast and the transcript line).
    fn action(&self, v: &ActionView);
    fn bots(&self) -> Vec<BotRef>;
    fn pipelines(&self, area: &ProjectRef) -> Vec<PipelineRef>;
    fn project_status(&self, project_id: &str) -> CortexResult<Value>;
    fn knowledge(&self) -> Option<KnowledgeIndex> {
        None
    }
    /// Where Undo moves a note Cortex created (the Trash).
    fn trash_dir(&self) -> Option<PathBuf>;
    fn ui_context(&self) -> UiContext;
}

/* ---------- A turn ---------- */

/// Where a Cortex turn was asked from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// An area chat; `edit`: the chat is in Edit mode (a note is then created without asking).
    Area {
        area_id: String,
        edit: bool,
    },
    Bot {
        bot_id: String,
    },
    /// The Cortex chat.
    Home,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnInfo {
    pub chat_id: String,
    pub origin: Origin,
    pub ui: UiContext,
}

/// The tool error text shown to the model.
type Out = Result<String, String>;

fn arg<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| args.get(*n).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

const P: [&str; 3] = ["projectID", "projectId", "project_id"];

fn compact(v: Value) -> String {
    serde_json::to_string(&v).unwrap_or_default()
}

fn area_ref(p: &HostProject) -> ProjectRef {
    ProjectRef {
        id: p.id.to_uppercase(),
        root_path: p.root_path.clone(),
    }
}

/// Cortex's logic, shared by every turn and by the UI's Undo, Create and Cancel.
pub struct Cortex {
    pub host: Arc<dyn CortexHost>,
    pub log: ActionLog,
    /// One action at a time (a pin and its undo never cross).
    one: Mutex<()>,
}

impl Cortex {
    pub fn new(host: Arc<dyn CortexHost>) -> Arc<Self> {
        let log = ActionLog::new(&host.data_dir());
        Arc::new(Cortex {
            host,
            log,
            one: Mutex::new(()),
        })
    }

    fn is_off(&self, id: &str) -> bool {
        self.host
            .cortex_off()
            .iter()
            .any(|o| o.eq_ignore_ascii_case(id))
    }

    /// The areas Cortex may act in: known, «Cortex may act here» on, folder present.
    pub fn enabled_areas(&self) -> Vec<HostProject> {
        self.host
            .areas()
            .into_iter()
            .filter(|p| !p.missing && !self.is_off(&p.id))
            .collect()
    }

    fn refusal(&self, p: &HostProject) -> Option<String> {
        if self.is_off(&p.id) {
            Some(format!(
                "Refused: Cortex may not act in “{}” (“Cortex may act here” is off for that area).",
                p.name
            ))
        } else if p.missing {
            Some(format!(
                "Refused: the folder of “{}” is missing, so Cortex does not act there.",
                p.name
            ))
        } else {
            None
        }
    }

    /// The area in context: the chat's area, the bot's only enabled area, the area the user has open.
    pub fn context_area(&self, turn: &TurnInfo) -> Option<String> {
        match &turn.origin {
            Origin::Area { area_id, .. } => Some(area_id.to_uppercase()),
            Origin::Bot { bot_id } => {
                let bot = self
                    .host
                    .bots()
                    .into_iter()
                    .find(|b| b.id.eq_ignore_ascii_case(bot_id))?;
                match bot.enabled_projects.as_slice() {
                    [one] => Some(one.to_uppercase()),
                    _ => None,
                }
            }
            Origin::Home => turn.ui.area_id.as_ref().map(|a| a.to_uppercase()),
        }
    }

    fn which_area(&self) -> String {
        let names: Vec<String> = self
            .enabled_areas()
            .iter()
            .map(|p| format!("“{}” ({})", p.name, p.id))
            .collect();
        format!(
            "Which area? There is no area in context: ask the user, then pass projectID. Areas Cortex may act in: {}.",
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        )
    }

    /// An area by id or name, known (any state).
    fn known_area(&self, query: &str) -> Result<HostProject, String> {
        let all = self.host.areas();
        match resolve_named(&all, query, |p| &p.id, |p| &p.name) {
            Resolved::One(p) => Ok(p.clone()),
            Resolved::Many(ps) => Err(format!(
                "Several areas are called “{query}”: {}. Pass the id as projectID.",
                ps.iter()
                    .map(|p| format!("{} ({})", p.name, p.id))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            Resolved::None => Err(format!("Unknown area: {query}.")),
        }
    }

    /// The area a tool acts in: `projectID` (id or name) or the one in context; enabled, or refused.
    pub fn target_area(&self, turn: &TurnInfo, args: &Value) -> Result<HostProject, String> {
        let id = match arg(args, &P) {
            Some(q) => q.to_string(),
            None => self.context_area(turn).ok_or_else(|| self.which_area())?,
        };
        let p = self.known_area(&id)?;
        match self.refusal(&p) {
            Some(why) => Err(why),
            None => Ok(p),
        }
    }

    fn need_writable(&self, what: &str) -> Result<(), String> {
        if self.host.writable() {
            Ok(())
        } else {
            Err(format!("Refused: the data folder is read-only, so {what}."))
        }
    }

    /// A note of the area by name: the path, or the answer to give (ambiguous, none).
    fn note_of(&self, area: &HostProject, query: &str, extra: &[String]) -> Result<Choice, Out> {
        let mut files = self.host.files(&area_ref(area));
        for p in extra {
            if !files.iter().any(|f| &f.path == p) {
                files.push(AreaFile {
                    path: p.clone(),
                    title: None,
                });
            }
        }
        let hits = self.host.title_hits(&area.id, query);
        match resolve_note(&files, &hits, query) {
            Resolved::One(c) => Ok(c),
            Resolved::Many(cs) => Err(Ok(ambiguous(&cs, &format!(
                "Several notes match “{query}” in {}: nothing was done. Ask the user which one, listing them numbered.",
                area.name
            )))),
            Resolved::None => Err(Ok(format!("No note matches “{query}” in {}.", area.name))),
        }
    }

    fn record(&self, line: ActionLine) -> Result<ActionView, String> {
        self.log
            .append(&line, self.host.writable())
            .map_err(|e| e.message().to_string())?;
        let v = line.view();
        self.host.action(&v);
        Ok(v)
    }

    fn new_line(turn: &TurnInfo, tool: &str, args: &Value, result: Value) -> ActionLine {
        ActionLine {
            id: crate::chat::model::new_id(),
            at: now_ms(),
            chat_id: turn.chat_id.to_uppercase(),
            tool: tool.to_string(),
            args: args.clone(),
            result,
            undone_at: None,
        }
    }

    /// A tool call of a Cortex turn.
    pub fn call(&self, turn: &TurnInfo, name: &str, args: &Value) -> Out {
        let _one = self.one.lock().unwrap_or_else(|e| e.into_inner());
        match name {
            LIST => {
                let open = turn.ui.area_id.clone().unwrap_or_default();
                let list: Vec<Value> = self
                    .host
                    .areas()
                    .into_iter()
                    .map(|p| {
                        json!({
                            "id": p.id,
                            "name": p.name,
                            "enabled": !p.missing && !self.is_off(&p.id),
                            "missing": p.missing,
                            "open": p.id.eq_ignore_ascii_case(&open),
                        })
                    })
                    .collect();
                Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
            }
            STATUS => {
                let q = arg(args, &P).ok_or("The argument “projectID” is missing.")?;
                let p = self.known_area(q)?;
                // An area Cortex may not act in keeps its chats and Sessions to itself.
                if let Some(why) = self.refusal(&p) {
                    return Err(why);
                }
                let mut v = self
                    .host
                    .project_status(&p.id)
                    .map_err(|e| e.message().to_string())?;
                if let Some(o) = v.as_object_mut() {
                    o.insert("enabled".into(), json!(true));
                }
                Ok(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            knowledge_tools::SEARCH | knowledge_tools::READ => {
                let index = self
                    .host
                    .knowledge()
                    .ok_or("Knowledge search is not available right now.")?;
                let known: Vec<AreaName> = self
                    .host
                    .areas()
                    .into_iter()
                    .map(|p| AreaName {
                        id: p.id.to_uppercase(),
                        name: p.name,
                    })
                    .collect();
                let scope = Scope {
                    enabled: self
                        .enabled_areas()
                        .into_iter()
                        .map(|p| p.id.to_uppercase())
                        .collect(),
                    known,
                };
                knowledge_tools::call(&index, &scope, name, args).0
            }
            PIN => self.pin_call(turn, args),
            UNPIN => self.unpin_call(turn, args),
            OPEN => self.open_call(turn, args),
            CREATE => self.create_call(turn, args),
            _ => Err(format!(
                "Unknown tool: {name}. Cortex has only {}.",
                TOOLS.join(", ")
            )),
        }
    }

    fn pin_call(&self, turn: &TurnInfo, args: &Value) -> Out {
        let area = self.target_area(turn, args)?;
        self.need_writable("nothing can be pinned")?;
        let q = arg(args, &["note", "path", "name"]).ok_or("The argument “note” is missing.")?;
        let note = match self.note_of(&area, q, &[]) {
            Ok(c) => c,
            Err(out) => return out,
        };
        let shown = stem(&note.path).to_string();
        if self.host.pins(&area.id).contains(&note.path) {
            return Ok(compact(json!({
                "done": format!("{shown} is already pinned in {}: nothing changed.", area.name),
                "changed": false
            })));
        }
        self.host
            .pin(&area_ref(&area), &note.path, None)
            .map_err(|e| format!("Refused: {}", e.message()))?;
        let text = format!("Pinned {shown} in {}", area.name);
        let v = self.record(Self::new_line(
            turn,
            PIN,
            args,
            json!({ "status": "done", "text": text, "projectId": area.id.to_uppercase(), "path": note.path }),
        ))?;
        Ok(compact(
            json!({ "done": format!("{text}."), "actionId": v.id }),
        ))
    }

    fn unpin_call(&self, turn: &TurnInfo, args: &Value) -> Out {
        let area = self.target_area(turn, args)?;
        self.need_writable("nothing can be unpinned")?;
        let q = arg(args, &["note", "path", "name"]).ok_or("The argument “note” is missing.")?;
        let pinned = self.host.pins(&area.id);
        let note = match self.note_of(&area, q, &pinned) {
            Ok(c) => c,
            Err(out) => return out,
        };
        let shown = stem(&note.path).to_string();
        let Some(index) = pinned.iter().position(|p| *p == note.path) else {
            return Ok(compact(json!({
                "done": format!("{shown} is not pinned in {}: nothing changed.", area.name),
                "changed": false
            })));
        };
        self.host
            .unpin(&area.id, &note.path)
            .map_err(|e| format!("Refused: {}", e.message()))?;
        let text = format!("Unpinned {shown} in {}", area.name);
        let v = self.record(Self::new_line(
            turn,
            UNPIN,
            args,
            json!({ "status": "done", "text": text, "projectId": area.id.to_uppercase(), "path": note.path, "index": index }),
        ))?;
        Ok(compact(
            json!({ "done": format!("{text}."), "actionId": v.id }),
        ))
    }

    fn open_call(&self, turn: &TurnInfo, args: &Value) -> Out {
        let target = arg(args, &["target"]).unwrap_or("note").to_lowercase();
        let name = arg(args, &["name", "note", "pane", "pipeline", "bot"]);
        let id = crate::chat::model::new_id();
        let mut ev = CortexOpen {
            action_id: id.clone(),
            target: target.clone(),
            project_id: None,
            path: None,
            pane: None,
            pipeline_id: None,
            bot_id: None,
        };
        let text = match target.as_str() {
            "area" => {
                let q = name
                    .or_else(|| arg(args, &P))
                    .ok_or("The argument “name” is missing.")?;
                let all = self.host.areas();
                let p = match resolve_named(&all, q, |p| &p.id, |p| &p.name) {
                    Resolved::One(p) => p.clone(),
                    Resolved::Many(ps) => {
                        let cs: Vec<Choice> = ps
                            .iter()
                            .map(|p| Choice {
                                path: p.id.clone(),
                                title: p.name.clone(),
                            })
                            .collect();
                        return Ok(ambiguous(&cs, &format!(
                            "Several areas are called “{q}”: nothing was opened. Ask the user which one."
                        )));
                    }
                    Resolved::None => return Err(format!("Unknown area: {q}.")),
                };
                if let Some(why) = self.refusal(&p) {
                    return Err(why);
                }
                ev.project_id = Some(p.id.to_uppercase());
                format!("Opened {}", p.name)
            }
            "note" => {
                let area = self.target_area(turn, args)?;
                let q = name.ok_or("The argument “name” is missing.")?;
                let note = match self.note_of(&area, q, &[]) {
                    Ok(c) => c,
                    Err(out) => return out,
                };
                ev.project_id = Some(area.id.to_uppercase());
                ev.path = Some(note.path.clone());
                format!("Opened {} in {}", stem(&note.path), area.name)
            }
            "pane" => {
                let area = self.target_area(turn, args)?;
                let q = name.ok_or("The argument “name” is missing.")?;
                let fq = fold(q);
                let pane = PANES
                    .iter()
                    .find(|(id, label)| fold(id) == fq || fold(label) == fq)
                    .ok_or_else(|| {
                        format!(
                            "No pane is called “{q}”. The panes: {}.",
                            PANES.iter().map(|p| p.1).collect::<Vec<_>>().join(", ")
                        )
                    })?;
                ev.project_id = Some(area.id.to_uppercase());
                ev.pane = Some(pane.0.to_string());
                format!("Opened {} in {}", pane.1, area.name)
            }
            "pipeline" => {
                let area = self.target_area(turn, args)?;
                let q = name.ok_or("The argument “name” is missing.")?;
                let all = self.host.pipelines(&area_ref(&area));
                let p = match resolve_named(&all, q, |p| &p.id, |p| &p.name) {
                    Resolved::One(p) => p.clone(),
                    Resolved::Many(ps) => {
                        let cs: Vec<Choice> = ps
                            .iter()
                            .map(|p| Choice {
                                path: p.id.clone(),
                                title: p.name.clone(),
                            })
                            .collect();
                        return Ok(ambiguous(&cs, &format!(
                            "Several pipelines match “{q}” in {}: nothing was opened. Ask the user which one.",
                            area.name
                        )));
                    }
                    Resolved::None => {
                        return Ok(format!("No pipeline matches “{q}” in {}.", area.name))
                    }
                };
                ev.project_id = Some(area.id.to_uppercase());
                ev.pipeline_id = Some(p.id.clone());
                format!("Opened the pipeline {} in {}", p.name, area.name)
            }
            "bot" => {
                let q = name.ok_or("The argument “name” is missing.")?;
                let all = self.host.bots();
                let b = match resolve_named(&all, q, |b| &b.id, |b| &b.name) {
                    Resolved::One(b) => b.clone(),
                    Resolved::Many(bs) => {
                        let cs: Vec<Choice> = bs
                            .iter()
                            .map(|b| Choice {
                                path: b.id.clone(),
                                title: b.name.clone(),
                            })
                            .collect();
                        return Ok(ambiguous(&cs, &format!(
                            "Several bots are called “{q}”: nothing was opened. Ask the user which one."
                        )));
                    }
                    Resolved::None => return Ok(format!("No bot is called “{q}”.")),
                };
                ev.bot_id = Some(b.id.to_uppercase());
                format!("Opened the bot {}", b.name)
            }
            other => {
                return Err(format!(
                    "Unknown target “{other}”: use area, note, pane, pipeline or bot."
                ))
            }
        };
        let mut line = Self::new_line(
            turn,
            OPEN,
            args,
            json!({ "status": "done", "text": text, "open": ev }),
        );
        line.id = id;
        if let Some(p) = &ev.project_id {
            line.result["projectId"] = json!(p);
        }
        if let Some(p) = &ev.path {
            line.result["path"] = json!(p);
        }
        // On screen first, then the line and the toast.
        self.host.open(&ev);
        let v = self.record(line)?;
        Ok(compact(
            json!({ "done": format!("{text}."), "actionId": v.id }),
        ))
    }

    fn create_call(&self, turn: &TurnInfo, args: &Value) -> Out {
        let area = self.target_area(turn, args)?;
        self.need_writable("no note can be created")?;
        let title = arg(args, &["title", "name"]).ok_or("The argument “title” is missing.")?;
        let folder = match arg(args, &["folder", "dir"]) {
            Some(f) => crate::areas_file::clean_pin_path(f)
                .ok_or_else(|| format!("Refused: the folder “{f}” is outside the area."))?,
            None => String::new(),
        };
        if let Some(hidden) = folder.split('/').find(|s| s.starts_with('.')) {
            return Err(format!(
                "Refused: “{hidden}” is a hidden folder. Notes go only in visible folders of the area."
            ));
        }
        // The folder as it resolves on disk: a symlink inside the area must not lead to a hidden one.
        if let Some(hidden) = resolved_hidden_segment(Path::new(&area.root_path), &folder) {
            return Err(format!(
                "Refused: “{folder}” leads to the hidden folder “{hidden}”. Notes go only in visible folders of the area."
            ));
        }
        {
            use crate::files::doc::{file_stem_from_title, removing_markdown_extension};
            // «CLAUDE» and «CLAUDE.md» alike, in any folder (the engines also load nested ones).
            let file = format!(
                "{}.md",
                removing_markdown_extension(&file_stem_from_title(title))
            );
            let folded = fold_name(&file);
            if let Some(n) = AGENT_INSTRUCTION_FILES
                .iter()
                .find(|n| fold_name(n) == folded)
            {
                return Err(format!(
                    "Refused: a note called “{n}” would become instructions for the agents. Use another title."
                ));
            }
        }
        let template = match arg(args, &["template"]) {
            Some(q) => {
                let all = templates();
                match resolve_named(&all, q, |t| &t.id, |t| &t.name) {
                    Resolved::One(t) => Some(t.clone()),
                    _ => {
                        return Err(format!(
                            "No template is called “{q}”. The templates: {}.",
                            all.iter()
                                .map(|t| t.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                    }
                }
            }
            None => None,
        };
        let where_ = if folder.is_empty() {
            "the area's root".to_string()
        } else {
            format!("{folder}/")
        };
        let from = template
            .as_ref()
            .map(|t| format!(" from {}", t.name))
            .unwrap_or_default();
        let clean_args = json!({
            "projectID": area.id.to_uppercase(),
            "title": title,
            "folder": folder,
            "template": template.as_ref().map(|t| t.id.clone()),
        });
        let direct = matches!(&turn.origin, Origin::Area { area_id, edit: true } if area_id.eq_ignore_ascii_case(&area.id));
        if !direct {
            let question = format!("Create “{title}” in {where_}{from}?");
            let v = self.record(Self::new_line(
                turn,
                CREATE,
                &clean_args,
                json!({ "status": "pending", "text": question, "projectId": area.id.to_uppercase() }),
            ))?;
            return Ok(compact(json!({
                "pending": question,
                "actionId": v.id,
                "message": "Not created yet: the user confirms with Create or Cancel in the transcript. Tell the user and stop; do not call the tool again."
            })));
        }
        let line = self.do_create(&area, Self::new_line(turn, CREATE, &clean_args, json!({})))?;
        let v = self.record(line)?;
        Ok(compact(
            json!({ "done": format!("{}.", v.text), "actionId": v.id, "path": v.path }),
        ))
    }

    /// Writes the note of a `cortex_create_note` line (its `args`) and fills its result.
    fn do_create(&self, area: &HostProject, mut line: ActionLine) -> Result<ActionLine, String> {
        let title = rstr(&line.args, "title").unwrap_or("").to_string();
        let folder = rstr(&line.args, "folder").unwrap_or("").to_string();
        let template = rstr(&line.args, "template")
            .and_then(|id| templates().into_iter().find(|t| t.id == id));
        let today = today_label(chrono::Local::now().date_naive());
        let body = note_body(template.as_ref(), &title, &area.name, &today);
        let path = self
            .host
            .create_note(&area_ref(area), &folder, &title, &body)
            .map_err(|e| format!("Refused: {}", e.message()))?;
        let text = format!("Created {} in {}", stem(&path), area.name);
        line.at = now_ms();
        line.result = json!({
            "status": "done",
            "text": text,
            "projectId": area.id.to_uppercase(),
            "path": path,
            "hash": crate::files::doc::hash(body.as_bytes()),
        });
        Ok(line)
    }

    /// The actions of a chat (the transcript's lines).
    pub fn actions(&self, chat_id: &str) -> Vec<ActionView> {
        self.log
            .for_chat(chat_id)
            .iter()
            .map(ActionLine::view)
            .collect()
    }

    fn area_by_id(&self, id: &str) -> CortexResult<HostProject> {
        self.host
            .areas()
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| CortexError::NotFound("Area not found.".into()))
    }

    /// «Create» or «Cancel» on a note waiting for its confirmation.
    pub fn confirm(&self, action_id: &str, create: bool) -> CortexResult<ActionView> {
        let _one = self.one.lock().unwrap_or_else(|e| e.into_inner());
        let line = self
            .log
            .current(action_id)
            .ok_or_else(|| CortexError::NotFound("Action not found.".into()))?;
        if line.tool != CREATE || line.status() != "pending" {
            return Ok(line.view());
        }
        if !create {
            let mut l = line.clone();
            l.at = now_ms();
            let title = rstr(&l.args, "title").unwrap_or("").to_string();
            l.result["status"] = json!("cancelled");
            l.result["text"] = json!(format!("Not created: “{title}”"));
            return self.record(l).map_err(CortexError::Conflict);
        }
        if !self.host.writable() {
            return Err(CortexError::ReadOnly(
                "The data folder is read-only: no note can be created.".into(),
            ));
        }
        let pid = rstr(&line.args, "projectID").unwrap_or("").to_string();
        let area = self.area_by_id(&pid)?;
        if let Some(why) = self.refusal(&area) {
            return Err(CortexError::Conflict(why));
        }
        let done = self.do_create(&area, line).map_err(CortexError::Conflict)?;
        self.record(done).map_err(CortexError::Conflict)
    }

    /// Undo: pin ↔ unpin (at the old position), open (the UI goes back; logged here), create (the note
    /// goes to the Trash only if unchanged since).
    pub fn undo(&self, action_id: &str) -> CortexResult<ActionView> {
        let _one = self.one.lock().unwrap_or_else(|e| e.into_inner());
        let line = self
            .log
            .current(action_id)
            .ok_or_else(|| CortexError::NotFound("Action not found.".into()))?;
        if line.undone_at.is_some() {
            return Err(CortexError::Conflict("Already undone.".into()));
        }
        if line.status() != "done" {
            return Err(CortexError::Conflict(
                "Nothing to undo: the action was not done.".into(),
            ));
        }
        let pid = rstr(&line.result, "projectId").unwrap_or("").to_string();
        let path = rstr(&line.result, "path").unwrap_or("").to_string();
        match line.tool.as_str() {
            PIN => {
                self.host.unpin(&pid, &path)?;
            }
            UNPIN => {
                let area = self.area_by_id(&pid)?;
                let index = line
                    .result
                    .get("index")
                    .and_then(|i| i.as_u64())
                    .map(|i| i as usize);
                self.host.pin(&area_ref(&area), &path, index)?;
            }
            CREATE => {
                let area = self.area_by_id(&pid)?;
                let full = Path::new(&area.root_path).join(&path);
                let now = std::fs::read(&full).map_err(|_| {
                    CortexError::Conflict(format!(
                        "{} is no longer there: nothing to undo.",
                        stem(&path)
                    ))
                })?;
                if Some(crate::files::doc::hash(&now).as_str()) != rstr(&line.result, "hash") {
                    return Err(CortexError::Conflict(format!(
                        "{} changed since Cortex created it: Undo would lose those edits, so the note stays.",
                        stem(&path)
                    )));
                }
                if !self.host.writable() {
                    return Err(CortexError::ReadOnly(
                        "The data folder is read-only: Undo cannot move the note.".into(),
                    ));
                }
                let trash = self.host.trash_dir().ok_or_else(|| {
                    CortexError::NotAvailable("Trash not found: the note stays.".into())
                })?;
                move_to_trash(&full, &trash)?;
            }
            _ => {}
        }
        let mut l = line;
        l.undone_at = Some(now_ms());
        let v = l.view();
        self.log.append(&l, self.host.writable())?;
        self.host.action(&v);
        Ok(v)
    }
}

fn ambiguous(choices: &[Choice], message: &str) -> String {
    compact(json!({ "ambiguous": choices, "message": message }))
}

/// Moves a file into the Trash folder under a free name. Never deletes.
pub fn move_to_trash(file: &Path, trash: &Path) -> CortexResult<PathBuf> {
    if crate::platform::paths::is_recycle_bin(trash) {
        // Windows: the Recycle Bin, not a folder to move into.
        crate::platform::paths::recycle(file).map_err(|e| CortexError::io("Trash", &e))?;
        return Ok(trash.join(file.file_name().unwrap_or_default()));
    }
    std::fs::create_dir_all(trash).map_err(|e| CortexError::io("Trash", &e))?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "note.md".into());
    let (base, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.clone(), String::new()),
    };
    let mut target = trash.join(&name);
    let mut n = 2;
    while std::fs::symlink_metadata(&target).is_ok() {
        target = trash.join(format!("{base} {n}{ext}"));
        n += 1;
    }
    if std::fs::rename(file, &target).is_err() {
        // Another volume: copy, then remove the original (never removed if the copy failed).
        std::fs::copy(file, &target).map_err(|e| CortexError::io("Move to the Trash", &e))?;
        std::fs::remove_file(file).map_err(|e| CortexError::io("Move to the Trash", &e))?;
    }
    Ok(target)
}

/* ---------- The turn's MCP server ---------- */

pub const INSTRUCTIONS: &str = "Cortex app tools: pin, unpin, open and create notes in the areas where Cortex may act; read the areas' state and knowledge to resolve names.";

/// The tools of a Cortex turn, and only these.
pub fn tool_list() -> Value {
    let s = |props: Value, req: &[&str]| json!({ "type": "object", "properties": props, "required": req });
    let str_ = |d: &str| json!({ "type": "string", "description": d });
    let area = str_("area id or name (optional: the area in context)");
    let panes = PANES.iter().map(|p| p.1).collect::<Vec<_>>().join(", ");
    let template_names = templates()
        .iter()
        .map(|t| t.name.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let mut list = vec![
        json!({ "name": PIN, "description": "Pins a note in the area's Knowledge column (the «Pinned» group). The note is a name, a title or a relative path: Cortex resolves it; several matches return {\"ambiguous\": [...]} and pin nothing.", "inputSchema": s(json!({ "projectID": area, "note": str_("the note: name, title or relative path") }), &["note"]) }),
        json!({ "name": UNPIN, "description": "Unpins a note from the area's «Pinned» group (resolved like cortex_pin_note).", "inputSchema": s(json!({ "projectID": area, "note": str_("the note: name, title or relative path") }), &["note"]) }),
        json!({ "name": OPEN, "description": format!("Opens something in the app: an area, a note, one of the area's panes ({panes}), a pipeline of the area, or a bot. Names are resolved by Cortex; several matches return {{\"ambiguous\": [...]}} and open nothing."), "inputSchema": s(json!({
            "target": { "type": "string", "enum": ["area", "note", "pane", "pipeline", "bot"], "description": "what to open" },
            "projectID": area,
            "name": str_(&format!("the area, note, pipeline or bot name; for a pane one of: {panes}")),
            "pane": { "type": "string", "enum": PANES.iter().map(|p| p.1).collect::<Vec<_>>(), "description": "the pane, for target pane" }
        }), &["target", "name"]) }),
        json!({ "name": CREATE, "description": format!("Creates a note in the area (asks the user to confirm, except from an area chat in Edit mode). Templates: {template_names}."), "inputSchema": s(json!({
            "projectID": area,
            "title": str_("the note's title (also its file name)"),
            "template": str_("a template name (optional)"),
            "folder": str_("a folder relative to the area (optional: the root)")
        }), &["title"]) }),
        json!({ "name": LIST, "description": "List of all Cortex areas, with the ones Cortex may act in (enabled) and the one the user has open.", "inputSchema": s(json!({}), &[]) }),
        json!({ "name": STATUS, "description": "State of an area: chats, terminals and Sessions with titles and status.", "inputSchema": s(json!({ "projectID": str_("area id or name") }), &["projectID"]) }),
    ];
    list.extend(knowledge_tools::tool_defs());
    Value::Array(list)
}

/// What a Cortex turn's socket serves.
pub struct CortexServer {
    pub cortex: Arc<Cortex>,
    pub turn: TurnInfo,
}

impl McpHandler for CortexServer {
    fn handle_line(&self, line: &str) -> Option<String> {
        mcp::rpc_line(line, INSTRUCTIONS, tool_list, |name, args| {
            self.cortex.call(&self.turn, name, args)
        })
    }
}

/* ---------- Prompt and arguments ---------- */

/// The fixed system prompt (English), with the context line.
pub fn system_prompt(context: &str) -> String {
    format!(
        "You are Cortex, the app where the user keeps their areas (folders of notes and files), their chats, bots and pipelines. \
         The user is talking to you, the app itself, not to a chat agent. You act on the app only through your tools: \
         cortex_pin_note and cortex_unpin_note pin and unpin a note in an area's Knowledge column, cortex_open opens an area, a note, a pane, a pipeline or a bot, \
         cortex_create_note creates a note, and cortex_list_projects, cortex_project_status, cortex_search and cortex_read find and read things. \
         You have no other tools: you cannot run commands, edit files or browse the web, and you act only in the areas where Cortex may act.\n\n\
         Never guess a note: resolve it with the tools, by the name the user gives. When a tool answers with several matches, ask the user which one, \
         listing them numbered (the user answers with the number or the name); when nothing matches, say so. \
         Do one action at a time, then say in one short sentence what you did. The user can undo every action from the transcript.\n\n\
         Answer in the language the user writes in.\n\n\
         Context: {context}"
    )
}

/// «This message comes from the chat of the area “Water” (id …). The user has the area “Water” open,
/// with the note notes/kpi.md.»
pub fn context_line(cortex: &Cortex, turn: &TurnInfo) -> String {
    let areas = cortex.host.areas();
    let name = |id: &str| {
        areas
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(id))
            .map(|p| format!("“{}” (id {})", p.name, p.id.to_uppercase()))
    };
    let from = match &turn.origin {
        Origin::Area { area_id, .. } => format!(
            "This message comes from the chat of the area {}.",
            name(area_id).unwrap_or_else(|| area_id.clone())
        ),
        Origin::Bot { bot_id } => {
            let bot = cortex
                .host
                .bots()
                .into_iter()
                .find(|b| b.id.eq_ignore_ascii_case(bot_id));
            format!(
                "This message comes from the chat of the bot “{}”.",
                bot.map(|b| b.name).unwrap_or_else(|| bot_id.clone())
            )
        }
        Origin::Home => "This message comes from the Cortex chat.".to_string(),
    };
    let open = match turn.ui.area_id.as_deref().and_then(name) {
        Some(a) => match &turn.ui.note {
            Some(n) => format!(" The user has the area {a} open, with the note {n}."),
            None => format!(" The user has the area {a} open."),
        },
        None => String::new(),
    };
    let ctx = match cortex.context_area(turn).as_deref().and_then(name) {
        Some(a) => format!(" The area in context is {a}."),
        None => " There is no area in context: ask which one when needed.".to_string(),
    };
    format!("{from}{open}{ctx}")
}

/// The Claude Code arguments of a Cortex turn: only flags chat, bot and Ask turns already pass.
pub fn arguments(
    message: &str,
    session_id: &str,
    resume: bool,
    mcp_config: &Path,
    system_prompt: &str,
    model: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-p".into(),
        safe_prompt(message),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--include-partial-messages".into(),
        if resume { "--resume" } else { "--session-id" }.into(),
        session_id.into(),
        "--append-system-prompt".into(),
        system_prompt.into(),
        "--permission-mode".into(),
        "default".into(),
        "--setting-sources".into(),
        USER_SETTING_SOURCES.into(),
        "--mcp-config".into(),
        mcp_config.to_string_lossy().into_owned(),
        "--strict-mcp-config".into(),
        // No built-in tool at all: only the `cortex` server's tools.
        "--tools".into(),
        String::new(),
        "--allowedTools".into(),
        ALLOWED.into(),
        "--disallowedTools".into(),
        crate::ask::ASK_DISALLOWED.join(" "),
    ];
    if let Some(m) = model
        .map(str::trim)
        .filter(|m| !m.is_empty() && !m.starts_with('-') && !m.contains(char::is_whitespace))
    {
        args.push("--model".into());
        args.push(m.into());
    }
    args
}

/// Where a turn comes from, by its chat.
pub fn origin_of(req: &TurnPlanRequest) -> Origin {
    if req.owner_id.eq_ignore_ascii_case(OWNER) {
        Origin::Home
    } else if req.bot_chat {
        Origin::Bot {
            bot_id: req.owner_id.to_uppercase(),
        }
    } else {
        Origin::Area {
            area_id: req.owner_id.to_uppercase(),
            edit: req.mode == ChatMode::Edit,
        }
    }
}

#[derive(Clone)]
pub struct PlannerConfig {
    /// Where the turn's socket and configuration go (`bots::mcp::run_dir`).
    pub run_dir: PathBuf,
    /// The MCP relay executable (the app itself). `None`: the current executable.
    pub relay: Option<PathBuf>,
    pub cortex: Arc<Cortex>,
    pub model: Option<String>,
}

/// The planner of Cortex turns (`ChatStore::set_cortex_planner`): the turn's server lives as long as
/// the turn.
pub fn planner(cfg: PlannerConfig) -> TurnPlanner {
    Arc::new(
        move |req: &TurnPlanRequest| -> Result<TurnPlan, Vec<String>> {
            let relay = cfg
                .relay
                .clone()
                .or_else(|| std::env::current_exe().ok())
                .ok_or_else(|| {
                    vec!["Cortex executable not found: Cortex cannot answer.".to_string()]
                })?;
            let turn = TurnInfo {
                chat_id: req.chat_id.to_uppercase(),
                origin: origin_of(req),
                ui: cfg.cortex.host.ui_context(),
            };
            let prompt = system_prompt(&context_line(&cfg.cortex, &turn));
            let server = Arc::new(CortexServer {
                cortex: Arc::clone(&cfg.cortex),
                turn,
            });
            let ts = TurnServer::start(&cfg.run_dir, &relay, server)
                .map_err(|e| vec![e.message().to_string()])?;
            let args = arguments(
                &without_mention(&req.message),
                &req.session_id,
                req.resume,
                &ts.config,
                &prompt,
                cfg.model.as_deref(),
            );
            Ok(TurnPlan {
                args,
                env: vec![],
                guard: Box::new(ts),
                mcp_targets: vec![],
                parser: None,
                watchdog: None,
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_first_word_only() {
        assert!(is_cortex_message("@cortex pin kpi"));
        assert!(is_cortex_message("  @Cortex, pin kpi"));
        assert!(is_cortex_message("@CORTEX"));
        assert!(!is_cortex_message("email@cortex.it pin"));
        assert!(!is_cortex_message("please @cortex pin"));
        assert!(!is_cortex_message("@cortexbot pin"));
        assert_eq!(without_mention("@cortex  pin kpi "), "pin kpi");
    }

    #[test]
    fn folding() {
        assert_eq!(fold("KPI-Acqua"), "kpi acqua");
        assert_eq!(fold("Perché_così"), "perche cosi");
    }
}
