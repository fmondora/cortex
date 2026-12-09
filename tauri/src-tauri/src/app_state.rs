//! T11: where you left off, in `<data>/tauri-state.json`.
//!
//! Separate from `tauri-settings.json`: settings are choices, the state changes all the time.
//! Window, last place (`location`, the same cases as `Selection` in the UI) and, for every project
//! and bot, pane and sidebar 2 tabs, chat, terminal, Session, file and side file.
//! `liveTerminals` (the terminals alive at close) is written only by Rust. T16a: `tabs`, the Notes pane's
//! tabs (`{ "items": [{ "path", "pinned" }], "active" }`, at most [`MAX_TABS`]); `file` stays the
//! active tab's path, so older builds still restore one note. T19a: `knowledgeLayout`, the Knowledge
//! pane's split layout (panes, split tree with sizes, typed tabs per pane, active pane); `tabs` keeps
//! being written as the first pane's notes.
//!
//! T22d (I18): more optional keys, so every view added after T11 reopens where it was: per place
//! `agentsPage` (the Agents pane's page: map, agent, marketplace, pipeline with run and node),
//! `treeExpanded` (the Knowledge tree's open folders), `collapsedGroups` (the Knowledge source groups
//! folded) and `recents` (quick open's recent files); at the top `cortexChat` (the Cortex chat was the
//! last place, and its conversation) and `settingsPane` (Settings open, and its section).
//!
//! Atomic, **coalesced** writes: [`STATE_DEBOUNCE`] after the last change, and at close
//! ([`StateStore::flush`]). When read-only the state stays in memory. Unreadable file: backup beside
//! it and defaults. Wrong values dropped one by one, entries of projects or bots that no longer exist
//! removed at the next write. T22d: **unknown keys are kept** (at the top and in each place), so a
//! state written by a newer build is rewritten by this one without loss.

use crate::error::{CortexError, CortexResult};
use crate::gate::WriteGate;
use crate::json_io;
use crate::settings::Location;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub const STATE_FILE: &str = "tauri-state.json";
pub const STATE_VERSION: u32 = 1;
/// How long to wait after the last change before writing.
pub const STATE_DEBOUNCE: Duration = Duration::from_millis(500);

/// T16a: at most this many tabs per project are remembered.
pub const MAX_TABS: usize = 30;

/// The pane tabs that are remembered (`settings` is a bot's Settings page).
pub const PANES: [&str; 6] = ["chat", "terminal", "files", "agents", "session", "settings"];
/// The sidebar 2 tabs.
pub const SIDEBAR_TABS: [&str; 3] = ["chat", "files", "agents"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocationKind {
    Project,
    Bot,
    Bots,
    Attention,
    Running,
    None,
}

/// The last place: `id` only for project and bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateLocation {
    pub kind: LocationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl StateLocation {
    /// Consistent: project and bot with a UUID, the others without an id.
    pub fn validated(self) -> Option<StateLocation> {
        match self.kind {
            LocationKind::Project | LocationKind::Bot => {
                let id = self.id.filter(|i| crate::chat::model::is_uuid(i))?;
                Some(StateLocation {
                    kind: self.kind,
                    id: Some(id),
                })
            }
            _ => Some(StateLocation {
                kind: self.kind,
                id: None,
            }),
        }
    }
}

/// Position and size in (logical) points, like `WebviewWindowBuilder::position`/`inner_size`.
/// The position is the outer one (with the title bar), the size the inner one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default)]
    pub fullscreen: bool,
}

/// T16a: one tab of the Notes pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabItem {
    /// Relative to the project's or bot's folder, never absolute nor with `..`.
    pub path: String,
    #[serde(default)]
    pub pinned: bool,
}

/// T16a: the Notes pane's tabs, in order, and the index of the active one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabsState {
    pub items: Vec<TabItem>,
    #[serde(default)]
    pub active: usize,
}

impl TabsState {
    /// Only valid entries (safe relative path, no duplicates), at most [`MAX_TABS`]; the active one
    /// follows its tab, or falls back to the first. `None` if nothing is left.
    pub fn sanitized(self) -> Option<TabsState> {
        let want = self.items.get(self.active).map(|t| t.path.clone());
        let mut items: Vec<TabItem> = Vec::new();
        for t in self.items {
            if items.len() >= MAX_TABS {
                break;
            }
            if is_safe_relative(&t.path) && !items.iter().any(|x| x.path == t.path) {
                items.push(t);
            }
        }
        if items.is_empty() {
            return None;
        }
        let active = want
            .and_then(|w| items.iter().position(|t| t.path == w))
            .unwrap_or(0);
        Some(TabsState { items, active })
    }
}

/* ---------- T19a: the Knowledge pane's split layout ---------- */

/// At most this many panes (2×2).
pub const MAX_PANES: usize = 4;
/// The tab kinds a layout keeps (`note`/`file` by path, the others by their reference).
pub const LAYOUT_KINDS: [&str; 10] = [
    "note",
    "file",
    "memory",
    "chat",
    "session",
    "mcp",
    "ask",
    "mcpResult",
    "askAnswer",
    // T22f: a chat attachment open read-only (`attachment:<path relative to the data folder>`).
    "attachment",
];
const MAX_REF: usize = 4096;
const MAX_LAYOUT_TITLE: usize = 300;
/// A split's first part, in thousandths of the whole (the rest is the second's).
pub const MIN_RATIO: u16 = 100;
pub const MAX_RATIO: u16 = 900;

