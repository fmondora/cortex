#!/usr/bin/env python3
# T35 (docs/impl/T35-updates-in-about.md §1.3): the release's version comes from the tag. The release workflow runs
# this in its own checkout, before the tests and the build, so that CARGO_PKG_VERSION and the npm package agree with
# the app version that overlay-version.json gives `tauri build`. Never run by hand on a working tree you keep.
#
#   stamp-version.py X.Y.Z [<tauri dir>]
#
# Writes X.Y.Z into src-tauri/Cargo.toml ([package]), src-tauri/Cargo.lock (the cortex-tauri entry), package.json
# and package-lock.json (top level and packages[""]), changing nothing else in them (text edits, formatting kept).
# Fails, writing nothing, when the version is not MAJOR.MINOR.PATCH or a file does not have the expected shape.
# T35c (review H1): a CRLF checkout (Git for Windows, `core.autocrlf=true`) is matched on LF and written back with
# each file's own line ending; `.gitattributes` keeps these files LF in any new checkout anyway.
import json, os, re, sys

VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")


def die(msg):
    sys.exit(f"stamp-version: {msg}")


def once(text, pattern, repl, what, flags=0):
    new, n = re.subn(pattern, repl, text, count=1, flags=flags)
    if n != 1:
        die(f"{what}: no version found")
    return new


def main():
    if len(sys.argv) not in (2, 3) or not VERSION.fullmatch(sys.argv[1]):
        die("usage: stamp-version.py MAJOR.MINOR.PATCH [<tauri dir>]")
    v = sys.argv[1]
    root = sys.argv[2] if len(sys.argv) == 3 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
    paths = {k: os.path.join(root, p) for k, p in (("toml", "src-tauri/Cargo.toml"), ("lock", "src-tauri/Cargo.lock"),
                                                     ("pkg", "package.json"), ("pkglock", "package-lock.json"))}
    text, eol = {}, {}
    for k, p in paths.items():
        with open(p, encoding="utf-8", newline="") as f:
            raw = f.read()
        eol[k] = "\r\n" if "\r\n" in raw else "\n"
        text[k] = raw.replace("\r\n", "\n")
    out = {}
    # Cargo.toml: the first `version = "…"` of [package], before any other section.
    m = re.search(r"(?ms)^\[package\]\n(.*?)(?=^\[|\Z)", text["toml"])
    if not m:
        die("Cargo.toml: no [package]")
    pkg = once(m.group(1), r'(?m)^(version\s*=\s*")[^"]*(")', rf"\g<1>{v}\g<2>", "Cargo.toml [package]")
    out["toml"] = text["toml"][: m.start(1)] + pkg + text["toml"][m.end(1):]
    name = re.search(r'(?m)^name\s*=\s*"([^"]+)"', m.group(1))
    if not name:
        die("Cargo.toml: no package name")
    crate = re.escape(name.group(1))
    out["lock"] = once(text["lock"], rf'(?m)^(\[\[package\]\]\nname = "{crate}"\nversion = ")[^"]*(")',
                       rf"\g<1>{v}\g<2>", f"Cargo.lock ({name.group(1)})")
    # package.json: the top-level "version" (two spaces of indent, as npm writes it).
    out["pkg"] = once(text["pkg"], r'(?m)^(  "version":\s*")[^"]*(")', rf"\g<1>{v}\g<2>", "package.json")
    # package-lock.json: the top-level "version", then the one of packages[""].
    lock = once(text["pkglock"], r'(?m)^(  "version":\s*")[^"]*(")', rf"\g<1>{v}\g<2>", "package-lock.json")
    root_pkg = re.search(r'(?ms)^    "": \{\n(.*?)^    \}', lock)
    if not root_pkg:
        die('package-lock.json: no packages[""]')
    inner = once(root_pkg.group(1), r'(?m)^(      "version":\s*")[^"]*(")', rf"\g<1>{v}\g<2>", 'package-lock.json packages[""]')
    out["pkglock"] = lock[: root_pkg.start(1)] + inner + lock[root_pkg.end(1):]
    for k in ("pkg", "pkglock"):
        d = json.loads(out[k])
        if d.get("version") != v or (k == "pkglock" and d["packages"][""].get("version") != v):
            die(f"{os.path.basename(paths[k])}: the version did not land where npm reads it")
    for k, p in paths.items():
        with open(p, "w", encoding="utf-8", newline="") as f:
            f.write(out[k] if eol[k] == "\n" else out[k].replace("\n", eol[k]))
    print(f"stamp-version: {v} in Cargo.toml, Cargo.lock, package.json, package-lock.json")


main()
