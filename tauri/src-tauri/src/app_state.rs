//! T11: dove eri rimasto, in `<data>/tauri-state.json`.
//!
//! Separato da `tauri-settings.json`: le impostazioni sono scelte, lo stato cambia di continuo.
//! Finestra, ultimo posto (`location`, gli stessi casi di `Selection` nella UI) e, per ogni
//! progetto e bot, tab del riquadro e della barra 2, chat, terminale, Sessione, file e file accanto.
//! `liveTerminals` (i terminali vivi alla chiusura) lo scrive solo Rust.
//!
//! Scrittura atomica e **accorpata**: [`STATE_DEBOUNCE`] dopo l'ultima modifica, e alla chiusura
//! ([`StateStore::flush`]). In sola lettura lo stato resta in memoria. File illeggibile: backup
//! accanto e predefiniti. Chiavi sconosciute ignorate, valori sbagliati scartati uno per uno, voci
//! di progetti o bot che non esistono più tolte alla scrittura successiva.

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
/// Quanto aspettare dall'ultima modifica prima di scrivere.
pub const STATE_DEBOUNCE: Duration = Duration::from_millis(500);

/// I tab del riquadro che si ricordano (`settings` è la pagina Impostazioni di un bot).
pub const PANES: [&str; 6] = ["chat", "terminal", "files", "agents", "session", "settings"];
/// I tab della barra 2.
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

/// L'ultimo posto: `id` solo per progetto e bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateLocation {
    pub kind: LocationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl StateLocation {
    /// Coerente: progetto e bot con un UUID, gli altri senza id.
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

/// Posizione e dimensione in punti (logici), come `WebviewWindowBuilder::position`/`inner_size`.
/// La posizione è quella esterna (con la barra del titolo), la dimensione quella interna.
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

/// Lo stato di un progetto o di un bot. Tutto facoltativo: ciò che manca si apre come sempre.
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
    /// Relativo alla cartella del progetto o del bot, mai assoluto né con `..`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_file: Option<String>,
    /// I terminali vivi alla chiusura, dal più recente. Lo scrive solo Rust.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_terminals: Vec<String>,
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
    /// Per id del progetto.
    pub projects: BTreeMap<String, PlaceState>,
    /// Per id del bot (senza `bot:`).
    pub bots: BTreeMap<String, PlaceState>,
}

impl Default for AppStateFile {
    fn default() -> Self {
        AppStateFile {
            version: STATE_VERSION,
            window: None,
            location: None,
            projects: BTreeMap::new(),
            bots: BTreeMap::new(),
        }
    }
}

/// Le modifiche della UI: il posto e, per luogo (id del progetto o `bot:<UUID>`), il suo stato
/// intero (sostituisce quello salvato; `liveTerminals` resta quello di Rust).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<StateLocation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, PlaceState>,
}

/* ---------- Controlli ---------- */

/// Un percorso relativo che resta dentro la cartella: niente assoluti, niente `..`, niente `~`
/// iniziale, niente byte nulli (stessi confini di `files::doc::resolve`, senza toccare il disco).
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

/// Tiene solo i valori validi (gli altri come se mancassero).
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
        live_terminals: live,
    }
}

/// Un campo alla volta: un valore del tipo sbagliato vale «assente».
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
        live_terminals: v
            .get("liveTerminals")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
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

/// Dal JSON, tollerante: `None` se non è un oggetto o se viene da una versione più recente.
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
    })
}

/// Senza `tauri-state.json`: il posto viene da `lastLocation` di `tauri-settings.json` (T0), che da
/// T11 si legge soltanto.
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

/// Il risultato della lettura all'avvio.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub state: AppStateFile,
    pub warning: Option<String>,
    /// Il file c'era (altrimenti lo stato viene dalla migrazione).
    pub existed: bool,
}

/// Legge lo stato. Mancante: migrazione da `lastLocation`. Illeggibile: backup accanto (solo se
/// la cartella è scrivibile) e predefiniti.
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
        Err(e) => return fresh(Some(format!("{STATE_FILE} non leggibile: {e}")), true),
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
                    "{STATE_FILE} illeggibile, spostato in {}: si riparte dai predefiniti.",
                    b.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(_) => format!("{STATE_FILE} illeggibile e non spostabile."),
            };
            Loaded {
                state: AppStateFile::default(),
                warning: Some(warning),
                existed: true,
            }
        }
        None => Loaded {
            state: AppStateFile::default(),
            warning: Some(format!("{STATE_FILE} illeggibile, lasciato dov'è.")),
            existed: true,
        },
    }
}

/// Applica una modifica della UI. Un percorso fuori dalla cartella (assoluto, con `..`) o un posto
/// incoerente è rifiutato e niente cambia. Vero se qualcosa è cambiato.
pub fn apply_patch(state: &mut AppStateFile, patch: AppStatePatch) -> CortexResult<bool> {
    let location = match patch.location {
        Some(l) => Some(l.validated().ok_or_else(|| {
            CortexError::InvalidData("Posto non valido nello stato della finestra.".into())
        })?),
        None => None,
    };
    let mut places = Vec::new();
    for (key, place) in patch.places {
        for f in [&place.file, &place.side_file].into_iter().flatten() {
            if !is_safe_relative(f) {
                return Err(CortexError::InvalidData(format!(
                    "Percorso non valido nello stato: «{f}» (solo relativo, dentro la cartella)."
                )));
            }
        }
        let (bot, id) = match crate::bots::place_bot_id(&key) {
            Some(b) => (true, b),
            None if crate::chat::model::is_uuid(&key) => (false, key),
            None => {
                return Err(CortexError::InvalidData(format!(
                    "Luogo sconosciuto nello stato: «{key}»."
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

/* ---------- Il negozio con la scrittura accorpata ---------- */

/// Progetti e bot che esistono adesso (per togliere le voci vecchie alla scrittura).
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
    /// Legge il file (o migra da `lastLocation`) e prepara la scrittura accorpata.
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

    /// Le scritture riuscite finora (i test contano gli accorpamenti).
    pub fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    pub fn set_known(&self, f: KnownFn) {
        *self.known.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn snapshot(&self) -> AppStateFile {
        self.inner().state.clone()
    }

    /// Una modifica della UI (accorpata).
    pub fn update(self: &Arc<Self>, patch: AppStatePatch) -> CortexResult<()> {
        let changed = apply_patch(&mut self.inner().state, patch)?;
        if changed {
            self.touch();
        }
        Ok(())
    }

    /// La geometria della finestra (dagli eventi `Moved`/`Resized`, accorpati).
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

    /// I terminali vivi alla chiusura (`(progetto, terminale)`, dal più recente). Per ogni
    /// progetto: i vivi adesso, poi quelli della lista precedente ancora «in pausa · riavvio»
    /// (`still_pending`), così chi non è stato riaperto resta in lista.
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

    /// Toglie dalla lista dei vivi i terminali appena riaperti.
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

    /// Segna lo stato da scrivere e sveglia lo scrittore (che aspetta la quiete).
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

    /// Scrive subito se c'è qualcosa (alla chiusura).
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
        // Sola lettura: lo stato resta in memoria per questa apertura.
        if self.gate.check().is_err() {
            return;
        }
        match json_io::write_json_atomic(&self.path, &inner.state) {
            Ok(()) => {
                self.writes.fetch_add(1, Ordering::SeqCst);
            }
            Err(e) => eprintln!("cortex: {STATE_FILE} non scritto: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percorsi_relativi_dentro_la_cartella() {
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
