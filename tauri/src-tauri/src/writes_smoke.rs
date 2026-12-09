//! T21b (I15 A): the `knowledge-writes` smoke (debug builds only; see `scripts/smoke-t21b.sh` and
//! `src/files/smokeKnowledgeWrites.ts`). An agent writing ten notes a second into an area that is open
//! on Knowledge: here the writer (a thread writing straight to the area folder, as an agent would) and
//! the counters; the frontend measures what the user sees and reports; here every threshold is checked,
//! plus two things only Rust can see: the incremental snapshot lists the same notes as a fresh walk,
//! and the `#triage` note written during the burst was recorded exactly once.

use crate::error::{CortexError, CortexResult};
#[cfg(debug_assertions)]
use crate::AppState;
use serde_json::Value;
#[cfg(debug_assertions)]
use tauri::{AppHandle, State};

/// Thresholds (debug build, see the T21 spec §2).
pub const LATENCY_MS: f64 = 500.0;
pub const TASK_MS: f64 = 100.0;
pub const SCAN_BYTES: f64 = 200.0 * 1024.0;
/// The burst note tagged `#triage` (index in the burst).
pub const TRIAGE_NOTE: usize = 7;

/// The path of the burst's `i`-th note.
pub fn burst_path(i: usize) -> String {
    format!("inbox/burst-{i:03}.md")
}

/// The burst's `i`-th note: a title, tags (`#triage` for one of them) and a word to search for.
pub fn burst_text(i: usize) -> String {
    let tags = if i == TRIAGE_NOTE {
        "[burst, triage]"
    } else {
        "[burst]"
    };
    format!(
        "---\ntitle: Burst note {i:03}\ntags: {tags}\n---\n# Burst note {i:03}\n\nzephyrburst written by the agent, \
         line {i}.\n\n{}\n",
        "More text from the agent. ".repeat(20)
    )
}

/// The perf smokes run with the window hidden: macOS would put the process in App Nap, which
/// stretches its timers (the file watcher's debounce tick) far beyond what the visible app sees. This
/// declares a latency-critical activity for the whole run, as an app the user is looking at gets.
///
/// T22e: a user looking at the app also has the display on. With the display asleep (an unattended
/// run, at night) macOS puts WebKit's web process at background priority even when its page counts
/// as visible (see `page_in_foreground`): the run declares the user active, as `caffeinate -u` does,
/// which turns the display on, and keeps it from sleeping until the run ends.
/// Debug builds, smoke runs only.
#[cfg(all(debug_assertions, target_os = "macos"))]
pub fn no_app_nap() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionDeclareUserActivity(
            name: *const std::ffi::c_void,
            user_type: u32,
            id: *mut u32,
        ) -> i32;
    }
    let reason = NSString::from_str("Cortex perf smoke");
    let token = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiated
            | NSActivityOptions::LatencyCritical
            | NSActivityOptions::IdleDisplaySleepDisabled,
        &reason,
    );
    // Held for the life of the process.
    std::mem::forget(token);
    let mut id = 0u32;
    // SAFETY: an NSString is a CFStringRef (toll-free bridged) and lives across the call; `id` too.
    // 0 is `kIOPMUserActiveLocal`. The assertion ends by itself (the user is idle again).
    unsafe {
        IOPMAssertionDeclareUserActivity(objc2::rc::Retained::as_ptr(&reason).cast(), 0, &mut id);
    }
}

#[cfg(not(all(debug_assertions, target_os = "macos")))]
pub fn no_app_nap() {}

