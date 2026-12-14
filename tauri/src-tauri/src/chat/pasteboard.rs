//! T32a (I32): files pasted in a chat (⌘V of files copied in the Finder).
//!
//! - **Rust reads the pasteboard itself**: the page only says «a paste happened»
//!   (`paste_attachments`); it never sends a path. The files found go through the same copy code as
//!   a drop ([`super::store::ChatStore::paste_files`]).
//! - **File URLs win**: a Finder copy also carries the file's icon as an image and the names as text;
//!   only the `public.file-url` items are read here, so the icon never becomes a chip.
//! - The pasteboard is a trait: the app reads the general pasteboard ([`SystemPasteboard`]), the
//!   tests a [`FakePasteboard`], the debug smokes a private named one ([`ENV_PASTEBOARD_NAME`], ignored
//!   in release builds), so Francesco's clipboard is never touched.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::error::CortexResult;
pub use crate::platform::pasteboard::{is_smoke_name, PasteRead, SMOKE_PREFIX};

/// Debug builds only: the name of a private pasteboard read instead of the general one (smokes).
pub const ENV_PASTEBOARD_NAME: &str = "CORTEX_PASTEBOARD_NAME";

/// T32b (M1): the reason of a file URL that cannot be read or resolved (a deleted or unmounted
/// source, a URL that cannot be parsed).
pub const GONE: &str = "The file is no longer available.";

/// T32b (L1): the reason of a file on the pasteboard that the paste event did not show.
pub const NOT_IN_PASTE: &str = "Not in the paste.";

/// T32b (L5): the system does not let Cortex read the pasteboard's file URLs.
pub const NOT_ALLOWED: &str = "Cortex may not read the clipboard.";

/// A pasteboard holding items, some of them file URLs.
pub trait Pasteboard: Send + Sync {
    /// One entry per item that has a file URL type (`public.file-url`), in order: its URL string, or
    /// `None` when it cannot be read or resolved. Item **types** say which items are file URLs, so an
    /// unreadable one is still counted (T32b, M1).
    fn read(&self) -> CortexResult<PasteRead>;
}

/// A file URL item of the pasteboard, once parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// A local path (absolute, decoded).
    Path(PathBuf),
    /// A `file:` item that cannot be read, resolved or parsed: refused by this name (T32b, M1).
    Gone(String),
}

/// The pasteboard's file URL items, parsed: each path once, in order; URLs of another scheme are
/// ignored; a `file:` item that cannot be read, resolved or parsed is [`Pasted::Gone`].
pub fn pasted(items: &[Option<String>]) -> Vec<Pasted> {
    let mut out: Vec<Pasted> = vec![];
    for item in items {
        let Some(url) = item else {
            out.push(Pasted::Gone("file".into()));
            continue;
        };
        if !is_file_scheme(url) {
            continue;
        }
        match path_of_file_url(url) {
            Some(p) => {
                if !out.contains(&Pasted::Path(p.clone())) {
                    out.push(Pasted::Path(p));
                }
            }
            None => out.push(Pasted::Gone(name_of_url(url))),
        }
    }
    out
}

fn is_file_scheme(url: &str) -> bool {
    url.trim()
        .split_once(':')
        .is_some_and(|(s, _)| s.eq_ignore_ascii_case("file"))
}

/// The name a `file:` URL that cannot be used is refused by: its last path segment, decoded when it
/// can be; `file` for an unresolved file reference or an empty segment.
pub fn name_of_url(url: &str) -> String {
    let rest = url.trim().split_once(':').map_or("", |(_, r)| r);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    if rest.contains("/.file/id=") {
        return "file".into();
    }
    let seg = rest.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let name = percent_decode(seg).unwrap_or_else(|| seg.to_string());
    let name: String = name.chars().filter(|c| !c.is_control()).take(255).collect();
    if name.trim().is_empty() {
        "file".into()
    } else {
        name
    }
}

/// The local path of a `file:` URL (`file:///…` or `file://localhost/…`), percent-decoded; `None` for
/// another scheme or host, a bad escape, an escaped `/` (`%2F`: it would turn a name into another
/// path), a path that is not UTF-8, relative or with a NUL byte, an unresolved file reference
/// (`file:///.file/id=…`). A folder's trailing `/` is dropped
/// (so a link to a folder is seen as the link, not followed).
pub fn path_of_file_url(url: &str) -> Option<PathBuf> {
    let url = url.trim();
    let (scheme, rest) = url.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let i = rest.find('/')?;
    let (host, path) = (&rest[..i], &rest[i..]);
    if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    if path.to_ascii_lowercase().contains("%2f") {
        return None;
    }
    let decoded = percent_decode(path)?;
    if decoded.contains('\0') || !decoded.starts_with('/') {
        return None;
    }
    // A Finder file reference left unresolved (its file is gone): not a path.
    if decoded.starts_with("/.file/id=") {
        return None;
    }
    let trimmed = decoded.trim_end_matches('/');
    let p = PathBuf::from(if trimmed.is_empty() { "/" } else { trimmed });
    // `has_root`: on Unix the same as `is_absolute`. Windows has no file paste (T32, out of scope)
    // and its file URLs (`file:///C:/…`) are not parsed here; the macOS URLs are tested there too.
    p.has_root().then_some(p)
}

/// `%XX` escapes decoded into bytes, read as UTF-8 (`None` if an escape is bad or the bytes are not
/// UTF-8).
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            // Two hex digits only (`from_str_radix` would also take a sign: `%+1`).
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The system pasteboard: the general one, or (debug builds) a private named one.
pub struct SystemPasteboard {
    pub name: Option<String>,
}

