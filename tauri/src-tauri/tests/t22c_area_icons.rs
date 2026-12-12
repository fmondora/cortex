//! T22c: area icons in `tauri-areas.json` (`icons`), images in `<data>/area-icons/`. Atomic write,
//! unknown keys kept, a corrupt file set aside with a backup, an image too large or not png/jpg (told by
//! its bytes, not its name) refused, resized to 128 px, removal and a vanished area's image deleted,
//! read-only shown but refused, `projects.json` byte-identical. All in /tmp.

mod common;

use cortex_tauri_lib::area_icons::{self, AreaIconView, IconKind, ICONS_DIR, ICON_PX};
use cortex_tauri_lib::areas_file::AREAS_FILE;
use cortex_tauri_lib::data_dir::{DataDirInfo, ReadonlyReason};
use cortex_tauri_lib::error::CortexError;
use cortex_tauri_lib::gate::WriteGate;
use cortex_tauri_lib::pins::PinStore;
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const A: &str = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
const B: &str = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427";

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    pics: PathBuf,
}

fn env() -> Env {
    let dir = common::tmp();
    let data = dir.path().join("data");
    let pics = dir.path().join("pics");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&pics).unwrap();
    common::write_projects_fixture(&data, dir.path());
    Env {
        _dir: dir,
        data,
        pics,
    }
}

impl Env {
    fn store(&self) -> Arc<PinStore> {
        PinStore::open(common::isolated_gate(&self.data), Duration::ZERO)
    }
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.data.join(AREAS_FILE)).unwrap()).unwrap()
    }
    fn image(&self, area: &str) -> PathBuf {
        self.data.join(ICONS_DIR).join(area_icons::image_name(area))
    }
    /// A picture in /tmp: `w`×`h`, encoded as `format`, saved under `name`.
    fn picture(&self, name: &str, w: u32, h: u32, format: ImageFormat) -> PathBuf {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
        });
        let mut out = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .write_to(&mut out, format)
                .unwrap(),
            _ => img.write_to(&mut out, format).unwrap(),
        }
        let p = self.pics.join(name);
        std::fs::write(&p, out.into_inner()).unwrap();
        p
    }
}

fn dims(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(b"\x89PNG"), "stored as png");
    let img = image::load_from_memory_with_format(png, ImageFormat::Png).unwrap();
    (img.width(), img.height())
}

fn view<'a>(list: &'a [AreaIconView], id: &str) -> Option<&'a AreaIconView> {
    list.iter().find(|v| v.project_id == id)
}

#[test]
fn each_kind_is_written_atomically_with_sorted_keys() {
    let e = env();
    let s = e.store();
    s.set_icon(A, IconKind::Emoji, "💧").unwrap();
    s.set_icon(B, IconKind::Lucide, "rocket").unwrap();
    let text = std::fs::read_to_string(e.data.join(AREAS_FILE)).unwrap();
    assert_eq!(
        text,
        format!(
            "{{\n  \"icons\" : {{\n    \"{B}\" : {{\n      \"kind\" : \"lucide\",\n      \"value\" : \"rocket\"\n    }},\n    \"{A}\" : {{\n      \"kind\" : \"emoji\",\n      \"value\" : \"💧\"\n    }}\n  }},\n  \"version\" : 1\n}}"
        )
    );
    // No temporary file left beside it.
    let names: Vec<String> = std::fs::read_dir(&e.data)
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.contains(".tmp-")), "{names:?}");
    // A fresh store (a relaunch) reads them back.
    let again = e.store().icons();
    assert_eq!(view(&again, A).unwrap().value, "💧");
    assert_eq!(view(&again, B).unwrap().kind, IconKind::Lucide);
}

