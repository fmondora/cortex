//! Encodings like Swift's `KnowledgeScanner.decode` and `NoteFileService.encode`: UTF-8 if valid, then
//! Windows-1252, finally Latin-1 (accepts any byte). The UTF-8 BOM is removed when reading and put back
//! when writing. A text that cannot be represented in the original encoding switches to UTF-8.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Encoding {
    #[default]
    Utf8,
    Windows1252,
    Latin1,
}

/// Line ending of the file that was read. The WebView always works with `\n`: on write every line
/// that did not change keeps its own ending (T19b, [`restore_newlines`]); new or edited lines take the
/// file's style (`crlf`, `cr`, `lf`; in a mixed file, the ending of the line they replace).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Newline {
    #[default]
    Lf,
    Crlf,
    Cr,
    Mixed,
}

pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// 0x80…0x9F of Windows-1252 (`None` = undefined byte: decoding switches to Latin-1).
const CP1252_HIGH: [Option<char>; 32] = [
    Some('€'),
    None,
    Some('‚'),
    Some('ƒ'),
    Some('„'),
    Some('…'),
    Some('†'),
    Some('‡'),
    Some('ˆ'),
    Some('‰'),
    Some('Š'),
    Some('‹'),
    Some('Œ'),
    None,
    Some('Ž'),
    None,
    None,
    Some('‘'),
    Some('’'),
    Some('“'),
    Some('”'),
    Some('•'),
    Some('–'),
    Some('—'),
    Some('˜'),
    Some('™'),
    Some('š'),
    Some('›'),
    Some('œ'),
    None,
    Some('ž'),
    Some('Ÿ'),
];

fn decode_cp1252(bytes: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            0x80..=0x9F => out.push(CP1252_HIGH[(b - 0x80) as usize]?),
            _ => out.push(b as char),
        }
    }
    Some(out)
}

fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// Text, encoding and BOM. The BOM (UTF-8 only) does not go into the text.
pub fn decode(bytes: &[u8]) -> (String, Encoding, bool) {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return match s.strip_prefix('\u{FEFF}') {
            Some(rest) => (rest.to_string(), Encoding::Utf8, true),
            None => (s.to_string(), Encoding::Utf8, false),
        };
    }
    if let Some(s) = decode_cp1252(bytes) {
        return (s, Encoding::Windows1252, false);
    }
    (decode_latin1(bytes), Encoding::Latin1, false)
}

/// First bytes of a file, decoded: a cut in the middle of a UTF-8 character must not make decoding
/// slide to Latin-1 (up to 3 trailing bytes are dropped).
pub fn decode_prefix(bytes: &[u8], limit: usize) -> String {
    if bytes.len() >= limit {
        for drop in 0..=3usize {
            if bytes.len() > drop {
                if let Ok(s) = std::str::from_utf8(&bytes[..bytes.len() - drop]) {
                    return s.trim_start_matches('\u{FEFF}').to_string();
                }
            }
        }
    }
    decode(bytes).0
}

fn encode_cp1252(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        let u = c as u32;
        if u < 0x80 || (0xA0..=0xFF).contains(&u) {
            out.push(u as u8);
        } else {
            let i = CP1252_HIGH.iter().position(|h| *h == Some(c))?;
            out.push(0x80 + i as u8);
        }
    }
    Some(out)
}

fn encode_latin1(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(c as u32).ok()).collect()
}

/// Bytes to write and the encoding really used (UTF-8 if the text does not fit in the original).
pub fn encode(text: &str, encoding: Encoding, bom: bool) -> (Vec<u8>, Encoding, bool) {
    let encoded = match encoding {
        Encoding::Utf8 => None,
        Encoding::Windows1252 => encode_cp1252(text),
        Encoding::Latin1 => encode_latin1(text),
    };
    if let Some(bytes) = encoded {
        return (bytes, encoding, false);
    }
    let mut out = Vec::with_capacity(text.len() + 3);
    let bom = bom && encoding == Encoding::Utf8;
    if bom {
        out.extend_from_slice(&UTF8_BOM);
    }
    out.extend_from_slice(text.as_bytes());
    (out, Encoding::Utf8, bom)
}

/// Line ending style of a text (`Lf` also with no newlines).
pub fn detect_newline(text: &str) -> Newline {
    let b = text.as_bytes();
    let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\r' if b.get(i + 1) == Some(&b'\n') => {
                crlf += 1;
                i += 1;
            }
            b'\r' => cr += 1,
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    match (lf > 0, crlf > 0, cr > 0) {
        (false, true, false) => Newline::Crlf,
        (false, false, true) => Newline::Cr,
        (_, false, false) => Newline::Lf,
        _ => Newline::Mixed,
    }
}

/// All line endings as `\n`.
pub fn normalize_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// From the WebView's text (`\n`) to the file's style.
pub fn apply_newline(text: &str, newline: Newline) -> String {
    let text = normalize_newlines(text);
    match newline {
        Newline::Crlf => text.replace('\n', "\r\n"),
        Newline::Cr => text.replace('\n', "\r"),
        Newline::Lf | Newline::Mixed => text,
    }
}

/// The lines of `text` with their endings (`""` for the last one, which may be empty).
fn lines_with_endings(text: &str) -> Vec<(&str, &str)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < b.len() {
        let end = match b[i] {
            b'\r' if b.get(i + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => {
                i += 1;
                continue;
            }
        };
        out.push((&text[start..i], &text[i..i + end]));
        i += end;
        start = i;
    }
    out.push((&text[start..], ""));
    out
}

