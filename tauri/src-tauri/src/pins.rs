//! T23a: pinned notes of an area (the «Pinned» group at the top of its Knowledge column).
//!
//! App state in `tauri-areas.json` (`pinned`, see [`crate::areas_file`]), never written into the note.
//! This store is the **only writer**: the IPC commands (`pins_get`, `pin_note`, `unpin_note`,
//! `pins_reorder`) and, later, T23b's Cortex tools call these functions; every change emits
//! `pins-changed { projectId }` through the sink.
//!
//! Moves are followed here, from the area watcher's groups ([`PinStore::on_changes`]), so a pinned note
//! moved outside Cortex is followed even when it is not open: by file identity (inode), refreshed when
//! Cortex or someone else saves the note. A pinned note gone with no new place waits [`DROP_GRACE`]
//! (the other half of a rename may come in a later group), then it is dropped and remembered for the
//! quiet line «… was deleted and unpinned». A pinned note missing at startup is dropped the same way.
//! Read-only data folder: the pins are read and followed in memory, never written; pin, unpin and
//! reorder are refused.
//!
//! T22c: the same store holds the area icons (`icons`, see [`crate::area_icons`]), the file's only
//! writer: set and removed here, an image in `<data>/area-icons/<UUID>.png`. A vanished area's icon
//! (and its image) goes at the next write. Read-only: the icons are shown, never changed.

use crate::area_icons::{self, AreaIconView, IconKind};
use crate::areas_file::{self, clean_pin_path, AreaIcon, AreasFile};
use crate::chat::store::ProjectRef;
use crate::error::{CortexError, CortexResult};
use crate::files::doc::FileIdentity;
use crate::files::scanner;
use crate::files::watch::Changes;
use crate::gate::WriteGate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// How long a pinned note that disappeared waits for the other half of its rename.
pub const DROP_GRACE: Duration = Duration::from_millis(1500);
/// At most this many «deleted and unpinned» lines per area are remembered.
pub const MAX_NOTICES: usize = 5;

/// What `pins_get` and the pin commands answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinsView {
    pub project_id: String,
    /// Relative paths, in display order (pin time, newest last, unless reordered).
    pub paths: Vec<String>,
    /// Pinned notes found deleted during this launch (newest last): the column's quiet line.
    pub dropped: Vec<String>,
}

/// The `pins-changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinsChanged {
    pub project_id: String,
}

/// The areas that exist now (`projects.json`); `None` if it cannot be read (then nothing is pruned).
pub type KnownAreas = Arc<dyn Fn() -> Option<Vec<String>> + Send + Sync>;
/// Called with the area id after every change.
pub type PinsSink = Arc<dyn Fn(&str) + Send + Sync>;

struct Pending {
    root: PathBuf,
    identity: Option<FileIdentity>,
    since: Instant,
}

#[derive(Default)]
struct Inner {
    file: AreasFile,
    /// (area, path) → the file's identity when last seen.
    identities: HashMap<(String, String), FileIdentity>,
    /// Pinned notes gone from their path, waiting for a new place (or the drop).
    pending: HashMap<(String, String), Pending>,
    dropped: HashMap<String, Vec<String>>,
    /// Area roots seen so far (Cortex's own saves report only the area id).
    roots: HashMap<String, PathBuf>,
    /// T22c: the icons as last written (or read): an image one of them names and no entry names
    /// after a write is deleted.
    icons_before: std::collections::BTreeMap<String, AreaIcon>,
}

pub struct PinStore {
    gate: Arc<WriteGate>,
    dir: PathBuf,
    inner: Mutex<Inner>,
    known: Mutex<Option<KnownAreas>>,
    sink: Mutex<Option<PinsSink>>,
    grace: Duration,
    warning: Option<String>,
    writes: AtomicUsize,
    me: Weak<PinStore>,
}

fn key(id: &str) -> String {
    id.to_uppercase()
}