/// One typed tab: `ref` is the path for a note or a file, the item's reference otherwise (a memory,
/// chat or Session ref, `mcp:<…>`, `ask:<area>`, `snapshot:<UUID>`). `title` only for items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutTab {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl LayoutTab {
    fn valid(&self) -> bool {
        let kind_ok = LAYOUT_KINDS.contains(&self.kind.as_str());
        let ref_ok = match self.kind.as_str() {
            "note" | "file" => is_safe_relative(&self.reference),
            _ => {
                !self.reference.trim().is_empty()
                    && self.reference.len() <= MAX_REF
                    && !self.reference.contains('\0')
            }
        };
        kind_ok
            && ref_ok
            && self
                .title
                .as_ref()
                .is_none_or(|t| t.chars().count() <= MAX_LAYOUT_TITLE)
    }
}

/// One pane: its tabs in order and the active one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutPane {
    pub tabs: Vec<LayoutTab>,
    #[serde(default)]
    pub active: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SplitDir {
    /// Side by side (⌘\, split right).
    Row,
    /// One above the other (⌥⌘\, split down).
    Column,
}

/// The split tree: a leaf is a pane's index in `panes`, a split has two parts and the first one's
/// share in thousandths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LayoutNode {
    Pane(usize),
    Split {
        dir: SplitDir,
        ratio: u16,
        a: Box<LayoutNode>,
        b: Box<LayoutNode>,
    },
}

impl LayoutNode {
    /// (columns, rows) the tree needs.
    fn dims(&self) -> (usize, usize) {
        match self {
            LayoutNode::Pane(_) => (1, 1),
            LayoutNode::Split { dir, a, b, .. } => {
                let (ca, ra) = a.dims();
                let (cb, rb) = b.dims();
                match dir {
                    SplitDir::Row => (ca + cb, ra.max(rb)),
                    SplitDir::Column => (ca.max(cb), ra + rb),
                }
            }
        }
    }

    /// The tree without the leaves `keep` refuses (a split left with one part becomes that part),
    /// leaves renumbered by `keep`'s answer.
    fn pruned(self, keep: &mut dyn FnMut(usize) -> Option<usize>) -> Option<LayoutNode> {
        match self {
            LayoutNode::Pane(i) => keep(i).map(LayoutNode::Pane),
            LayoutNode::Split { dir, ratio, a, b } => {
                match (a.pruned(&mut *keep), b.pruned(&mut *keep)) {
                    (Some(a), Some(b)) => Some(LayoutNode::Split {
                        dir,
                        ratio: ratio.clamp(MIN_RATIO, MAX_RATIO),
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (Some(x), None) | (None, Some(x)) => Some(x),
                    (None, None) => None,
                }
            }
        }
    }

    fn leaves(&self, out: &mut Vec<usize>) {
        match self {
            LayoutNode::Pane(i) => out.push(*i),
            LayoutNode::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }
}

/// T19a: the Knowledge pane's layout, per area (`knowledgeLayout`): the panes, the split tree and the
/// active pane. The T16a `tabs` key keeps being written beside it (the first pane's notes) for older
/// builds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeLayout {
    pub panes: Vec<LayoutPane>,
    pub split: LayoutNode,
    #[serde(default)]
    pub active: usize,
}

impl KnowledgeLayout {
    /// Only valid tabs (no duplicates in a pane, at most [`MAX_TABS`]); panes left without tabs are
    /// closed; leaves out of range or repeated dropped; panes renumbered in the tree's order; at most
    /// [`MAX_PANES`] in 2×2; the active pane follows its pane (else the first). `None` if nothing is
    /// left.
    pub fn sanitized(self) -> Option<KnowledgeLayout> {
        let KnowledgeLayout {
            panes,
            split,
            active,
        } = self;
        let panes: Vec<Option<LayoutPane>> = panes
            .into_iter()
            .map(|p| {
                let want = p.tabs.get(p.active).cloned();
                let mut tabs: Vec<LayoutTab> = Vec::new();
                for t in p.tabs {
                    if tabs.len() >= MAX_TABS {
                        break;
                    }
                    if t.valid()
                        && !tabs
                            .iter()
                            .any(|x| x.kind == t.kind && x.reference == t.reference)
                    {
                        tabs.push(t);
                    }
                }
                let active = want
                    .and_then(|w| tabs.iter().position(|t| *t == w))
                    .unwrap_or(0);
                (!tabs.is_empty()).then_some(LayoutPane { tabs, active })
            })
            .collect();
        let mut order: Vec<usize> = Vec::new();
        let split = split.pruned(&mut |i| {
            if order.contains(&i) || order.len() >= MAX_PANES {
                return None;
            }
            panes.get(i)?.as_ref()?;
            order.push(i);
            Some(order.len() - 1)
        })?;
        let (cols, rows) = split.dims();
        if cols > 2 || rows > 2 {
            return None;
        }
        let mut leaves = Vec::new();
        split.leaves(&mut leaves);
        debug_assert_eq!(leaves.len(), order.len());
        let active = order.iter().position(|&i| i == active).unwrap_or(0);
        let mut panes = panes;
        let panes = order.iter().filter_map(|&i| panes[i].take()).collect();
        Some(KnowledgeLayout {
            panes,
            split,
            active,
        })
    }
}

/* ---------- T22d: the views added after T11 ---------- */

/// The Agents pane pages that are remembered (`read`, «Read with AI», is not: opening it starts a
/// reading turn, and restoring starts no process).
pub const AGENTS_PAGES: [&str; 4] = ["map", "agent", "market", "pipeline"];
/// At most this many open folders per place in the Knowledge tree.
pub const MAX_TREE_EXPANDED: usize = 512;
/// At most this many recent files per place (quick open shows 10).
pub const MAX_RECENTS: usize = 30;
/// At most this many folded source groups per place.
pub const MAX_GROUPS: usize = 16;
/// The tree's «Notes» folder (`files/tree.ts` `SMART`).
pub const TREE_NOTES_KEY: &str = "smart:note";
/// At most this many unknown keys are kept per object (a newer build's), each name this long.
const MAX_EXTRA: usize = 64;
const MAX_EXTRA_NAME: usize = 64;

/// T22d: the Agents pane's page in a place (`useAgentic` `page`): the map, an agent's detail (`path`),
/// the marketplaces (`market`, `plugin`) or a pipeline (`id`, its `run` and `node`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsPage {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
}

fn short_ref(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.trim().is_empty() && s.len() <= MAX_REF && !s.contains('\0'))
}

