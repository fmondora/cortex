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

/// Debug builds only: the name of a private pasteboard read instead of the general one (smokes).
pub const ENV_PASTEBOARD_NAME: &str = "CORTEX_PASTEBOARD_NAME";

/// A pasteboard holding items, some of them file URLs.
pub trait Pasteboard: Send + Sync {
    /// The raw `public.file-url` string of each item, in order.
    fn file_url_strings(&self) -> Vec<String>;

    /// The files on the pasteboard: `file:` URLs only, percent-decoded, absolute, each once, in order.
    fn file_urls(&self) -> Vec<PathBuf> {
        file_paths(&self.file_url_strings())
    }
}

/// The local path of a `file:` URL (`file:///…` or `file://localhost/…`), percent-decoded; `None` for
/// another scheme or host, a bad escape, an escaped `/` (`%2F`: it would turn a name into another
/// path), a path that is not UTF-8, relative or with a NUL byte. A folder's trailing `/` is dropped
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
    let trimmed = decoded.trim_end_matches('/');
    let p = PathBuf::from(if trimmed.is_empty() { "/" } else { trimmed });
    p.is_absolute().then_some(p)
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
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The paths of the `file:` URLs among `urls`, each once, in order (other URLs are ignored).
pub fn file_paths(urls: &[String]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    for p in urls.iter().filter_map(|u| path_of_file_url(u)) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The system pasteboard: the general one, or (debug builds) a private named one.
pub struct SystemPasteboard {
    pub name: Option<String>,
}

impl Pasteboard for SystemPasteboard {
    fn file_url_strings(&self) -> Vec<String> {
        crate::platform::pasteboard::file_url_strings(self.name.as_deref())
    }
}

/// The private pasteboard named by [`ENV_PASTEBOARD_NAME`]: debug builds only, never the general
/// pasteboard's own name; `None` in release builds.
pub fn private_name() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(ENV_PASTEBOARD_NAME)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != crate::platform::pasteboard::GENERAL_NAME)
}

/// The app's pasteboard: the general one (release), or the private one a debug smoke names.
pub fn app_pasteboard() -> Arc<dyn Pasteboard> {
    Arc::new(SystemPasteboard {
        name: private_name(),
    })
}

/// A pasteboard in memory (tests): its items' file URL strings.
#[derive(Default)]
pub struct FakePasteboard {
    items: Mutex<Vec<String>>,
}

impl FakePasteboard {
    pub fn new<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        Self {
            items: Mutex::new(items.into_iter().map(Into::into).collect()),
        }
    }

    pub fn set<S: Into<String>>(&self, items: impl IntoIterator<Item = S>) {
        *self.items.lock().unwrap_or_else(|e| e.into_inner()) =
            items.into_iter().map(Into::into).collect();
    }
}

impl Pasteboard for FakePasteboard {
    fn file_url_strings(&self) -> Vec<String> {
        self.items.lock().unwrap_or_else(|e| e.into_inner()).clone()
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
            "mailto:x@example.com",
            "",
        ] {
            assert_eq!(path_of_file_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn each_path_once_in_order_and_round_trip() {
        let urls = vec![
            "file:///tmp/b.txt".to_string(),
            "https://x/y".into(),
            "file:///tmp/a.txt".into(),
            "file:///tmp/b.txt".into(),
        ];
        assert_eq!(
            file_paths(&urls),
            vec![PathBuf::from("/tmp/b.txt"), PathBuf::from("/tmp/a.txt")]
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
    }
}