#[test]
fn bad_values_are_refused() {
    let e = env();
    let s = e.store();
    for (k, v) in [
        (IconKind::Emoji, "ab"),
        (IconKind::Emoji, "💧💧"),
        (IconKind::Lucide, "../x"),
        (IconKind::Image, "x.png"),
    ] {
        let r = s.set_icon(A, k, v);
        assert!(
            matches!(r, Err(CortexError::InvalidData(_))),
            "{k:?} {v}: {r:?}"
        );
    }
    assert!(!e.data.join(AREAS_FILE).exists());
}

#[test]
fn unknown_keys_are_kept() {
    let e = env();
    let other = "AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE";
    std::fs::write(
        e.data.join(AREAS_FILE),
        format!(
            r#"{{"version":1,"future":{{"x":[1]}},"pinned":{{"{A}":["a.md"]}},"icons":{{"{A}":{{"kind":"emoji","value":"💧","tint":"blue"}},"{other}":{{"kind":"sf-symbol","value":"drop"}}}}}}"#
        ),
    )
    .unwrap();
    let s = e.store();
    // A kind this build does not know is not shown…
    assert!(view(&s.icons(), other).is_none());
    s.set_icon(A, IconKind::Lucide, "droplet").unwrap();
    let v = e.json();
    assert_eq!(v["future"], serde_json::json!({ "x": [1] }));
    assert_eq!(v["pinned"][A], serde_json::json!(["a.md"]));
    assert_eq!(
        v["icons"][A],
        serde_json::json!({ "kind": "lucide", "value": "droplet", "tint": "blue" })
    );
    // …but it is written back as it was.
    assert_eq!(
        v["icons"][other],
        serde_json::json!({ "kind": "sf-symbol", "value": "drop" })
    );
}

#[test]
fn a_corrupt_file_goes_to_a_backup_and_the_defaults_are_used() {
    let e = env();
    std::fs::write(e.data.join(AREAS_FILE), "{ \"icons\" : ").unwrap();
    let s = e.store();
    assert!(
        s.warning().unwrap().contains("unreadable"),
        "{:?}",
        s.warning()
    );
    assert!(s.icons().is_empty());
    let backups: Vec<String> = std::fs::read_dir(&e.data)
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("tauri-areas.corrupt-"))
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read_to_string(e.data.join(&backups[0])).unwrap(),
        "{ \"icons\" : "
    );
    // The next change writes a fresh file.
    s.set_icon(A, IconKind::Emoji, "🌊").unwrap();
    assert_eq!(e.json()["icons"][A]["value"], "🌊");
}