impl AgentsPage {
    /// Only a known page with the references it needs (the others dropped); `None` if it does not hold.
    pub fn sanitized(self) -> Option<AgentsPage> {
        let empty = AgentsPage {
            kind: self.kind.clone(),
            id: None,
            run: None,
            node: None,
            path: None,
            market: None,
            plugin: None,
        };
        match self.kind.as_str() {
            "map" => Some(empty),
            "agent" => Some(AgentsPage {
                path: Some(short_ref(self.path)?),
                ..empty
            }),
            "market" => Some(AgentsPage {
                market: short_ref(self.market),
                plugin: short_ref(self.plugin),
                ..empty
            }),
            "pipeline" => {
                let run = short_ref(self.run);
                Some(AgentsPage {
                    id: Some(short_ref(self.id)?),
                    // A node belongs to the run it was opened in: without the run it is dropped.
                    node: run.as_ref().and_then(|_| short_ref(self.node)),
                    run,
                    ..empty
                })
            }
            _ => None,
        }
    }
}

/* ---------- T22e: the pipeline board's view, per pipeline ---------- */

/// Zoom limits of the pipeline board, in percent.
pub const ZOOM_MIN: u16 = 25;
pub const ZOOM_MAX: u16 = 400;
/// At most this many pipelines remembered per place.
pub const MAX_PIPELINE_VIEWS: usize = 64;
/// The board's two views.
pub const PIPELINE_MODES: [&str; 2] = ["agents", "states"];

/// T22e: how a pipeline's board was left: its zoom (percent, 25–400) and the «Agents · States» toggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PipelineViewState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

impl PipelineViewState {
    /// A zoom outside the limits is brought inside; an unknown mode is dropped.
    pub fn sanitized(self) -> Option<PipelineViewState> {
        let v = PipelineViewState {
            zoom: self.zoom.map(|z| z.clamp(ZOOM_MIN, ZOOM_MAX)),
            mode: self.mode.filter(|m| PIPELINE_MODES.contains(&m.as_str())),
        };
        (v != PipelineViewState::default()).then_some(v)
    }
}

fn pipeline_views(m: BTreeMap<String, PipelineViewState>) -> BTreeMap<String, PipelineViewState> {
    m.into_iter()
        .filter(|(k, _)| crate::pipeline::model::valid_pipeline_id(k))
        .filter_map(|(k, v)| Some((k, v.sanitized()?)))
        .take(MAX_PIPELINE_VIEWS)
        .collect()
}

fn lenient_pipeline_views(v: Option<&Value>) -> BTreeMap<String, PipelineViewState> {
    let Some(o) = v.and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    pipeline_views(
        o.iter()
            .map(|(k, x)| {
                let zoom = x
                    .get("zoom")
                    .and_then(Value::as_u64)
                    .map(|z| z.min(u16::MAX as u64) as u16);
                let mode = x.get("mode").and_then(Value::as_str).map(String::from);
                (k.clone(), PipelineViewState { zoom, mode })
            })
            .collect(),
    )
}

/// T22d: a tree key that stays inside the folder: the «Notes» folder or `d:<relative folder>`.
pub fn is_tree_key(key: &str) -> bool {
    key == TREE_NOTES_KEY || key.strip_prefix("d:").is_some_and(is_safe_relative)
}

