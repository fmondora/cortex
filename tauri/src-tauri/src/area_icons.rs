//! T22c (I17): area icons. The entries live in `tauri-areas.json` `icons` (see [`crate::areas_file`],
//! written only by [`crate::pins::PinStore`]); images in `<data>/area-icons/<UUID>.png`.
//!
//! Three kinds: `emoji` (one grapheme), `lucide` (a name of the curated set in `src/ui/areaIcons.ts`:
//! Rust checks the name's shape only, the UI shows the initials for a name it does not know) and
//! `image` (png or jpg ≤ 1 MB, told by its first bytes, never the extension; decoded, resized so its
//! longer side is 128 px, stored as png). No SVG, no remote URL. `projects.json` is never touched.

use crate::error::{CortexError, CortexResult};
use base64::Engine;
use image::{imageops::FilterType, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use unicode_segmentation::UnicodeSegmentation;

/// The folder of the images, beside `tauri-areas.json`.
pub const ICONS_DIR: &str = "area-icons";
/// The largest image accepted (the source file).
pub const MAX_IMAGE_BYTES: u64 = 1024 * 1024;
/// The stored image's longer side.
pub const ICON_PX: u32 = 128;
/// Sources larger than this on either side are refused before decoding (a small file can still
/// declare a huge canvas).
pub const MAX_SOURCE_PX: u32 = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconKind {
    Emoji,
    Lucide,
    Image,
}

impl IconKind {
    pub fn as_str(self) -> &'static str {
        match self {
            IconKind::Emoji => "emoji",
            IconKind::Lucide => "lucide",
            IconKind::Image => "image",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "emoji" => Some(IconKind::Emoji),
            "lucide" => Some(IconKind::Lucide),
            "image" => Some(IconKind::Image),
            _ => None,
        }
    }
}

/// What the UI gets for an area with an icon. `dataUrl`: the image as `data:image/png;base64,…`
/// (`image` only); `null` when the file is gone, so the UI falls back to the initials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaIconView {
    pub project_id: String,
    pub kind: IconKind,
    pub value: String,
    pub data_url: Option<String>,
}

pub fn icons_dir(data: &Path) -> PathBuf {
    data.join(ICONS_DIR)
}

/// The stored image's name for an area: `<UUID>.png`.
pub fn image_name(area_id: &str) -> String {
    format!("{}.png", area_id.to_uppercase())
}

/// A stored image name read from the file: a plain `.png` name inside the folder, nothing else.
pub fn safe_image_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && name.ends_with(".png")
        && !name.contains(['/', '\\', '\0'])
}

/// One emoji: exactly one grapheme, not plain ASCII text, no control characters.
pub fn valid_emoji(s: &str) -> bool {
    s.len() <= 64
        && s.graphemes(true).count() == 1
        && !s.chars().any(char::is_control)
        && !s.is_ascii()
}

/// A lucide name's shape (kebab case, as lucide names its icons).
pub fn valid_lucide(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// The format told by the first bytes (png, jpeg); anything else is `None`.
pub fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageFormat::Jpeg)
    } else {
        None
    }
}

fn too_large() -> CortexError {
    CortexError::InvalidData("The image is larger than 1 MB.".into())
}

/// The png stored for an image: checked (≤ 1 MB, png or jpeg by content), decoded, its longer side
/// resized to [`ICON_PX`], encoded as png.
pub fn icon_png(bytes: &[u8]) -> CortexResult<Vec<u8>> {
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    let format = sniff(bytes).ok_or_else(|| {
        CortexError::InvalidData("Only PNG and JPEG images can be used as an icon.".into())
    })?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_PX);
    limits.max_image_height = Some(MAX_SOURCE_PX);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|_| CortexError::InvalidData("The image could not be read.".into()))?;
    let img = img.resize(ICON_PX, ICON_PX, FilterType::Lanczos3);
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| CortexError::Io(format!("the icon could not be written: {e}")))?;
    Ok(out.into_inner())
}

/// Reads an image the user chose: a file (not a folder), ≤ 1 MB, then [`icon_png`].
pub fn icon_png_from(path: &Path) -> CortexResult<Vec<u8>> {
    let meta = std::fs::metadata(path)
        .map_err(|_| CortexError::NotFound("The image is not there any more.".into()))?;
    if !meta.is_file() {
        return Err(CortexError::InvalidData(
            "Choose an image file, not a folder.".into(),
        ));
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    let bytes =
        std::fs::read(path).map_err(|e| CortexError::io("the image could not be read", &e))?;
    icon_png(&bytes)
}

pub fn data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_is_one_grapheme() {
        for ok in ["💧", "🚀", "👩‍💻", "🇮🇹", "1️⃣", "❤️", "✳"] {
            assert!(valid_emoji(ok), "{ok}");
        }
        for bad in ["", "a", "ab", "💧💧", ":)", "💧 ", "\u{7}"] {
            assert!(!valid_emoji(bad), "{bad:?}");
        }
    }

    #[test]
    fn lucide_names() {
        assert!(valid_lucide("rocket"));
        assert!(valid_lucide("book-open"));
        assert!(valid_lucide("heart-pulse2"));
        for bad in ["", "Rocket", "../x", "a b", "-x", &"a".repeat(41)] {
            assert!(!valid_lucide(bad), "{bad:?}");
        }
    }

    #[test]
    fn image_names() {
        assert!(safe_image_name("3F2504E0-4F89-11D3-9A0C-0305E82C3301.png"));
        for bad in ["", "../x.png", "a/b.png", ".png", "x.jpg", "x.svg"] {
            assert!(!safe_image_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn sniffs_by_content() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\nrest"), Some(ImageFormat::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageFormat::Jpeg));
        assert_eq!(sniff(b"<svg xmlns="), None);
        assert_eq!(sniff(b"GIF89a"), None);
    }
}
