//! T25a (I27): in-app updates through `tauri-plugin-updater`, **inert without a key**.
//!
//! - The plugin is registered only when its config (`plugins.updater` of the bundled config, which only
//!   CI adds through an overlay, or `CORTEX_UPDATER_CONFIG` in **debug builds only**) has a non-empty
//!   `pubkey` and at least one endpoint. Otherwise nothing is registered, no timer runs and no request
//!   is made: Settings › Updates says so.
//! - A check after the window is shown (the WebView asks after its first paint, never on the
//!   cold-open path), then every 6 h, plus «Check for updates». One check at a time.
//! - Install only on a click: download, signature verified **by the plugin** (`Update::download`
//!   verifies), install, then «Restart to finish». Debug builds never install: the verified bytes go
//!   to a recorder (the smoke reads it).
//! - The update path never reads or writes the data folder.

use chrono::{DateTime, Duration as CDuration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Debug builds only: a JSON file with the plugin's config (`pubkey`, `endpoints`, …).
pub const ENV_CONFIG: &str = "CORTEX_UPDATER_CONFIG";
/// Between two automatic checks.
pub const CHECK_INTERVAL_HOURS: i64 = 6;
pub const NOT_CONFIGURED: &str = "Updates are not configured in this build.";
pub const REFUSED: &str = "The update was refused: its signature does not verify.";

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

/// What Settings › Updates shows.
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
    /// Offline, HTTP error, unreadable manifest: a quiet line, no Attention.
    Failed {
        message: String,
    },
    RestartToFinish,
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
    pub state: UpdateState,
    /// The update found, while there is one to install.
    pub update: Option<UpdateInfo>,
    /// This build records the verified update instead of installing it (debug builds).
    pub records_only: bool,
}

/// A verified update the recorder received instead of installing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub version: String,
    pub bytes: usize,
    pub sha256: String,
}

type Emit = Arc<dyn Fn(&UpdateView) + Send + Sync>;

pub struct Updates {
    configured: bool,
    current_version: String,
    records_only: bool,
    state: Mutex<UpdateState>,
    schedule: Mutex<Schedule>,
    pending: Mutex<Option<tauri_plugin_updater::Update>>,
    recorded: Mutex<Vec<Recorded>>,
    installing: AtomicBool,
    timer: AtomicBool,
    /// Install clicks that reached a download (the smoke: none before the click).
    downloads: AtomicUsize,
    emit: Mutex<Option<Emit>>,
}

impl Updates {
    pub fn new(configured: bool, current_version: &str) -> Arc<Self> {
        Arc::new(Updates {
            configured,
            current_version: current_version.into(),
            records_only: cfg!(debug_assertions),
            state: Mutex::new(if configured {
                UpdateState::Idle
            } else {
                UpdateState::NotConfigured
            }),
            schedule: Mutex::new(Schedule::default()),
            pending: Mutex::new(None),
            recorded: Mutex::new(vec![]),
            installing: AtomicBool::new(false),
            timer: AtomicBool::new(false),
            downloads: AtomicUsize::new(0),
            emit: Mutex::new(None),
        })
    }

    pub fn configured(&self) -> bool {
        self.configured
    }

    pub fn set_emit(&self, f: Emit) {
        *self.emit.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    pub fn view(&self) -> UpdateView {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
            state,
            update,
            records_only: self.records_only,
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
            *self.state.lock().unwrap_or_else(|e| e.into_inner()),
            UpdateState::Downloading { .. } | UpdateState::RestartToFinish
        ) || self.installing.load(Ordering::SeqCst)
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
            Err(e) => UpdateState::Failed {
                message: format!("Could not check for updates: {e}"),
            },
        };
        self.schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .end();
        self.set(next);
    }

    /// The Install click: download (the plugin verifies the signature), then install, or the
    /// recorder in debug builds. A signature that does not verify leaves everything untouched.
    pub async fn install(&self) -> Result<(), String> {
        let Some(update) = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        else {
            return Err("There is no update to install.".into());
        };
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err("The update is already being installed.".into());
        }
        self.downloads.fetch_add(1, Ordering::SeqCst);
        self.set(UpdateState::Downloading {
            received: 0,
            total: None,
        });
        let mut received: u64 = 0;
        let mut last_emit: u64 = 0;
        let downloaded = update
            .download(
                |chunk, total| {
                    received += chunk as u64;
                    // Progress at most every 256 KB (events are for rare changes).
                    if received - last_emit >= 256 * 1024 || Some(received) == total {
                        last_emit = received;
                        self.set(UpdateState::Downloading { received, total });
                    }
                },
                || {},
            )
            .await;
        let outcome = match downloaded {
            Err(e) if is_signature_error(&e) => UpdateState::Refused {
                message: REFUSED.into(),
            },
            Err(e) => UpdateState::Failed {
                message: format!("Could not download the update: {e}"),
            },
            Ok(bytes) if self.records_only => {
                use sha2::{Digest, Sha256};
                let sha = Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>();
                self.recorded
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(Recorded {
                        version: update.version.clone(),
                        bytes: bytes.len(),
                        sha256: sha,
                    });
                UpdateState::RestartToFinish
            }
            Ok(bytes) => match update.install(&bytes) {
                Ok(()) => UpdateState::RestartToFinish,
                Err(e) if is_signature_error(&e) => UpdateState::Refused {
                    message: REFUSED.into(),
                },
                Err(e) => UpdateState::Failed {
                    message: format!("Could not install the update: {e}"),
                },
            },
        };
        self.installing.store(false, Ordering::SeqCst);
        self.set(outcome);
        Ok(())
    }

    /// «Restart to finish»: only after an install, and never in a build that only records.
    pub fn may_restart(&self) -> Result<(), String> {
        if self.records_only {
            return Err("This build records updates instead of installing them.".into());
        }
        if *self.state.lock().unwrap_or_else(|e| e.into_inner()) != UpdateState::RestartToFinish {
            return Err("There is no installed update to restart into.".into());
        }
        Ok(())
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
        assert!(c.may_restart().is_err());
    }
}
