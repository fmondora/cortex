//! T25a (I27): in-app updates through `tauri-plugin-updater`, **inert without a key**.
//!
//! - The plugin is registered only when its config (`plugins.updater` of the bundled config, which only
//!   CI adds through an overlay, or `CORTEX_UPDATER_CONFIG` in **debug builds only**) has a non-empty
//!   `pubkey` and at least one endpoint. Otherwise nothing is registered, no timer runs and no request
//!   is made: About says so.
//! - A check after the window is shown (the WebView asks after its first paint, never on the
//!   cold-open path), then every 6 h, plus «Check for updates». One check at a time.
//! - The update path never reads or writes the data folder.
//!
//! T35 (I34, docs/impl/T35-updates-in-about.md): one flow on macOS and Windows, shown in About.
//! - **Download** (only on the click): the plugin downloads into memory and verifies the signature;
//!   the bytes and the manifest are then kept on disk in the stage folder (`<app cache dir>/updates`,
//!   outside the data folder), state `ready`. **Cancel** aborts the download task: nothing is written.
//! - **Restart now**: the normal quit path (`request_restart`), at whose very end [`Updates::finish_at_exit`]
//!   installs the kept update and the app relaunches (macOS: Tauri's restart; Windows: the NSIS installer
//!   reopens Cortex). **Later**: the same install at the end of the next quit (no relaunch), or at the next
//!   launch before the window opens ([`Updates::install_at_launch`]).
//! - Before installing, the plugin rebuilds the update from the kept manifest (`restore_update`, offline,
//!   `requireSignedVersion` forced) and `install` verifies the bytes again. A kept update that is not
//!   newer than the running app, or does not verify, is deleted, not installed.
//! - Debug builds never install: Restart now, and a kept update found at launch, go to the recorder.
//! - After an install on macOS `com.apple.quarantine` is removed from the bundle (`platform::update`).
//! - A translocated app (macOS: never moved out of a quarantined download) cannot be replaced: About
//!   says so and Download is refused.
//! - A newer release whose manifest has no entry for this platform reads as «up to date» (T30c).
//!
//! T35c (review fixes): only the instance that holds the data folder's lock installs (M1), and only into the
//! bundle recorded at Download (M1); a kept update not newer than the bundle on disk is deleted (L4); a failed
//! install is shown in About after the relaunch (L1); debug builds never share the release stage folder (L5);
//! a build installed by an update says so to the Keychain errors (M3, `platform::secrets`).

use chrono::{DateTime, Duration as CDuration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Debug builds only: a JSON file with the plugin's config (`pubkey`, `endpoints`, …).
pub const ENV_CONFIG: &str = "CORTEX_UPDATER_CONFIG";
/// T35, debug builds only: the stage folder (the smokes keep it in /tmp).
pub const ENV_STAGE_DIR: &str = "CORTEX_UPDATE_DIR";
/// Between two automatic checks.
pub const CHECK_INTERVAL_HOURS: i64 = 6;
/// T35c (review L2): neutral, true of every inert build (no key, or an ad-hoc build without the opt-in).
pub const NOT_CONFIGURED: &str = "Updates are not enabled in this build.";
/// T35c (review M1): a second Cortex on the same data folder (read-only) neither downloads nor installs.
pub const NOT_OWNER: &str = "Another Cortex is open on this data folder: update from that one.";
pub const REFUSED: &str = "The update was refused: its signature does not verify.";
pub const TRANSLOCATED: &str = "Cortex runs from a temporary location because it was opened without being moved to Applications: move it to Applications to get updates.";
pub const NOT_REPLACEABLE: &str = "Cortex is in a folder you cannot write to, so it cannot update itself: move it to Applications (or a folder of yours) to get updates.";
/// T35: the commit and the build date `build.rs` embedded (About: «0.2.0 · <commit> · <date>»).
pub const COMMIT: &str = env!("CORTEX_COMMIT");
pub const BUILD_DATE: &str = env!("CORTEX_BUILD_DATE");
const STAGE_BIN: &str = "update.bin";
const STAGE_JSON: &str = "update.json";
/// T35c (review L1): the last install's error, one line, shown in About after the relaunch.
const LAST_ERROR: &str = "last-install-error";
/// T35c (review M3): the version an in-app update installed (the next launch knows it was updated).
const INSTALLED: &str = "installed.json";

/// The plugin config to register, or `None` (the inert build). `bundled` is `plugins.updater` of the
/// app config; `override_json` the debug-only file. Pure.
///
/// Rules: a non-empty `pubkey`, at least one endpoint that parses as a URL: `https://` only in the
/// bundled config (review fix N2: the plugin refuses plain HTTP without the `dangerous…` switch, which
/// the bundled config never keeps), `http://` too in the debug override (the loopback smoke);
/// `requireSignedVersion` is always on (a manifest cannot pair a new version with an older artifact).
pub fn resolve(bundled: Option<&Value>, override_json: Option<Value>) -> Option<Value> {
    let from_override = override_json.is_some();
    let mut v = override_json.or_else(|| bundled.cloned())?;
    let obj = v.as_object_mut()?;
    let pubkey = obj
        .get("pubkey")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if pubkey.is_empty() {
        return None;
    }
    let endpoints: Vec<String> = obj
        .get("endpoints")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|e| url_ok(e, from_override))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    if endpoints.is_empty() {
        return None;
    }
    obj.insert("endpoints".into(), Value::from(endpoints));
    if !from_override {
        obj.retain(|k, _| !k.to_lowercase().starts_with("dangerous"));
    }
    obj.insert("requireSignedVersion".into(), Value::Bool(true));
    Some(v)
}

fn url_ok(e: &str, allow_http: bool) -> bool {
    let e = e.trim();
    let scheme = if e.starts_with("https://") {
        "https://"
    } else if allow_http && e.starts_with("http://") {
        "http://"
    } else {
        return false;
    };
    e.len() > scheme.len()
}

/// The debug override's JSON (`CORTEX_UPDATER_CONFIG`). Compiled out of release builds.
#[cfg(debug_assertions)]
pub fn override_from_env() -> Option<Value> {
    let path = std::env::var(ENV_CONFIG).ok()?;
    let text = std::fs::read_to_string(path.trim()).ok()?;
    serde_json::from_str(&text).ok()
}

/// Release builds ignore `CORTEX_UPDATER_CONFIG`: only the bundled config counts.
#[cfg(not(debug_assertions))]
pub fn override_from_env() -> Option<Value> {
    None
}

/// When the automatic checks run (pure, on an injectable time): the first right after the window is
/// shown, then every 6 h from the start of the previous one; never two at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Schedule {
    next: Option<DateTime<Utc>>,
    running: bool,
}

impl Schedule {
    pub fn interval() -> CDuration {
        CDuration::hours(CHECK_INTERVAL_HOURS)
    }