/// A source group's or a Settings section's name: a short identifier (`notes`, `mcpPolicy`).
pub fn is_ident(v: &str) -> bool {
    let mut c = v.chars();
    v.len() <= 32
        && c.next().is_some_and(|f| f.is_ascii_lowercase())
        && c.all(|x| x.is_ascii_alphanumeric())
}

/// Valid, without duplicates, at most `max`.
fn kept(list: Vec<String>, ok: impl Fn(&str) -> bool, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in list {
        if out.len() >= max {
            break;
        }
        if ok(&v) && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// A newer build's keys, kept as they are (bounded).
fn kept_extra(extra: BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    extra
        .into_iter()
        .filter(|(k, _)| !k.is_empty() && k.len() <= MAX_EXTRA_NAME)
        .take(MAX_EXTRA)
        .collect()
}

/// T22d: the Cortex chat (T23b) was the last place (`open`) and its conversation. `location` keeps the
/// last place an older build can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CortexChatState {
    #[serde(default)]
    pub open: bool,
    #[serde(rename = "chatID", default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
}

impl CortexChatState {
    fn sanitized(self) -> CortexChatState {
        CortexChatState {
            open: self.open,
            chat_id: uuid_or_none(self.chat_id),
        }
    }
}

/// T22d: Settings was open at close, and the section it showed (the view falls back to Settings'
/// first section when this build does not know it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPaneState {
    #[serde(default)]
    pub open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

impl SettingsPaneState {
    fn sanitized(self) -> SettingsPaneState {
        SettingsPaneState {
            open: self.open,
            section: self.section.filter(|s| is_ident(s)),
        }
    }
}

/// The state of a project or a bot. All optional: what is missing opens as usual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlaceState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_tab: Option<String>,
    #[serde(rename = "chatID", default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(
        rename = "terminalID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub terminal_id: Option<String>,
    #[serde(rename = "sessionID", default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Relative to the project's or bot's folder, never absolute nor with `..`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_file: Option<String>,
    /// T16a: the Notes pane's tabs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<TabsState>,
    /// T19a: the Knowledge pane's split layout and typed tabs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge_layout: Option<KnowledgeLayout>,
    /// The terminals alive at close, newest first. Written only by Rust.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_terminals: Vec<String>,
    /// T22d: the Agents pane's page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents_page: Option<AgentsPage>,
    /// T22d: the Knowledge tree's open folders (tree keys); an empty list is «all folded», absent is
    /// the tree's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_expanded: Option<Vec<String>>,
    /// T22d: the Knowledge source groups folded (all open when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed_groups: Option<Vec<String>>,
    /// T22d: quick open's recent files, newest first (relative, inside the folder).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recents: Vec<String>,
    /// T22e: each pipeline board's zoom and view, by pipeline id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pipeline_views: BTreeMap<String, PipelineViewState>,
    /// T22d: keys this build does not know (a newer one wrote them), kept as they are.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The keys of a place this build knows (the others are a newer build's, kept in `extra`).
const PLACE_KEYS: [&str; 15] = [
    "pane",
    "sidebarTab",
    "chatID",
    "terminalID",
    "sessionID",
    "file",
    "sideFile",
    "tabs",
    "knowledgeLayout",
    "liveTerminals",
    "agentsPage",
    "treeExpanded",
    "collapsedGroups",
    "recents",
    "pipelineViews",
];
/// The top-level keys this build knows.
const TOP_KEYS: [&str; 7] = [
    "version",
    "window",
    "location",
    "projects",
    "bots",
    "cortexChat",
    "settingsPane",
];

fn unknown_keys(v: &Value, known: &[&str]) -> BTreeMap<String, Value> {
    kept_extra(
        v.as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| !known.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

impl PlaceState {
    pub fn is_empty(&self) -> bool {
        *self == PlaceState::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateFile {
    pub version: u32,
    pub window: Option<WindowGeometry>,
    pub location: Option<StateLocation>,
    /// By project id.
    pub projects: BTreeMap<String, PlaceState>,
    /// By bot id (without `bot:`).
    pub bots: BTreeMap<String, PlaceState>,
    /// T22d: the Cortex chat as the last place, and its conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cortex_chat: Option<CortexChatState>,
    /// T22d: Settings open at close, and its section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_pane: Option<SettingsPaneState>,
    /// T22d: keys this build does not know (a newer one wrote them), kept as they are.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for AppStateFile {
    fn default() -> Self {
        AppStateFile {
            version: STATE_VERSION,
            window: None,
            location: None,
            projects: BTreeMap::new(),
            bots: BTreeMap::new(),
            cortex_chat: None,
            settings_pane: None,
            extra: BTreeMap::new(),
        }
    }
}

/// The UI's changes: the place and, per place (project id or `bot:<UUID>`), its whole state (it
/// replaces the saved one; `liveTerminals` stays Rust's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<StateLocation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, PlaceState>,
    /// T22d: the Cortex chat as the last place (replaces the saved one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cortex_chat: Option<CortexChatState>,
    /// T22d: Settings open and its section (replaces the saved one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_pane: Option<SettingsPaneState>,
}

/* ---------- Controlli ---------- */

/// A relative path that stays inside the folder: no absolute paths, no `..`, no leading `~`, no null
/// bytes (same bounds as `files::doc::resolve`, without touching the disk).
pub fn is_safe_relative(path: &str) -> bool {
    if path.is_empty() || path.len() > 4096 || path.contains('\0') || path.starts_with('~') {
        return false;
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return false;
    }
    let mut normal = 0;
    for c in p.components() {
        match c {
            Component::Normal(_) => normal += 1,
            Component::CurDir => {}
            _ => return false,
        }
    }
    normal > 0
}

fn uuid_or_none(v: Option<String>) -> Option<String> {
    v.filter(|s| crate::chat::model::is_uuid(s))
}

/// Keeps only the valid values (the others as if missing).
pub fn sanitize(p: PlaceState) -> PlaceState {
    let mut live: Vec<String> = Vec::new();
    for id in p.live_terminals {
        if crate::chat::model::is_uuid(&id) && !live.iter().any(|l| l.eq_ignore_ascii_case(&id)) {
            live.push(id);
        }
    }
    PlaceState {
        pane: p.pane.filter(|v| PANES.contains(&v.as_str())),
        sidebar_tab: p.sidebar_tab.filter(|v| SIDEBAR_TABS.contains(&v.as_str())),
        chat_id: uuid_or_none(p.chat_id),
        terminal_id: uuid_or_none(p.terminal_id),
        session_id: uuid_or_none(p.session_id),
        file: p.file.filter(|f| is_safe_relative(f)),
        side_file: p.side_file.filter(|f| is_safe_relative(f)),
        tabs: p.tabs.and_then(TabsState::sanitized),
        knowledge_layout: p.knowledge_layout.and_then(KnowledgeLayout::sanitized),
        live_terminals: live,
        agents_page: p.agents_page.and_then(AgentsPage::sanitized),
        tree_expanded: p
            .tree_expanded
            .map(|l| kept(l, is_tree_key, MAX_TREE_EXPANDED)),
        collapsed_groups: p.collapsed_groups.map(|l| kept(l, is_ident, MAX_GROUPS)),
        recents: kept(p.recents, is_safe_relative, MAX_RECENTS),
        pipeline_views: pipeline_views(p.pipeline_views),
        extra: kept_extra(p.extra),
    }
}

/// T16a, tolerant: an entry of the wrong shape is dropped, the others stay.
fn lenient_tabs(v: Option<&Value>) -> Option<TabsState> {
    let o = v?.as_object()?;
    let raw = o.get("items")?.as_array()?;
    let item = |t: &Value| {
        Some(TabItem {
            path: t.get("path")?.as_str()?.to_string(),
            pinned: t.get("pinned").and_then(Value::as_bool).unwrap_or(false),
        })
    };
    // `active` counts the entries as written: resolved before the wrong ones go.
    let want = o
        .get("active")
        .and_then(Value::as_u64)
        .and_then(|i| raw.get(i as usize))
        .and_then(item);
    let items: Vec<TabItem> = raw.iter().filter_map(item).collect();
    let active = want
        .and_then(|w| items.iter().position(|t| *t == w))
        .unwrap_or(usize::MAX);
    Some(TabsState { items, active })
}

/// T19a, tolerant: a tab of the wrong shape is dropped (the others stay); a tree of the wrong shape
/// drops the layout (the T16a `tabs` key still opens the notes).
fn lenient_layout(v: Option<&Value>) -> Option<KnowledgeLayout> {
    let o = v?.as_object()?;
    let split: LayoutNode = serde_json::from_value(o.get("split")?.clone()).ok()?;
    let panes = o
        .get("panes")?
        .as_array()?
        .iter()
        .map(|p| {
            let raw = p.get("tabs").and_then(Value::as_array);
            let raw: &[Value] = raw.map(Vec::as_slice).unwrap_or(&[]);
            let tab = |t: &Value| serde_json::from_value::<LayoutTab>(t.clone()).ok();
            let want = p
                .get("active")
                .and_then(Value::as_u64)
                .and_then(|i| raw.get(i as usize))
                .and_then(tab);
            let tabs: Vec<LayoutTab> = raw.iter().filter_map(tab).collect();
            let active = want
                .and_then(|w| tabs.iter().position(|t| *t == w))
                .unwrap_or(usize::MAX);
            LayoutPane { tabs, active }
        })
        .collect();
    let active = o.get("active").and_then(Value::as_u64).unwrap_or(0) as usize;
    Some(KnowledgeLayout {
        panes,
        split,
        active,
    })
}

/// One field at a time: a value of the wrong type counts as «absent».
fn lenient_place(v: &Value) -> PlaceState {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
    sanitize(PlaceState {
        pane: s("pane"),
        sidebar_tab: s("sidebarTab"),
        chat_id: s("chatID"),
        terminal_id: s("terminalID"),
        session_id: s("sessionID"),
        file: s("file"),
        side_file: s("sideFile"),
        tabs: lenient_tabs(v.get("tabs")),
        knowledge_layout: lenient_layout(v.get("knowledgeLayout")),
        live_terminals: v
            .get("liveTerminals")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        agents_page: v
            .get("agentsPage")
            .and_then(|p| serde_json::from_value::<AgentsPage>(p.clone()).ok()),
        tree_expanded: strings(v.get("treeExpanded")),
        collapsed_groups: strings(v.get("collapsedGroups")),
        recents: strings(v.get("recents")).unwrap_or_default(),
        pipeline_views: lenient_pipeline_views(v.get("pipelineViews")),
        extra: unknown_keys(v, &PLACE_KEYS),
    })
}

/// A list of strings, its other entries dropped; `None` if it is not a list.
fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    Some(
        v?.as_array()?
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect(),
    )
}

fn lenient_places(v: Option<&Value>) -> BTreeMap<String, PlaceState> {
    let mut out = BTreeMap::new();
    if let Some(o) = v.and_then(Value::as_object) {
        for (k, p) in o {
            if !crate::chat::model::is_uuid(k) {
                continue;
            }
            let place = lenient_place(p);
            if !place.is_empty() {
                out.insert(k.clone(), place);
            }
        }
    }
    out
}

/// From JSON, tolerant: `None` if it is not an object or if it comes from a newer version.
pub fn parse(bytes: &[u8]) -> Option<AppStateFile> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let o = v.as_object()?;
    if o.get("version")
        .and_then(Value::as_u64)
        .is_some_and(|n| n > STATE_VERSION as u64)
    {
        return None;
    }
    Some(AppStateFile {
        version: STATE_VERSION,
        window: o
            .get("window")
            .and_then(|w| serde_json::from_value::<WindowGeometry>(w.clone()).ok())
            .filter(|w| w.width > 0 && w.height > 0),
        location: o
            .get("location")
            .and_then(|l| serde_json::from_value::<StateLocation>(l.clone()).ok())
            .and_then(StateLocation::validated),
        projects: lenient_places(o.get("projects")),
        bots: lenient_places(o.get("bots")),
        cortex_chat: o
            .get("cortexChat")
            .and_then(|c| serde_json::from_value::<CortexChatState>(c.clone()).ok())
            .map(CortexChatState::sanitized),
        settings_pane: o
            .get("settingsPane")
            .and_then(|c| serde_json::from_value::<SettingsPaneState>(c.clone()).ok())
            .map(SettingsPaneState::sanitized),
        extra: unknown_keys(&v, &TOP_KEYS),
    })
}

/// Without `tauri-state.json`: the place comes from `lastLocation` in `tauri-settings.json` (T0), which
/// since T11 is only read.
pub fn migrated(last_location: Option<&Location>) -> AppStateFile {
    let location = last_location.filter(|l| l.kind == "project").and_then(|l| {
        StateLocation {
            kind: LocationKind::Project,
            id: Some(l.id.clone()),
        }
        .validated()
    });
    AppStateFile {
        location,
        ..AppStateFile::default()
    }
}

pub fn state_path(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE)
}

/// The result of the read at startup.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub state: AppStateFile,
    pub warning: Option<String>,
    /// The file was there (otherwise the state comes from the migration).
    pub existed: bool,
}