/// The perf smokes measure the UI's longest task, which only means something with the page scheduled
/// as the user would have it. The smoke window is hidden, and for a hidden page WebKit keeps its web
/// process running (background throttling is off) but at background priority (`ps` shows 4 against 46
/// for the app): on the efficiency cores and behind every other process, so tasks of a few ms came out
/// at 110–260 ms now and then (T22e verification, about one run in six; the patch itself, set and
/// React commit, stays under 7 ms in those same runs). Here the window is ordered
/// in behind every other window, fully transparent and deaf to the mouse, without becoming key or
/// activating the app, and WebKit stops treating a covered window as hidden: the page counts as
/// visible and its process gets a visible window's priority. Debug builds, perf smokes only; nothing
/// shows on screen.
#[cfg(all(debug_assertions, target_os = "macos"))]
pub fn page_in_foreground(window: &tauri::WebviewWindow) {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};
    let _ = window.with_webview(|wv| {
        let view = wv.inner() as *mut AnyObject;
        let win = wv.ns_window() as *mut AnyObject;
        if view.is_null() || win.is_null() {
            return;
        }
        // SAFETY: on the main thread (`with_webview`), the WKWebView and the NSWindow Tauri created
        // and still owns; the WebKit setter is called only if this WebKit has it.
        unsafe {
            let (view, win) = (&*view, &*win);
            let occlusion: bool =
                msg_send![view, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
            if occlusion {
                let _: () = msg_send![view, _setWindowOcclusionDetectionEnabled: false];
            }
            let _: () = msg_send![win, setAlphaValue: 0.0f64];
            let _: () = msg_send![win, setIgnoresMouseEvents: true];
            let _: () = msg_send![win, orderBack: std::ptr::null::<AnyObject>()];
        }
    });
}

#[cfg(not(all(debug_assertions, target_os = "macos")))]
pub fn page_in_foreground(_window: &tauri::WebviewWindow) {}

/// What failed in one area's measures. Pure, for the tests.
pub fn writes_failures(area: &Value) -> Vec<String> {
    let num = |k: &str| area.get(k).and_then(Value::as_f64);
    let name = area.get("name").and_then(Value::as_str).unwrap_or("?");
    let mut out = vec![];
    let mut fail = |what: String| out.push(format!("{name}: {what}"));
    let count = num("count").unwrap_or(0.0);
    if count < 1.0 {
        fail("no notes written".into());
    }
    if num("seen") != Some(count) {
        fail(format!(
            "{} of {count} notes reached the notes list",
            num("seen").unwrap_or(0.0)
        ));
    }
    if !num("maxLatencyMs").is_some_and(|v| v < LATENCY_MS) {
        fail(format!(
            "a note reached the list in {:?} ms (want under {LATENCY_MS})",
            num("maxLatencyMs")
        ));
    }
    if !num("burstMaxTaskMs").is_some_and(|v| v < TASK_MS) {
        fail(format!(
            "a UI task of {:?} ms during the burst (want under {TASK_MS})",
            num("burstMaxTaskMs")
        ));
    }
    if !num("burstWalks").is_some_and(|v| v <= 1.0) {
        fail(format!(
            "{:?} full walks during the burst (want at most 1)",
            num("burstWalks")
        ));
    }
    if !num("burstScanBytes").is_some_and(|v| v < SCAN_BYTES) {
        fail(format!(
            "scan_files sent {:?} bytes during the burst (want under 200 KB)",
            num("burstScanBytes")
        ));
    }
    for k in [
        "autosaveScanCalls",
        "autosaveWalks",
        "autosaveTriagePasses",
        "autosaveTreeLoads",
    ] {
        if num(k) != Some(0.0) {
            fail(format!("typing in a note: {k} = {:?} (want 0)", num(k)));
        }
    }
    for k in ["autosaveSaved", "autosaveEntryUpdated"] {
        if area.get(k).and_then(Value::as_bool) != Some(true) {
            fail(format!("typing in a note: {k} not true"));
        }
    }
    if num("searchHits") != Some(count) {
        fail(format!(
            "search found {:?} of {count} new notes",
            num("searchHits")
        ));
    }
    let want = num("expectedNotes").unwrap_or(-1.0);
    if num("notesListed") != Some(want) {
        fail(format!(
            "{:?} notes listed (want {want})",
            num("notesListed")
        ));
    }
    out
}