    /// The window is shown: the first check is due now (once).
    pub fn window_shown(&mut self, now: DateTime<Utc>) {
        if self.next.is_none() {
            self.next = Some(now);
        }
    }

    pub fn next(&self) -> Option<DateTime<Utc>> {
        self.next
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Whether a check starts now: automatic ones only when due, manual ones whenever none runs.
    /// A started check sets the next automatic one 6 h later.
    pub fn begin(&mut self, now: DateTime<Utc>, manual: bool) -> bool {
        if self.running {
            return false;
        }
        if !manual && !self.next.is_some_and(|n| now >= n) {
            return false;
        }
        self.running = true;
        self.next = Some(now + Self::interval());
        true
    }

    pub fn end(&mut self) {
        self.running = false;
    }
}

/// What About shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UpdateState {
    NotConfigured,
    /// Configured, no check yet.
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading {
        received: u64,
        total: Option<u64>,
    },
    Refused {
        message: String,
    },
    /// Offline, HTTP error, unreadable manifest, a write that failed: a quiet line, no Attention.
    Failed {
        message: String,
    },
    /// T35: downloaded, verified and kept on disk: «Restart now» / «Later».
    Ready,
    /// T35: «Later»: it installs at the next quit or launch.
    Later,
    /// T35: «Restart now»: Cortex is quitting to install it.
    Installing,
    /// T35, debug builds: Restart now gave the verified update to the recorder; nothing installed.
    Recorded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub configured: bool,
    pub current_version: String,
    /// T35: the short commit hash and the UTC build date of this build.
    pub commit: String,
    pub build_date: String,
    /// T35: an ad-hoc macOS build with the opt-in (About: «Updates from GitHub (not Apple-signed)»).
    pub unsigned_updates: bool,
    /// T35: why Download is not possible here (a translocated app), if it is not.
    pub blocked: Option<String>,
    pub state: UpdateState,
    /// The update found, while there is one to install.
    pub update: Option<UpdateInfo>,
    /// This build records the verified update instead of installing it (debug builds).
    pub records_only: bool,
    /// T35c (review L1): why the last install failed, shown after the relaunch.
    pub last_install_error: Option<String>,
}

/// A verified update the recorder received instead of installing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub version: String,
    pub bytes: usize,
    pub sha256: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// T35: an update kept on disk: its bytes (verified by the plugin when downloaded) and the manifest
/// the plugin rebuilds it from. T35c: the app bundle it was downloaded for (`None`: a bare executable).
#[derive(Debug, Clone, PartialEq)]
pub struct Staged {
    pub version: String,
    pub manifest: Value,
    pub bytes: Vec<u8>,
    pub bundle: Option<PathBuf>,
}

/// Writes the update into `dir` (created if missing): the bytes, then the description; each through a
/// temporary name and a rename, so a half-written update is never read as one. `bundle`: the app the
/// Download was made from, the only one this update may replace (review M1).
pub fn stage_write(
    dir: &Path,
    version: &str,
    manifest: &Value,
    bytes: &[u8],
    bundle: Option<&Path>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let _ = std::fs::remove_file(dir.join(STAGE_JSON));
    let tmp = dir.join(format!("{STAGE_BIN}.part"));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dir.join(STAGE_BIN))?;
    let desc = serde_json::json!({
        "version": version,
        "sha256": sha256_hex(bytes),
        "manifest": manifest,
        "bundle": bundle.map(|b| b.to_string_lossy().into_owned()),
    });
    let tmp = dir.join(format!("{STAGE_JSON}.part"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(&desc).unwrap_or_default())?;
    std::fs::rename(&tmp, dir.join(STAGE_JSON))
}

/// The kept update, if there is a complete one whose bytes are those that were kept (sha256). The
/// signature is verified by the plugin before any install, not here.
pub fn stage_read(dir: &Path) -> Option<Staged> {
    let desc: Value = serde_json::from_slice(&std::fs::read(dir.join(STAGE_JSON)).ok()?).ok()?;
    let version = desc.get("version")?.as_str()?.to_string();
    let sha = desc.get("sha256")?.as_str()?.to_string();
    let manifest = desc.get("manifest")?.clone();
    let bundle = desc.get("bundle").and_then(Value::as_str).map(PathBuf::from);
    let bytes = std::fs::read(dir.join(STAGE_BIN)).ok()?;
    (sha256_hex(&bytes) == sha).then_some(Staged {
        version,
        manifest,
        bytes,
        bundle,
    })
}

/// Whether anything of an update is kept (complete or not).
pub fn stage_exists(dir: &Path) -> bool {
    [STAGE_BIN, STAGE_JSON]
        .iter()
        .any(|f| dir.join(f).exists() || dir.join(format!("{f}.part")).exists())
}

/// Deletes the kept update (only Cortex's own files in the folder).
pub fn stage_clear(dir: &Path) {
    for f in [STAGE_BIN, STAGE_JSON] {
        let _ = std::fs::remove_file(dir.join(f));
        let _ = std::fs::remove_file(dir.join(format!("{f}.part")));
    }
}

/// T35c (review L1): keeps the install's error for About after the relaunch (one line).
pub fn last_error_write(dir: &Path, message: &str) {
    let line: String = message.replace(['\n', '\r'], " ").chars().take(500).collect();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(LAST_ERROR), line);
}

/// T35c (review L1): the last install's error, read once and deleted.
pub fn last_error_take(dir: &Path) -> Option<String> {
    let p = dir.join(LAST_ERROR);
    let text = std::fs::read_to_string(&p).ok();
    let _ = std::fs::remove_file(&p);
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// T35c (review M3): an in-app update installed `version`.
fn installed_write(dir: &Path, version: &str) {
    let _ = std::fs::write(
        dir.join(INSTALLED),
        serde_json::json!({ "version": version }).to_string(),
    );
}

/// T35c (review M3): whether the running version is the one an in-app update installed (its new ad-hoc
/// code identity may have reset Keychain access).
pub fn installed_by_update(dir: &Path, current_version: &str) -> bool {
    std::fs::read(dir.join(INSTALLED))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("version").and_then(Value::as_str).map(String::from))
        .is_some_and(|v| v == current_version)
}

/// `MAJOR.MINOR.PATCH` (what the release tags allow), else `None`.
fn triple(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.trim().split('.').map(|p| p.parse::<u64>().ok());
    let t = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(t)
}

/// T35c (review L4): `CFBundleShortVersionString` of an app bundle on disk (an XML Info.plist, as the Tauri
/// bundler writes it); `None` when unreadable.
pub fn bundle_version(bundle: &Path) -> Option<String> {
    let text = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let after = &text[text.find("<key>CFBundleShortVersionString</key>")? ..];
    let start = after.find("<string>")? + "<string>".len();
    let end = after[start..].find("</string>")? + start;
    Some(after[start..end].trim().to_string())
}