/// Reads the state. Missing: migration from `lastLocation`. Unreadable: backup beside it (only if the
/// folder is writable) and defaults.
pub fn load(dir: &Path, writable: bool, last_location: Option<&Location>) -> Loaded {
    let fresh = |warning, existed| Loaded {
        state: migrated(last_location),
        warning,
        existed,
    };
    if !dir.is_absolute() {
        return fresh(None, false);
    }
    let path = state_path(dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return fresh(None, false),
        Err(e) => return fresh(Some(format!("{STATE_FILE} not readable: {e}")), true),
    };
    match parse(&bytes) {
        Some(state) => Loaded {
            state,
            warning: None,
            existed: true,
        },
        None if writable => {
            let warning = match json_io::move_to_backup(&path) {
                Ok(b) => format!(
                    "{STATE_FILE} unreadable, moved to {}: starting again from the defaults.",
                    b.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(_) => format!("{STATE_FILE} unreadable and cannot be moved."),
            };
            Loaded {
                state: AppStateFile::default(),
                warning: Some(warning),
                existed: true,
            }
        }
        None => Loaded {
            state: AppStateFile::default(),
            warning: Some(format!("{STATE_FILE} unreadable, left where it is.")),
            existed: true,
        },
    }
}

/// Applies a UI change. A path outside the folder (absolute, with `..`) or an inconsistent place is
/// refused and nothing changes. True if something changed.
pub fn apply_patch(state: &mut AppStateFile, patch: AppStatePatch) -> CortexResult<bool> {
    let location = match patch.location {
        Some(l) => Some(l.validated().ok_or_else(|| {
            CortexError::InvalidData("Invalid place in the window state.".into())
        })?),
        None => None,
    };
    let mut places = Vec::new();
    for (key, place) in patch.places {
        let tab_paths = place
            .tabs
            .iter()
            .flat_map(|t| t.items.iter().map(|i| &i.path));
        let layout_paths = place.knowledge_layout.iter().flat_map(|l| {
            l.panes
                .iter()
                .flat_map(|p| p.tabs.iter())
                .filter(|t| t.kind == "note" || t.kind == "file")
                .map(|t| &t.reference)
        });
        for f in [&place.file, &place.side_file]
            .into_iter()
            .flatten()
            .chain(tab_paths)
            .chain(layout_paths)
            .chain(place.recents.iter())
        {
            if !is_safe_relative(f) {
                return Err(CortexError::InvalidData(format!(
                    "Invalid path in the state: “{f}” (relative only, inside the folder)."
                )));
            }
        }
        let (bot, id) = match crate::bots::place_bot_id(&key) {
            Some(b) => (true, b),
            None if crate::chat::model::is_uuid(&key) => (false, key),
            None => {
                return Err(CortexError::InvalidData(format!(
                    "Unknown place in the state: “{key}”."
                )))
            }
        };
        places.push((bot, id, sanitize(place)));
    }
    let mut changed = false;
    if let Some(l) = location {
        if state.location.as_ref() != Some(&l) {
            state.location = Some(l);
            changed = true;
        }
    }
    if let Some(c) = patch.cortex_chat.map(CortexChatState::sanitized) {
        if state.cortex_chat.as_ref() != Some(&c) {
            state.cortex_chat = Some(c);
            changed = true;
        }
    }
    if let Some(c) = patch.settings_pane.map(SettingsPaneState::sanitized) {
        if state.settings_pane.as_ref() != Some(&c) {
            state.settings_pane = Some(c);
            changed = true;
        }
    }
    for (bot, id, mut place) in places {
        let map = if bot {
            &mut state.bots
        } else {
            &mut state.projects
        };
        let key = map
            .keys()
            .find(|k| k.eq_ignore_ascii_case(&id))
            .cloned()
            .unwrap_or(id);
        place.live_terminals = map
            .get(&key)
            .map(|p| p.live_terminals.clone())
            .unwrap_or_default();
        // T22d: a newer build's keys stay, even if the view did not send them back.
        if let Some(old) = map.get(&key) {
            for (k, v) in &old.extra {
                if place.extra.len() >= MAX_EXTRA {
                    break;
                }
                place.extra.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        let old = map.get(&key);
        if old != Some(&place) && !(old.is_none() && place.is_empty()) {
            if place.is_empty() {
                map.remove(&key);
            } else {
                map.insert(key, place);
            }
            changed = true;
        }
    }
    Ok(changed)
}

/* ---------- The store with coalesced writes ---------- */

/// Projects and bots that exist now (to remove old entries at write time).
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub projects: Vec<String>,
    pub bots: Vec<String>,
}

pub type KnownFn = Arc<dyn Fn() -> Option<Known> + Send + Sync>;

struct Inner {
    state: AppStateFile,
    dirty: bool,
}

pub struct StateStore {
    path: PathBuf,
    gate: Arc<WriteGate>,
    inner: Mutex<Inner>,
    delay: Duration,
    tx: Mutex<Option<Sender<()>>>,
    writes: AtomicUsize,
    warning: Option<String>,
    known: Mutex<Option<KnownFn>>,
}

fn prune(map: &mut BTreeMap<String, PlaceState>, known: &[String]) {
    map.retain(|k, _| known.iter().any(|id| id.eq_ignore_ascii_case(k)));
}

impl StateStore {
    /// Reads the file (or migrates from `lastLocation`) and prepares the coalesced writer.
    pub fn open(
        gate: Arc<WriteGate>,
        last_location: Option<&Location>,
        delay: Duration,
    ) -> Arc<Self> {
        let dir = gate.path();
        let loaded = load(&dir, gate.check().is_ok(), last_location);
        Arc::new(StateStore {
            path: state_path(&dir),
            gate,
            inner: Mutex::new(Inner {
                state: loaded.state,
                dirty: false,
            }),
            delay,
            tx: Mutex::new(None),
            writes: AtomicUsize::new(0),
            warning: loaded.warning,
            known: Mutex::new(None),
        })
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    /// The writes that succeeded so far (the tests count the coalescing).
    pub fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    pub fn set_known(&self, f: KnownFn) {
        *self.known.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn snapshot(&self) -> AppStateFile {
        self.inner().state.clone()
    }

    /// A UI change (coalesced).
    pub fn update(self: &Arc<Self>, patch: AppStatePatch) -> CortexResult<()> {
        let changed = apply_patch(&mut self.inner().state, patch)?;
        if changed {
            self.touch();
        }
        Ok(())
    }

    /// The window geometry (from the `Moved`/`Resized` events, coalesced).
    pub fn set_window(self: &Arc<Self>, geometry: WindowGeometry) {
        let changed = {
            let mut inner = self.inner();
            if inner.state.window.as_ref() == Some(&geometry) {
                false
            } else {
                inner.state.window = Some(geometry);
                true
            }
        };
        if changed {
            self.touch();
        }
    }

    pub fn window(&self) -> Option<WindowGeometry> {
        self.inner().state.window.clone()
    }

    /// The terminals alive at close (`(project, terminal)`, newest first). For each project: those
    /// alive now, then those of the previous list still «Paused · restart» (`still_pending`), so the
    /// ones not reopened stay in the list.
    pub fn set_live_terminals(
        self: &Arc<Self>,
        live: &[(String, String)],
        still_pending: impl Fn(&str) -> Vec<String>,
    ) {
        let changed = {
            let mut inner = self.inner();
            let mut projects: Vec<String> = live.iter().map(|(p, _)| p.clone()).collect();
            projects.extend(
                inner
                    .state
                    .projects
                    .iter()
                    .filter(|(_, p)| !p.live_terminals.is_empty())
                    .map(|(k, _)| k.clone()),
            );
            projects.sort_by_key(|p| p.to_uppercase());
            projects.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
            let mut changed = false;
            for pid in projects {
                let key = inner
                    .state
                    .projects
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&pid))
                    .cloned()
                    .unwrap_or_else(|| pid.to_uppercase());
                let mut list: Vec<String> = live
                    .iter()
                    .filter(|(p, _)| p.eq_ignore_ascii_case(&pid))
                    .map(|(_, id)| id.clone())
                    .collect();
                let pending = still_pending(&pid);
                let old = inner
                    .state
                    .projects
                    .get(&key)
                    .map(|p| p.live_terminals.clone())
                    .unwrap_or_default();
                for id in old {
                    if pending.iter().any(|p| p.eq_ignore_ascii_case(&id))
                        && !list.iter().any(|l| l.eq_ignore_ascii_case(&id))
                    {
                        list.push(id);
                    }
                }
                let entry = inner.state.projects.entry(key.clone()).or_default();
                if entry.live_terminals != list {
                    entry.live_terminals = list;
                    changed = true;
                }
                if entry.is_empty() {
                    inner.state.projects.remove(&key);
                }
            }
            changed
        };
        if changed {
            self.touch();
        }
    }

    pub fn live_terminals(&self, project_id: &str) -> Vec<String> {
        self.inner()
            .state
            .projects
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(project_id))
            .map(|(_, p)| p.live_terminals.clone())
            .unwrap_or_default()
    }

    /// Removes the terminals just reopened from the list of live ones.
    pub fn consume_live(self: &Arc<Self>, project_id: &str, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let changed = {
            let mut inner = self.inner();
            let key = inner
                .state
                .projects
                .keys()
                .find(|k| k.eq_ignore_ascii_case(project_id))
                .cloned();
            match key.and_then(|k| inner.state.projects.get_mut(&k).map(|p| (k, p))) {
                Some((k, p)) => {
                    let before = p.live_terminals.len();
                    p.live_terminals
                        .retain(|l| !ids.iter().any(|i| i.eq_ignore_ascii_case(l)));
                    let changed = before != p.live_terminals.len();
                    if p.is_empty() {
                        inner.state.projects.remove(&k);
                    }
                    changed
                }
                None => false,
            }
        };
        if changed {
            self.touch();
        }
    }

    /// Marks the state to be written and wakes the writer (which waits for quiet).
    fn touch(self: &Arc<Self>) {
        self.inner().dirty = true;
        let mut tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        if tx.as_ref().is_some_and(|t| t.send(()).is_ok()) {
            return;
        }
        let (sender, rx) = mpsc::channel::<()>();
        let weak: Weak<StateStore> = Arc::downgrade(self);
        let delay = self.delay;
        let spawned = std::thread::Builder::new()
            .name("cortex-stato".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    loop {
                        match rx.recv_timeout(delay) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    match weak.upgrade() {
                        Some(s) => s.write_if_dirty(),
                        None => return,
                    }
                }
            });
        if spawned.is_ok() {
            let _ = sender.send(());
            *tx = Some(sender);
        }
    }

    /// Writes at once if there is something (at close).
    pub fn flush(&self) {
        self.write_if_dirty();
    }

    fn write_if_dirty(&self) {
        let known = self.known.lock().ok().and_then(|g| g.clone());
        let known = known.and_then(|f| f());
        let mut inner = self.inner();
        if !inner.dirty {
            return;
        }
        inner.dirty = false;
        if let Some(k) = known {
            prune(&mut inner.state.projects, &k.projects);
            prune(&mut inner.state.bots, &k.bots);
        }
        // Read-only: the state stays in memory for this launch.
        if self.gate.check().is_err() {
            return;
        }
        match json_io::write_json_atomic(&self.path, &inner.state) {
            Ok(()) => {
                self.writes.fetch_add(1, Ordering::SeqCst);
            }
            Err(e) => eprintln!("cortex: {STATE_FILE} not written: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_inside_the_folder() {
        for ok in ["README.md", "docs/impl/T11.md", "./a.md", "a b/c.md"] {
            assert!(is_safe_relative(ok), "{ok}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../fuori.md",
            "docs/../../x",
            "a/..",
            "~/x",
            ".",
            "a\0b",
        ] {
            assert!(!is_safe_relative(bad), "{bad:?}");
        }
    }

    #[test]
    fn posto_coerente() {
        let p = StateLocation {
            kind: LocationKind::Project,
            id: None,
        };
        assert_eq!(p.validated(), None);
        let b = StateLocation {
            kind: LocationKind::Bots,
            id: Some("x".into()),
        };
        assert_eq!(b.validated().unwrap().id, None);
    }
}