#[test]
fn images_are_resized_to_128_px_and_told_by_content() {
    let e = env();
    let s = e.store();
    // A wide png: its longer side becomes 128.
    let wide = e.picture("wide.png", 300, 150, ImageFormat::Png);
    let list = s.set_icon_image(A, &wide).unwrap();
    assert_eq!(dims(&std::fs::read(e.image(A)).unwrap()), (ICON_PX, 64));
    let v = view(&list, A).unwrap();
    assert_eq!(
        (v.kind, v.value.as_str()),
        (IconKind::Image, format!("{A}.png").as_str())
    );
    assert!(v
        .data_url
        .as_deref()
        .unwrap()
        .starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert_eq!(e.json()["icons"][A]["value"], format!("{A}.png"));
    // A small jpeg saved with a misleading name: read as jpeg, scaled up to 128.
    let jpg = e.picture("photo.txt", 32, 32, ImageFormat::Jpeg);
    s.set_icon_image(B, &jpg).unwrap();
    assert_eq!(
        dims(&std::fs::read(e.image(B)).unwrap()),
        (ICON_PX, ICON_PX)
    );
}

#[test]
fn too_large_or_not_png_jpg_is_refused() {
    let e = env();
    let s = e.store();
    // A real png over 1 MB (noise does not compress).
    let mut seed: u32 = 7;
    let noise = RgbaImage::from_fn(700, 700, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = seed.to_le_bytes();
        image::Rgba([b[0], b[1], b[2], b[3]])
    });
    let big = e.pics.join("big.png");
    noise.save_with_format(&big, ImageFormat::Png).unwrap();
    assert!(std::fs::metadata(&big).unwrap().len() > area_icons::MAX_IMAGE_BYTES);
    let svg = e.pics.join("logo.png");
    std::fs::write(&svg, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    let gif = e.pics.join("anim.png");
    std::fs::write(&gif, b"GIF89a\x01\x00\x01\x00\x00\x00\x00;").unwrap();
    let broken = e.pics.join("broken.png");
    std::fs::write(&broken, b"\x89PNG\r\n\x1a\nnot really").unwrap();
    for (p, want) in [
        (&big, "larger than 1 MB"),
        (&svg, "Only PNG and JPEG"),
        (&gif, "Only PNG and JPEG"),
        (&broken, "could not be read"),
        (&e.pics, "not a folder"),
    ] {
        let r = s.set_icon_image(A, p);
        match r {
            Err(err) => assert!(err.to_string().contains(want), "{p:?}: {err}"),
            Ok(_) => panic!("{p:?} accepted"),
        }
    }
    assert!(!e.image(A).exists());
    assert!(!e.data.join(AREAS_FILE).exists());
    // The bytes alone are checked too (the size limit is on the source).
    let mut huge = b"\x89PNG\r\n\x1a\n".to_vec();
    huge.resize(area_icons::MAX_IMAGE_BYTES as usize + 1, 0);
    assert!(area_icons::icon_png(&huge)
        .unwrap_err()
        .to_string()
        .contains("1 MB"));
}

#[test]
fn removal_and_replacement_delete_the_image() {
    let e = env();
    let s = e.store();
    s.set_icon_image(A, &e.picture("a.png", 64, 64, ImageFormat::Png))
        .unwrap();
    assert!(e.image(A).exists());
    // An emoji in place of the image: the image goes.
    s.set_icon(A, IconKind::Emoji, "🔥").unwrap();
    assert!(!e.image(A).exists());
    s.set_icon_image(A, &e.picture("b.png", 64, 64, ImageFormat::Png))
        .unwrap();
    let list = s.remove_icon(A).unwrap();
    assert!(view(&list, A).is_none());
    assert!(!e.image(A).exists());
    assert!(e.json().get("icons").is_none(), "{}", e.json());
    // Removing again changes nothing.
    assert!(s.remove_icon(A).unwrap().is_empty());
}

#[test]
fn a_missing_image_falls_back_and_a_vanished_area_goes_at_the_next_write() {
    let e = env();
    let s = e.store();
    s.set_icon_image(B, &e.picture("b.png", 40, 40, ImageFormat::Png))
        .unwrap();
    std::fs::remove_file(e.image(B)).unwrap();
    let v = view(&s.icons(), B).cloned().unwrap();
    assert_eq!(v.data_url, None, "the UI shows the initials");
    s.set_icon_image(B, &e.picture("b2.png", 40, 40, ImageFormat::Png))
        .unwrap();
    // B leaves projects.json: its entry and image go when the file is next written.
    s.set_known(Arc::new(|| Some(vec![A.to_string()])));
    assert!(e.image(B).exists());
    s.set_icon(A, IconKind::Lucide, "leaf").unwrap();
    assert!(e.json()["icons"].get(B).is_none(), "{}", e.json());
    assert!(!e.image(B).exists());
}

#[test]
fn read_only_shows_the_icons_and_refuses_changes() {
    let e = env();
    {
        let s = e.store();
        s.set_icon(A, IconKind::Emoji, "💧").unwrap();
        s.set_icon_image(B, &e.picture("b.png", 40, 40, ImageFormat::Png))
            .unwrap();
    }
    let before = std::fs::read(e.data.join(AREAS_FILE)).unwrap();
    let gate = Arc::new(WriteGate::new(
        DataDirInfo {
            path: e.data.clone(),
            isolated: true,
            writable: false,
            readonly_reason: Some(ReadonlyReason::NotWritable),
        },
        Box::new(common::FakeProbe::quiet()),
    ));
    let s = PinStore::open(gate, Duration::ZERO);
    let list = s.icons();
    assert_eq!(view(&list, A).unwrap().value, "💧");
    assert!(view(&list, B).unwrap().data_url.is_some());
    let pic = e.picture("c.png", 40, 40, ImageFormat::Png);
    for r in [
        s.set_icon(A, IconKind::Emoji, "🔥").map(|_| ()),
        s.set_icon_image(A, &pic).map(|_| ()),
        s.remove_icon(B).map(|_| ()),
    ] {
        assert!(matches!(r, Err(CortexError::ReadOnly(_))), "{r:?}");
    }
    assert_eq!(std::fs::read(e.data.join(AREAS_FILE)).unwrap(), before);
    assert!(!e.image(A).exists());
}

#[test]
fn projects_json_stays_byte_identical() {
    let e = env();
    let projects = e.data.join("projects.json");
    let before = std::fs::read(&projects).unwrap();
    let s = e.store();
    s.set_icon(A, IconKind::Emoji, "💧").unwrap();
    s.set_icon(B, IconKind::Lucide, "rocket").unwrap();
    s.set_icon_image(A, &e.picture("a.png", 200, 200, ImageFormat::Png))
        .unwrap();
    s.remove_icon(B).unwrap();
    assert_eq!(std::fs::read(&projects).unwrap(), before);
    // Only the two Tauri-only paths are new in the data folder.
    let mut names: Vec<String> = std::fs::read_dir(&e.data)
        .unwrap()
        .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [ICONS_DIR, "projects.json", AREAS_FILE]);
}