/// T35c (review L4): whether `kept` is newer than the version on disk. Unknown on either side: `true`
/// (the plugin's own check against the running app still applies).
pub fn newer_than_disk(kept: &str, on_disk: Option<&str>) -> bool {
    match (triple(kept), on_disk.and_then(triple)) {
        (Some(k), Some(d)) => k > d,
        _ => true,
    }
}

/// The stage folder: `CORTEX_UPDATE_DIR` in debug builds, else `<app cache dir>/updates`. `None` when
/// it would sit inside the data folder (the update path never touches it). T35c (review L5): a debug
/// build without `CORTEX_UPDATE_DIR` uses `<app cache dir>/updates-dev`, never the release app's folder.
pub fn stage_dir_for(cache_dir: Option<PathBuf>, data_dir: &Path) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    let over = std::env::var_os(ENV_STAGE_DIR)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    #[cfg(not(debug_assertions))]
    let over: Option<PathBuf> = None;
    let leaf = if cfg!(debug_assertions) {
        "updates-dev"
    } else {
        "updates"
    };
    let dir = over.or_else(|| cache_dir.map(|c| c.join(leaf)))?;
    if dir.starts_with(data_dir) || data_dir.starts_with(&dir) {
        return None;
    }
    Some(dir)
}

type Emit = Arc<dyn Fn(&UpdateView) + Send + Sync>;
type Cancel = Box<dyn Fn() + Send + Sync>;

pub struct Updates {
    configured: bool,
    current_version: String,
    unsigned_updates: AtomicBool,
    blocked: Option<String>,
    records_only: bool,
    /// T35c (review M1): the app bundle this process runs from (`None`: a bare executable).
    bundle: Option<PathBuf>,
    /// T35c (review M1): this process holds the data folder's instance lock (set in `setup`).
    owner: AtomicBool,
    /// T35c (review L1): the error of the last install, read at launch.
    last_install_error: Mutex<Option<String>>,
    state: Mutex<UpdateState>,
    schedule: Mutex<Schedule>,
    pending: Mutex<Option<tauri_plugin_updater::Update>>,
    /// T35: where the verified update is kept (set in `setup`, from the app's cache folder).
    stage_dir: Mutex<Option<PathBuf>>,
    /// T35: aborts the running download (Cancel).
    cancel: Mutex<Option<Cancel>>,
    cancelled: AtomicBool,
    /// T35: «Restart now» in a build that installs: the quit path installs and relaunches.
    restart_requested: AtomicBool,
    recorded: Mutex<Vec<Recorded>>,
    downloading: AtomicBool,
    timer: AtomicBool,
    /// Download clicks that reached a download (the smoke: none before the click).
    downloads: AtomicUsize,
    emit: Mutex<Option<Emit>>,
}

impl Updates {
    pub fn new(configured: bool, current_version: &str) -> Arc<Self> {
        Self::with_recorder(configured, current_version, cfg!(debug_assertions))
    }

    /// `new` with the recorder chosen by the caller (the tests).
    pub fn with_recorder(configured: bool, current_version: &str, records_only: bool) -> Arc<Self> {
        let exe = std::env::current_exe().ok();
        let blocked = exe.as_deref().and_then(blocked_reason);
        let bundle = exe
            .as_deref()
            .and_then(crate::platform::update::installed_bundle);
        Arc::new(Updates {
            configured,
            current_version: current_version.into(),
            unsigned_updates: AtomicBool::new(false),
            blocked,
            records_only,
            bundle,
            owner: AtomicBool::new(false),
            last_install_error: Mutex::new(None),
            state: Mutex::new(if configured {
                UpdateState::Idle
            } else {
                UpdateState::NotConfigured
            }),
            schedule: Mutex::new(Schedule::default()),
            pending: Mutex::new(None),
            stage_dir: Mutex::new(None),
            cancel: Mutex::new(None),
            cancelled: AtomicBool::new(false),
            restart_requested: AtomicBool::new(false),
            recorded: Mutex::new(vec![]),
            downloading: AtomicBool::new(false),
            timer: AtomicBool::new(false),
            downloads: AtomicUsize::new(0),
            emit: Mutex::new(None),
        })
    }

    /// T35: the build's opt-in flag (`plugins.cortex.unsignedMacUpdates` of the bundled config).
    pub fn set_unsigned_updates(&self, on: bool) {
        self.unsigned_updates
            .store(on && self.configured, Ordering::SeqCst);
    }

    pub fn configured(&self) -> bool {
        self.configured
    }

    /// T35c (review M1): whether this process holds the instance lock (only then it downloads or installs).
    pub fn set_owner(&self, owner: bool) {
        self.owner.store(owner, Ordering::SeqCst);
    }

    fn owner(&self) -> bool {
        self.owner.load(Ordering::SeqCst)
    }

    /// T35c (review L1): at launch, the error the last install left (shown in About).
    pub fn load_last_install_error(&self) {
        let Some(dir) = self.stage_dir() else { return };
        if !self.owner() {
            return;
        }
        *self
            .last_install_error
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = last_error_take(&dir);
    }

    /// T35c (review M3): this launch runs the version an in-app update installed.
    pub fn installed_by_update(&self) -> bool {
        self.stage_dir()
            .is_some_and(|d| installed_by_update(&d, &self.current_version))
    }

