//! The system pasteboard (T32a, I32). macOS: `NSPasteboard` through `objc2-app-kit` (already in the
//! tree through Tauri). Elsewhere: an empty pasteboard (Windows and Linux paste of files are out of
//! scope, I28).
//!
//! `name`: `None` = the general pasteboard (the one ⌘C and ⌘V use); `Some(n)` = a private named one
//! (the debug smokes, so Francesco's clipboard is never touched). Only a named pasteboard whose name
//! starts with [`SMOKE_PREFIX`] can be written ([`put_file_urls`]); nothing here writes to the general
//! one. T32b: the app calls these on the main thread (`NSPasteboard` is not documented as thread
//! safe).

/// The general pasteboard's own name (`NSPasteboardNameGeneral`): never accepted as a private one.
pub const GENERAL_NAME: &str = "Apple CFPasteboard general";

/// T32b (L6): a private pasteboard's name starts with this (so never a system pasteboard: general,
/// find, drag, font, ruler).
pub const SMOKE_PREFIX: &str = "cortex-smoke-";

/// A private smoke pasteboard's name: [`SMOKE_PREFIX`] and something after it.
pub fn is_smoke_name(name: &str) -> bool {
    name.len() > SMOKE_PREFIX.len() && name.starts_with(SMOKE_PREFIX)
}

/// What a read of a pasteboard's file URLs found (T32b).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasteRead {
    /// One entry per item whose **types** include `public.file-url`, in order: its URL (a file
    /// reference resolved to its path URL), or `None` when its data cannot be read or the reference
    /// cannot be resolved (a deleted or unmounted file).
    pub items: Vec<Option<String>>,
    /// The system refuses Cortex the pasteboard's contents: its access behaviour is «always deny», or
    /// every file URL item has a type but no data.
    pub denied: bool,
}

/// The file URL items of the pasteboard. Only items whose types include `public.file-url` have their
/// data read: a screenshot or plain text is never read here (types only).
pub fn file_url_items(name: Option<&str>) -> PasteRead {
    imp::file_url_items(name)
}

/// The pasteboard's change count (`None`: no pasteboard here). Reading it reads no contents.
pub fn change_count(name: Option<&str>) -> Option<i64> {
    imp::change_count(name)
}

/// The type identifiers of each item, in order (types only, never contents).
pub fn item_types(name: Option<&str>) -> Vec<Vec<String>> {
    imp::item_types(name)
}

/// Replaces a **named** pasteboard's contents with one item per URL (`public.file-url`). Refused for
/// the general pasteboard.
pub fn put_file_urls(name: &str, urls: &[String]) -> Result<(), String> {
    if !is_smoke_name(name) {
        return Err("only a private named pasteboard can be written".into());
    }
    imp::put_file_urls(name, urls)
}

/// Releases a named pasteboard (its contents go). Only a private smoke one.
pub fn release(name: &str) {
    if !is_smoke_name(name) {
        return;
    }
    imp::release(name)
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2::sel;
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardItem, NSPasteboardTypeFileURL,
        NSPasteboardWriting,
    };
    use objc2_foundation::{NSArray, NSString, NSURL};

    fn board(name: Option<&str>) -> Retained<NSPasteboard> {
        match name {
            Some(n) => NSPasteboard::pasteboardWithName(&NSString::from_str(n)),
            None => NSPasteboard::generalPasteboard(),
        }
    }

    /// A `file:` URL's path URL: a file reference (`file:///.file/id=…`, what the Finder writes, in
    /// any spelling) resolved through `NSURL`; `None` when it cannot be (its file is gone). Another
    /// scheme is left as is (ignored later).
    fn path_url(s: String) -> Option<String> {
        let is_file = s
            .trim()
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("file"));
        if !is_file {
            return Some(s);
        }
        // A string NSURL cannot parse: the parser in `chat::pasteboard` decides (it refuses an
        // unresolved reference, a host, a bad escape).
        let Some(url) = NSURL::URLWithString(&NSString::from_str(&s)) else {
            return Some(s);
        };
        let path = url.filePathURL()?;
        path.absoluteString().map(|a| a.to_string())
    }

    /// «Always deny» in System Settings (macOS 15.4 and later; earlier systems have no such setting).
    fn always_deny(pb: &NSPasteboard) -> bool {
        if !pb.respondsToSelector(sel!(accessBehavior)) {
            return false;
        }
        pb.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny
    }

    pub fn file_url_items(name: Option<&str>) -> super::PasteRead {
        autoreleasepool(|_| {
            let pb = board(name);
            // SAFETY: an AppKit constant, valid for the life of the process.
            let ty = unsafe { NSPasteboardTypeFileURL };
            let mut unreadable = 0;
            let items: Vec<Option<String>> = pb
                .pasteboardItems()
                .map(|items| {
                    items
                        .iter()
                        .filter(|item| item.types().iter().any(|t| t.isEqualToString(ty)))
                        .map(|item| match item.stringForType(ty) {
                            Some(s) => path_url(s.to_string()),
                            None => {
                                unreadable += 1;
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let denied = always_deny(&pb) || (!items.is_empty() && unreadable == items.len());
            super::PasteRead { items, denied }
        })
    }

    pub fn change_count(name: Option<&str>) -> Option<i64> {
        autoreleasepool(|_| Some(board(name).changeCount() as i64))
    }

    pub fn item_types(name: Option<&str>) -> Vec<Vec<String>> {
        autoreleasepool(|_| {
            let pb = board(name);
            let Some(items) = pb.pasteboardItems() else {
                return vec![];
            };
            items
                .iter()
                .map(|item| item.types().iter().map(|t| t.to_string()).collect())
                .collect()
        })
    }

    pub fn put_file_urls(name: &str, urls: &[String]) -> Result<(), String> {
        autoreleasepool(|_| {
            let pb = board(Some(name));
            pb.clearContents();
            // SAFETY: an AppKit constant, valid for the life of the process.
            let ty = unsafe { NSPasteboardTypeFileURL };
            let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = urls
                .iter()
                .map(|u| {
                    let item = NSPasteboardItem::new();
                    item.setString_forType(&NSString::from_str(u), ty);
                    ProtocolObject::from_retained(item)
                })
                .collect();
            if pb.writeObjects(&NSArray::from_retained_slice(&items)) {
                Ok(())
            } else {
                Err("the pasteboard refused the items".into())
            }
        })
    }

    pub fn release(name: &str) {
        autoreleasepool(|_| {
            let pb = board(Some(name));
            // SAFETY: `releaseGlobally` takes no argument and returns nothing.
            unsafe {
                let _: () = objc2::msg_send![&*pb, releaseGlobally];
            }
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn file_url_items(_name: Option<&str>) -> super::PasteRead {
        super::PasteRead::default()
    }

    pub fn change_count(_name: Option<&str>) -> Option<i64> {
        None
    }

    pub fn item_types(_name: Option<&str>) -> Vec<Vec<String>> {
        vec![]
    }

    pub fn put_file_urls(_name: &str, _urls: &[String]) -> Result<(), String> {
        Err(super::super::PlatformError::NotSupported.to_string())
    }

    pub fn release(_name: &str) {}
}