impl Pasteboard for SystemPasteboard {
    fn read(&self) -> CortexResult<PasteRead> {
        Ok(crate::platform::pasteboard::file_url_items(
            self.name.as_deref(),
        ))
    }
}

/// The private pasteboard named by [`ENV_PASTEBOARD_NAME`]: debug builds only, and only a name
/// starting with [`SMOKE_PREFIX`] (never a system pasteboard: general, find, drag, font, ruler);
/// `None` in release builds.
pub fn private_name() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(ENV_PASTEBOARD_NAME)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| is_smoke_name(v))
}

/// The app's pasteboard: the general one (release), or the private one a debug smoke names.
pub fn app_pasteboard() -> Arc<dyn Pasteboard> {
    Arc::new(SystemPasteboard {
        name: private_name(),
    })
}

/// A pasteboard in memory (tests): its file URL items, as the system one gives them (an unresolved
/// file reference stays `file:///.file/id=…`).
#[derive(Default)]
pub struct FakePasteboard {
    read: Mutex<PasteRead>,
}

impl FakePasteboard {
    /// One readable file URL item per string.
    pub fn new<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        let f = Self::default();
        f.set(items);
        f
    }

    pub fn set<S: Into<String>>(&self, items: impl IntoIterator<Item = S>) {
        self.set_read(PasteRead {
            items: items.into_iter().map(|s| Some(s.into())).collect(),
            denied: false,
        });
    }

    /// Exactly what a read gives (unreadable items, a denied read).
    pub fn set_read(&self, read: PasteRead) {
        *self.read.lock().unwrap_or_else(|e| e.into_inner()) = read;
    }
}

impl Pasteboard for FakePasteboard {
    fn read(&self) -> CortexResult<PasteRead> {
        Ok(self.read.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
}

/// The `file:` URL of an absolute path, percent-encoded (the form `NSURL` writes): the smokes put
/// their fixtures on the private pasteboard with it.
pub fn file_url_of(path: &std::path::Path) -> String {
    let mut s = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_decoded_others_ignored() {
        assert_eq!(
            path_of_file_url("file:///tmp/a%20b/My%20Report%3A%20v2.pdf"),
            Some(PathBuf::from("/tmp/a b/My Report: v2.pdf"))
        );
        assert_eq!(
            path_of_file_url("file://localhost/tmp/x.png"),
            Some(PathBuf::from("/tmp/x.png"))
        );
        assert_eq!(
            path_of_file_url("FILE:///tmp/folder/"),
            Some(PathBuf::from("/tmp/folder"))
        );
        assert_eq!(
            path_of_file_url("file:///tmp/caf%C3%A9.txt"),
            Some(PathBuf::from("/tmp/café.txt"))
        );
        for bad in [
            "https://example.com/x.png",
            "file://server/share/x.png",
            "file:relative/x",
            "file:///tmp/bad%2",
            "file:///tmp/bad%zz",
            "file:///tmp/nul%00x",
            "file:///tmp/%FF",
            "file:///tmp/a%2Fb.txt",
            "file:///tmp/a%2f..%2fb.txt",
            "file:///tmp/a%+1.txt",
            "file:///tmp/a%-f.txt",
            "file:///.file/id=6571367.2773",
            "file://localhost/.file/id=1.2",
            "mailto:x@example.com",
            "",
        ] {
            assert_eq!(path_of_file_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn each_path_once_in_order_and_round_trip() {
        let urls = [
            Some("file:///tmp/b.txt".to_string()),
            Some("https://x/y".into()),
            Some("file:///tmp/a.txt".into()),
            Some("file:///tmp/b.txt".into()),
            None,
            Some("file://host/share/x%20y.txt".into()),
            Some("file:///.file/id=0.0".into()),
            Some("file:///tmp/bad%zz/".into()),
        ];
        assert_eq!(
            pasted(&urls),
            vec![
                Pasted::Path(PathBuf::from("/tmp/b.txt")),
                Pasted::Path(PathBuf::from("/tmp/a.txt")),
                Pasted::Gone("file".into()),
                Pasted::Gone("x y.txt".into()),
                Pasted::Gone("file".into()),
                Pasted::Gone("bad%zz".into()),
            ]
        );
        let p = std::path::Path::new("/tmp/x y/ä (1)#?.png");
        assert_eq!(path_of_file_url(&file_url_of(p)).as_deref(), Some(p));
    }

    #[test]
    fn the_general_pasteboard_is_never_a_private_one() {
        assert!(crate::platform::pasteboard::put_file_urls(
            crate::platform::pasteboard::GENERAL_NAME,
            &[]
        )
        .is_err());
        assert!(crate::platform::pasteboard::put_file_urls(" ", &[]).is_err());
        // T32b (L6): only `cortex-smoke-…` names, never another system pasteboard.
        for bad in [
            "Apple CFPasteboard find",
            "Apple CFPasteboard drag",
            "Apple CFPasteboard font",
            "dev.mondora.cortex.smoke-t32a",
            "cortex-smoke-",
        ] {
            assert!(!is_smoke_name(bad), "{bad}");
            assert!(
                crate::platform::pasteboard::put_file_urls(bad, &[]).is_err(),
                "{bad}"
            );
        }
        assert!(is_smoke_name("cortex-smoke-t32a-123"));
    }
}