    pub fn set_emit(&self, f: Emit) {
        *self.emit.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn set_stage_dir(&self, dir: Option<PathBuf>) {
        *self.stage_dir.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    }

    pub fn stage_dir(&self) -> Option<PathBuf> {
        self.stage_dir
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn state(&self) -> UpdateState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn view(&self) -> UpdateView {
        let state = self.state();
        let update = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|u| UpdateInfo {
                version: u.version.clone(),
                notes: u.body.clone().filter(|b| !b.trim().is_empty()),
            });
        UpdateView {
            configured: self.configured,
            current_version: self.current_version.clone(),
            commit: COMMIT.into(),
            build_date: BUILD_DATE.into(),
            unsigned_updates: self.unsigned_updates.load(Ordering::SeqCst),
            blocked: self.blocked.clone().filter(|_| self.configured),
            state,
            update,
            records_only: self.records_only,
            last_install_error: self
                .last_install_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    fn set(&self, s: UpdateState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = s;
        let emit = self.emit.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(f) = emit {
            f(&self.view());
        }
    }

    pub fn recorded(&self) -> Vec<Recorded> {
        self.recorded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }

    /// The window is shown. `true` once, and only when configured: the caller starts the timer.
    /// The inert build never starts one.
    pub fn window_shown(&self, now: DateTime<Utc>) -> bool {
        if !self.configured {
            return false;
        }
        self.schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .window_shown(now);
        !self.timer.swap(true, Ordering::SeqCst)
    }

    fn busy(&self) -> bool {
        matches!(
            self.state(),
            UpdateState::Downloading { .. }
                | UpdateState::Ready
                | UpdateState::Later
                | UpdateState::Installing
        ) || self.downloading.load(Ordering::SeqCst)
    }

    /// A check, if one may start now (automatic: when due; manual: whenever none runs).
    pub async fn check(&self, app: &tauri::AppHandle, now: DateTime<Utc>, manual: bool) {
        use tauri_plugin_updater::UpdaterExt;
        if !self.configured || self.busy() {
            return;
        }
        if !self
            .schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .begin(now, manual)
        {
            return;
        }
        self.set(UpdateState::Checking);
        let result = match app.updater() {
            Ok(u) => u.check().await,
            Err(e) => Err(e),
        };
        let next = match result {
            Ok(Some(u)) => {
                *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(u);
                UpdateState::Available
            }
            Ok(None) => {
                *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
                UpdateState::UpToDate
            }
            Err(e) => {
                let state = check_error_state(&e);
                if state == UpdateState::UpToDate {
                    *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                state
            }
        };
        self.schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .end();
        self.set(next);
    }

    /// Whether Download may start now (an update found, nothing downloading or kept).
    fn may_download(&self) -> Result<(), String> {
        if let Some(b) = &self.blocked {
            return Err(b.clone());
        }
        if !self.owner() {
            return Err(NOT_OWNER.into());
        }
        match self.state() {
            UpdateState::Available | UpdateState::Refused { .. } | UpdateState::Failed { .. } => {}
            UpdateState::Downloading { .. } => return Err("The update is already downloading.".into()),
            UpdateState::Ready | UpdateState::Later | UpdateState::Installing => {
                return Err("The update is downloaded: Restart now installs it.".into())
            }
            _ => return Err("There is no update to download.".into()),
        }
        Ok(())
    }

    /// The Download click: the plugin downloads and verifies (in a task Cancel can abort), then the
    /// verified update is kept on disk. A signature that does not verify keeps nothing.
    pub async fn download(self: &Arc<Self>) -> Result<(), String> {
        let Some(update) = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        else {
            return Err("There is no update to download.".into());
        };
        self.may_download()?;
        if self.downloading.swap(true, Ordering::SeqCst) {
            return Err("The update is already downloading.".into());
        }
        self.cancelled.store(false, Ordering::SeqCst);
        self.downloads.fetch_add(1, Ordering::SeqCst);
        self.set(UpdateState::Downloading {
            received: 0,
            total: None,
        });
        let me = Arc::clone(self);
        let task_update = update.clone();
        let task = tauri::async_runtime::spawn(async move {
            let mut received: u64 = 0;
            let mut last_emit: u64 = 0;
            task_update
                .download(
                    |chunk, total| {
                        received += chunk as u64;
                        // Progress at most every 256 KB (events are for rare changes).
                        if received - last_emit >= 256 * 1024 || Some(received) == total {
                            last_emit = received;
                            me.set(UpdateState::Downloading { received, total });
                        }
                    },
                    || {},
                )
                .await
        });
        let abort = task.inner().abort_handle();
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(move || abort.abort()));
        let result = task.await;
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let outcome = match result {
            Err(_) if self.cancelled.swap(false, Ordering::SeqCst) => UpdateState::Available,
            Err(e) => UpdateState::Failed {
                message: format!("Could not download the update: {e}"),
            },
            Ok(Err(e)) if is_signature_error(&e) => UpdateState::Refused {
                message: REFUSED.into(),
            },
            Ok(Err(e)) => UpdateState::Failed {
                message: format!("Could not download the update: {e}"),
            },
            Ok(Ok(bytes)) => self.keep(&update.version, &update.raw_json, &bytes),
        };
        self.downloading.store(false, Ordering::SeqCst);
        self.set(outcome);
        Ok(())
    }

    /// Cancel: aborts the running download (the plugin holds it in memory: nothing is left on disk).
    /// `false` when no download runs.
    pub fn cancel(&self) -> bool {
        let Some(abort) = self.cancel.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return false;
        };
        self.cancelled.store(true, Ordering::SeqCst);
        abort();
        true
    }

    /// After the plugin verified a download: keep it on disk, then «Restart now» / «Later».
    fn keep(&self, version: &str, manifest: &Value, bytes: &[u8]) -> UpdateState {
        let Some(dir) = self.stage_dir() else {
            return UpdateState::Failed {
                message: "Could not keep the update: no folder for it.".into(),
            };
        };
        match stage_write(&dir, version, manifest, bytes, self.bundle.as_deref()) {
            Ok(()) => {
                *self
                    .last_install_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                UpdateState::Ready
            }
            Err(e) => {
                stage_clear(&dir);
                UpdateState::Failed {
                    message: format!("Could not keep the update: {e}"),
                }
            }
        }
    }

    fn record(&self, version: &str, bytes: &[u8]) {
        self.recorded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Recorded {
                version: version.into(),
                bytes: bytes.len(),
                sha256: sha256_hex(bytes),
            });
    }

    /// «Later»: only from `ready`. The kept update installs at the next quit or launch.
    pub fn later(&self) -> Result<(), String> {
        if self.state() != UpdateState::Ready {
            return Err("There is no downloaded update.".into());
        }
        self.set(UpdateState::Later);
        Ok(())
    }

    /// «Restart now», from `ready` or `later`. `Ok(true)`: the caller restarts through the normal quit
    /// path, at whose end [`Self::finish_at_exit`] installs. A debug build gives the kept update to the
    /// recorder instead (and deletes it) and answers `Ok(false)`: it neither installs nor quits.
    pub fn restart_now(&self) -> Result<bool, String> {
        if !matches!(self.state(), UpdateState::Ready | UpdateState::Later) {
            return Err("There is no downloaded update.".into());
        }
        let dir = self.stage_dir();
        let Some(staged) = dir.as_deref().and_then(stage_read) else {
            if let Some(d) = &dir {
                stage_clear(d);
            }
            self.set(UpdateState::Failed {
                message: "The downloaded update is gone: download it again.".into(),
            });
            return Err("The downloaded update is gone: download it again.".into());
        };
        if self.records_only {
            self.record(&staged.version, &staged.bytes);
            if let Some(d) = &dir {
                stage_clear(d);
            }
            self.set(UpdateState::Recorded);
            return Ok(false);
        }
        self.restart_requested.store(true, Ordering::SeqCst);
        self.set(UpdateState::Installing);
        Ok(true)
    }

    /// Whether «Restart now» asked for the install and the relaunch.
    pub fn restart_requested(&self) -> bool {
        self.restart_requested.load(Ordering::SeqCst)
    }

    /// The end of the quit path (agents, terminals and the lock already released): a kept update is
    /// installed now, after Restart now or Later. Debug builds leave it on disk (the launch smoke reads it).
    /// macOS returns, and the app relaunches only after Restart now; on Windows the plugin starts the
    /// installer and exits (it reopens Cortex only after Restart now).
    pub fn finish_at_exit(&self, app: &tauri::AppHandle) {
        if !self.configured || self.records_only {
            return;
        }
        if !matches!(self.state(), UpdateState::Ready | UpdateState::Later | UpdateState::Installing) {
            return;
        }
        let relaunch = self.restart_requested();
        if let Err(e) = self.install_staged(app, relaunch) {
            self.failed_install(&e);
        }
    }

    /// At launch, before the window: a kept update is verified and installed (release builds) or
    /// recorded (debug builds). `Ok(true)`: a release build installed it and the caller relaunches
    /// (Windows never gets here: the installer took over). Nothing kept: `Ok(false)`.
    pub fn install_at_launch(&self, app: &tauri::AppHandle) -> Result<bool, String> {
        if !self.configured {
            return Ok(false);
        }
        self.install_staged(app, true).inspect_err(|e| self.failed_install(e))
    }

    /// T35c (review L1): an install that failed is kept for About after the relaunch (and on stderr).
    fn failed_install(&self, e: &str) {
        eprintln!("Cortex: the update could not be installed: {e}");
        if let Some(dir) = self.stage_dir() {
            last_error_write(&dir, &format!("The last update could not be installed: {e}."));
        }
    }

    /// Whether the kept update may be installed by this process: it holds the instance lock (a second
    /// Cortex on the same data folder, or a read-only one, never swaps the bundle another one runs from)
    /// and it runs from the bundle the update was downloaded for (a stale copy elsewhere leaves it alone).
    /// Review fix M1. Pure on its inputs.
    pub fn may_install(owner: bool, kept_for: Option<&Path>, running: Option<&Path>) -> bool {
        owner && kept_for == running
    }

    /// Rebuilds the kept update from its manifest (offline) and installs it: the plugin verifies the
    /// bytes again. Not newer than the running app or the bundle on disk, or not verifying: deleted, not
    /// installed. Not this process's to install (M1): left alone, `Ok(false)`.
    fn install_staged(&self, app: &tauri::AppHandle, relaunch: bool) -> Result<bool, String> {
        use tauri_plugin_updater::UpdaterExt;
        let Some(dir) = self.stage_dir() else {
            return Ok(false);
        };
        if !self.owner() || !stage_exists(&dir) {
            return Ok(false);
        }
        let Some(staged) = stage_read(&dir) else {
            stage_clear(&dir);
            return Err("the kept update is incomplete: deleted".into());
        };
        if !Self::may_install(true, staged.bundle.as_deref(), self.bundle.as_deref()) {
            eprintln!(
                "Cortex: the kept update was downloaded by another copy of Cortex ({}): left alone",
                staged
                    .bundle
                    .as_deref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "a development build".into())
            );
            return Ok(false);
        }
        // Review fix L4: never older than (or equal to) what is on disk now (the bundle may have been
        // replaced by hand while this process ran).
        let on_disk = self.bundle.as_deref().and_then(bundle_version);
        if !newer_than_disk(&staged.version, on_disk.as_deref()) {
            stage_clear(&dir);
            eprintln!(
                "Cortex: the kept update {} is not newer than the app on disk ({}): deleted",
                staged.version,
                on_disk.unwrap_or_default()
            );
            return Ok(false);
        }
        let restored = app
            .updater()
            .and_then(|u| u.restore_update(staged.manifest.clone()));
        let update = match restored {
            Ok(Some(u)) if u.version == staged.version => u,
            Ok(Some(_)) => {
                stage_clear(&dir);
                return Err("the kept update does not match its manifest: deleted".into());
            }
            Ok(None) => {
                stage_clear(&dir);
                return Ok(false);
            }
            Err(e) => {
                stage_clear(&dir);
                return Err(format!("the kept update cannot be restored ({e}): deleted"));
            }
        };
        if let Err(e) = update.verify(&staged.bytes) {
            stage_clear(&dir);
            return Err(format!("the kept update does not verify ({e}): deleted"));
        }
        // Never the plugin's administrator prompt here: see `blocked_reason`.
        if let Some(reason) = std::env::current_exe().ok().and_then(|e| blocked_reason(&e)) {
            stage_clear(&dir);
            return Err(format!("{reason} (the kept update was deleted)"));
        }
        if self.records_only {
            self.record(&staged.version, &staged.bytes);
            stage_clear(&dir);
            return Ok(false);
        }
        let update = update.restart_after_install(relaunch);
        let result = update.install(&staged.bytes);
        stage_clear(&dir);
        match result {
            Ok(()) => {
                installed_write(&dir, &staged.version);
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(bundle) = crate::platform::update::installed_bundle(&exe) {
                        let _ = crate::platform::update::strip_quarantine(&bundle);
                    }
                }
                Ok(true)
            }
            Err(e) => Err(format!("the install failed: {e}")),
        }
    }
}