/// The file is there, with exactly this case (APFS does not tell case apart).
fn exists(root: &Path, rel: &str) -> bool {
    root.join(rel).is_file() && scanner::exists_with_exact_case(root, rel)
}

/// Where a gone note went in this group of changes: the candidate with its identity.
fn find_moved(
    root: &Path,
    path: &str,
    identity: Option<FileIdentity>,
    changes: &Changes,
) -> Option<String> {
    let id = identity?;
    changes
        .move_candidates(path)
        .into_iter()
        .filter_map(|c| clean_pin_path(&c))
        .find(|c| exists(root, c) && FileIdentity::of(&root.join(c)) == Some(id))
}

/// `from` becomes `to` in the list (once: if `to` is already pinned, `from` just goes).
fn replace(list: &mut Vec<String>, from: &str, to: &str) {
    if list.iter().any(|p| p == to) {
        list.retain(|p| p != from);
    } else if let Some(p) = list.iter_mut().find(|p| *p == from) {
        *p = to.to_string();
    }
}

impl PinStore {
    /// Reads `tauri-areas.json` (a corrupt one goes to a backup if the folder is writable).
    pub fn open(gate: Arc<WriteGate>, grace: Duration) -> Arc<Self> {
        let dir = gate.path();
        let loaded = areas_file::load(&dir, gate.check().is_ok());
        Arc::new_cyclic(|me| PinStore {
            gate,
            dir,
            inner: Mutex::new(Inner {
                icons_before: loaded.file.icons.clone(),
                file: loaded.file,
                ..Inner::default()
            }),
            known: Mutex::new(None),
            sink: Mutex::new(None),
            grace,
            warning: loaded.warning,
            writes: AtomicUsize::new(0),
            me: me.clone(),
        })
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    /// Successful writes of `tauri-areas.json` so far.
    pub fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    pub fn set_known(&self, f: KnownAreas) {
        *self.known.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_on_changed(&self, f: PinsSink) {
        *self.sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn emit(&self, area: &str) {
        let s = self.sink.lock().ok().and_then(|g| g.clone());
        if let Some(s) = s {
            s(area);
        }
    }

    fn view_of(g: &Inner, area_id: &str) -> PinsView {
        let k = key(area_id);
        PinsView {
            project_id: area_id.to_string(),
            paths: g.file.pinned.get(&k).cloned().unwrap_or_default(),
            dropped: g.dropped.get(&k).cloned().unwrap_or_default(),
        }
    }

    /// The area's pins (any area id; none for an unknown one).
    pub fn get(&self, area_id: &str) -> PinsView {
        Self::view_of(&self.inner(), area_id)
    }

    /// The areas that have pins.
    pub fn areas(&self) -> Vec<String> {
        self.inner()
            .file
            .pinned
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// T23b: the areas where «Cortex may act here» is off.
    pub fn cortex_off(&self) -> Vec<String> {
        self.inner().file.cortex_off.clone()
    }

    /// T23b: «Cortex may act here» on or off for an area (`tauri-areas.json` `cortexOff`). Returns
    /// the areas where it is off.
    pub fn set_cortex_allowed(&self, area_id: &str, allowed: bool) -> CortexResult<Vec<String>> {
        self.gate.check()?;
        let id = key(area_id);
        let mut g = self.inner();
        let before = g.file.clone();
        let list = &mut g.file.cortex_off;
        let was = list.clone();
        list.retain(|k| *k != id);
        if !allowed {
            list.push(id);
            list.sort();
        }
        if *list != was {
            self.commit(&mut g, before)?;
        }
        Ok(g.file.cortex_off.clone())
    }

    /// T31c: area UUID (uppercase) → the agent of its new chats (absent = Claude Code).
    pub fn default_agents(&self) -> BTreeMap<String, String> {
        self.inner().file.default_agent.clone()
    }

    /// T31c: the agent of an area's new chats (`None` or `claude`: Claude Code, the key removed).
    pub fn set_default_agent(
        &self,
        area_id: &str,
        agent: Option<&str>,
    ) -> CortexResult<BTreeMap<String, String>> {
        self.gate.check()?;
        let id = key(area_id);
        let agent = agent
            .map(|a| a.trim().to_ascii_lowercase())
            .filter(|a| !a.is_empty() && a != "claude");
        let mut g = self.inner();
        let before = g.file.clone();
        let was = g.file.default_agent.get(&id).cloned();
        if was != agent {
            match agent {
                Some(a) => g.file.default_agent.insert(id, a),
                None => g.file.default_agent.remove(&id),
            };
            self.commit(&mut g, before)?;
        }
        Ok(g.file.default_agent.clone())
    }

    /// T22c: the icons of known kinds, for the UI (an image's bytes as a data URL, `None` if gone).
    pub fn icons(&self) -> Vec<AreaIconView> {
        let icons = self.inner().file.icons.clone();
        let dir = area_icons::icons_dir(&self.dir);
        // Review L2: never read through a symbolic link (the folder or the image).
        let real = crate::chat::attachments::real_folders(&self.dir, &dir);
        icons
            .into_iter()
            .filter_map(|(id, icon)| {
                let kind = IconKind::parse(&icon.kind)?;
                let data_url = match kind {
                    IconKind::Image if real && area_icons::safe_image_name(&icon.value) => {
                        let path = dir.join(&icon.value);
                        std::fs::symlink_metadata(&path)
                            .ok()
                            .filter(|m| m.file_type().is_file())
                            .and_then(|_| std::fs::read(&path).ok())
                            .map(|b| area_icons::data_url(&b))
                    }
                    _ => None,
                };
                Some(AreaIconView {
                    project_id: id,
                    kind,
                    value: icon.value,
                    data_url,
                })
            })
            .collect()
    }

    /// T22c: an emoji or a lucide icon for an area (an image: [`Self::set_icon_image`]).
    pub fn set_icon(
        &self,
        area_id: &str,
        kind: IconKind,
        value: &str,
    ) -> CortexResult<Vec<AreaIconView>> {
        self.gate.check()?;
        let ok = match kind {
            IconKind::Emoji => area_icons::valid_emoji(value),
            IconKind::Lucide => area_icons::valid_lucide(value),
            IconKind::Image => false,
        };
        if !ok {
            return Err(CortexError::InvalidData(match kind {
                IconKind::Emoji => "Choose one emoji.".into(),
                IconKind::Lucide => format!("“{value}” is not an icon name."),
                IconKind::Image => "Choose an image file.".into(),
            }));
        }
        self.put_icon(area_id, AreaIcon::new(kind.as_str(), value))?;
        Ok(self.icons())
    }

    /// T22c: an image for an area (the file the user chose, checked and resized in
    /// [`area_icons::icon_png_from`]), stored as `area-icons/<UUID>.png`.
    pub fn set_icon_image(&self, area_id: &str, source: &Path) -> CortexResult<Vec<AreaIconView>> {
        self.gate.check()?;
        let png = area_icons::icon_png_from(source)?;
        let dir = area_icons::icons_dir(&self.dir);
        let linked = || {
            CortexError::Conflict(
                "The area icons folder is a symbolic link: Cortex does not write through it."
                    .into(),
            )
        };
        // Review L2: a symbolic link there is refused, never followed.
        if crate::chat::attachments::is_symlink(&dir) {
            return Err(linked());
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| CortexError::io("creating the icons folder failed", &e))?;
        if !crate::chat::attachments::real_folders(&self.dir, &dir) {
            return Err(linked());
        }
        let name = area_icons::image_name(area_id);
        // The new picture waits beside the old one until the entry is written: a failed write of
        // `tauri-areas.json` leaves the previous icon (and its file) as it was.
        let pending = dir.join(format!(".{name}.new"));
        crate::json_io::write_atomic(&pending, &png)?;
        if let Err(e) = self.put_icon(area_id, AreaIcon::new(IconKind::Image.as_str(), &name)) {
            let _ = std::fs::remove_file(&pending);
            return Err(e);
        }
        std::fs::rename(&pending, dir.join(&name))
            .map_err(|e| CortexError::io("saving the icon failed", &e))?;
        Ok(self.icons())
    }

    /// T22c: back to the initials.
    pub fn remove_icon(&self, area_id: &str) -> CortexResult<Vec<AreaIconView>> {
        self.gate.check()?;
        let id = key(area_id);
        {
            let mut g = self.inner();
            if g.file.icons.contains_key(&id) {
                let before = g.file.clone();
                g.file.icons.remove(&id);
                self.commit(&mut g, before)?;
            }
        }
        Ok(self.icons())
    }

    fn put_icon(&self, area_id: &str, icon: AreaIcon) -> CortexResult<()> {
        let id = key(area_id);
        let mut g = self.inner();
        let mut icon = icon;
        if let Some(old) = g.file.icons.get(&id) {
            // The entry's keys from a newer build stay with the area.
            icon.extra = old.extra.clone();
        }
        let before = g.file.clone();
        g.file.icons.insert(id, icon);
        self.commit(&mut g, before)
    }

    /// The whole file as held now (the tests).
    pub fn snapshot(&self) -> AreasFile {
        self.inner().file.clone()
    }

    /// Drops the entries of vanished areas, then writes (only when the folder is writable).
    fn persist(&self, g: &mut Inner) -> CortexResult<()> {
        let known = self.known.lock().ok().and_then(|k| k.clone());
        if let Some(ids) = known.as_ref().and_then(|f| f()) {
            g.file
                .pinned
                .retain(|k, _| ids.iter().any(|id| id.eq_ignore_ascii_case(k)));
        }
        g.file.pinned.retain(|_, v| !v.is_empty());
        if let Some(ids) = known.as_ref().and_then(|f| f()) {
            g.file
                .cortex_off
                .retain(|k| ids.iter().any(|id| id.eq_ignore_ascii_case(k)));
            g.file
                .icons
                .retain(|k, _| ids.iter().any(|id| id.eq_ignore_ascii_case(k)));
            g.file
                .default_agent
                .retain(|k, _| ids.iter().any(|id| id.eq_ignore_ascii_case(k)));
        }
        self.gate.check()?;
        areas_file::save(&self.dir, &g.file)?;
        self.writes.fetch_add(1, Ordering::SeqCst);
        // T22c: images no entry points at any more (a vanished area, a replaced or removed icon).
        let kept: Vec<&str> = g
            .file
            .icons
            .values()
            .filter(|i| i.kind == IconKind::Image.as_str())
            .map(|i| i.value.as_str())
            .collect();
        // Review L2: only in a real folder, and never a symbolic link (nor what it points at).
        let icons_dir = area_icons::icons_dir(&self.dir);
        let real = crate::chat::attachments::real_folders(&self.dir, &icons_dir);
        for icon in g.icons_before.values() {
            let path = icons_dir.join(&icon.value);
            if real
                && icon.kind == IconKind::Image.as_str()
                && !kept.contains(&icon.value.as_str())
                && area_icons::safe_image_name(&icon.value)
                && !crate::chat::attachments::is_symlink(&path)
            {
                let _ = std::fs::remove_file(path);
            }
        }
        g.icons_before = g.file.icons.clone();
        Ok(())
    }

    /// A change the user asked for: written, or undone if the write fails.
    fn commit(&self, g: &mut Inner, before: AreasFile) -> CortexResult<()> {
        if let Err(e) = self.persist(g) {
            g.file = before;
            return Err(e);
        }
        Ok(())
    }

    /// A change Cortex noticed (move, delete): written when possible, else kept in memory.
    fn persist_quietly(&self, g: &mut Inner) {
        if let Err(e) = self.persist(g) {
            if !matches!(e, CortexError::ReadOnly(_)) {
                eprintln!("cortex: {} not written: {e}", areas_file::AREAS_FILE);
            }
        }
    }

    /// Pins a note or file of the area, at `index` (clamped) or last. Already pinned: moved to
    /// `index` if given, else left where it is.
    pub fn pin(
        &self,
        area: &ProjectRef,
        path: &str,
        index: Option<usize>,
    ) -> CortexResult<PinsView> {
        self.gate.check()?;
        let rel = clean_pin_path(path)
            .ok_or_else(|| CortexError::InvalidData("This path is outside the area.".into()))?;
        let root = PathBuf::from(&area.root_path);
        if !exists(&root, &rel) {
            return Err(CortexError::NotFound(format!("{rel} is not in the area.")));
        }
        let pid = key(&area.id);
        let identity = FileIdentity::of(&root.join(&rel));
        let (view, changed) = {
            let mut g = self.inner();
            g.roots.insert(pid.clone(), root);
            let before = g.file.clone();
            let list = g.file.pinned.entry(pid.clone()).or_default();
            let was = list.clone();
            let at_now = list.iter().position(|p| *p == rel);
            if at_now.is_none() || index.is_some() {
                list.retain(|p| *p != rel);
                let at = index.unwrap_or(list.len()).min(list.len());
                list.insert(at, rel.clone());
            }
            let changed = *list != was;
            if let Some(id) = identity {
                g.identities.insert((pid.clone(), rel.clone()), id);
            }
            g.pending.remove(&(pid.clone(), rel));
            if changed {
                self.commit(&mut g, before)?;
            }
            (Self::view_of(&g, &area.id), changed)
        };
        if changed {
            self.emit(&pid);
        }
        Ok(view)
    }

    /// Unpins a path (not pinned: nothing happens).
    pub fn unpin(&self, area_id: &str, path: &str) -> CortexResult<PinsView> {
        self.gate.check()?;
        let pid = key(area_id);
        let rel = clean_pin_path(path).unwrap_or_default();
        let (view, changed) = {
            let mut g = self.inner();
            let before = g.file.clone();
            let changed = match g.file.pinned.get_mut(&pid) {
                Some(list) if list.contains(&rel) => {
                    list.retain(|p| *p != rel);
                    true
                }
                _ => false,
            };
            if changed {
                g.identities.remove(&(pid.clone(), rel.clone()));
                g.pending.remove(&(pid.clone(), rel));
                self.commit(&mut g, before)?;
            }
            (Self::view_of(&g, area_id), changed)
        };
        if changed {
            self.emit(&pid);
        }
        Ok(view)
    }

    /// The new order: the same paths as now, in another order (else refused, nothing changes).
    pub fn reorder(&self, area_id: &str, paths: &[String]) -> CortexResult<PinsView> {
        self.gate.check()?;
        let pid = key(area_id);
        let wanted: Vec<String> = paths.iter().filter_map(|p| clean_pin_path(p)).collect();
        let (view, changed) = {
            let mut g = self.inner();
            let current = g.file.pinned.get(&pid).cloned().unwrap_or_default();
            let mut a = current.clone();
            let mut b = wanted.clone();
            a.sort();
            b.sort();
            if a != b || wanted.len() != paths.len() {
                return Err(CortexError::Conflict(
                    "The pinned notes changed meanwhile: try again.".into(),
                ));
            }
            let changed = current != wanted;
            if changed {
                let before = g.file.clone();
                g.file.pinned.insert(pid.clone(), wanted);
                self.commit(&mut g, before)?;
            }
            (Self::view_of(&g, area_id), changed)
        };
        if changed {
            self.emit(&pid);
        }
        Ok(view)
    }

    /// A rename done in Cortex (a file, or a folder and what is inside it): the pins follow at once.
    pub fn renamed(&self, area_id: &str, from: &str, to: &str) {
        let (Some(from), Some(to)) = (clean_pin_path(from), clean_pin_path(to)) else {
            return;
        };
        let pid = key(area_id);
        let changed = {
            let mut g = self.inner();
            let Some(list) = g.file.pinned.get(&pid).cloned() else {
                return;
            };
            let mut out = list.clone();
            let mut moves = vec![];
            for p in &list {
                let new = if *p == from {
                    Some(to.clone())
                } else {
                    p.strip_prefix(&format!("{from}/"))
                        .map(|rest| format!("{to}/{rest}"))
                };
                if let Some(n) = new {
                    replace(&mut out, p, &n);
                    moves.push((p.clone(), n));
                }
            }
            if out == list {
                return;
            }
            for (a, b) in moves {
                if let Some(id) = g.identities.remove(&(pid.clone(), a)) {
                    g.identities.insert((pid.clone(), b), id);
                }
            }
            g.file.pinned.insert(pid.clone(), out);
            self.persist_quietly(&mut g);
            true
        };
        if changed {
            self.emit(&pid);
        }
    }

    /// Cortex saved these paths (its own saves never reach [`Self::on_changes`]): a save replaces the
    /// file, so the identity of a pinned one is read again.
    pub fn touched(&self, area_id: &str, paths: &[String]) {
        let pid = key(area_id);
        let mut g = self.inner();
        let Some(root) = g.roots.get(&pid).cloned() else {
            return;
        };
        let pinned = g.file.pinned.get(&pid).cloned().unwrap_or_default();
        for p in paths.iter().filter(|p| pinned.contains(p)) {
            if let Some(id) = FileIdentity::of(&root.join(p)) {
                g.identities.insert((pid.clone(), p.clone()), id);
            }
        }
    }

    /// At startup: the identities of the pinned notes, and those no longer on disk dropped (with the
    /// line). An area whose folder is missing (an unplugged disk) keeps its pins.
    pub fn check_areas(&self, areas: &[ProjectRef]) {
        let mut changed = vec![];
        {
            let mut g = self.inner();
            for area in areas {
                let pid = key(&area.id);
                let root = PathBuf::from(&area.root_path);
                if !root.is_dir() {
                    continue;
                }
                g.roots.insert(pid.clone(), root.clone());
                let list = g.file.pinned.get(&pid).cloned().unwrap_or_default();
                let mut kept = vec![];
                for p in list.iter() {
                    if exists(&root, p) {
                        if let Some(id) = FileIdentity::of(&root.join(p)) {
                            g.identities.insert((pid.clone(), p.clone()), id);
                        }
                        kept.push(p.clone());
                    } else {
                        Self::notice(&mut g, &pid, p);
                    }
                }
                if kept != list {
                    g.file.pinned.insert(pid.clone(), kept);
                    changed.push(pid);
                }
            }
            if !changed.is_empty() {
                self.persist_quietly(&mut g);
            }
        }
        for pid in changed {
            self.emit(&pid);
        }
    }

    fn notice(g: &mut Inner, pid: &str, path: &str) {
        let list = g.dropped.entry(pid.to_string()).or_default();
        list.retain(|p| p != path);
        list.push(path.to_string());
        if list.len() > MAX_NOTICES {
            let extra = list.len() - MAX_NOTICES;
            list.drain(..extra);
        }
        g.identities.remove(&(pid.to_string(), path.to_string()));
    }

    /// A group of the area watcher's changes: pinned notes moved are followed, those gone wait for the
    /// drop ([`Self::sweep`]).
    pub fn on_changes(&self, area: &ProjectRef, changes: &Changes) {
        let pid = key(&area.id);
        let root = PathBuf::from(&area.root_path);
        let now = Instant::now();
        let mut waiting = false;
        let changed = {
            let mut g = self.inner();
            g.roots.insert(pid.clone(), root.clone());
            let list = g.file.pinned.get(&pid).cloned().unwrap_or_default();
            if list.is_empty() {
                return;
            }
            let mut out = list.clone();
            for path in &list {
                let touched = changes.rescan
                    || changes
                        .paths
                        .iter()
                        .any(|p| path == p || path.starts_with(&format!("{p}/")));
                if !touched {
                    continue;
                }
                let k = (pid.clone(), path.clone());
                if exists(&root, path) {
                    // Saved or replaced in place: the same note, maybe a new inode.
                    if let Some(id) = FileIdentity::of(&root.join(path)) {
                        g.identities.insert(k.clone(), id);
                    }
                    g.pending.remove(&k);
                    continue;
                }
                let recorded = g.identities.get(&k).copied();
                if let Some(to) = find_moved(&root, path, recorded, changes) {
                    replace(&mut out, path, &to);
                    g.identities.remove(&k);
                    if let Some(id) = recorded {
                        g.identities.insert((pid.clone(), to), id);
                    }
                    g.pending.remove(&k);
                    continue;
                }
                g.pending.entry(k).or_insert(Pending {
                    root: root.clone(),
                    identity: recorded,
                    since: now,
                });
                waiting = true;
            }
            // Gone in an earlier group: the rename's other half may be in this one.
            let earlier: Vec<(String, Option<FileIdentity>)> = g
                .pending
                .iter()
                .filter(|((a, p), _)| *a == pid && out.contains(p))
                .map(|((_, p), v)| (p.clone(), v.identity))
                .collect();
            for (path, identity) in earlier {
                let k = (pid.clone(), path.clone());
                if exists(&root, &path) {
                    g.pending.remove(&k);
                } else if let Some(to) = find_moved(&root, &path, identity, changes) {
                    replace(&mut out, &path, &to);
                    g.pending.remove(&k);
                    g.identities.remove(&k);
                    if let Some(id) = identity {
                        g.identities.insert((pid.clone(), to), id);
                    }
                }
            }
            if out != list {
                g.file.pinned.insert(pid.clone(), out);
                self.persist_quietly(&mut g);
                true
            } else {
                false
            }
        };
        if waiting {
            self.schedule_sweep();
        }
        if changed {
            self.emit(&pid);
        }
    }

    /// Pinned notes gone for at least the grace time and still not back: dropped, with the line.
    pub fn sweep(&self, now: Instant) {
        let mut changed: Vec<String> = vec![];
        {
            let mut g = self.inner();
            let due: Vec<((String, String), PathBuf)> = g
                .pending
                .iter()
                .filter(|(_, v)| now.saturating_duration_since(v.since) >= self.grace)
                .map(|(k, v)| (k.clone(), v.root.clone()))
                .collect();
            for ((pid, path), root) in due {
                g.pending.remove(&(pid.clone(), path.clone()));
                if exists(&root, &path) {
                    continue;
                }
                let gone = match g.file.pinned.get_mut(&pid) {
                    Some(list) if list.contains(&path) => {
                        list.retain(|p| *p != path);
                        true
                    }
                    _ => false,
                };
                if gone {
                    Self::notice(&mut g, &pid, &path);
                    if !changed.contains(&pid) {
                        changed.push(pid);
                    }
                }
            }
            if !changed.is_empty() {
                self.persist_quietly(&mut g);
            }
        }
        for pid in changed {
            self.emit(&pid);
        }
    }

    /// Notes waiting for the drop (the tests).
    pub fn pending(&self) -> usize {
        self.inner().pending.len()
    }

    fn schedule_sweep(&self) {
        let me = self.me.clone();
        let wait = self.grace + Duration::from_millis(20);
        let _ = std::thread::Builder::new()
            .name("pins-sweep".into())
            .spawn(move || {
                std::thread::sleep(wait);
                if let Some(s) = me.upgrade() {
                    s.sweep(Instant::now());
                }
            });
    }
}