/// T19b, byte-stable saves: the WebView's `text` (with `\n`) written over `original` (the file's text
/// as it is on disk, its own endings). The lines before and after the edited block keep their bytes,
/// endings included; the edited lines take the ending of the line they replace, or the file's style.
/// Same text (endings aside) → `original` itself.
pub fn restore_newlines(original: &str, text: &str, newline: Newline) -> String {
    let text = normalize_newlines(text);
    let old = lines_with_endings(original);
    let new = lines_with_endings(&text);
    let same = |a: &(&str, &str), b: &(&str, &str)| a.0 == b.0 && a.1.is_empty() == b.1.is_empty();
    let max = old.len().min(new.len());
    let mut head = 0;
    while head < max && same(&old[head], &new[head]) {
        head += 1;
    }
    let mut tail = 0;
    while tail < max - head && same(&old[old.len() - 1 - tail], &new[new.len() - 1 - tail]) {
        tail += 1;
    }
    let style = match newline {
        Newline::Crlf => "\r\n",
        Newline::Cr => "\r",
        Newline::Lf => "\n",
        // Mixed: like the line just before the edit, else `\n`.
        Newline::Mixed => head
            .checked_sub(1)
            .map(|i| old[i].1)
            .filter(|e| !e.is_empty())
            .unwrap_or("\n"),
    };
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for (line, end) in &old[..head] {
        out.push_str(line);
        out.push_str(end);
    }
    let old_mid = &old[head..old.len() - tail];
    for (k, (line, end)) in new[head..new.len() - tail].iter().enumerate() {
        out.push_str(line);
        if !end.is_empty() {
            let replaced = old_mid.get(k).map(|o| o.1).filter(|e| !e.is_empty());
            out.push_str(match newline {
                Newline::Mixed => replaced.unwrap_or(style),
                _ => style,
            });
        }
    }
    for (line, end) in &old[old.len() - tail..] {
        out.push_str(line);
        out.push_str(end);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_then_windows1252_then_latin1() {
        assert_eq!(
            decode("città".as_bytes()),
            ("città".into(), Encoding::Utf8, false)
        );
        assert_eq!(
            decode(b"citt\xe0 \x80"),
            ("città €".into(), Encoding::Windows1252, false)
        );
        assert_eq!(
            decode(b"x\x81y"),
            ("x\u{81}y".into(), Encoding::Latin1, false)
        );
        let mut bom = UTF8_BOM.to_vec();
        bom.extend_from_slice(b"# t");
        assert_eq!(decode(&bom), ("# t".into(), Encoding::Utf8, true));
    }

    #[test]
    fn unrepresentable_text_switches_to_utf8() {
        assert_eq!(encode("€ è", Encoding::Windows1252, false).0, b"\x80 \xe8");
        let (bytes, enc, _) = encode("emoji 🙂", Encoding::Windows1252, false);
        assert_eq!(enc, Encoding::Utf8);
        assert_eq!(bytes, "emoji 🙂".as_bytes());
        assert_eq!(encode("x", Encoding::Utf8, true).0, b"\xEF\xBB\xBFx");
    }

    #[test]
    fn prefix_cut_mid_character_stays_utf8() {
        let s = "aè".repeat(10);
        let bytes = s.as_bytes();
        // `aèaèa` = 7 bytes, the eighth is the first of the two bytes of the next `è`.
        assert_eq!(decode_prefix(&bytes[..8], 8), "aèaèa");
        assert_eq!(decode_prefix(&bytes[..7], 7), "aèaèa");
    }

    #[test]
    fn line_endings_detected_and_restored() {
        assert_eq!(detect_newline("a\nb"), Newline::Lf);
        assert_eq!(detect_newline("a\r\nb\r\n"), Newline::Crlf);
        assert_eq!(detect_newline("a\rb"), Newline::Cr);
        assert_eq!(detect_newline("a\r\nb\n"), Newline::Mixed);
        assert_eq!(detect_newline("niente"), Newline::Lf);
        assert_eq!(apply_newline("a\nb\n", Newline::Crlf), "a\r\nb\r\n");
        assert_eq!(apply_newline("a\nb", Newline::Cr), "a\rb");
    }

    #[test]
    fn restore_newlines_keeps_unchanged_lines_byte_for_byte() {
        // Nothing changed: the original, whatever its endings.
        for orig in [
            "a\r\nb\r\n",
            "a\nb",
            "a\r\nb\nc\rd",
            "",
            "\n",
            "x \t\r\n\r\n",
        ] {
            let lf = normalize_newlines(orig);
            assert_eq!(restore_newlines(orig, &lf, detect_newline(orig)), orig);
        }
        // One line edited in a mixed file: only that line's bytes change, its ending stays.
        let orig = "one\r\ntwo\nthree\r\nfour";
        assert_eq!(
            restore_newlines(orig, "one\ntwo!\nthree\nfour", Newline::Mixed),
            "one\r\ntwo!\nthree\r\nfour"
        );
        // A line added after a CRLF one, in a CRLF file and in a mixed one.
        assert_eq!(
            restore_newlines("a\r\nb\r\n", "a\nnew\nb\n", Newline::Crlf),
            "a\r\nnew\r\nb\r\n"
        );
        assert_eq!(
            restore_newlines("a\r\nb\nc", "a\nnew\nb\nc", Newline::Mixed),
            "a\r\nnew\r\nb\nc"
        );
        // The trailing newline added or removed: only the end changes.
        assert_eq!(
            restore_newlines("a\r\nb", "a\nb\n", Newline::Crlf),
            "a\r\nb\r\n"
        );
        assert_eq!(
            restore_newlines("a\r\nb\r\n", "a\nb", Newline::Crlf),
            "a\r\nb"
        );
        // Lines removed; everything replaced.
        assert_eq!(
            restore_newlines("a\rb\rc\r", "a\nc\n", Newline::Cr),
            "a\rc\r"
        );
        assert_eq!(restore_newlines("a\r\nb", "", Newline::Crlf), "");
    }
}
