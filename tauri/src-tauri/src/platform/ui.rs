//! The app's shell on each system (I28, T27d): the menu's shape and what the frontend is told.
//!
//! Also the perf smokes' window helpers (T21b/T22e, debug builds, macOS only; moved from
//! `writes_smoke.rs`, unchanged): no App Nap, the hidden page scheduled as a visible one.
//!
//! macOS: an app submenu (About, Settings…, Services, Hide, Quit) and a View submenu; the frontend
//! is told nothing (macOS is its default: ⌘, `/`).
//! Windows: a window menu bar, Settings… and Quit in File, About in Help, Ctrl accelerators
//! (`CmdOrCtrl+…`); the frontend is told `windows` (Ctrl, `\` and `/`). Compiled, not run.

/// The macOS app submenu (and View › Full Screen); elsewhere those items go to File and Help.
pub const APP_SUBMENU: bool = cfg!(target_os = "macos");

/// The platform the boot info names for the frontend; `None` on macOS (the frontend's default),
/// so its boot payload is unchanged.
pub const FRONTEND_PLATFORM: Option<&str> = if cfg!(target_os = "macos") {
    None
} else if cfg!(windows) {
    Some("windows")
} else {
    Some("linux")
};

/// T30c: how `tauri-plugin-updater` installs here. Windows: it starts the NSIS installer and exits
/// the process at once, so Cortex waits for a second click («Install and restart») and lets it run
/// at the end of the normal quit path. macOS: it replaces the app in place («Restart to finish»).
/// Windows side compiled, not run.
pub const UPDATE_INSTALLS_ON_EXIT: bool = cfg!(windows);

/// The name of the system's file manager, in error messages.
pub const FILE_MANAGER: &str = if cfg!(windows) {
    "File Explorer"
} else {
    "Finder"
};

/// Review fix (T29b H2): shows `path` selected in the file manager. macOS: `/usr/bin/open -R <path>`
/// (moved from `lib.rs`, unchanged). Windows: `%SystemRoot%\explorer.exe /select,"<path>"`.
/// Started, not waited for.
pub fn reveal(path: &std::path::Path) -> std::io::Result<()> {
    imp::reveal(path)
}

#[cfg(unix)]
mod imp {
    pub fn reveal(path: &std::path::Path) -> std::io::Result<()> {
        std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;

    pub fn reveal(path: &std::path::Path) -> std::io::Result<()> {
        let root = std::env::var_os("SystemRoot")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "C:\\Windows".into());
        // Explorer reads `/select,"<path>"` itself (not the C runtime's rules): passed as written. A
        // Windows path cannot hold a `"`.
        std::process::Command::new(std::path::Path::new(&root).join("explorer.exe"))
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
    }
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