#[cfg(debug_assertions)]
mod run {
    use super::*;
    use crate::chat::store::ProjectRef;
    use crate::files::AreaFiles;
    use std::collections::{BTreeSet, HashMap};
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[derive(Default, Clone)]
    struct Writer {
        count: usize,
        written: Vec<(String, f64)>,
        done: bool,
    }

    fn writers() -> &'static Mutex<HashMap<String, Writer>> {
        static W: OnceLock<Mutex<HashMap<String, Writer>>> = OnceLock::new();
        W.get_or_init(Default::default)
    }

    fn now_ms() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0)
    }

    fn only_here(state: &AppState) -> CortexResult<()> {
        if state.smoke_mode.as_deref() != Some(crate::smoke::WRITES_MODE) {
            return Err(CortexError::NotAvailable("only in the T21b smoke".into()));
        }
        Ok(())
    }

    pub fn start(
        project_id: String,
        count: usize,
        interval_ms: u64,
        state: &AppState,
    ) -> CortexResult<()> {
        only_here(state)?;
        let place = state.place(&project_id)?;
        let root = std::path::PathBuf::from(&place.root_path);
        let id = place.id.to_uppercase();
        writers().lock().unwrap_or_else(|e| e.into_inner()).insert(
            id.clone(),
            Writer {
                count,
                ..Default::default()
            },
        );
        std::thread::spawn(move || {
            for i in 0..count {
                let rel = burst_path(i);
                let abs = root.join(&rel);
                if let Some(dir) = abs.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if std::fs::write(&abs, burst_text(i)).is_ok() {
                    let at = now_ms();
                    if let Some(w) = writers()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get_mut(&id)
                    {
                        w.written.push((rel, at));
                    }
                }
                std::thread::sleep(Duration::from_millis(interval_ms));
            }
            if let Some(w) = writers()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(&id)
            {
                w.done = true;
            }
        });
        Ok(())
    }

    pub fn stats(project_ids: Vec<String>, state: &AppState) -> CortexResult<Value> {
        only_here(state)?;
        let w = writers().lock().unwrap_or_else(|e| e.into_inner()).clone();
        let areas: serde_json::Map<String, Value> = project_ids
            .iter()
            .map(|id| {
                let mut v = serde_json::json!(state.files.scan_stats(id));
                if let (Some(o), Some(wr)) = (v.as_object_mut(), w.get(&id.to_uppercase())) {
                    o.insert("writerCount".into(), wr.count.into());
                    o.insert("writerDone".into(), wr.done.into());
                    o.insert(
                        "written".into(),
                        Value::Array(
                            wr.written
                                .iter()
                                .map(|(p, at)| serde_json::json!({ "path": p, "at": at }))
                                .collect(),
                        ),
                    );
                }
                (id.clone(), v)
            })
            .collect();
        Ok(serde_json::json!({
            "areas": areas,
            "triage": state.triage.stats(),
            "events": state.files.events_sent(),
        }))
    }

    /// The snapshot (what the tree, the index and triage read) against a fresh walk: the same notes.
    fn snapshot_matches(state: &AppState, project: &ProjectRef) -> Result<usize, String> {
        let mine = state.files.area_entries(project).ok_or("no snapshot")?;
        let fresh = crate::files::scanner::scan(
            std::path::Path::new(&project.root_path),
            &HashMap::new(),
            &Default::default(),
        )
        .map_err(|e| e.to_string())?;
        let notes =
            |es: &[crate::files::scanner::FileEntry]| -> BTreeSet<(String, Option<String>)> {
                es.iter()
                    .filter(|e| e.kind == crate::files::scanner::FileKind::Note)
                    .map(|e| (e.path.clone(), e.title.clone()))
                    .collect()
            };
        let (a, b) = (notes(&mine), notes(&fresh.entries));
        if a != b {
            let only_mine = a.difference(&b).count();
            let only_fresh = b.difference(&a).count();
            return Err(format!(
                "snapshot and a fresh walk differ: {only_mine} notes only in the snapshot, {only_fresh} only on disk"
            ));
        }
        if mine.len() != fresh.entries.len() {
            return Err(format!(
                "snapshot lists {} files, a fresh walk {}",
                mine.len(),
                fresh.entries.len()
            ));
        }
        Ok(a.len())
    }

    /// Items recorded for the burst's `#triage` note in `triage-state.json`.
    fn triage_items(state: &AppState, area: &str) -> usize {
        let (f, _) = crate::triage::load_state(&state.gate.path());
        let path = burst_path(TRIAGE_NOTE);
        f.items
            .iter()
            .filter(|e| e.project_id.eq_ignore_ascii_case(area) && e.path == path)
            .count()
    }

    pub fn report(report: Value, app: AppHandle, state: &AppState) {
        if only_here(state).is_err() || state.smoke_done.load(Ordering::SeqCst) {
            return;
        }
        // The triage worker may still be looking at the last batch.
        state.triage.wait_idle(Duration::from_secs(5));
        let mut failed: Vec<String> = vec![];
        if let Some(e) = report.get("error") {
            failed.push(format!("error: {e}"));
        }
        let mut areas = vec![];
        for mut a in report
            .get("areas")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            failed.extend(writes_failures(&a));
            let id = a
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let name = a
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            let items = triage_items(state, &id);
            if items != 1 {
                failed.push(format!(
                    "{name}: the #triage note recorded {items} times (want 1)"
                ));
            }
            let matches = state
                .place(&id)
                .map_err(|e| e.to_string())
                .and_then(|p| snapshot_matches(state, &p));
            if let Err(e) = &matches {
                failed.push(format!("{name}: {e}"));
            }
            if let Some(o) = a.as_object_mut() {
                o.insert("triageItems".into(), items.into());
                o.insert("snapshotNotes".into(), matches.unwrap_or(0).into());
            }
            areas.push(a);
        }
        if areas.len() != 2 {
            failed.push(format!("{} areas measured (want 2)", areas.len()));
        }
        let ok = failed.is_empty();
        let line = format!(
            r#"{{"smoke":"{}","areas":{},"triage":{},"events":{},"failed":{}}}"#,
            if ok { "ok" } else { "error" },
            Value::Array(areas),
            serde_json::json!(state.triage.stats()),
            state.files.events_sent(),
            serde_json::json!(failed)
        );
        if state.smoke_done.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::print_line(&line);
        app.exit(if ok { 0 } else { 1 });
    }
}

/// T21b smoke: an agent writing `count` notes into the area, one every `interval_ms`.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn smoke_writes_start(
    project_id: String,
    count: usize,
    interval_ms: u64,
    state: State<'_, AppState>,
) -> CortexResult<()> {
    run::start(project_id, count, interval_ms, &state)
}

/// T21b smoke: the scan counters per area, the writer's log, triage's counters, events sent.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn smoke_writes_stats(
    project_ids: Vec<String>,
    state: State<'_, AppState>,
) -> CortexResult<Value> {
    run::stats(project_ids, &state)
}

/// T21b smoke: the frontend's measures; every threshold checked here, one line printed, exit.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn smoke_writes_report(report: Value, app: AppHandle, state: State<'_, AppState>) {
    run::report(report, app, &state)
}

#[cfg(not(debug_assertions))]
#[tauri::command]
pub fn smoke_writes_start() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21b test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
pub fn smoke_writes_stats() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21b test exists only in debug builds".into(),
    ))
}

#[cfg(not(debug_assertions))]
#[tauri::command]
pub fn smoke_writes_report() -> CortexResult<()> {
    Err(CortexError::NotAvailable(
        "the T21b test exists only in debug builds".into(),
    ))
}