/// T35: why this app cannot update itself, from its executable's path: translocated (macOS), or a bundle
/// the user cannot replace without an administrator. T35c (review L6): the plugin would then ask for an
/// administrator password through `run_on_main_thread`, which does run (synchronously on the main thread,
/// or `EventLoopClosed` once the loop is gone: it does not hang); Cortex refuses anyway because that prompt
/// would appear unannounced during a quit or before the window opens. `replaceable` checks write access
/// only: an ACL deny, `uchg` or macOS App Management can still send the plugin to that prompt. A bare
/// executable (debug builds) is never blocked.
pub fn blocked_reason(exe: &Path) -> Option<String> {
    use crate::platform::update as p;
    if p::translocated(exe) {
        return Some(TRANSLOCATED.into());
    }
    let bundle = p::installed_bundle(exe)?;
    (!p::replaceable(&bundle)).then(|| NOT_REPLACEABLE.into())
}

/// What a failed check shows. T30c: a manifest with a newer release but no entry for this platform
/// (`TargetNotFound`/`TargetsNotFound`) means nothing to install here: «up to date», not an error.
pub(crate) fn check_error_state(e: &tauri_plugin_updater::Error) -> UpdateState {
    use tauri_plugin_updater::Error as E;
    match e {
        E::TargetNotFound(_) | E::TargetsNotFound(_) => UpdateState::UpToDate,
        e => UpdateState::Failed {
            message: format!("Could not check for updates: {e}"),
        },
    }
}