#[test]
fn ipc_sample_round_trips() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ipc-samples/area-icons.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    let t: Vec<AreaIconView> = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&t).unwrap(), v);
    assert_eq!(t.len(), 3);
    assert_eq!(t[2].kind, IconKind::Image);
}

/* ---------- Review L2: symbolic links in `area-icons/` ---------- */

fn listing(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

#[cfg(unix)]
#[test]
fn a_symlinked_icons_folder_is_never_read_written_or_emptied() {
    let e = env();
    let s = e.store();
    s.set_icon_image(A, &e.picture("a.png", 64, 64, ImageFormat::Png))
        .unwrap();
    // `area-icons` becomes a link to a folder outside the data folder holding a file of that name.
    let outside = e.pics.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join(area_icons::image_name(A)), b"keep me").unwrap();
    std::fs::remove_dir_all(e.data.join(ICONS_DIR)).unwrap();
    std::os::unix::fs::symlink(&outside, e.data.join(ICONS_DIR)).unwrap();
    let before = listing(&outside);

    // Not read through the link.
    let list = s.icons();
    assert!(view(&list, A).unwrap().data_url.is_none());
    // Not written through it.
    let r = s.set_icon_image(B, &e.picture("b.png", 40, 40, ImageFormat::Png));
    assert!(
        matches!(r, Err(CortexError::Conflict(ref m)) if m.contains("symbolic link")),
        "{r:?}"
    );
    // Not emptied through it: removing A's icon leaves the outside file alone.
    s.remove_icon(A).unwrap();
    assert_eq!(listing(&outside), before);
}

#[cfg(unix)]
#[test]
fn a_symlinked_icon_image_is_neither_read_nor_followed_on_removal() {
    let e = env();
    let s = e.store();
    s.set_icon_image(A, &e.picture("a.png", 64, 64, ImageFormat::Png))
        .unwrap();
    let outside = e.pics.join("secret.png");
    std::fs::write(&outside, b"not an icon").unwrap();
    std::fs::remove_file(e.image(A)).unwrap();
    std::os::unix::fs::symlink(&outside, e.image(A)).unwrap();
    assert!(view(&s.icons(), A).unwrap().data_url.is_none());
    s.remove_icon(A).unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), b"not an icon");
    // The link is left as it is (never removed through or as the image).
    assert!(std::fs::symlink_metadata(e.image(A))
        .unwrap()
        .file_type()
        .is_symlink());
}
