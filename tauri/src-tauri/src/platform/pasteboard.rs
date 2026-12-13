//! The system pasteboard (T32a, I32). macOS: `NSPasteboard` through `objc2-app-kit` (already in the
//! tree through Tauri). Elsewhere: an empty pasteboard (Windows and Linux paste of files are out of
//! scope, I28).
//!
//! `name`: `None` = the general pasteboard (the one ⌘C and ⌘V use); `Some(n)` = a private named one
//! (the debug smokes, so Francesco's clipboard is never touched). Only a named pasteboard can be
//! written ([`put_file_urls`]); nothing here writes to the general one.

/// The general pasteboard's own name (`NSPasteboardNameGeneral`): never accepted as a private one.
pub const GENERAL_NAME: &str = "Apple CFPasteboard general";

/// The `public.file-url` string of each item, in order. A file reference URL (`file:///.file/id=…`,
/// what the Finder writes) is resolved to its path URL; an item without a file URL is skipped.
pub fn file_url_strings(name: Option<&str>) -> Vec<String> {
    imp::file_url_strings(name)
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
    if name.trim().is_empty() || name == GENERAL_NAME {
        return Err("only a private named pasteboard can be written".into());
    }
    imp::put_file_urls(name, urls)
}

/// Releases a named pasteboard (its contents go). Never the general one.
pub fn release(name: &str) {
    if name.trim().is_empty() || name == GENERAL_NAME {
        return;
    }
    imp::release(name)
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardWriting,
    };
    use objc2_foundation::{NSArray, NSString, NSURL};

    fn board(name: Option<&str>) -> Retained<NSPasteboard> {
        match name {
            Some(n) => NSPasteboard::pasteboardWithName(&NSString::from_str(n)),
            None => NSPasteboard::generalPasteboard(),
        }
    }

    /// A file reference URL's path URL (`file:///.file/id=…` → `file:///Users/…`).
    fn path_url(s: String) -> Option<String> {
        if !s.starts_with("file:///.file/id=") {
            return Some(s);
        }
        let url = NSURL::URLWithString(&NSString::from_str(&s))?;
        let path = url.filePathURL()?;
        path.absoluteString().map(|a| a.to_string())
    }

    pub fn file_url_strings(name: Option<&str>) -> Vec<String> {
        autoreleasepool(|_| {
            let pb = board(name);
            let Some(items) = pb.pasteboardItems() else {
                return vec![];
            };
            // SAFETY: an AppKit constant, valid for the life of the process.
            let ty = unsafe { NSPasteboardTypeFileURL };
            items
                .iter()
                .filter_map(|item| item.stringForType(ty))
                .filter_map(|s| path_url(s.to_string()))
                .collect()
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
    pub fn file_url_strings(_name: Option<&str>) -> Vec<String> {
        vec![]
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