/// The plugin's own verification failed (bad signature, wrong key, version not the signed one).
/// `pub(crate)` for its unit test (review fix N1).
pub(crate) fn is_signature_error(e: &tauri_plugin_updater::Error) -> bool {
    use tauri_plugin_updater::Error as E;
    matches!(
        e,
        E::Minisign(_)
            | E::Base64(_)
            | E::SignatureUtf8(_)
            | E::SignedVersionMismatch { .. }
            | E::MissingSignedVersion
    )
}

/// The automatic checks: every minute the schedule is asked whether one is due.
pub fn spawn_timer(updates: Arc<Updates>, app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        tauri::async_runtime::block_on(updates.check(&app, Utc::now(), false));
        std::thread::sleep(std::time::Duration::from_secs(60));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHRlc3Q=";

    #[test]
    fn inert_without_a_key_or_an_endpoint() {
        assert_eq!(resolve(None, None), None);
        for bad in [
            json!({}),
            json!({ "pubkey": "", "endpoints": ["https://example.invalid/latest.json"] }),
            json!({ "pubkey": "   ", "endpoints": ["https://example.invalid/latest.json"] }),
            json!({ "pubkey": KEY }),
            json!({ "pubkey": KEY, "endpoints": [] }),
            json!({ "pubkey": KEY, "endpoints": ["not a url", 3] }),
            json!("updater"),
        ] {
            assert_eq!(resolve(Some(&bad), None), None, "{bad}");
            assert_eq!(resolve(None, Some(bad.clone())), None, "{bad}");
        }
    }

    #[test]
    fn a_key_and_an_endpoint_register_it_without_dangerous_switches() {
        let bundled = json!({
            "pubkey": KEY,
            "endpoints": ["https://github.com/fmondora/cortex/releases/latest/download/latest.json"],
            "dangerousInsecureTransportProtocol": true,
            "dangerousAcceptInvalidCerts": true,
        });
        let v = resolve(Some(&bundled), None).expect("configured");
        assert_eq!(v["pubkey"], KEY);
        assert!(v.get("dangerousInsecureTransportProtocol").is_none());
        assert!(v.get("dangerousAcceptInvalidCerts").is_none());
        assert_eq!(v["requireSignedVersion"], true);
        // The debug override (the loopback smoke) may keep plain HTTP.
        let o = json!({ "pubkey": KEY, "endpoints": ["http://127.0.0.1:1/latest.json"], "dangerousInsecureTransportProtocol": true });
        let v = resolve(Some(&bundled), Some(o)).unwrap();
        assert_eq!(v["dangerousInsecureTransportProtocol"], true);
        assert_eq!(v["endpoints"][0], "http://127.0.0.1:1/latest.json");
    }

    /// Review fix (N2): the bundled config keeps only `https://` endpoints (plain HTTP would fail at
    /// every check, its `dangerous…` switch being stripped); with none left the build is inert.
    #[test]
    fn the_bundled_config_takes_https_only() {
        let mixed = json!({
            "pubkey": KEY,
            "endpoints": ["http://example.invalid/latest.json", "https://example.invalid/latest.json", "https://"],
        });
        let v = resolve(Some(&mixed), None).expect("one https endpoint");
        assert_eq!(
            v["endpoints"],
            json!(["https://example.invalid/latest.json"])
        );
        let http_only =
            json!({ "pubkey": KEY, "endpoints": ["http://example.invalid/latest.json"] });
        assert_eq!(resolve(Some(&http_only), None), None);
        assert!(
            resolve(None, Some(http_only)).is_some(),
            "the debug override may use http"
        );
    }

    /// Review fix (N1): which plugin errors Settings › Updates shows as «refused» (the signature
    /// does not verify) and which as a failure. `Minisign` (a flipped byte) is covered by
    /// smoke-t25a, its error type is not constructible from here; wrong key and signed-version
    /// mismatch also run end to end in smoke-t25a's variants.
    #[test]
    fn signature_errors_are_refusals_and_the_rest_are_failures() {
        use tauri_plugin_updater::Error as E;
        for refused in [
            E::SignedVersionMismatch {
                signed: "0.1.0".into(),
                announced: "0.1.1".into(),
            },
            E::MissingSignedVersion,
            E::SignatureUtf8("x".into()),
            E::Base64(base64::DecodeError::InvalidLength(3)),
        ] {
            assert!(is_signature_error(&refused), "{refused:?}");
        }
        for failed in [
            E::ReleaseNotFound,
            E::Network("reset".into()),
            E::Io(std::io::Error::other("disk")),
            E::InvalidUpdaterFormat,
            E::TempDirNotFound,
            E::InsecureTransportProtocol,
        ] {
            assert!(!is_signature_error(&failed), "{failed:?}");
        }
    }

    /// The override is read in debug builds only (this test runs in both: `cargo test` and
    /// `cargo test --release`).
    #[test]
    fn override_only_in_debug_builds() {
        let dir = std::env::temp_dir().join(format!("cortex-t25a-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("updater.json");
        std::fs::write(
            &file,
            json!({ "pubkey": KEY, "endpoints": ["http://127.0.0.1:1/latest.json"] }).to_string(),
        )
        .unwrap();
        std::env::set_var(ENV_CONFIG, &file);
        let read = override_from_env();
        std::env::remove_var(ENV_CONFIG);
        let _ = std::fs::remove_dir_all(&dir);
        #[cfg(debug_assertions)]
        assert!(read.is_some(), "debug builds read the override");
        #[cfg(not(debug_assertions))]
        assert!(read.is_none(), "release builds ignore the override");
    }

    fn at(h: i64, m: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-10T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
            + CDuration::hours(h)
            + CDuration::minutes(m)
    }

    #[test]
    fn first_check_after_the_window_then_every_six_hours_never_two() {
        let mut s = Schedule::default();
        // Before the window is shown: nothing is due.
        assert!(!s.begin(at(0, 0), false));
        s.window_shown(at(0, 0));
        assert!(s.begin(at(0, 0), false));
        assert_eq!(s.next(), Some(at(6, 0)));
        // One at a time: neither the timer nor a click starts another while it runs.
        assert!(!s.begin(at(6, 0), false));
        assert!(!s.begin(at(0, 1), true));
        s.end();
        // 6 h ± 1 min: not a minute before, at once at the mark.
        assert!(!s.begin(at(5, 59), false));
        assert!(s.begin(at(6, 0), false));
        s.end();
        assert_eq!(s.next(), Some(at(12, 0)));
        // A manual check whenever none runs; the next automatic one moves 6 h after it.
        assert!(s.begin(at(7, 30), true));
        s.end();
        assert_eq!(s.next(), Some(at(13, 30)));
        // A second window_shown does not bring the next check forward.
        s.window_shown(at(8, 0));
        assert_eq!(s.next(), Some(at(13, 30)));
    }

    /// T30c: a newer release whose manifest has no entry for this platform is «up to date» (both
    /// systems); every other check error stays a failure.
    #[test]
    fn a_manifest_without_this_platform_reads_as_up_to_date() {
        use tauri_plugin_updater::Error as E;
        assert_eq!(
            check_error_state(&E::TargetNotFound("windows-x86_64".into())),
            UpdateState::UpToDate
        );
        assert_eq!(
            check_error_state(&E::TargetsNotFound(vec![
                "darwin-aarch64-app".into(),
                "darwin-aarch64".into()
            ])),
            UpdateState::UpToDate
        );
        for failed in [
            E::ReleaseNotFound,
            E::Network("reset".into()),
            E::InvalidUpdaterFormat,
            E::UnsupportedOs,
        ] {
            assert!(
                matches!(check_error_state(&failed), UpdateState::Failed { ref message } if message.starts_with("Could not check for updates: ")),
                "{failed:?}"
            );
        }
    }

    fn staged_dir(tag: &str) -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(&format!("cortex-t35-{tag}"))
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap()
    }

    /// T35: the kept update round-trips; changed bytes or a missing half read as nothing; clearing
    /// removes only Cortex's own files.
    #[test]
    fn the_kept_update_round_trips_and_a_changed_one_is_not_read() {
        let d = staged_dir("stage");
        let dir = d.path().join("updates");
        let manifest = json!({ "version": "0.2.0", "platforms": {} });
        assert!(!stage_exists(&dir));
        assert_eq!(stage_read(&dir), None);
        stage_write(&dir, "0.2.0", &manifest, b"verified bytes", Some(Path::new("/Applications/Cortex Tauri.app"))).unwrap();
        assert!(stage_exists(&dir));
        let s = stage_read(&dir).expect("kept");
        assert_eq!((s.version.as_str(), s.bytes.as_slice()), ("0.2.0", &b"verified bytes"[..]));
        assert_eq!(s.manifest, manifest);
        assert_eq!(s.bundle.as_deref(), Some(Path::new("/Applications/Cortex Tauri.app")));
        std::fs::write(dir.join("other.txt"), b"not ours").unwrap();
        // Bytes changed on disk: not read (the plugin would refuse them anyway).
        std::fs::write(dir.join(STAGE_BIN), b"verified bytez").unwrap();
        assert_eq!(stage_read(&dir), None);
        assert!(stage_exists(&dir));
        stage_clear(&dir);
        assert!(!stage_exists(&dir));
        assert!(dir.join("other.txt").exists(), "only Cortex's files are deleted");
        // A half-written update (no description) is not an update.
        std::fs::write(dir.join(STAGE_BIN), b"x").unwrap();
        assert_eq!(stage_read(&dir), None);
    }

    /// T35: the stage folder is the app's cache folder, never inside the data folder (nor around it).
    #[test]
    fn the_stage_folder_is_outside_the_data_folder() {
        let data = Path::new("/home/x/data/Cortex");
        if std::env::var_os(ENV_STAGE_DIR).is_none() {
            // T35c (review L5): a debug build never uses the release app's folder.
            let leaf = if cfg!(debug_assertions) { "updates-dev" } else { "updates" };
            assert_eq!(
                stage_dir_for(Some("/home/x/cache/dev.mondora.cortex.tauri".into()), data),
                Some(PathBuf::from("/home/x/cache/dev.mondora.cortex.tauri").join(leaf))
            );
            assert_eq!(stage_dir_for(Some(data.join("cache")), data), None);
            assert_eq!(stage_dir_for(Some("/home/x".into()), &Path::new("/home/x").join(leaf).join("data")), None);
            assert_eq!(stage_dir_for(None, data), None);
        }
    }

    /// T35: one flow on both systems. Ready → Later → Restart now; a debug build gives the kept update
    /// to the recorder and deletes it; a build that installs asks for the quit path.
    #[test]
    fn ready_later_and_restart_now() {
        let d = staged_dir("flow");
        let rec = Updates::with_recorder(true, "0.1.0", true);
        rec.set_stage_dir(Some(d.path().join("updates")));
        // Nothing downloaded: no Later, no Restart now.
        assert!(rec.later().is_err());
        assert!(rec.restart_now().is_err());
        let state = rec.keep("0.2.0", &json!({ "version": "0.2.0" }), b"verified");
        assert_eq!(state, UpdateState::Ready);
        rec.set(state);
        assert!(rec.busy(), "no check while an update waits");
        assert!(rec.may_download().is_err(), "no second download");
        assert_eq!(rec.later(), Ok(()));
        assert_eq!(rec.view().state, UpdateState::Later);
        assert!(rec.later().is_err(), "Later only from ready");
        assert_eq!(rec.restart_now(), Ok(false));
        assert_eq!(rec.view().state, UpdateState::Recorded);
        let r = rec.recorded();
        assert_eq!((r.len(), r[0].version.as_str(), r[0].bytes), (1, "0.2.0", 8));
        assert!(!stage_exists(&d.path().join("updates")), "recorded and deleted");
        assert!(!rec.restart_requested());

        let real = Updates::with_recorder(true, "0.1.0", false);
        real.set_stage_dir(Some(d.path().join("real")));
        let state = real.keep("0.2.0", &json!({ "version": "0.2.0" }), b"verified");
        real.set(state);
        assert_eq!(real.restart_now(), Ok(true));
        assert!(real.restart_requested());
        assert_eq!(real.view().state, UpdateState::Installing);
        assert!(real.recorded().is_empty());
        assert!(stage_exists(&d.path().join("real")), "kept until the quit path installs it");
        assert!(real.restart_now().is_err(), "one restart only");
    }

    /// T35: a kept update that vanished (or changed) is not restarted into: the state says so.
    #[test]
    fn restart_now_without_the_kept_update_fails_quietly() {
        let d = staged_dir("gone");
        let u = Updates::with_recorder(true, "0.1.0", false);
        u.set_stage_dir(Some(d.path().to_path_buf()));
        u.set(u.keep("0.2.0", &json!({}), b"bytes"));
        std::fs::write(d.path().join(STAGE_BIN), b"bytez").unwrap();
        assert!(u.restart_now().is_err());
        assert!(matches!(u.view().state, UpdateState::Failed { .. }));
        assert!(!stage_exists(d.path()));
        assert!(!u.restart_requested());
        // No folder at all: the download is not kept.
        let none = Updates::with_recorder(true, "0.1.0", false);
        assert!(matches!(none.keep("0.2.0", &json!({}), b"x"), UpdateState::Failed { .. }));
    }

    /// T35: Download only from «available» (or after a refusal or a failure), never while blocked
    /// (translocated); Cancel without a download does nothing.
    #[test]
    fn download_and_cancel_rules() {
        let u = Updates::with_recorder(true, "0.1.0", true);
        u.set_owner(true);
        assert!(u.may_download().is_err(), "nothing found");
        u.set(UpdateState::Available);
        assert_eq!(u.may_download(), Ok(()));
        // T35c (review M1): a Cortex without the instance lock never downloads.
        u.set_owner(false);
        assert_eq!(u.may_download(), Err(NOT_OWNER.to_string()));
        u.set_owner(true);
        u.set(UpdateState::Refused { message: REFUSED.into() });
        assert_eq!(u.may_download(), Ok(()));
        u.set(UpdateState::Downloading { received: 1, total: None });
        assert!(u.may_download().is_err());
        assert!(!u.cancel(), "no download task to cancel");
        let mut blocked = Updates::with_recorder(true, "0.1.0", true);
        Arc::get_mut(&mut blocked).unwrap().blocked = Some(TRANSLOCATED.into());
        blocked.set_owner(true);
        blocked.set(UpdateState::Available);
        assert_eq!(blocked.may_download(), Err(TRANSLOCATED.to_string()));
        assert_eq!(blocked.view().blocked.as_deref(), Some(TRANSLOCATED));
    }

    /// T35: a bare executable (debug builds) is never blocked; the macOS cases are in `platform::update`.
    #[test]
    fn a_bare_executable_is_never_blocked() {
        assert_eq!(blocked_reason(Path::new("/tmp/x/target/debug/cortex-tauri")), None);
    }

    /// T35: the view carries the build's identity and the opt-in only where it means something.
    #[test]
    fn the_view_names_the_build_and_the_opt_in() {
        let u = Updates::new(true, "0.2.0");
        let v = u.view();
        assert_eq!((v.commit.as_str(), v.build_date.as_str()), (COMMIT, BUILD_DATE));
        assert!(!COMMIT.is_empty() && BUILD_DATE.len() == 10, "{COMMIT} {BUILD_DATE}");
        assert!(!v.unsigned_updates);
        u.set_unsigned_updates(true);
        assert!(u.view().unsigned_updates);
        let inert = Updates::new(false, "0.2.0");
        inert.set_unsigned_updates(true);
        assert!(!inert.view().unsigned_updates, "an inert build never says it updates");
        assert_eq!(inert.view().blocked, None);
    }

    /// T30c §3.3: the NSIS uninstaller's «delete the application data» removes the identifier's
    /// folders (`%APPDATA%\<identifier>`, `%LOCALAPPDATA%\<identifier>`); Cortex's data folder is
    /// `%APPDATA%\Cortex`, another folder. What the uninstaller offers is checked on a real PC.
    #[test]
    fn the_data_folder_is_not_the_identifier_folder() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let id = conf["identifier"].as_str().unwrap();
        let data = crate::platform::paths::real_data_dir(std::path::Path::new("home"));
        let leaf = data.file_name().unwrap().to_str().unwrap();
        assert_eq!(leaf, "Cortex");
        assert!(!id.eq_ignore_ascii_case(leaf), "{id}");
    }

    /// T35c (review M1): only the lock holder, and only the bundle the update was downloaded for.
    #[test]
    fn only_the_lock_holder_installs_and_only_into_its_own_bundle() {
        let app = Path::new("/Applications/Cortex Tauri.app");
        let other = Path::new("/Users/x/Desktop/Cortex Tauri.app");
        assert!(Updates::may_install(true, Some(app), Some(app)));
        assert!(!Updates::may_install(false, Some(app), Some(app)), "no lock");
        assert!(!Updates::may_install(true, Some(app), Some(other)), "another copy");
        assert!(!Updates::may_install(true, None, Some(app)), "kept by a development build");
        assert!(Updates::may_install(true, None, None), "debug builds: the recorder");
    }

    /// T35c (review L4): the kept version against the bundle on disk.
    #[test]
    fn a_kept_update_not_newer_than_the_bundle_on_disk_is_not_installed() {
        assert!(newer_than_disk("0.2.0", Some("0.1.9")));
        assert!(newer_than_disk("0.10.0", Some("0.9.0")), "numeric, not text");
        assert!(!newer_than_disk("0.2.0", Some("0.2.0")));
        assert!(!newer_than_disk("0.2.0", Some("0.3.0")), "replaced by hand with a newer one");
        assert!(newer_than_disk("0.2.0", None), "unreadable: the plugin's check decides");
        assert!(newer_than_disk("0.2.0", Some("weird")));
        let d = staged_dir("plist");
        let app = d.path().join("Cortex Tauri.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        assert_eq!(bundle_version(&app), None);
        std::fs::write(
            app.join("Contents/Info.plist"),
            "<plist><dict><key>CFBundleVersion</key><string>abc1234</string>\n<key>CFBundleShortVersionString</key>\n  <string>0.3.0</string></dict></plist>",
        )
        .unwrap();
        assert_eq!(bundle_version(&app).as_deref(), Some("0.3.0"));
    }

    /// T35c (review L1, M3): the last install error is read once; the installed marker names the version.
    #[test]
    fn the_last_install_error_shows_once_and_the_marker_names_the_version() {
        let d = staged_dir("lasterr");
        let u = Updates::with_recorder(true, "0.2.0", true);
        u.set_stage_dir(Some(d.path().to_path_buf()));
        last_error_write(d.path(), "The last update could not be installed: EPERM\nsecond line.");
        u.load_last_install_error();
        assert_eq!(u.view().last_install_error, None, "not the lock holder: left for it");
        u.set_owner(true);
        u.load_last_install_error();
        assert_eq!(
            u.view().last_install_error.as_deref(),
            Some("The last update could not be installed: EPERM second line.")
        );
        assert!(!d.path().join(LAST_ERROR).exists(), "read once");
        // A new Download clears it.
        u.set(u.keep("0.3.0", &json!({}), b"x"));
        assert_eq!(u.view().last_install_error, None);
        assert!(!u.installed_by_update());
        installed_write(d.path(), "0.2.0");
        assert!(u.installed_by_update());
        installed_write(d.path(), "0.1.0");
        assert!(!u.installed_by_update());
        stage_clear(d.path());
        assert!(d.path().join(INSTALLED).exists(), "the marker is not part of the kept update");
    }

    #[test]
    fn the_inert_build_starts_no_timer_and_says_so() {
        let u = Updates::new(false, "0.1.0");
        assert!(!u.window_shown(at(0, 0)));
        let v = u.view();
        assert!(!v.configured);
        assert_eq!(v.state, UpdateState::NotConfigured);
        assert_eq!(v.current_version, "0.1.0");
        let c = Updates::new(true, "0.1.0");
        assert!(c.window_shown(at(0, 0)));
        assert!(!c.window_shown(at(0, 1)), "one timer only");
        assert_eq!(c.view().state, UpdateState::Idle);
        assert!(c.restart_now().is_err());
    }
}
