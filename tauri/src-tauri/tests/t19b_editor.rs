//! T19b criterion 3 (disk side): byte-stable round trip. A fixture set (CRLF, no trailing newline, BOM,
//! tabs, trailing spaces, unicode, front-matter, table, code fence, mixed endings, Windows-1252, tasks)
//! read and written back as the WebView sends it (all endings as `\n`): the file is not touched. One
//! line edited: only that line's bytes differ, its ending included. /tmp only.

mod common;

use common::tmp;
use cortex_tauri_lib::files::doc::{self, FileContent, TextFormat, WriteStatus};
use cortex_tauri_lib::files::encoding::{Encoding, Newline};

const BOM: &[u8] = b"\xEF\xBB\xBF";

fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let with_bom = |s: &str| [BOM, s.as_bytes()].concat();
    vec![
        (
            "crlf.md",
            b"# CRLF\r\n\r\nLine one\r\nLine two\r\n".to_vec(),
        ),
        (
            "no-newline.md",
            b"# No trailing newline\n\nMiddle\nLast line".to_vec(),
        ),
        ("bom.md", with_bom("# BOM\n\nText\nMore text\n")),
        ("tabs.md", b"# Tabs\n\n\tindented\n- a\t\tb\n\t\n".to_vec()),
        (
            "trailing-spaces.md",
            b"# Spaces  \n\nhard break  \nend   \n \n".to_vec(),
        ),
        (
            "unicode.md",
            "# Unicode città 🙂\n\nnaïve — “quotes” 日本語\nZWJ 👩‍💻 e\u{301}\n"
                .as_bytes()
                .to_vec(),
        ),
        (
            "front-matter.md",
            b"---\ntitle: Front\ntags: [a, b]\n---\n# Body\n\nText\n".to_vec(),
        ),
        (
            "table.md",
            b"| a | b |\n| --- | :-: |\n| 1 | 2 |\n| 3 | 4 |\n".to_vec(),
        ),
        (
            "fence.md",
            b"Before\n\n```ts\nconst a = 1   \n\tconst b = 2\n```\nAfter\n".to_vec(),
        ),
        ("mixed.md", b"# Mixed\r\none\ntwo\r\nthree\rfour".to_vec()),
        (
            "cp1252.md",
            b"# Caf\xe9\r\n\r\nNa\xefve \x80 text\r\nEnd\r\n".to_vec(),
        ),
        (
            "tasks.md",
            b"# Tasks\r\n- [ ] open\r\n- [x] done\r\n".to_vec(),
        ),
    ]
}

/// Lines of the bytes with their endings (`\r\n`, `\r`, `\n`), the last one possibly empty.
fn byte_lines(b: &[u8]) -> Vec<Vec<u8>> {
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
        out.push(b[start..i + end].to_vec());
        i += end;
        start = i;
    }
    out.push(b[start..].to_vec());
    out
}

fn fmt(c: &FileContent) -> TextFormat {
    TextFormat {
        encoding: c.encoding,
        bom: c.bom,
        newline: c.newline,
    }
}

/// What the WebView holds: CodeMirror splits on every ending and joins with `\n`.
fn webview_text(c: &FileContent) -> String {
    c.text
        .as_deref()
        .unwrap()
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

#[test]
fn fixture_set_saved_without_edits_is_byte_identical() {
    let d = tmp();
    for (name, bytes) in fixtures() {
        std::fs::write(d.path().join(name), &bytes).unwrap();
        let (c, _) = doc::read(d.path(), name).unwrap();
        let out = doc::write(d.path(), name, &webview_text(&c), Some(&c.hash), fmt(&c)).unwrap();
        assert_eq!(out.status, WriteStatus::Unchanged, "{name}");
        assert_eq!(std::fs::read(d.path().join(name)).unwrap(), bytes, "{name}");
    }
    // The format seen at reading, for the record.
    let (c, _) = doc::read(d.path(), "bom.md").unwrap();
    assert!(c.bom);
    let (c, _) = doc::read(d.path(), "cp1252.md").unwrap();
    assert_eq!(
        (c.encoding, c.newline),
        (Encoding::Windows1252, Newline::Crlf)
    );
    let (c, _) = doc::read(d.path(), "mixed.md").unwrap();
    assert_eq!(c.newline, Newline::Mixed);
}

#[test]
fn one_line_edit_changes_only_that_lines_bytes() {
    let d = tmp();
    for (name, bytes) in fixtures() {
        std::fs::write(d.path().join(name), &bytes).unwrap();
        let (c, _) = doc::read(d.path(), name).unwrap();
        let text = webview_text(&c);
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        // A line with text in the middle of the note.
        let at = (1..lines.len())
            .find(|&i| i >= lines.len() / 2 && !lines[i].trim().is_empty())
            .unwrap_or(1);
        lines[at].push_str(" edited");
        let out = doc::write(d.path(), name, &lines.join("\n"), Some(&c.hash), fmt(&c)).unwrap();
        assert_eq!(out.status, WriteStatus::Saved, "{name}");
        let after = std::fs::read(d.path().join(name)).unwrap();
        let (old, new) = (byte_lines(&bytes), byte_lines(&after));
        assert_eq!(old.len(), new.len(), "{name}");
        let differing: Vec<usize> = (0..old.len()).filter(|&i| old[i] != new[i]).collect();
        assert_eq!(
            differing,
            vec![at],
            "{name}: {:?}",
            String::from_utf8_lossy(&after)
        );
        // The edited line keeps its ending and gains exactly the edit.
        let (o, n) = (&old[at], &new[at]);
        let body = |l: &[u8]| {
            let cut = l
                .iter()
                .rposition(|&b| b != b'\r' && b != b'\n')
                .map_or(0, |p| p + 1);
            (l[..cut].to_vec(), l[cut..].to_vec())
        };
        let ((ob, oe), (nb, ne)) = (body(o), body(n));
        assert_eq!(oe, ne, "{name}: line ending");
        assert_eq!([ob, b" edited".to_vec()].concat(), nb, "{name}");
    }
}

#[test]
fn a_task_toggle_is_one_byte() {
    let d = tmp();
    let bytes = b"# Tasks\r\n- [ ] open\r\n- [x] done\r\n";
    std::fs::write(d.path().join("t.md"), bytes).unwrap();
    let (c, _) = doc::read(d.path(), "t.md").unwrap();
    let toggled = webview_text(&c).replacen("- [ ] open", "- [x] open", 1);
    doc::write(d.path(), "t.md", &toggled, Some(&c.hash), fmt(&c)).unwrap();
    let after = std::fs::read(d.path().join("t.md")).unwrap();
    assert_eq!(after.len(), bytes.len());
    let diff: Vec<usize> = (0..bytes.len()).filter(|&i| bytes[i] != after[i]).collect();
    assert_eq!(diff, vec![12]);
    assert_eq!(after[12], b'x');
}
